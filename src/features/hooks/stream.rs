//! Bounded local mailbox for short-lived hook processes. A single reader
//! owns task lifetimes. IDs are reduced to opaque keys before crossing the
//! process boundary. Never write prompts, transcripts, arguments or paths.
use super::{Client, Event, Phase};
use crate::features::progress::{now, Ms, Status, Task, HOLD};
use fs2::FileExt;
use serde::{Deserialize, Serialize};
use std::{
    collections::{hash_map::DefaultHasher, HashSet, VecDeque},
    fs::{self, File, OpenOptions},
    hash::{Hash, Hasher},
    io::{self, Read, Seek, Write},
    path::{Path, PathBuf},
    time::Duration,
};

pub const MAILBOX: &str = "glance-events-v1";
const MAX_BYTES: u64 = 1024 * 1024;
const MAX_SESSIONS: usize = 128;
const STALE: Ms = 30 * 60 * 1000;
const KEEP_TURN: Ms = 60 * 1000;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Notice {
    source: Client,
    session: u64,
    turn: Option<u64>,
    tool: Option<u64>,
    phase: Phase,
    at: Ms,
}

fn opaque(id: &str) -> u64 {
    let mut h = DefaultHasher::new();
    id.hash(&mut h);
    h.finish()
}
impl Notice {
    fn new(source: Client, e: Event, at: Ms) -> Self {
        Self {
            source,
            session: opaque(&e.session),
            turn: e.turn.as_deref().map(opaque),
            tool: e.tool_id.as_deref().map(opaque),
            phase: e.phase,
            at,
        }
    }
}
pub(super) fn send(profile: &Path, source: Client, event: Event) -> io::Result<()> {
    if event.phase == Phase::SessionStart {
        return Ok(());
    }
    let path = profile.join(MAILBOX);
    if path.is_symlink() || !path.is_file() {
        return Ok(());
    }
    // A stale mailbox after a crash is never treated as a running desktop.
    let lock = match File::open(profile.join("instance.lock")) {
        Ok(lock) => lock,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e),
    };
    if !matches!(FileExt::try_lock_shared(&lock),Err(e) if e.raw_os_error()==fs2::lock_contended_error().raw_os_error())
    {
        return Ok(());
    }
    let mut file = OpenOptions::new().read(true).write(true).open(path)?;
    // A Windows reader or another hook can be descheduled with the byte
    // range locked. Wait only for contention, well inside the hook timeout.
    // Never retry after writing, as the client may also retry a delivery.
    let budget = Duration::from_millis(if cfg!(windows) { 500 } else { 24 });
    let start = std::time::Instant::now();
    let mut delay = Duration::from_millis(2);
    while let Err(error) = FileExt::try_lock_exclusive(&file) {
        if error.raw_os_error() != fs2::lock_contended_error().raw_os_error() {
            return Err(error);
        }
        let remaining = budget.saturating_sub(start.elapsed());
        if remaining.is_zero() {
            return Ok(());
        }
        std::thread::sleep(delay.min(remaining));
        if cfg!(windows) {
            delay = (delay * 2).min(Duration::from_millis(16));
        }
    }
    let mut line = serde_json::to_vec(&Notice::new(source, event, now()))?;
    line.push(b'\n');
    if file.seek(io::SeekFrom::End(0))? + line.len() as u64 <= MAX_BYTES {
        file.write_all(&line)?;
    }
    FileExt::unlock(&file)
}

struct Session {
    client: Client,
    session: u64,
    turn: Option<u64>,
    task: Task,
    last: Ms,
    tools: HashSet<u64>,
    // A retried start can arrive after the next generation's first event.
    previous_turns: VecDeque<u64>,
}
impl Session {
    fn new(n: &Notice, index: u64) -> Self {
        // Codex owns the letter badges. Give local sessions short numeric
        // badges without renumbering Codex tasks when a client disconnects.
        let tag = index.to_string();
        let task = Task {
            key: tag.clone(),
            id: format!("{}:{:016x}", n.source.slug(), n.session),
            turn: tag,
            title: n.source.label().into(),
            status: Status::Run,
            start: n.at,
            percent: 1,
            work: 0,
            answering: false,
            quiet_s: 0,
            ended_at: 0,
            plan: None,
            project: String::new(),
        };
        Self {
            client: n.source,
            session: n.session,
            turn: n.turn,
            task,
            last: n.at,
            tools: HashSet::new(),
            previous_turns: VecDeque::new(),
        }
    }
    fn update(&mut self, n: &Notice) {
        if self.task.status.ended()
            || (n.phase == Phase::ToolEnd && n.tool.is_some_and(|id| self.tools.contains(&id)))
        {
            return;
        }
        self.last = self.last.max(n.at);
        if self.turn.is_none() {
            self.turn = n.turn
        }
        let t = &mut self.task;
        t.quiet_s = 0;
        t.status = match n.phase {
            Phase::Success => {
                t.percent = 100;
                Status::Done
            }
            Phase::Failed => Status::Failed,
            Phase::Cancelled | Phase::Stopped => Status::Stop,
            Phase::Waiting => Status::Wait,
            Phase::ToolEnd => {
                // A retried delivery of the same post-tool hook counts once.
                if n.tool
                    .is_none_or(|id| self.tools.len() < 4096 && self.tools.insert(id))
                {
                    t.work = t.work.saturating_add(1);
                }
                Status::Run
            }
            _ => Status::Run,
        };
        if t.status.ended() {
            t.ended_at = n.at
        }
    }
}

#[derive(Default)]
struct Activity {
    sessions: Vec<Session>,
    next: u64,
}
impl Activity {
    fn accept(&mut self, n: Notice) {
        if n.phase == Phase::SessionStart {
            return;
        }
        let ended = matches!(
            n.phase,
            Phase::Success | Phase::Failed | Phase::Cancelled | Phase::Stopped
        );
        let found = self
            .sessions
            .iter()
            .rposition(|s| s.client == n.source && s.session == n.session);
        let mut previous_turns = VecDeque::new();
        if let Some(i) = found {
            let s = &self.sessions[i];
            let different = s.turn.is_some() && n.turn.is_some() && s.turn != n.turn;
            if n.at < s.last {
                return;
            }
            if different {
                // A late stop/tool result from the previous generation cannot
                // terminate or advance the new one.
                if n.phase != Phase::Start
                    || n.turn.is_some_and(|id| s.previous_turns.contains(&id))
                {
                    return;
                }
            } else if !s.task.status.ended() {
                self.sessions[i].update(&n);
                return;
            } else if n.turn.is_some() || !matches!(n.phase, Phase::Start | Phase::Activity) {
                return;
            }
            let previous = self.sessions.remove(i);
            previous_turns = previous.previous_turns;
            if let Some(id) = previous.turn {
                if previous_turns.len() >= 32 {
                    previous_turns.pop_front();
                }
                previous_turns.push_back(id);
            }
        }
        if ended || self.sessions.len() >= MAX_SESSIONS {
            return;
        }
        self.next += 1;
        let mut s = Session::new(&n, self.next);
        s.previous_turns = previous_turns;
        s.update(&n);
        self.sessions.push(s);
    }

    fn collect(&mut self, at: Ms) -> Vec<Task> {
        self.sessions.retain(|s| {
            at - s.last
                < if s.task.status.ended() {
                    KEEP_TURN
                } else {
                    STALE
                }
        });
        let mut tasks = Vec::new();
        for s in &self.sessions {
            let mut task = s.task.clone();
            if task.status.ended() && at - task.ended_at >= HOLD {
                continue;
            }
            if task.status == Status::Run && at - s.last >= 180_000 {
                task.status = Status::Stuck;
                task.quiet_s = ((at - s.last) / 1000) as u64;
            }
            tasks.push(task);
        }
        let mut count = std::collections::HashMap::new();
        for task in &tasks {
            *count.entry(task.title.clone()).or_insert(0) += 1
        }
        for t in &mut tasks {
            if count[&t.title] > 1 {
                t.title = format!("{} · {}", t.title, t.key)
            }
        }
        tasks
    }
}

pub struct Stream {
    path: PathBuf,
    file: File,
    state: Activity,
}

impl Stream {
    pub fn open(profile: &Path) -> io::Result<Self> {
        let path = profile.join(MAILBOX);
        // The desktop holds the single-instance lock for this profile.
        if path.is_file() && !path.is_symlink() {
            fs::remove_file(&path)?
        }
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .create_new(true)
            .open(&path)?;
        Ok(Self {
            path,
            file,
            state: Activity::default(),
        })
    }
    pub fn tasks(&mut self, at: Ms) -> Vec<Task> {
        if self.file.metadata().is_ok_and(|m| m.len() > 0)
            && FileExt::try_lock_exclusive(&self.file).is_ok()
        {
            let mut data = Vec::new();
            let read = self
                .file
                .rewind()
                .and_then(|_| (&self.file).take(MAX_BYTES).read_to_end(&mut data))
                .and_then(|_| self.file.set_len(0));
            let _ = FileExt::unlock(&self.file);
            if read.is_ok() {
                for line in data
                    .split(|b| *b == b'\n')
                    .filter(|l| !l.is_empty() && l.len() <= 512)
                {
                    if let Ok(n) = serde_json::from_slice::<Notice>(line) {
                        if (at - STALE..=at + 1000).contains(&n.at) {
                            self.state.accept(n)
                        }
                    }
                }
            }
        }
        self.state.collect(at)
    }
    pub fn next_expiry(&self, at: Ms) -> Option<Ms> {
        self.state
            .sessions
            .iter()
            .filter(|s| s.task.status.ended())
            .map(|s| s.task.ended_at + HOLD)
            .filter(|&n| n > at)
            .min()
    }
}
impl Drop for Stream {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        app::fixture::Fixture, features::hooks::Adapter, features::observer::Watch,
        infrastructure::storage as config,
    };
    use std::sync::mpsc;
    fn event(phase: Phase, turn: &str) -> Event {
        Event {
            session: "private-session".into(),
            turn: Some(turn.into()),
            tool_id: Some("private-tool".into()),
            phase,
        }
    }
    #[test]
    fn delayed_start_and_duplicate_tool_do_not_replace_waiting_turn() {
        let mut state = Activity::default();
        let mut feed = |phase, turn, at| {
            state.accept(Notice::new(Client::GrokDesktop, event(phase, turn), at));
            state.collect(at)
        };
        feed(Phase::Start, "first", 1);
        feed(Phase::Start, "second", 2);
        feed(Phase::Start, "current", 3);
        feed(Phase::ToolEnd, "current", 4);
        let waiting = feed(Phase::Waiting, "current", 5);
        assert_eq!(waiting[0].status, Status::Wait);
        assert_eq!(waiting[0].work, 1);
        assert_eq!(feed(Phase::Start, "first", 6), waiting);
        assert_eq!(feed(Phase::Start, "second", 7), waiting);
        assert_eq!(feed(Phase::ToolEnd, "current", 8), waiting);
        assert_eq!(feed(Phase::Success, "current", 9)[0].status, Status::Done);
    }
    #[test]
    fn duplicate_tools_late_stops_and_idle_expiry() {
        let mut state = Activity::default();
        let mut feed = |phase, turn, at| {
            state.accept(Notice::new(Client::Grok, event(phase, turn), at));
            state.collect(at)
        };
        assert!(feed(Phase::SessionStart, "A", 1).is_empty());
        assert!(feed(Phase::Success, "A", 2).is_empty());
        let key = feed(Phase::Start, "A", 3)[0].key.clone();
        assert_eq!(feed(Phase::ToolEnd, "A", 4)[0].work, 1);
        assert_eq!(feed(Phase::ToolEnd, "A", 5)[0].work, 1);
        assert_eq!(feed(Phase::Waiting, "A", 6)[0].status, Status::Wait);
        assert_eq!(feed(Phase::ToolStart, "A", 7)[0].status, Status::Run);
        let done = feed(Phase::Success, "A", 8);
        assert_eq!(done[0].percent, 100);
        assert_eq!(done[0].key, key);
        let next = feed(Phase::Start, "B", 9);
        assert_ne!(next[0].key, key);
        assert!(next[0].status_only());
        assert_eq!(feed(Phase::Success, "A", 10), next);
        assert_eq!(feed(Phase::Failed, "B", 11)[0].status, Status::Failed);
        assert!(feed(Phase::Success, "B", 11 + HOLD).is_empty());
        assert_eq!(feed(Phase::Start, "C", 4000)[0].status, Status::Run);
        assert_eq!(state.collect(184000)[0].status, Status::Stuck);
        assert!(state.collect(STALE + 4000).is_empty());
    }
    #[cfg(windows)]
    #[test]
    fn busy_windows_mailbox_keeps_the_next_distinct_tool_completion() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path();
        let _instance = config::lock(path).unwrap();
        let mut stream = Stream::open(path).unwrap();
        let complete = |id: &str| {
            let mut notice = event(Phase::ToolEnd, "turn1");
            notice.tool_id = Some(id.into());
            send(path, Client::GrokDesktop, notice).unwrap();
        };
        complete("t1");
        assert_eq!(stream.tasks(now())[0].work, 1);
        let reader = OpenOptions::new()
            .read(true)
            .write(true)
            .open(path.join(MAILBOX))
            .unwrap();
        FileExt::lock_exclusive(&reader).unwrap();
        let unlock = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(220));
            FileExt::unlock(&reader).unwrap();
        });
        complete("t2");
        unlock.join().unwrap();
        assert_eq!(stream.tasks(now())[0].work, 2);
        complete("t2");
        assert_eq!(stream.tasks(now())[0].work, 2);
    }
    #[test]
    fn concurrent_mailbox_is_private_and_only_live_while_locked() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path();
        let file = path.join(MAILBOX);
        let mut stream = Stream::open(path).unwrap();
        send(path, Client::Grok, event(Phase::Start, "secret-prompt")).unwrap();
        assert_eq!(fs::metadata(&file).unwrap().len(), 0);
        let _lock = config::lock(path).unwrap();
        std::thread::scope(|scope| {
            for i in 0..8 {
                scope.spawn(move || {
                    let mut e = event(Phase::ToolEnd, "secret-prompt");
                    e.tool_id = Some(format!("secret-tool-{i}"));
                    send(path, Client::Grok, e).unwrap()
                });
            }
        });
        let data = fs::read_to_string(&file).unwrap();
        assert!(!data.contains("private") && !data.contains("secret"));
        assert_eq!(stream.tasks(now())[0].work, 8);
        assert_eq!(fs::metadata(&file).unwrap().len(), 0);
        drop(stream);
        assert!(!file.exists());
    }
    #[test]
    fn simultaneous_codex_antigravity_and_grok_survive_codex_disconnect() {
        let fixture = Fixture::new(1);
        let dir = tempfile::tempdir().unwrap();
        let _lock = config::lock(dir.path()).unwrap();
        let (tx, rx) = mpsc::channel();
        let watch = Watch::with_profile(
            fixture.tmp.path().into(),
            Some(dir.path().into()),
            move || {
                let _ = tx.send(());
            },
        );
        let next = || {
            rx.recv_timeout(Duration::from_secs(5)).unwrap();
            watch.take().unwrap().tasks
        };
        let first = next();
        assert_eq!(first.len(), 1);
        let codex = first[0].key.clone();
        let post = |client: Client, raw: &[u8]| {
            send(dir.path(), client, client.decode(raw).unwrap()).unwrap()
        };
        post(Client::Antigravity,br#"{"hookEventName":"PreInvocation","conversationId":"11111111-1111-4111-8111-000000000000","invocationNum":0}"#);
        assert_eq!(next().len(), 2);
        post(Client::Grok,br#"{"hookEventName":"user_prompt_submit","workspaceRoot":"/tmp","sessionId":"same","promptId":"one"}"#);
        assert_eq!(next().len(), 3);
        post(Client::GrokDesktop,br#"{"hook_event_name":"beforeSubmitPrompt","workspace_roots":[],"cursor_version":"1","conversation_id":"same","generation_id":"one"}"#);
        let all = next();
        assert_eq!(all.len(), 4);
        assert_eq!(all[0].key, codex);
        assert_eq!(all.iter().filter(|t| t.status_only()).count(), 3);
        assert_eq!(all.iter().map(|t| &t.id).collect::<HashSet<_>>().len(), 4);
        watch.set_online(false);
        let offline = next();
        assert_eq!(offline[0].status, Status::Sync);
        assert!(offline[1..].iter().all(|t| t.status == Status::Run));
        post(Client::Grok,br#"{"hookEventName":"stop","reason":"end_turn","workspaceRoot":"/tmp","sessionId":"same","promptId":"one"}"#);
        let finished = next();
        assert_eq!(
            finished
                .iter()
                .filter(|t| t.status == Status::Done && t.percent == 100)
                .count(),
            1
        );
        watch.set_online(true);
        let restored = next();
        assert_eq!(restored[0].key, codex);
        assert_eq!(restored[0].status, Status::Run);
    }
}
