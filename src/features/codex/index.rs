//! Detect index rotation, negotiate optional columns and read threads/turns.
use super::Head;
use crate::features::progress::History;
use crate::features::progress::{is_id, short, Ms, Sample, Stage};
use rusqlite::{params, Connection, OpenFlags, OptionalExtension, Result};
use serde_json::Value;
use std::{
    collections::HashSet,
    path::{Path, PathBuf},
    time::Duration,
};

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
pub(super) struct Indices {
    state: Option<IndexFile>,
    history: Option<IndexFile>,
}
impl Indices {
    pub(super) fn current(root: &Path) -> Self {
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

#[derive(Default)]
pub(super) struct Database {
    state: Option<Connection>,
    history: Option<HistoryIndex>,
    head_sql: String,
    by_id: String,
}

pub(super) struct HistoryIndex {
    pub(super) db: Connection,
    pub(super) has_ordinal: bool,
    pub(super) has_json: bool,
    has_duration: bool,
    has_offset: bool,
}

pub(super) struct Turn {
    pub(super) id: String,
    pub(super) stage: Stage,
    pub(super) start: Ms,
    pub(super) ordinal: i64,
    pub(super) offset: Option<i64>,
}

impl Database {
    pub(super) fn needs_history(&self, files: &Indices) -> bool {
        self.state.is_some() && self.history.is_none() && files.history.is_some()
    }

    pub(super) fn connect(&mut self, files: &Indices) -> Result<()> {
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
            self.history = HistoryIndex::open(&file.path)?;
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
    pub(super) fn heads(&self, ids: &[String]) -> Result<Vec<Head>> {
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

    pub(super) fn snapshot(&self) -> Result<Option<(&HistoryIndex, (i64, i64))>> {
        let (Some(s), Some(h)) = (&self.state, &self.history) else {
            return Ok(None);
        };
        let get = |c: &Connection| c.query_row("PRAGMA data_version", [], |r| r.get::<_, i64>(0));
        Ok(Some((h, (get(s)?, get(&h.db)?))))
    }
}

impl HistoryIndex {
    fn open(path: &Path) -> Result<Option<Self>> {
        let h = open(path)?;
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
            Ok(Some(Self {
                has_ordinal: items.contains("updated_at_ordinal"),
                has_duration: turns.contains("duration_ms"),
                has_json: items.contains("item_json"),
                has_offset: turns.contains("rollout_byte_offset"),
                db: h,
            }))
        } else {
            Ok(None)
        }
    }

    pub(super) fn latest_turn(&self, head: &Head) -> Result<Option<Turn>> {
        let h = &self.db;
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
            return Ok(None);
        };
        let stage = Stage::parse(&st);
        let start = if start < 10_000_000_000 {
            start.saturating_mul(1000)
        } else {
            start
        };
        Ok(Some(Turn {
            id: turn,
            stage,
            start,
            ordinal: turn_seq,
            offset,
        }))
    }

    // Preserve a terminal record even if a newer turn is already indexed.
    pub(super) fn previous_completion(&self, old: &Sample) -> Result<Option<Sample>> {
        let h = &self.db;
        let terminal: Option<String> = h
            .prepare_cached("SELECT status FROM thread_turns WHERE thread_id=? AND turn_id=?")?
            .query_row(params![old.id, old.turn], |r| r.get(0))
            .optional()?;
        Ok(terminal
            .as_deref()
            .map(Stage::parse)
            .filter(|s| s.ended())
            .map(|stage| Sample {
                stage,
                ..old.clone()
            }))
    }

    pub(super) fn previous_durations(&self, head: &Head, turn_seq: i64) -> Result<History> {
        if head.parent.is_some() || !self.has_duration {
            return Ok(History::default());
        }
        let h = &self.db;
        let mut q=h.prepare_cached("SELECT duration_ms FROM thread_turns WHERE thread_id=? AND rollout_ordinal<? AND status='completed'
                          AND duration_ms BETWEEN 5000 AND 86400000 ORDER BY rollout_ordinal DESC LIMIT 15")?;
        let mut times = q
            .query_map(params![head.id, turn_seq], |r| r.get::<_, i64>(0))?
            .collect::<Result<Vec<_>>>()?;
        Ok(History::previous(&mut times))
    }
}
