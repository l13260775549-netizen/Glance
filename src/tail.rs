//! Compatibility reader for Codex versions without the turn-history index.
//! Open only regular session files inside CODEX_HOME/sessions. Incremental, bounded
//! reads skip long records. Only a named update_plan call can supply step states.
use crate::estimate::{Kind, Timeline};
use crate::model::*;
use crate::source::Head;
use serde::Deserialize;
use std::{
    collections::{HashMap, HashSet},
    fs::{self, File},
    io::{self, Read, Seek, SeekFrom},
    path::{Path, PathBuf},
};
use time::{format_description::well_known::Rfc3339, OffsetDateTime};

const CHUNK: usize = 64 * 1024;
const CONTROL_LIMIT: usize = 1024 * 1024;
const LOOKBACK: u64 = 8 * 1024 * 1024;

#[derive(Deserialize, Default)]
#[serde(default)]
struct Event<'a> {
    timestamp: &'a str,
    #[serde(borrow, rename = "type")]
    kind: &'a str,
    #[serde(borrow)]
    payload: Payload<'a>,
}
#[derive(Deserialize, Default)]
#[serde(default)]
struct Payload<'a> {
    id: Option<&'a str>,
    name: Option<&'a str>,
    role: Option<&'a str>,
    phase: Option<&'a str>,
    delivery: Option<&'a str>,
    call_id: Option<&'a str>,
    item: Option<Item<'a>>,
    turn_id: &'a str,
    #[serde(rename = "type")]
    kind: &'a str,
    started_at: Option<i64>,
    source: Option<serde_json::Value>,
    thread_source: Option<&'a str>,
    #[serde(borrow)]
    plan: Option<Vec<Step<'a>>>,
}
#[derive(Deserialize)]
struct Step<'a> {
    status: &'a str,
}
#[derive(Deserialize)]
struct Item<'a> {
    #[serde(rename = "type")]
    kind: &'a str,
    phase: Option<&'a str>,
    delivery: Option<&'a str>,
}

fn count_plan(steps: &[Step<'_>]) -> Option<(u32, u32)> {
    if steps.is_empty()
        || steps.len() > 1024
        || steps.iter().any(|s| {
            !matches!(
                s.status,
                "completed" | "in_progress" | "inProgress" | "pending"
            )
        })
    {
        return None;
    }
    Some((
        steps.iter().filter(|s| s.status == "completed").count() as u32,
        steps.len() as u32,
    ))
}

// Called only after verifying the event type, exact built-in name and turn.
// A tool output or a user message quoting a plan can never set the estimate.
fn call_plan(line: &[u8]) -> Option<(u32, u32)> {
    #[derive(Deserialize)]
    struct Call {
        payload: Args,
    }
    #[derive(Deserialize)]
    struct Args {
        arguments: String,
    }
    #[derive(Deserialize)]
    struct Plan<'a> {
        #[serde(borrow)]
        plan: Vec<Step<'a>>,
    }
    let args = serde_json::from_slice::<Call>(line).ok()?.payload.arguments;
    let plan = serde_json::from_str::<Plan<'_>>(&args).ok()?;
    count_plan(&plan.plan)
}

fn stamp(s: &str) -> Ms {
    OffsetDateTime::parse(s, &Rfc3339)
        .map(|v| (v.unix_timestamp_nanos() / 1_000_000) as i64)
        .unwrap_or(0)
}
#[derive(Default)]
struct Cursor {
    offset: u64,
    pending: Vec<u8>,
    discard: bool,
    meta: bool,
    reject: bool,
    sample: Sample,
    timeline: Timeline,
    calls: HashMap<String, Ms>,
    plan_only: bool,
    hint: u64,
    plan_at: Ms,
}
impl Cursor {
    fn line(&mut self, line: &[u8], head: &Head) {
        if self.reject {
            return;
        }
        if self.plan_only && self.meta {
            let Ok(header) = std::str::from_utf8(line) else {
                return;
            };
            if ![
                "task_started",
                "plan_update",
                "update_plan",
                "task_complete",
                "turn_aborted",
                "task_failed",
            ]
            .iter()
            .any(|k| header.contains(k))
            {
                return;
            }
        }
        let Ok(e) = serde_json::from_slice::<Event<'_>>(line) else {
            return;
        };
        let p = e.payload;
        if !self.meta {
            let source = p
                .source
                .as_ref()
                .and_then(|s| {
                    s.as_str()
                        .or_else(|| s.get("custom").and_then(|x| x.as_str()))
                })
                .unwrap_or("");
            self.reject = e.kind != "session_meta"
                || p.id != Some(head.id.as_str())
                || !is_id(&head.id)
                || !matches!(
                    source,
                    "cli" | "vscode" | "desktop" | "appServer" | "app_server" | "chatgpt" | "atlas"
                )
                || p.thread_source
                    .is_some_and(|s| s != "user" && !s.is_empty());
            self.meta = true;
            return;
        }
        if e.kind != "event_msg" && e.kind != "response_item" {
            return;
        }
        let when = stamp(e.timestamp);
        if when <= 0 {
            return;
        }
        if e.kind == "event_msg" && p.kind == "task_started" && is_id(p.turn_id) {
            self.timeline = Timeline::default();
            self.plan_at = 0;
            self.calls.clear();
            self.sample = Sample {
                id: head.id.clone(),
                turn: p.turn_id.to_owned(),
                title: head.title.clone(),
                project: head.project.clone(),
                stage: Stage::Working,
                start: p
                    .started_at
                    .filter(|s| *s > 0)
                    .map(|s| if s < 10_000_000_000 { s * 1000 } else { s })
                    .unwrap_or(when),
                seen: when,
                ..Default::default()
            };
            return;
        }
        let r = &mut self.sample;
        if r.turn.is_empty() || r.stage.ended() || (!p.turn_id.is_empty() && p.turn_id != r.turn) {
            return;
        }
        let plan = match (e.kind, p.kind) {
            ("event_msg", "plan_update" | "turn_plan_updated") => {
                p.plan.as_deref().and_then(count_plan)
            }
            ("response_item", "function_call")
                if matches!(p.name, Some("update_plan" | "functions.update_plan")) =>
            {
                call_plan(line)
            }
            _ => None,
        };
        if let Some(progress) = plan {
            r.plan = Some(progress);
            self.plan_at = when;
            r.seen = r.seen.max(when);
            return;
        }
        match (e.kind, p.kind) {
            ("event_msg", "task_complete" | "turn_aborted" | "task_failed")
                if p.turn_id == r.turn =>
            {
                r.stage = Stage::parse(p.kind)
            }
            _ if self.plan_only => return,
            (
                "event_msg",
                "request_user_input"
                | "exec_approval_request"
                | "apply_patch_approval_request"
                | "request_permissions",
            ) => r.stage = Stage::Waiting,
            ("event_msg", "user_message" | "user_input_response" | "approval_response") => {
                r.stage = Stage::Working;
                r.answering = false;
            }
            ("event_msg", "item_completed")
                if p.item.as_ref().is_some_and(|v| v.kind == "AgentMessage") =>
            {
                let item = p.item.unwrap();
                r.answering = matches!(item.phase, Some("final_answer" | "finalAnswer"))
                    && item.delivery.is_none();
                self.timeline.record(r.start, when, 0, Kind::Message);
                r.stage = Stage::Working
            }
            ("response_item", "message") if p.role == Some("assistant") => {
                // The paired item_completed event carries delivery metadata.
                // Raw messages can be async, so are not sufficient for a finish signal.
                self.timeline.record(r.start, when, 0, Kind::Message);
                r.stage = Stage::Working;
            }
            ("event_msg", "agent_message") => {
                self.timeline.record(r.start, when, 0, Kind::Message);
                r.answering = p.phase == Some("final_answer") && p.delivery.is_none();
                r.stage = Stage::Working
            }
            ("response_item", "reasoning") => {
                self.timeline.record(r.start, when, 0, Kind::Thought);
                r.answering = false;
                r.stage = Stage::Working
            }
            ("response_item", "function_call" | "custom_tool_call") => {
                if let Some(id) = p
                    .call_id
                    .filter(|s| s.len() <= 160 && self.calls.len() < 64)
                {
                    self.calls.insert(id.into(), when);
                }
                r.live_tool = true;
                r.answering = false;
                r.stage = Stage::Working
            }
            (
                "response_item",
                "function_call_output" | "custom_tool_call_output" | "web_search_call",
            ) => {
                let began = p
                    .call_id
                    .and_then(|id| self.calls.remove(id))
                    .unwrap_or(when);
                self.timeline
                    .record(r.start, when, when.saturating_sub(began), Kind::Work);
                r.work = r.work.saturating_add(1);
                r.live_tool = !self.calls.is_empty();
                r.answering = false;
                r.stage = Stage::Working
            }
            _ => return,
        }
        r.seen = r.seen.max(when);
    }
    fn consume(&mut self, bytes: &[u8], head: &Head) {
        for block in bytes.split_inclusive(|&b| b == b'\n') {
            let end = block.last() == Some(&b'\n');
            let length = self.pending.len() + block.len();
            if !self.discard && length > CHUNK {
                // Large tool results are skipped. Metadata and terminal events
                // can also be long, so give just those a bounded larger limit.
                // A write boundary may split the event name. Classify against
                // the beginning of the *whole* line without copying its body.
                let mut header = [0; 256];
                let first = self.pending.len().min(header.len());
                let extra = block.len().min(header.len() - first);
                header[..first].copy_from_slice(&self.pending[..first]);
                header[first..first + extra].copy_from_slice(&block[..extra]);
                let prefix = &header[..first + extra];
                let control = !self.meta
                    || ["task_complete", "turn_aborted", "task_failed"]
                        .iter()
                        .any(|k| prefix.windows(k.len()).any(|w| w == k.as_bytes()));
                if !control || length > CONTROL_LIMIT {
                    self.discard = true;
                    self.pending.clear()
                }
            }
            if !self.discard {
                if self.pending.is_empty() && end {
                    self.line(block, head)
                } else {
                    self.pending.extend_from_slice(block);
                    if end {
                        let tmp = std::mem::take(&mut self.pending);
                        self.line(&tmp, head);
                    }
                }
            }
            if end {
                self.discard = false
            }
        }
    }
    fn refresh(&mut self, head: &Head, path: &Path) -> io::Result<()> {
        let mut file = File::open(path)?;
        let len = file.metadata()?.len();
        if len < self.offset {
            *self = Self {
                plan_only: self.plan_only,
                ..Self::default()
            };
        }
        if self.reject || len == self.offset {
            return Ok(());
        }
        let mut buf = vec![0; CHUNK];
        let lookback = if self.plan_only { 512 * 1024 } else { LOOKBACK };
        if self.offset == 0 && (len > lookback || self.hint > 0) {
            // Read at most the metadata record before seeking to the bounded tail.
            while !self.meta && self.pending.len() < CONTROL_LIMIT {
                let n = file.read(&mut buf)?;
                if n == 0 {
                    break;
                }
                if let Some(end) = buf[..n].iter().position(|b| *b == b'\n') {
                    self.consume(&buf[..=end], head);
                    break;
                }
                self.consume(&buf[..n], head);
                if self.discard {
                    break;
                }
            }
            if !self.meta {
                self.reject = true;
                return Ok(());
            }
            if self.hint > 0 && self.hint <= len {
                self.offset = self.hint;
            }
            if !self.plan_only && len - self.offset > lookback {
                self.offset = len - lookback;
                self.discard = true;
            }
        }
        if self.plan_only && len - self.offset > lookback {
            // A plan frequently precedes a large attachment or tool result.
            // Also scan the first two blocks from the indexed turn (or the
            // current cursor). Still require an actual matching task_started.
            file.seek(SeekFrom::Start(self.offset))?;
            let tail = len - lookback;
            let through = (self.offset + 2 * CHUNK as u64).min(tail);
            while self.offset < through && !self.reject {
                let n =
                    file.read(&mut buf[..(through - self.offset).min(CHUNK as u64) as usize])?;
                if n == 0 {
                    return Ok(());
                }
                self.consume(&buf[..n], head);
                self.offset += n as u64;
            }
            if self.offset < tail {
                self.offset = tail;
                self.pending.clear();
                self.discard = true;
            }
        }
        file.seek(SeekFrom::Start(self.offset))?;
        let end = len.min(self.offset + lookback);
        while self.offset < end && !self.reject {
            let n = file.read(&mut buf[..(end - self.offset).min(CHUNK as u64) as usize])?;
            if n == 0 {
                break;
            }
            self.consume(&buf[..n], head);
            self.offset += n as u64;
        }
        Ok(())
    }
}
#[derive(Default)]
pub struct Tails {
    dir: PathBuf,
    files: HashMap<String, Cursor>,
    plans: HashMap<String, (String, PathBuf, Cursor)>,
}
impl Tails {
    pub fn new(dir: PathBuf) -> Self {
        Self {
            dir,
            files: HashMap::new(),
            plans: HashMap::new(),
        }
    }
    pub fn retain_plans(&mut self, relevant: &HashSet<String>) {
        self.plans.retain(|id, _| relevant.contains(id));
    }

    pub fn has_plans(&self) -> bool {
        !self.plans.is_empty()
    }
    pub fn plans_dirty(&self) -> bool {
        self.plans
            .values()
            .any(|(_, path, c)| !c.reject && path.metadata().is_ok_and(|m| m.len() != c.offset))
    }

    pub fn plan(
        &mut self,
        head: &Head,
        turn: &str,
        offset: Option<i64>,
    ) -> Option<((u32, u32), Ms)> {
        let path = head.path.canonicalize().ok()?;
        if !path.starts_with(self.dir.canonicalize().ok()?)
            || path.extension().is_none_or(|s| s != "jsonl")
            || !path.is_file()
        {
            return None;
        }
        let (saved, location, c) = self.plans.entry(head.id.clone()).or_default();
        if saved != turn || location != &path {
            *saved = turn.into();
            *location = path;
            *c = Cursor {
                plan_only: true,
                hint: offset.unwrap_or(0).max(0) as u64,
                ..Default::default()
            };
        }
        c.refresh(head, location).ok()?;
        if c.reject || c.sample.turn != turn {
            return None;
        }
        Some((c.sample.plan?, c.plan_at))
    }

    fn discover(&self, at: Ms) -> Vec<Head> {
        let mut heads = Vec::new();
        let mut visited = HashSet::new();
        let Ok(now) = OffsetDateTime::from_unix_timestamp(at / 1000) else {
            return heads;
        };
        for day in [now - time::Duration::DAY, now, now + time::Duration::DAY] {
            let dir = self.dir.join(format!(
                "{:04}/{:02}/{:02}",
                day.year(),
                day.month() as u8,
                day.day()
            ));
            let Ok(it) = fs::read_dir(dir) else { continue };
            for file in it.flatten() {
                let path = file.path();
                let name = path.file_stem().and_then(|s| s.to_str()).unwrap_or("");
                if !name.starts_with("rollout-") || path.extension().is_none_or(|s| s != "jsonl") {
                    continue;
                }
                let Some(id) = name.get(name.len().saturating_sub(36)..) else {
                    continue;
                };
                if !is_id(id) || !visited.insert(id.to_string()) {
                    continue;
                }
                let stamp = file
                    .metadata()
                    .ok()
                    .and_then(|m| m.modified().ok())
                    .and_then(|s| s.duration_since(std::time::UNIX_EPOCH).ok())
                    .map(|s| s.as_millis() as Ms)
                    .unwrap_or_default();
                if at - stamp < 1_800_000 || self.files.contains_key(id) {
                    heads.push(Head {
                        id: id.into(),
                        path,
                        stamp,
                        ..Default::default()
                    })
                }
            }
        }
        heads.sort_by_key(|h| std::cmp::Reverse(h.stamp));
        heads.truncate(48);
        heads
    }
    pub fn poll(&mut self, at: Ms, heads: &[Head], ids: &[String]) -> io::Result<Vec<Sample>> {
        let base = self.dir.canonicalize()?;
        let found;
        let heads = if heads.is_empty() {
            found = self.discover(at);
            &found[..]
        } else {
            heads
        };
        let mut samples = Vec::new();
        let mut keep = HashSet::new();
        for h in heads
            .iter()
            .filter(|h| h.parent.is_none() && (at - h.stamp <= 1_800_000 || ids.contains(&h.id)))
        {
            let Ok(path) = h.path.canonicalize() else {
                continue;
            };
            if !path.starts_with(&base)
                || path.extension().is_none_or(|s| s != "jsonl")
                || !path.is_file()
            {
                continue;
            }
            keep.insert(h.id.clone());
            let cursor = self.files.entry(h.id.clone()).or_default();
            if cursor.refresh(h, &path).is_ok() && cursor.sample.valid() {
                cursor.sample.evidence = cursor.timeline.evidence();
                samples.push(cursor.sample.clone())
            }
        }
        self.files.retain(|id, _| keep.contains(id));
        Ok(samples)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture::{thread_id, turn_id};
    #[test]
    fn terminal_event_split_inside_name_with_a_long_final_message() {
        let head = Head {
            id: thread_id(5),
            ..Default::default()
        };
        let mut cur = Cursor {
            meta: true,
            sample: Sample {
                turn: turn_id(5),
                ..Sample::default()
            },
            ..Default::default()
        };
        let prefix = br#"{"timestamp":"2026-12-12T00:00:00Z","type":"event_msg","payload":{"type":"task_com"#;
        cur.consume(prefix, &head);
        let remainder = format!(
            "plete\",\"turn_id\":\"{}\",\"last_agent_message\":\"{}\"}}}}\n",
            turn_id(5),
            "X".repeat(125000)
        );
        for chunk in remainder.as_bytes().chunks(CHUNK) {
            cur.consume(chunk, &head);
        }
        assert_eq!(cur.sample.stage, Stage::Done);
        assert!(cur.pending.is_empty());
    }
}
