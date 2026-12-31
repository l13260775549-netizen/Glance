//! Read-only adapter. Projects identifiers, time, labels, kinds and structured status flags.
//! State and history are separate read-only connections. We never resume a Codex thread.
use crate::estimate::{History, Kind, Timeline};
use crate::model::*;
use crate::tail::Tails;
use rusqlite::{params, Connection, OpenFlags, OptionalExtension};
use serde_json::Value;
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    time::Duration,
};

type Result<T> = std::result::Result<T, rusqlite::Error>;

pub fn home() -> PathBuf {
    std::env::var_os("CODEX_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| crate::config::user_dir().join(".codex"))
}
fn latest(root: &Path, prefix: &str) -> Option<PathBuf> {
    std::fs::read_dir(root)
        .ok()?
        .flatten()
        .filter_map(|f| {
            let name = f.file_name();
            let name = name.to_str()?;
            let version = name
                .strip_prefix(prefix)?
                .strip_suffix(".sqlite")?
                .parse::<u32>()
                .ok()?;
            Some((version, f.path()))
        })
        .max_by_key(|p| p.0)
        .map(|p| p.1)
}
// Codex may create the history index after the UI has started, or rotate
// state_N.sqlite during an upgrade. A live SQLite handle can still refer to
// an old file after a rename. Compare identity, never the write timestamp.
#[derive(Clone, PartialEq)]
struct IndexFile {
    path: PathBuf,
    identity: u64,
}
impl IndexFile {
    fn find(root: &Path, prefix: &str) -> Option<Self> {
        let path = latest(root, prefix)?;
        let metadata = path.metadata().ok()?;
        #[cfg(unix)]
        let identity = std::os::unix::fs::MetadataExt::ino(&metadata);
        #[cfg(windows)]
        let identity = std::os::windows::fs::MetadataExt::creation_time(&metadata);
        Some(Self { path, identity })
    }
}
#[derive(Clone, PartialEq)]
struct Indices {
    state: Option<IndexFile>,
    history: Option<IndexFile>,
}
impl Indices {
    fn current(root: &Path) -> Self {
        Self {
            state: IndexFile::find(root, "state_"),
            history: IndexFile::find(root, "thread_history_"),
        }
    }
}
fn open(path: &Path) -> Result<Connection> {
    let db = Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )?;
    db.busy_timeout(Duration::ZERO)?;
    db.execute_batch("PRAGMA query_only=ON; PRAGMA trusted_schema=OFF; PRAGMA cache_size=-768;")?;
    Ok(db)
}
fn columns(db: &Connection, table: &str) -> Result<HashSet<String>> {
    let mut q = db.prepare(&format!("PRAGMA table_info({table})"))?;
    let c = q
        .query_map([], |r| r.get(1))?
        .collect::<Result<HashSet<String>>>()?;
    Ok(c)
}
#[derive(Default, Debug, Clone)]
pub(crate) struct Head {
    pub id: String,
    pub title: String,
    pub project: String,
    pub path: PathBuf,
    pub stamp: Ms,
    pub parent: Option<String>,
}

#[derive(Default)]
pub struct Reader {
    root: PathBuf,
    indices: Option<Indices>,
    last_index_check: Ms,
    state: Option<Connection>,
    history: Option<Connection>,
    head_sql: String,
    by_id: String,
    tails: Tails,
    cache: HashMap<String, Activity>,
    has_ordinal: bool,
    has_duration: bool,
    has_json: bool,
    has_offset: bool,
    version: Option<(i64, i64)>,
    last_refresh: Ms,
    pub kind: &'static str,
    old: Vec<Sample>,
}
#[derive(Default)]
struct Activity {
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

impl Reader {
    pub fn new(root: PathBuf) -> Self {
        Self {
            tails: Tails::new(root.join("sessions")),
            root,
            ..Default::default()
        }
    }
    pub fn reads_rollouts(&self) -> bool {
        matches!(self.kind, "rollout" | "mixed") || self.tails.has_plans()
    }
    pub fn reset(&mut self) {
        *self = Self::new(self.root.clone())
    }
    fn connect(&mut self, files: &Indices) -> Result<()> {
        let Some(state) = &files.state else {
            return Ok(());
        };
        let db = open(&state.path)?;
        let c = columns(&db, "threads")?;
        let field = |k: &str, def: &str| {
            if c.contains(k) {
                k.to_owned()
            } else {
                def.to_owned()
            }
        };
        let stamp = field("updated_at_ms", "updated_at*1000");
        let name = field("name", "''");
        let title = field("title", "''");
        let cwd = field("cwd", "''");
        let path = field("rollout_path", "''");
        let source = field("source", "'cli'");
        let ty = field("thread_source", "NULL");
        let agent = field("agent_path", "NULL");
        let attach = field("attached_thread_parent_id", "NULL");
        let archived = field("archived", "0");
        let query=format!("SELECT id, substr(coalesce(nullif({name},''),case when length({title})<=80 then {title} end,''),1,72),
          coalesce({cwd},''),coalesce({path},''),coalesce({stamp},0),substr({source},1,1024),coalesce({ty},'')
          FROM threads WHERE {archived}=0 AND {attach} IS NULL AND (
           ({agent} IS NULL AND ({ty}='user' OR {ty} IS NULL OR {ty}='') AND
            ({source} in ('vscode','cli','appServer','desktop','app_server','chatgpt','atlas') OR {source} LIKE '{{\"custom\":\"chatgpt\"%' OR {source} LIKE '{{\"custom\":\"atlas\"%'))
           OR {ty}='subagent' OR {source} LIKE '{{\"subagent\":{{\"thread_spawn\"%')");
        self.head_sql = format!("{query} ORDER BY {stamp} DESC LIMIT 96");
        self.by_id = format!("{query} AND id=?1");
        db.prepare(&self.head_sql)?;
        if let Some(file) = &files.history {
            let h = open(&file.path)?;
            let items = columns(&h, "thread_items")?;
            let turns = columns(&h, "thread_turns")?;
            if [
                "thread_id",
                "turn_id",
                "status",
                "rollout_ordinal",
                "started_at",
            ]
            .iter()
            .all(|k| turns.contains(*k))
                && [
                    "thread_id",
                    "turn_id",
                    "item_type",
                    "created_at_ms",
                    "completed_at_ms",
                    "started_at_ms",
                    "rollout_ordinal",
                ]
                .iter()
                .all(|k| items.contains(*k))
            {
                self.has_ordinal = items.contains("updated_at_ordinal");
                self.has_duration = turns.contains("duration_ms");
                self.has_json = items.contains("item_json");
                self.has_offset = turns.contains("rollout_byte_offset");
                self.history = Some(h);
            }
        }
        self.state = Some(db);
        Ok(())
    }
    fn head(r: &rusqlite::Row<'_>) -> Result<Head> {
        let source: String = r.get(5)?;
        let ty: String = r.get(6)?;
        let parent = if ty == "subagent" || source.contains("\"subagent\"") {
            Some(
                serde_json::from_str::<Value>(&source)
                    .ok()
                    .and_then(|v| {
                        v.pointer("/subagent/thread_spawn/parent_thread_id")
                            .and_then(|s| s.as_str())
                            .map(str::to_owned)
                    })
                    .unwrap_or_default(),
            )
        } else {
            None
        };
        let cwd: String = r.get(2)?;
        Ok(Head {
            id: r.get(0)?,
            title: short(&r.get::<_, String>(1)?, 48),
            project: short(
                cwd.trim_end_matches(['/', '\\'])
                    .rsplit(['/', '\\'])
                    .next()
                    .unwrap_or(""),
                16,
            ),
            path: PathBuf::from(r.get::<_, String>(3)?),
            stamp: r.get(4)?,
            parent,
        })
    }
    fn heads(&self, ids: &[String]) -> Result<Vec<Head>> {
        let Some(db) = self.state.as_ref() else {
            return Ok(vec![]);
        };
        let mut q = db.prepare_cached(&self.head_sql)?;
        let mut v = q.query_map([], Self::head)?.collect::<Result<Vec<_>>>()?;
        let mut find = db.prepare_cached(&self.by_id)?;
        for id in ids {
            if !v.iter().any(|h| &h.id == id) {
                if let Some(row) = find.query_row([id], Self::head).optional()? {
                    v.push(row)
                }
            }
        }
        v.retain(|r| is_id(&r.id));
        Ok(v)
    }
    pub fn poll(&mut self, at: Ms, ids: &[String], force: bool) -> Result<Vec<Sample>> {
        let elapsed = at.saturating_sub(self.last_index_check);
        if self.indices.is_none() || force || !(0..3000).contains(&elapsed) {
            let current = Indices::current(&self.root);
            if self.indices.as_ref() != Some(&current) {
                self.reset();
                self.connect(&current)?;
                self.indices = Some(current);
            } else if self.state.is_some() && self.history.is_none() && current.history.is_some() {
                // The file may have appeared while its tables were still being created.
                self.connect(&current)?;
            }
            self.last_index_check = at;
        }
        if let (Some(s), Some(h)) = (&self.state, &self.history) {
            let get =
                |c: &Connection| c.query_row("PRAGMA data_version", [], |r| r.get::<_, i64>(0));
            let v = (get(s)?, get(h)?);
            if !force
                && self.kind != "mixed"
                && self.version == Some(v)
                && !self.tails.plans_dirty()
                && at - self.last_refresh < 8000
            {
                return Ok(self.old.clone());
            }
            self.version = None;
            let heads = self.heads(ids)?;
            let mut rows = Vec::new();
            let mut children = Vec::new();
            let mut unindexed = Vec::new();
            let mut relevant = HashSet::new();
            for head in &heads {
                if head.stamp > 0 && at - head.stamp > 86_400_000 && !ids.contains(&head.id) {
                    continue;
                }
                let turn_sql = if self.has_offset {
                    "SELECT turn_id,status,coalesce(started_at,0),rollout_ordinal,rollout_byte_offset
                     FROM thread_turns WHERE thread_id=? ORDER BY rollout_ordinal DESC LIMIT 1"
                } else {
                    "SELECT turn_id,status,coalesce(started_at,0),rollout_ordinal,NULL
                     FROM thread_turns WHERE thread_id=? ORDER BY rollout_ordinal DESC LIMIT 1"
                };
                let Some((turn, st, start, turn_seq, offset)) = h
                    .prepare_cached(turn_sql)?
                    .query_row([&head.id], |r| {
                        Ok((
                            r.get::<_, String>(0)?,
                            r.get::<_, String>(1)?,
                            r.get::<_, i64>(2)?,
                            r.get::<_, i64>(3)?,
                            r.get::<_, Option<i64>>(4)?,
                        ))
                    })
                    .optional()?
                else {
                    if head.parent.is_none()
                        && !head.path.as_os_str().is_empty()
                        && (at - head.stamp < 1_800_000 || ids.contains(&head.id))
                    {
                        unindexed.push(head.clone());
                    }
                    continue;
                };
                let stage = Stage::parse(&st);
                let start = if start < 10_000_000_000 {
                    start.saturating_mul(1000)
                } else {
                    start
                };
                // A fresh turn may be indexed before the observer sees the previous
                // terminal record. Confirm the *old* ID explicitly and report both.
                if head.parent.is_none() && ids.contains(&head.id) {
                    if let Some(old) = self
                        .old
                        .iter()
                        .find(|r| r.id == head.id && r.turn != turn && !r.stage.ended())
                    {
                        let terminal: Option<String> = h
                            .prepare_cached(
                                "SELECT status FROM thread_turns WHERE thread_id=? AND turn_id=?",
                            )?
                            .query_row(params![old.id, old.turn], |r| r.get(0))
                            .optional()?;
                        if let Some(done) =
                            terminal.as_deref().map(Stage::parse).filter(|s| s.ended())
                        {
                            rows.push(Sample {
                                stage: done,
                                ..old.clone()
                            });
                        }
                    }
                }
                if stage.ended() && head.parent.is_none() && !ids.contains(&head.id) {
                    continue;
                }
                if head.parent.is_some() && at - head.stamp > 3_600_000 {
                    continue;
                }
                relevant.insert(head.id.clone());
                let activity = self.cache.entry(head.id.clone()).or_default();
                if activity.turn != turn {
                    *activity = Activity {
                        turn: turn.clone(),
                        ordinal: -1,
                        updated: -1,
                        start,
                        seen: start,
                        ..Default::default()
                    };
                    if head.parent.is_none() && self.has_duration {
                        let mut q=h.prepare_cached("SELECT duration_ms FROM thread_turns WHERE thread_id=? AND rollout_ordinal<? AND status='completed'
                          AND duration_ms BETWEEN 5000 AND 86400000 ORDER BY rollout_ordinal DESC LIMIT 15")?;
                        let mut times = q
                            .query_map(params![head.id, turn_seq], |r| r.get::<_, i64>(0))?
                            .collect::<Result<Vec<_>>>()?;
                        activity.history = History::previous(&mut times);
                    }
                }
                activity.read(h, &head.id, self.has_ordinal, self.has_json)?;
                if let Some(parent) = &head.parent {
                    children.push((parent.clone(), head.id.clone()));
                    continue;
                }
                if !stage.ended() && !head.path.as_os_str().is_empty() {
                    // Some Codex versions record update_plan only in the rollout.
                    if let Some((progress, when)) = self.tails.plan(head, &turn, offset) {
                        // Multiple plan calls may be flushed in the same millisecond.
                        // The cursor has already selected the last complete record.
                        if activity.plan.is_none() || when >= activity.plan_at {
                            activity.plan = Some(progress);
                            activity.plan_at = when;
                            activity.seen = activity.seen.max(when);
                        }
                    }
                }
                rows.push(Sample {
                    id: head.id.clone(),
                    turn,
                    title: head.title.clone(),
                    project: head.project.clone(),
                    start,
                    seen: activity.seen,
                    stage: if stage == Stage::Working && activity.waiting {
                        Stage::Waiting
                    } else {
                        stage
                    },
                    work: activity.work,
                    evidence: Default::default(),
                    answering: activity.answer == Some(activity.ordinal),
                    live_tool: activity
                        .pending
                        .values()
                        .any(|(_, k)| !matches!(k, Kind::Message | Kind::Thought)),
                    history: activity.history,
                    plan: activity.plan,
                    step_median: median(&mut activity.steps.clone(), 5),
                });
            }
            for r in &mut rows {
                let Some(activity) = self.cache.get(&r.id).filter(|a| a.turn == r.turn) else {
                    continue;
                };
                let mut merged = None;
                for (parent, id) in &children {
                    if r.stage.ended() || parent != &r.id {
                        continue;
                    }
                    let child = &self.cache[id];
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
            self.kind = "sqlite";
            if !unindexed.is_empty() {
                if let Ok(extra) = self.tails.poll(at, &unindexed, ids) {
                    self.kind = "mixed";
                    rows.extend(extra)
                }
            }
            self.tails.retain_plans(&relevant);
            self.cache.retain(|id, _| relevant.contains(id));
            self.version = Some(v);
            self.last_refresh = at;
            self.old = rows.clone();
            Ok(rows)
        } else {
            let heads = self.heads(ids)?;
            self.kind = "rollout";
            self.tails
                .poll(at, &heads, ids)
                .map_err(|_| rusqlite::Error::InvalidQuery)
        }
    }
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
                continue;
            }
            let observation = match kind.as_str() {
                "agentMessage" => Some(Kind::Message),
                "reasoning" => Some(Kind::Thought),
                "commandExecution" | "mcpToolCall" | "dynamicToolCall" | "webSearch"
                | "imageView" | "shellCommand" | "toolCall" => Some(Kind::Work),
                "imageGeneration" => Some(Kind::Output),
                "fileChange" => Some(if state == 3 { Kind::Output } else { Kind::Work }),
                "subAgentActivity" if state == 2 => {
                    // Starting a child or exchanging a message isn't a completed operation.
                    self.timeline.record(self.start, at, 0, Kind::Parallel);
                    self.seen = self.seen.max(at);
                    continue;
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
                    "requestUserInput" | "approvalRequest" | "userInputRequest"
                    | "requestApproval"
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
                    _ => continue,
                }
            }
            self.seen = self.seen.max(at);
        }
        // Some versions complete an existing row without increasing its
        // ordinal. A single query checks every outstanding operation, even if
        // earlier items are still pending. Do not rescan finished output.
        if incremental && !self.pending.is_empty() {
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
        }
        // A step status can change in place even after newer commands have
        // appeared. Refresh just the last plan row via its indexed ordinal.
        if let Some(row) = self.plan_row.filter(|_| has_json) {
            self.read_plan(h, id, row)?;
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
