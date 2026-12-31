//! Read-only adapter. Projects identifiers, time, labels, kinds and structured status flags.
//! State and history are separate read-only connections. We never resume a Codex thread.
mod activity;
mod index;
mod rollout;

use crate::features::progress::{Ms, Sample};
use activity::Activity;
use index::{Database, HistoryIndex, Indices};
use rollout::Tails;
use rusqlite::Result;
use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
};

pub fn home() -> PathBuf {
    std::env::var_os("CODEX_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| crate::infrastructure::storage::user_dir().join(".codex"))
}

#[derive(Default, Debug, Clone)]
struct Head {
    id: String,
    title: String,
    project: String,
    path: PathBuf,
    stamp: Ms,
    parent: Option<String>,
}

#[derive(Default)]
pub struct Reader {
    root: PathBuf,
    indices: Option<Indices>,
    last_index_check: Ms,
    db: Database,
    threads: Threads,
    version: Option<(i64, i64)>,
    last_refresh: Ms,
    pub kind: &'static str,
}

#[derive(Default)]
struct Threads {
    tails: Tails,
    cache: HashMap<String, Activity>,
    old: Vec<Sample>,
}

impl Reader {
    pub fn new(root: PathBuf) -> Self {
        Self {
            threads: Threads {
                tails: Tails::new(root.join("sessions")),
                ..Default::default()
            },
            root,
            ..Default::default()
        }
    }
    pub fn reads_rollouts(&self) -> bool {
        matches!(self.kind, "rollout" | "mixed") || self.threads.tails.has_plans()
    }
    pub fn reset(&mut self) {
        *self = Self::new(self.root.clone())
    }

    fn refresh_indices(&mut self, at: Ms, force: bool) -> Result<()> {
        let elapsed = at.saturating_sub(self.last_index_check);
        if self.indices.is_none() || force || !(0..3000).contains(&elapsed) {
            let current = Indices::current(&self.root);
            if self.indices.as_ref() != Some(&current) {
                self.reset();
                self.db.connect(&current)?;
                self.indices = Some(current);
            } else if self.db.needs_history(&current) {
                // The file may have appeared while its tables were still being created.
                self.db.connect(&current)?;
            }
            self.last_index_check = at;
        }
        Ok(())
    }

    pub fn poll(&mut self, at: Ms, ids: &[String], force: bool) -> Result<Vec<Sample>> {
        self.refresh_indices(at, force)?;
        let Some((history, version)) = self.db.snapshot()? else {
            let heads = self.db.heads(ids)?;
            self.kind = "rollout";
            return self
                .threads
                .tails
                .poll(at, &heads, ids)
                .map_err(|_| rusqlite::Error::InvalidQuery);
        };
        if !force
            && self.kind != "mixed"
            && self.version == Some(version)
            && !self.threads.tails.plans_dirty()
            && at - self.last_refresh < 8000
        {
            return Ok(self.threads.old.clone());
        }
        self.version = None;
        let heads = self.db.heads(ids)?;
        let (rows, kind) = self.threads.read(history, &heads, at, ids)?;
        self.kind = kind;
        self.version = Some(version);
        self.last_refresh = at;
        self.threads.old = rows.clone();
        Ok(rows)
    }
}

impl Threads {
    fn previous_completion(
        &self,
        history: &HistoryIndex,
        head: &Head,
        turn: &str,
    ) -> Result<Option<Sample>> {
        // A fresh turn may be indexed before the observer sees the previous
        // terminal record. Confirm the old ID explicitly and report both.
        match self
            .old
            .iter()
            .find(|r| r.id == head.id && r.turn != turn && !r.stage.ended())
        {
            Some(old) => history.previous_completion(old),
            None => Ok(None),
        }
    }

    fn read(
        &mut self,
        history: &HistoryIndex,
        heads: &[Head],
        at: Ms,
        ids: &[String],
    ) -> Result<(Vec<Sample>, &'static str)> {
        let mut rows = Vec::new();
        let mut children = Vec::new();
        let mut unindexed = Vec::new();
        let mut relevant = HashSet::new();
        for head in heads {
            if head.stamp > 0 && at - head.stamp > 86_400_000 && !ids.contains(&head.id) {
                continue;
            }
            let Some(turn) = history.latest_turn(head)? else {
                if head.parent.is_none()
                    && !head.path.as_os_str().is_empty()
                    && (at - head.stamp < 1_800_000 || ids.contains(&head.id))
                {
                    unindexed.push(head.clone());
                }
                continue;
            };
            if head.parent.is_none() && ids.contains(&head.id) {
                if let Some(previous) = self.previous_completion(history, head, &turn.id)? {
                    rows.push(previous);
                }
            }
            if turn.stage.ended() && head.parent.is_none() && !ids.contains(&head.id) {
                continue;
            }
            if head.parent.is_some() && at - head.stamp > 3_600_000 {
                continue;
            }
            relevant.insert(head.id.clone());
            let activity = self.cache.entry(head.id.clone()).or_default();
            activity.refresh(history, head, &turn)?;
            if let Some(parent) = &head.parent {
                children.push((parent.clone(), head.id.clone()));
                continue;
            }
            if !turn.stage.ended() && !head.path.as_os_str().is_empty() {
                // Some Codex versions record update_plan only in the rollout.
                if let Some((progress, when)) = self.tails.plan(head, &turn.id, turn.offset) {
                    activity.merge_plan(progress, when);
                }
            }
            rows.push(activity.sample(head, turn));
        }
        activity::summarize(&mut rows, &children, &self.cache);

        let mut kind = "sqlite";
        if !unindexed.is_empty() {
            if let Ok(extra) = self.tails.poll(at, &unindexed, ids) {
                kind = "mixed";
                rows.extend(extra)
            }
        }
        self.tails.retain_plans(&relevant);
        self.cache.retain(|id, _| relevant.contains(id));
        Ok((rows, kind))
    }
}
