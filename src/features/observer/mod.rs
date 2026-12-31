//! The observer owns both read-only connections. File notifications are hints, never
//! evidence that work advanced. A one-slot channel coalesces bursts from SQLite WAL.
mod feed;
use crate::features::progress::{now, Ledger, Task};
use feed::Feed;
#[cfg(target_os = "macos")]
mod kqueue;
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
                n == crate::features::hooks::MAILBOX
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
                let _pulse = kqueue::Pulse::start(&root, tx.clone()).ok();
                let mut feed = Feed::new(&root, &tx);
                // The hook mailbox is independent of Codex, including when the
                // user has no Codex installation or has just closed its GUI.
                let mut hooks = profile
                    .as_deref()
                    .and_then(|p| crate::features::hooks::Stream::open(p).ok());
                let _hook_observer = profile.as_deref().and_then(|p| watch(p, &tx, false));
                let mut ledger = Ledger::default();
                let mut last = None;
                let mut prev = Instant::now();
                let mut previous_wall = now();
                while !quit.load(Ordering::Relaxed) {
                    let at = now();
                    let gap = at - previous_wall;
                    previous_wall = at;
                    let active = connected.load(Ordering::Relaxed);
                    let online = feed.refresh(&root, &tx, &mut ledger, active, at, gap);
                    let external = hooks.as_mut().map(|s| s.tasks(at)).unwrap_or_default();
                    if !active || online || feed.retries_exhausted() || !external.is_empty() {
                        let event = Update::merge(&ledger, external, online, active, feed.kind());
                        if last.as_ref() != Some(&event) {
                            last = Some(event.clone());
                            *queue.lock().unwrap() = Some(event);
                            wake();
                        }
                    }
                    let wait = feed.next_poll(active, &ledger, hooks.as_ref(), at);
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

impl Update {
    fn merge(
        ledger: &Ledger,
        external: Vec<Task>,
        online: bool,
        active: bool,
        kind: &'static str,
    ) -> Self {
        let mut tasks = ledger.tasks();
        let has_external = !external.is_empty();
        if has_external {
            tasks.extend(external);
            tasks.sort_by_key(|t| t.start);
        }
        Self {
            tasks,
            online: online || has_external,
            adapter: if has_external {
                "platforms"
            } else if active {
                kind
            } else {
                "offline"
            },
        }
    }
}
