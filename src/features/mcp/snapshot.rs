//! Anonymized Codex summaries and local progress snapshots.
use crate::{features::codex as source, features::progress::*, infrastructure::storage as config};
use fs2::FileExt;
use std::{
    fs,
    path::{Path, PathBuf},
};
pub(super) type Summary = Vec<(String, u8, Status)>;
pub(super) fn compact(tasks: &[Task]) -> Summary {
    tasks
        .iter()
        // The Codex integration has no access to other clients' activity.
        .filter(|t| t.provider().is_none())
        .map(|t| (t.key.clone(), t.percent, t.status))
        .collect()
}

// Only the three anonymous columns exposed by the MCP tool. No titles, paths or IDs.
// The lock is owned by the app, so a crash cannot make an old file appear live.
pub struct Snapshot {
    file: PathBuf,
    last: Option<Summary>,
    retry: Option<std::time::Instant>,
}
impl Snapshot {
    pub fn new(dir: &Path) -> Self {
        let mut current = Self {
            file: dir.join("progress.json"),
            last: None,
            retry: None,
        };
        current.publish(&[]);
        current
    }
    pub fn publish(&mut self, tasks: &[Task]) {
        self.retry = None;
        let data = compact(tasks);
        if self.last.as_ref() == Some(&data) {
            return;
        }
        if config::atomic(&self.file, &serde_json::to_vec(&data).unwrap()).is_ok() {
            self.last = Some(data);
        } else {
            // A reader can temporarily prevent a Windows file replacement.
            // A quiet task may never trigger another watcher notification.
            self.retry = Some(std::time::Instant::now() + std::time::Duration::from_millis(250));
        }
    }
    pub fn retry_delay(&mut self, tasks: &[Task], delay: u32) -> u32 {
        if self
            .retry
            .is_some_and(|due| due <= std::time::Instant::now())
        {
            self.publish(tasks);
        }
        self.retry.map_or(delay, |due| {
            delay.min(
                (due.saturating_duration_since(std::time::Instant::now())
                    .as_millis() as u32)
                    .max(1),
            )
        })
    }
}
impl Drop for Snapshot {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.file);
    }
}
pub(super) fn active(dir: &Path) -> Option<Summary> {
    let file = fs::File::open(dir.join("instance.lock")).ok()?;
    match FileExt::try_lock_shared(&file) {
        Ok(()) => {
            let _ = FileExt::unlock(&file);
            return None;
        }
        Err(e) if e.raw_os_error() == fs2::lock_contended_error().raw_os_error() => {}
        Err(_) => return None,
    }
    let data = fs::read(dir.join("progress.json")).ok()?;
    let rows = serde_json::from_slice::<Summary>(&data).ok()?;
    rows.iter()
        .all(|(k, p, _)| {
            k.len() <= 6 && k.bytes().all(|b| b.is_ascii_uppercase()) && (1..=100).contains(p)
        })
        .then_some(rows)
}
pub(super) fn current(ledger: &mut Ledger) -> Option<Summary> {
    if let Some(rows) = active(&config::profile()) {
        return Some(rows);
    }
    // An explicit call also works with no floating window. No background polling.
    let mut db = source::Reader::new(source::home());
    let t = now();
    let ids = ledger.active_ids();
    ledger.update(db.poll(t, &ids, true).ok()?, t, true);
    Some(compact(&ledger.tasks()))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn recover_after_snapshot_write_failure_without_another_event() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("progress.json");
        fs::create_dir(&path).unwrap();
        let mut snap = Snapshot::new(tmp.path());
        let tasks = demo(2);
        snap.publish(&tasks);
        assert!(snap.retry.is_some());
        fs::remove_dir(&path).unwrap();
        snap.retry = Some(std::time::Instant::now());
        assert_eq!(snap.retry_delay(&tasks, 1500), 1500);
        let read: Summary = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
        assert_eq!(read, compact(&tasks));
        assert!(snap.retry.is_none());
    }
}
