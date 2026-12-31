//! Reconcile incremental thread_items, completions, plans and child activity.
use super::{
    index::{HistoryIndex, Turn},
    Head,
};
use crate::features::progress::{History, Signal as Kind, Timeline};
use crate::features::progress::{Ms, Sample, Stage};
use rusqlite::{params, Connection, OptionalExtension, Result};
use std::collections::HashMap;

#[derive(Default)]
pub(super) struct Activity {
    turn: String,
    ordinal: i64,
    updated: i64,
    seen: Ms,
    work: u32,
    start: Ms,
    timeline: Timeline,
    answer: Option<i64>,
    pending: HashMap<i64, (Ms, Kind)>,
    waiting: bool,
    history: History,
    steps: Vec<Ms>,
    plan: Option<(u32, u32)>,
    plan_at: Ms,
    plan_row: Option<i64>,
}
fn median(ns: &mut [Ms], min: usize) -> Ms {
    if ns.len() < min {
        return 0;
    }
    ns.sort_unstable();
    ns[ns.len() / 2]
}

// Project only these states for the few item types that need them. In
// particular, never select command text, command output or message content.
const SIGNAL: &str = "CASE
  WHEN item_type IN ('agentMessage','subAgentActivity','fileChange') AND octet_length(item_json)<262144
   THEN CASE WHEN json_valid(item_json) THEN CASE
    WHEN item_type='agentMessage' AND json_extract(item_json,'$.phase') IN ('final_answer','finalAnswer')
      AND json_extract(item_json,'$.delivery') IS NULL THEN 1
    WHEN item_type='subAgentActivity' AND json_extract(item_json,'$.kind')!='completed' THEN 2
    WHEN item_type='fileChange' AND json_extract(item_json,'$.status')='completed' THEN 3
    WHEN item_type='fileChange' AND json_extract(item_json,'$.status') IN ('failed','declined','cancelled','canceled','interrupted') THEN 4
    ELSE 0 END ELSE 0 END
  WHEN item_type IN ('commandExecution','imageGeneration','mcpToolCall','fileChange','dynamicToolCall')
    AND octet_length(item_json)<32768 THEN CASE WHEN json_valid(item_json) THEN CASE
      WHEN json_extract(item_json,'$.status') IN ('failed','cancelled','canceled','declined','interrupted')
        OR (item_type='commandExecution' AND CAST(json_extract(item_json,'$.exitCode') AS INTEGER) != 0)
      THEN 4 ELSE 0 END ELSE 0 END
  ELSE 0 END";

impl Activity {
    pub(super) fn refresh(
        &mut self,
        history: &HistoryIndex,
        head: &Head,
        turn: &Turn,
    ) -> Result<()> {
        if self.turn != turn.id {
            *self = Self {
                turn: turn.id.clone(),
                ordinal: -1,
                updated: -1,
                start: turn.start,
                seen: turn.start,
                ..Default::default()
            };
            self.history = history.previous_durations(head, turn.ordinal)?;
        }
        self.read(&history.db, &head.id, history.has_ordinal, history.has_json)
    }

    pub(super) fn merge_plan(&mut self, progress: (u32, u32), when: Ms) {
        // The cursor already selected the last complete record when calls
        // were flushed in the same millisecond.
        if self.plan.is_none() || when >= self.plan_at {
            self.plan = Some(progress);
            self.plan_at = when;
            self.seen = self.seen.max(when);
        }
    }

    pub(super) fn sample(&self, head: &Head, turn: Turn) -> Sample {
        let Turn {
            id: turn,
            stage,
            start,
            ..
        } = turn;
        Sample {
            id: head.id.clone(),
            turn,
            title: head.title.clone(),
            project: head.project.clone(),
            start,
            seen: self.seen,
            stage: if stage == Stage::Working && self.waiting {
                Stage::Waiting
            } else {
                stage
            },
            work: self.work,
            evidence: Default::default(),
            answering: self.answer == Some(self.ordinal),
            live_tool: self
                .pending
                .values()
                .any(|(_, k)| !matches!(k, Kind::Message | Kind::Thought)),
            history: self.history,
            plan: self.plan,
            step_median: median(&mut self.steps.clone(), 5),
        }
    }

    fn finish(&mut self, begin: Ms, finish: Ms, kind: Kind) {
        let duration = if begin > 0 {
            finish.saturating_sub(begin).max(0)
        } else {
            0
        };
        self.timeline.record(self.start, finish, duration, kind);
        if matches!(kind, Kind::Message | Kind::Thought) {
            return;
        }
        self.work = self.work.saturating_add(1);
        if duration > 0 {
            if self.steps.len() >= 31 {
                self.steps.remove(0);
            }
            self.steps.push(duration)
        }
    }

    fn read(&mut self, h: &Connection, id: &str, incremental: bool, has_json: bool) -> Result<()> {
        if !incremental {
            *self = Self {
                turn: self.turn.clone(),
                start: self.start,
                seen: self.start,
                history: self.history,
                ordinal: -1,
                updated: -1,
                ..Default::default()
            };
        }
        let ordinal = if incremental {
            "updated_at_ordinal"
        } else {
            "rollout_ordinal"
        };
        let flag = if has_json { SIGNAL } else { "0" };
        let sql = format!("SELECT rollout_ordinal,{ordinal},item_type,created_at_ms,started_at_ms,completed_at_ms,{flag}
              FROM thread_items WHERE thread_id=?1 AND turn_id=?2 AND {ordinal}>=?3 ORDER BY {ordinal},rollout_ordinal");
        let mut query = h.prepare_cached(&sql)?;
        let mut rows = query.query(params![id, self.turn, self.updated])?;
        let prior = self.ordinal;
        while let Some(row) = rows.next()? {
            self.apply_item(row, prior)?;
        }
        if incremental && !self.pending.is_empty() {
            self.resolve_pending(h, id, flag)?;
        }
        // A step status can change in place even after newer commands have
        // appeared. Refresh just the last plan row via its indexed ordinal.
        if let Some(row) = self.plan_row.filter(|_| has_json) {
            self.read_plan(h, id, row)?;
        }
        Ok(())
    }

    fn apply_item(&mut self, row: &rusqlite::Row<'_>, prior: i64) -> Result<()> {
        let seq: i64 = row.get(0)?;
        let up: i64 = row.get(1)?;
        let kind: String = row.get(2)?;
        let created: Option<Ms> = row.get(3)?;
        let started: Option<Ms> = row.get(4)?;
        let end: Option<Ms> = row.get(5)?;
        let state: i32 = row.get(6)?;
        let begin = started.or(created).unwrap_or(0);
        let at = end.unwrap_or(begin);
        self.ordinal = self.ordinal.max(seq);
        self.updated = self.updated.max(up);
        let latest = seq == self.ordinal;
        if state == 4 {
            self.pending.remove(&seq);
            // An unsuccessful tool is not a successful milestone. Keep
            // watching the main turn; it may retry without user input.
            return Ok(());
        }
        let observation = match kind.as_str() {
            "agentMessage" => Some(Kind::Message),
            "reasoning" => Some(Kind::Thought),
            "commandExecution" | "mcpToolCall" | "dynamicToolCall" | "webSearch" | "imageView"
            | "shellCommand" | "toolCall" => Some(Kind::Work),
            "imageGeneration" => Some(Kind::Output),
            "fileChange" => Some(if state == 3 { Kind::Output } else { Kind::Work }),
            "subAgentActivity" if state == 2 => {
                // Starting a child or exchanging a message isn't a completed operation.
                self.timeline.record(self.start, at, 0, Kind::Parallel);
                self.seen = self.seen.max(at);
                return Ok(());
            }
            "collabAgentToolCall" | "subAgentActivity" => Some(Kind::Parallel),
            _ => None,
        };
        if let Some(event) = observation {
            if let Some(finish) = end {
                if self.pending.remove(&seq).is_some() || seq > prior {
                    self.finish(begin, finish, event);
                }
            } else {
                self.pending.insert(seq, (begin, event));
            }
            if latest {
                self.answer = (state == 1 && end.is_some()).then_some(seq);
                self.waiting = false;
            }
        } else {
            match kind.as_str() {
                "requestUserInput" | "approvalRequest" | "userInputRequest" | "requestApproval"
                    if latest =>
                {
                    self.waiting = end.is_none()
                }
                "userMessage" | "approvalResponse" | "userInputResponse" if latest => {
                    self.waiting = false
                }
                "plan" | "planUpdate" | "turnPlanUpdated" | "turn/plan/updated" => {
                    self.plan_row = Some(seq.max(self.plan_row.unwrap_or(seq)));
                }
                _ => return Ok(()),
            }
        }
        self.seen = self.seen.max(at);
        Ok(())
    }

    // Some versions complete an existing row without increasing its
    // ordinal. A single query checks every outstanding operation, even if
    // earlier items are still pending. Do not rescan finished output.
    fn resolve_pending(&mut self, h: &Connection, id: &str, flag: &str) -> Result<()> {
        let sql = format!("SELECT rollout_ordinal,completed_at_ms,{flag} FROM thread_items
                WHERE thread_id=?1 AND turn_id=?2 AND rollout_ordinal IN
                (SELECT value FROM json_each(?3)) AND completed_at_ms IS NOT NULL ORDER BY rollout_ordinal");
        let mut done = h.prepare_cached(&sql)?;
        let numbers = serde_json::json!(self.pending.keys().collect::<Vec<_>>()).to_string();
        let mut finished = done.query(params![id, self.turn, numbers])?;
        while let Some(row) = finished.next()? {
            let seq = row.get(0)?;
            let end = row.get(1)?;
            let state: i32 = row.get(2)?;
            let Some((beg, kind)) = self.pending.remove(&seq) else {
                continue;
            };
            if state == 4 {
                continue;
            }
            self.seen = self.seen.max(end);
            self.finish(beg, end, if state == 3 { Kind::Output } else { kind });
            if seq == self.ordinal {
                self.answer = (state == 1).then_some(seq);
            }
        }
        Ok(())
    }

    fn read_plan(&mut self, h: &Connection, id: &str, ordinal: i64) -> Result<()> {
        // A Markdown plan has no completion states. Only an array of known
        // statuses is actionable. Do not let malformed text become "0 of N".
        let mut q=h.prepare_cached("WITH latest AS (
          SELECT CASE WHEN json_valid(item_json) THEN item_json ELSE '{}' END AS p,
                coalesce(completed_at_ms,started_at_ms,created_at_ms,0) AS t
          FROM thread_items WHERE thread_id=?1 AND turn_id=?2 AND rollout_ordinal=?3
            AND item_type IN ('plan','turnPlanUpdated','planUpdate','turn/plan/updated')
          ORDER BY rollout_ordinal DESC LIMIT 1),
          steps AS (SELECT t, CASE WHEN j.type='object' THEN json_extract(j.value,'$.status') END AS state
            FROM latest, json_each(CASE
             WHEN json_type(p,'$.plan')='array' THEN json_extract(p,'$.plan')
             WHEN json_type(p,'$.params.plan')='array' THEN json_extract(p,'$.params.plan')
             ELSE '[]' END) j)
          SELECT count(*) FILTER (WHERE state='completed'),count(*),max(t)
          FROM steps HAVING count(*) BETWEEN 1 AND 1024
             AND count(*)=count(*) FILTER (WHERE state IN ('pending','inProgress','in_progress','completed'))")?;
        let value: Option<(u32, u32, Ms)> = q
            .query_row(params![id, self.turn, ordinal], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?))
            })
            .optional()?;
        if let Some((d, n, t)) = value {
            if t >= self.plan_at {
                self.plan = Some((d, n));
                self.plan_at = t;
                self.seen = self.seen.max(t);
            }
        }
        Ok(())
    }
}

pub(super) fn summarize(
    rows: &mut [Sample],
    children: &[(String, String)],
    cache: &HashMap<String, Activity>,
) {
    for r in rows {
        let Some(activity) = cache.get(&r.id).filter(|a| a.turn == r.turn) else {
            continue;
        };
        let mut merged = None;
        for (parent, id) in children {
            if r.stage.ended() || parent != &r.id {
                continue;
            }
            let child = &cache[id];
            if child.start < r.start {
                continue;
            }
            r.seen = r.seen.max(child.seen);
            r.work = r.work.saturating_add(child.work);
            merged
                .get_or_insert_with(|| activity.timeline.clone())
                .merge_child(child.start - r.start, &child.timeline);
        }
        r.evidence = merged
            .as_ref()
            .unwrap_or(&activity.timeline)
            .summarize(r.history);
    }
}
