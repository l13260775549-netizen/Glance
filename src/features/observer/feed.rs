//! Read-only Codex polling, watcher recovery and rescheduling.
//! The mailbox and the notification channel live in the worker thread.
use super::watch;
use crate::features::{
    codex::Reader,
    hooks::Stream,
    progress::{now, Ledger, Ms},
};
use notify::RecommendedWatcher;
use std::{
    path::Path,
    sync::mpsc::SyncSender,
    time::{Duration, Instant},
};

pub(super) struct Feed {
    db: Reader,
    observer: Option<RecommendedWatcher>,
    old_mode: bool,
    errors: u32,
    next_setup: Instant,
    suspended: bool,
}
impl Feed {
    pub(super) fn new(root: &Path, tx: &SyncSender<()>) -> Self {
        Self {
            db: Reader::new(root.to_owned()),
            observer: watch(root, tx, false),
            old_mode: false,
            errors: 0,
            next_setup: Instant::now(),
            suspended: false,
        }
    }
    pub(super) fn kind(&self) -> &'static str {
        self.db.kind
    }

    // Hide transient database errors until the existing retry budget is exhausted.
    pub(super) fn retries_exhausted(&self) -> bool {
        self.errors >= 3
    }

    pub(super) fn refresh(
        &mut self,
        root: &Path,
        tx: &SyncSender<()>,
        ledger: &mut Ledger,
        active: bool,
        at: Ms,
        gap: Ms,
    ) -> bool {
        let wakeup = active && (self.suspended || !(0..30_000).contains(&gap));
        if (!active && !self.suspended) || wakeup || self.errors > 0 && self.errors % 5 == 0 {
            self.db.reset()
        }
        self.suspended = !active;
        if self.observer.is_none() && Instant::now() >= self.next_setup || wakeup {
            self.observer = watch(root, tx, self.old_mode);
            self.next_setup = Instant::now() + Duration::from_secs(15);
        }
        let result = active.then(|| self.db.poll(at, &ledger.active_ids(), wakeup));
        let online = result.as_ref().is_some_and(Result::is_ok);
        if let Some(Ok(samples)) = result {
            self.errors = 0;
            if self.old_mode != self.db.reads_rollouts() {
                self.old_mode = !self.old_mode;
                self.observer = watch(root, tx, self.old_mode);
            }
            ledger.update(samples, at, true);
        } else if !active {
            self.errors = 0;
            ledger.update(Vec::new(), at, false);
        } else {
            self.errors = self.errors.saturating_add(1);
            if self.errors >= 3 {
                ledger.update(Vec::new(), at, false)
            }
        }

        online
    }
    pub(super) fn next_poll(
        &self,
        active: bool,
        ledger: &Ledger,
        hooks: Option<&Stream>,
        at: Ms,
    ) -> u64 {
        // Windows can delay last-write notifications until a handle closes.
        // A cheap data_version check bounds the delay for active tasks.
        let mut wait = if !active {
            2000
        } else if self.errors > 0 {
            if self.errors <= 3 {
                100
            } else {
                2500
            }
        } else if self.old_mode {
            if ledger.active_ids().is_empty() {
                1300
            } else {
                180
            }
        } else if ledger.active_ids().is_empty() {
            if cfg!(windows) {
                1000
            } else {
                5000
            }
        } else if cfg!(windows) {
            180
        } else {
            1100
        };
        if let Some(expiry) = ledger.next_expiry() {
            wait = wait.min((expiry - now()).max(1) as u64)
        }
        if let Some(expiry) = hooks.and_then(|s| s.next_expiry(at)) {
            wait = wait.min((expiry - now()).max(1) as u64)
        }

        wait
    }
}
