//! Compatibility reader for Codex versions without the turn-history index.
//! Open only regular session files inside CODEX_HOME/sessions. Incremental, bounded
//! reads skip long records. Only a named update_plan call can supply step states.
mod cursor;
mod events;

use super::Head;
use crate::features::progress::{is_id, Ms, Sample};
use cursor::Cursor;
use std::{
    collections::{HashMap, HashSet},
    fs, io,
    path::PathBuf,
};
use time::OffsetDateTime;

#[derive(Default)]
pub(super) struct Tails {
    dir: PathBuf,
    files: HashMap<String, Cursor>,
    plans: HashMap<String, (String, PathBuf, Cursor)>,
}
impl Tails {
    pub(super) fn new(dir: PathBuf) -> Self {
        Self {
            dir,
            files: HashMap::new(),
            plans: HashMap::new(),
        }
    }
    pub(super) fn retain_plans(&mut self, relevant: &HashSet<String>) {
        self.plans.retain(|id, _| relevant.contains(id));
    }

    pub(super) fn has_plans(&self) -> bool {
        !self.plans.is_empty()
    }
    pub(super) fn plans_dirty(&self) -> bool {
        self.plans.values().any(|(_, path, c)| c.changed(path))
    }

    pub(super) fn plan(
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
            *c = Cursor::for_plan(offset);
        }
        c.refresh(head, location).ok()?;
        c.plan(turn)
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
    pub(super) fn poll(
        &mut self,
        at: Ms,
        heads: &[Head],
        ids: &[String],
    ) -> io::Result<Vec<Sample>> {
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
            if cursor.refresh(h, &path).is_ok() {
                samples.extend(cursor.sample());
            }
        }
        self.files.retain(|id, _| keep.contains(id));
        Ok(samples)
    }
}
