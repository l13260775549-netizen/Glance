//! The observer owns both read-only connections. File notifications are hints, never
//! evidence that work advanced. A one-slot channel coalesces bursts from SQLite WAL.
use crate::{model::*, source::Reader};
use notify::{Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use std::{
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{sync_channel, RecvTimeoutError, SyncSender},
        Arc, Mutex,
    },
    thread,
    time::{Duration, Instant},
};

#[derive(Clone, Debug, PartialEq)]
pub struct Update {
    pub tasks: Vec<Task>,
    pub online: bool,
    pub adapter: &'static str,
}
pub type Inbox = Arc<Mutex<Option<Update>>>;
pub struct Watch {
    stop: Arc<AtomicBool>,
    online: Arc<AtomicBool>,
    kick: SyncSender<()>,
    join: Option<thread::JoinHandle<()>>,
    pub inbox: Inbox,
}
fn relevant(e: &Event) -> bool {
    if matches!(e.kind, EventKind::Access(_)) {
        return false;
    }
    e.need_rescan()
        || e.paths.iter().any(|p| {
            p.file_name().and_then(|s| s.to_str()).is_some_and(|n| {
                n == crate::hooks::MAILBOX
                    || (n.starts_with("state_") || n.starts_with("thread_history_"))
                        && (n.ends_with(".sqlite") || n.ends_with(".sqlite-wal"))
                    || n.starts_with("rollout-") && n.ends_with(".jsonl")
            })
        })
}
fn watch(root: &Path, tx: &SyncSender<()>, tails: bool) -> Option<RecommendedWatcher> {
    let t = tx.clone();
    let mut watcher = notify::recommended_watcher(move |result: notify::Result<Event>| {
        if result.as_ref().map(relevant).unwrap_or(true) {
            let _ = t.try_send(());
        }
    })
    .ok()?;
    watcher.watch(root, RecursiveMode::NonRecursive).ok()?;
    if tails && root.join("sessions").is_dir() {
        // Some builds only persist step updates in the active rollout.
        let _ = watcher.watch(&root.join("sessions"), RecursiveMode::Recursive);
    }
    Some(watcher)
}
impl Watch {
    pub fn start(root: PathBuf, wake: impl Fn() + Send + 'static) -> Self {
        Self::with_profile(root, None, wake)
    }
    pub fn with_profile(
        root: PathBuf,
        profile: Option<PathBuf>,
        wake: impl Fn() + Send + 'static,
    ) -> Self {
        let online = Arc::new(AtomicBool::new(true));
        let connected = online.clone();
        let stop = Arc::new(AtomicBool::new(false));
        let quit = stop.clone();
        let inbox = Inbox::default();
        let queue = inbox.clone();
        let (kick, rx) = sync_channel(1);
        let tx = kick.clone();
        let join = thread::Builder::new()
            .name("progress-reader".into())
            .spawn(move || {
                #[cfg(target_os = "macos")]
                let _pulse = crate::kqueue::Pulse::start(&root, tx.clone()).ok();
                let mut db = Reader::new(root.clone());
                let mut observer = watch(&root, &tx, false);
                // The hook mailbox is independent of Codex, including when the
                // user has no Codex installation or has just closed its GUI.
                let mut hooks = profile
                    .as_deref()
                    .and_then(|p| crate::hooks::Stream::open(p).ok());
                let _hook_observer = profile.as_deref().and_then(|p| watch(p, &tx, false));
                let mut old_mode = false;
                let mut ledger = Ledger::default();
                let mut last = None;
                let mut errors = 0u32;
                let mut prev = Instant::now();
                let mut next_setup = Instant::now();
                let mut previous_wall = now();
                let mut suspended = false;
                while !quit.load(Ordering::Relaxed) {
                    let at = now();
                    let gap = at - previous_wall;
                    previous_wall = at;
                    let active = connected.load(Ordering::Relaxed);
                    let wakeup = active && (suspended || !(0..30_000).contains(&gap));
                    if (!active && !suspended) || wakeup || errors > 0 && errors % 5 == 0 {
                        db.reset()
                    }
                    suspended = !active;
                    if observer.is_none() && Instant::now() >= next_setup || wakeup {
                        observer = watch(&root, &tx, old_mode);
                        next_setup = Instant::now() + Duration::from_secs(15);
                    }
                    let result = active.then(|| db.poll(at, &ledger.active_ids(), wakeup));
                    let online = result.as_ref().is_some_and(Result::is_ok);
                    if let Some(Ok(samples)) = result {
                        errors = 0;
                        if old_mode != db.reads_rollouts() {
                            old_mode = !old_mode;
                            observer = watch(&root, &tx, old_mode);
                        }
                        ledger.update(samples, at, true);
                    } else if !active {
                        errors = 0;
                        ledger.update(Vec::new(), at, false);
                    } else {
                        errors = errors.saturating_add(1);
                        if errors >= 3 {
                            ledger.update(Vec::new(), at, false)
                        }
                    }
                    let external = hooks.as_mut().map(|s| s.tasks(at)).unwrap_or_default();
                    if !active || online || errors >= 3 || !external.is_empty() {
                        let mut tasks = ledger.tasks();
                        let has_external = !external.is_empty();
                        if has_external {
                            tasks.extend(external);
                            tasks.sort_by_key(|t| t.start);
                        }
                        let event = Update {
                            tasks,
                            online: online || has_external,
                            adapter: if has_external {
                                "platforms"
                            } else if active {
                                db.kind
                            } else {
                                "offline"
                            },
                        };
                        if last.as_ref() != Some(&event) {
                            last = Some(event.clone());
                            *queue.lock().unwrap() = Some(event);
                            wake();
                        }
                    }
                    // Windows can delay last-write notifications until a handle closes.
                    // A cheap data_version check bounds the delay for active tasks.
                    let mut wait = if !active {
                        2000
                    } else if errors > 0 {
                        if errors <= 3 {
                            100
                        } else {
                            2500
                        }
                    } else if old_mode {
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
                    if let Some(expiry) = hooks.as_ref().and_then(|s| s.next_expiry(at)) {
                        wait = wait.min((expiry - now()).max(1) as u64)
                    }
                    match rx.recv_timeout(Duration::from_millis(wait)) {
                        Ok(()) => {
                            if quit.load(Ordering::Relaxed) {
                                break;
                            }
                            // Combine adjacent WAL events, capping reads at about 14/s.
                            let delay = Duration::from_millis(72)
                                .saturating_sub(prev.elapsed())
                                .max(Duration::from_millis(16));
                            thread::sleep(delay);
                            while rx.try_recv().is_ok() {}
                        }
                        Err(RecvTimeoutError::Disconnected) => break,
                        Err(RecvTimeoutError::Timeout) => {}
                    }
                    prev = Instant::now();
                }
            })
            .expect("start progress observer");
        Self {
            stop,
            online,
            kick,
            join: Some(join),
            inbox,
        }
    }
    pub fn set_online(&self, live: bool) {
        if self.online.swap(live, Ordering::Relaxed) != live {
            let _ = self.kick.try_send(());
        }
    }
    pub fn take(&self) -> Option<Update> {
        self.inbox.lock().unwrap().take()
    }
}
impl Drop for Watch {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        let _ = self.kick.try_send(());
        if let Some(t) = self.join.take() {
            let _ = t.join();
        }
    }
}
