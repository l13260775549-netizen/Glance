use crate::estimate::{Evidence, History};
use crate::i18n::{Language, Msg, DEMO_TITLES};
use serde::{Deserialize, Serialize};
use std::borrow::Cow;
use std::collections::HashMap;
use std::time::{SystemTime, UNIX_EPOCH};
use unicode_segmentation::UnicodeSegmentation;

pub type Ms = i64;
pub fn now() -> Ms {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as Ms
}

pub fn is_id(s: &str) -> bool {
    s.len() == 36
        && s.bytes().enumerate().all(|(i, c)| {
            if matches!(i, 8 | 13 | 18 | 23) {
                c == b'-'
            } else {
                c.is_ascii_hexdigit()
            }
        })
}
pub fn link(id: &str) -> Option<String> {
    is_id(id).then(|| format!("codex://threads/{id}"))
}

pub fn short(s: &str, n: usize) -> String {
    let line = s
        .lines()
        .map(str::trim)
        .find(|s| !s.is_empty())
        .unwrap_or("");
    line.graphemes(true)
        .take(n)
        .flat_map(|s| s.chars().take(12))
        .filter(|c| {
            !c.is_control() && !matches!(*c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}')
        })
        .collect()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Stage {
    #[default]
    Working,
    Waiting,
    Done,
    Cancelled,
    Failed,
    Unknown,
}
impl Stage {
    pub fn parse(s: &str) -> Self {
        match s {
            "inProgress" | "in_progress" | "running" | "task_started" => Self::Working,
            "waitingForInput"
            | "waitingForApproval"
            | "waitingForUserInput"
            | "needsApproval"
            | "waiting_for_input"
            | "waiting_for_approval" => Self::Waiting,
            "completed" | "task_complete" => Self::Done,
            "interrupted" | "cancelled" | "canceled" | "turn_aborted" => Self::Cancelled,
            "failed" | "task_failed" => Self::Failed,
            _ => Self::Unknown,
        }
    }
    pub fn ended(self) -> bool {
        matches!(self, Self::Done | Self::Cancelled | Self::Failed)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Run,
    Slow,
    Stuck,
    Wait,
    Sync,
    Done,
    Failed,
    Stop,
}
impl Status {
    pub fn ended(self) -> bool {
        matches!(self, Self::Done | Self::Failed | Self::Stop)
    }
    pub fn alert(self) -> bool {
        matches!(self, Self::Slow | Self::Stuck | Self::Failed)
    }
    pub fn label(self, lang: Language) -> &'static str {
        lang.text(match self {
            Self::Run => Msg::Running,
            Self::Wait => Msg::Pending,
            Self::Sync => Msg::Sync,
            Self::Slow => Msg::Slow,
            Self::Stuck => Msg::Stuck,
            Self::Done => Msg::Done,
            Self::Failed => Msg::Failed,
            Self::Stop => Msg::Stopped,
        })
    }
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sample {
    pub id: String,
    pub turn: String,
    pub title: String,
    pub project: String,
    pub start: Ms,
    pub seen: Ms,
    pub stage: Stage,
    pub work: u32,
    pub evidence: Evidence,
    pub answering: bool,
    pub live_tool: bool,
    pub plan: Option<(u32, u32)>,
    pub history: History,
    pub step_median: Ms,
}
impl Sample {
    pub fn valid(&self) -> bool {
        is_id(&self.id) && is_id(&self.turn) && self.start > 0
    }
    pub fn progress(&self) -> u8 {
        if self.stage == Stage::Done {
            return 100;
        }
        if let Some((done, total)) = self.plan.filter(|(d, n)| *n > 0 && d <= n) {
            // Preserve exact step fractions. The final percent is reserved for
            // a successful terminal event, including a one-step plan.
            return step_percent(done, total);
        }
        if self.answering && !self.live_tool && self.stage == Stage::Working {
            return 98;
        }
        self.evidence.estimate(self.history)
    }
}

fn step_percent(done: u32, total: u32) -> u8 {
    let n = u64::from(total).max(1);
    ((100 * u64::from(done) + n / 2) / n).clamp(1, 99) as u8
}

// If a plan is expanded or first appears after several operations, keep the
// already displayed portion. Allocate the remaining range to the remaining steps.
#[derive(Clone, Copy)]
struct PlanAnchor {
    done: u32,
    total: u32,
    percent: u8,
}
impl PlanAnchor {
    fn project(anchor: &mut Option<Self>, prior: u8, done: u32, total: u32) -> u8 {
        let nominal = step_percent(done, total);
        if anchor.is_some_and(|a| a.total != total || done < a.done) {
            *anchor = None;
        }
        if anchor.is_none() && prior > nominal {
            *anchor = Some(Self {
                done,
                total,
                percent: prior,
            });
        }
        if let Some(a) = anchor {
            let remaining = u64::from(total - a.done).max(1);
            let earned = u64::from(done - a.done) * u64::from(100 - a.percent);
            return (a.percent + ((earned + remaining / 2) / remaining) as u8).min(99);
        }
        nominal
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Task {
    pub key: String,
    pub id: String,
    pub turn: String,
    pub title: String,
    pub percent: u8,
    pub answering: bool,
    pub status: Status,
    pub quiet_s: u64,
    pub ended_at: Ms,
    pub start: Ms,
    pub plan: Option<(u32, u32)>,
    pub work: u32,
    pub project: String,
}
impl Task {
    pub fn provider(&self) -> Option<&'static str> {
        crate::hooks::provider(&self.id)
    }
    pub fn status_only(&self) -> bool {
        self.provider().is_some() && self.status != Status::Done
    }
    pub fn estimated(&self) -> bool {
        !self.status_only()
            && self.status != Status::Done
            && self.percent > 1
            && self
                .plan
                .is_none_or(|(done, total)| self.percent != step_percent(done, total))
    }
    pub fn display_title(&self, lang: Language) -> Cow<'_, str> {
        if self.title.is_empty() {
            Cow::Owned(format!("{} {}", lang.text(Msg::Task), self.key))
        } else {
            Cow::Borrowed(&self.title)
        }
    }
    pub fn reason(&self, lang: Language) -> String {
        match self.status {
            Status::Run => {
                if let Some((n, t)) = self.plan {
                    let steps = lang.steps(n, t);
                    if n == t {
                        format!("{steps} · {}", lang.text(Msg::AllSteps))
                    } else if self.estimated() {
                        format!("{steps} · {}", lang.text(Msg::Replanned))
                    } else {
                        steps
                    }
                } else if self.status_only() && self.work == 0 {
                    self.status.label(lang).into()
                } else if self.answering {
                    lang.text(Msg::WrappingUp).into()
                } else if self.work > 0 {
                    lang.actions(self.work)
                } else {
                    lang.text(Msg::Estimate).into()
                }
            }
            Status::Slow | Status::Stuck => format!(
                "{} · {}",
                self.status.label(lang),
                lang.elapsed(self.quiet_s)
            ),
            Status::Sync => lang.text(Msg::SyncHeld).into(),
            Status::Wait => lang.text(Msg::Input).into(),
            _ => self.status.label(lang).into(),
        }
    }
}

#[derive(Default)]
pub struct Ledger {
    entries: Vec<Entry>,
    next: usize,
    last: Ms,
}
struct Entry {
    task: Task,
    last_seen: Ms,
    quiet_since: Ms,
    plan_anchor: Option<PlanAnchor>,
    expiry: Ms,
    lost: Ms,
}
fn code(mut n: usize) -> String {
    let mut s = String::new();
    loop {
        s.insert(0, (b'A' + (n % 26) as u8) as char);
        if n < 26 {
            return s;
        }
        n = n / 26 - 1;
    }
}
const START_FRESH: Ms = 30 * 60 * 1000;
pub const HOLD: Ms = 2860;
impl Ledger {
    pub fn active_ids(&self) -> Vec<String> {
        self.entries
            .iter()
            .filter(|e| e.expiry == 0)
            .map(|e| e.task.id.clone())
            .collect()
    }
    pub fn tasks(&self) -> Vec<Task> {
        let mut v: Vec<_> = self.entries.iter().map(|e| e.task.clone()).collect();
        for t in &mut v {
            if t.title.is_empty() {
                continue;
            }
            if self
                .entries
                .iter()
                .filter(|e| e.task.title == t.title)
                .count()
                > 1
            {
                let suffix = if !t.project.is_empty()
                    && self
                        .entries
                        .iter()
                        .filter(|e| e.task.title == t.title && e.task.project == t.project)
                        .count()
                        == 1
                {
                    &t.project
                } else {
                    &t.key
                };
                t.title = format!("{suffix} · {}", t.title);
            }
        }
        v
    }

    pub fn next_expiry(&self) -> Option<Ms> {
        self.entries
            .iter()
            .filter(|e| e.expiry > 0)
            .map(|e| e.expiry)
            .min()
    }
    pub fn expire(&mut self, at: Ms) {
        self.entries.retain(|e| e.expiry == 0 || at < e.expiry);
    }
    pub fn update(&mut self, mut rows: Vec<Sample>, at: Ms, online: bool) {
        self.expire(at);
        let wake = self.last > 0 && (at - self.last > 30_000 || at < self.last);
        self.last = at;
        rows.retain(|r| r.valid() && r.start <= at + 30_000);
        rows.sort_by(|a, b| a.start.cmp(&b.start).then(a.id.cmp(&b.id)));
        let mut matched = HashMap::new();
        for r in rows {
            let id = (r.id.clone(), r.turn.clone());
            if matched.insert(id, ()).is_some() {
                continue;
            }
            let known = self
                .entries
                .iter()
                .position(|e| e.task.id == r.id && e.task.turn == r.turn);
            let seen = r.seen.max(r.start).min(at);
            let i = if let Some(i) = known {
                i
            } else {
                // Never replay terminal notifications at cold start.
                if !online
                    || r.stage.ended()
                    || r.stage == Stage::Unknown
                    || at - seen > START_FRESH
                {
                    continue;
                }
                self.entries.retain(|e| e.task.id != r.id || e.expiry > 0);
                let tag = code(self.next);
                self.next += 1;
                let task = Task {
                    key: tag,
                    id: r.id.clone(),
                    turn: r.turn.clone(),
                    title: String::new(),
                    percent: 1,
                    answering: false,
                    status: Status::Run,
                    quiet_s: 0,
                    ended_at: 0,
                    start: r.start,
                    plan: None,
                    work: 0,
                    project: r.project.clone(),
                };
                self.entries.push(Entry {
                    task,
                    last_seen: 0,
                    quiet_since: seen,
                    plan_anchor: None,
                    expiry: 0,
                    lost: 0,
                });
                self.entries.len() - 1
            };
            let e = &mut self.entries[i];
            if e.expiry > 0 {
                continue;
            }
            let t = &mut e.task;
            // Preserve user titles verbatim. Only generate a missing label in the view.
            t.title = if r.title.is_empty() {
                r.project.clone()
            } else {
                r.title.clone()
            };
            if seen > e.last_seen || wake || matches!(t.status, Status::Sync | Status::Wait) {
                e.quiet_since = if wake || matches!(t.status, Status::Sync | Status::Wait) {
                    at
                } else {
                    seen
                };
            }
            if !online || r.stage == Stage::Unknown {
                t.status = Status::Sync;
                continue;
            }
            e.lost = 0;
            if matches!(r.stage, Stage::Working | Stage::Done) || e.last_seen == 0 {
                let plan = r.plan.filter(|(d, n)| *n > 0 && d <= n);
                if e.last_seen > 0 && plan.is_some() && plan != t.plan {
                    // An existing step can be edited without a new timestamp.
                    e.quiet_since = at;
                }
                let next = match (r.stage, plan) {
                    (Stage::Working, Some((d, n))) => {
                        PlanAnchor::project(&mut e.plan_anchor, t.percent, d, n)
                    }
                    _ => r.progress(),
                };
                t.percent = t.percent.max(next);
                t.plan = plan;
                t.answering = r.answering && !r.live_tool && plan.is_none();
            }
            e.last_seen = seen.max(e.last_seen);
            t.work = r.work;
            let idle = at.saturating_sub(e.quiet_since).max(0);
            let delay = if r.live_tool {
                (r.step_median.saturating_mul(3)).clamp(300_000, 3_600_000)
            } else {
                180_000
            };
            t.status = match r.stage {
                Stage::Done => Status::Done,
                Stage::Cancelled => Status::Stop,
                Stage::Failed => Status::Failed,
                Stage::Waiting => Status::Wait,
                Stage::Unknown => Status::Sync,
                Stage::Working if idle >= delay => Status::Stuck,
                Stage::Working
                    if !r.live_tool
                        && r.step_median > 0
                        && idle >= 90_000
                        && idle > r.step_median.saturating_mul(2) =>
                {
                    Status::Slow
                }
                _ => Status::Run,
            };
            t.quiet_s = if t.status.alert() {
                (idle / 1000) as u64
            } else {
                0
            };
            if t.status.ended() {
                t.ended_at = at;
                e.expiry = at + HOLD;
            }
        }
        for e in &mut self.entries {
            if e.expiry == 0 && !matched.contains_key(&(e.task.id.clone(), e.task.turn.clone())) {
                if online && e.lost == 0 {
                    e.lost = at
                } else if !online {
                    e.lost = 0
                }
                e.task.status = Status::Sync;
            }
        }
        self.entries
            .retain(|e| e.lost == 0 || at - e.lost < 120_000);

        if self.entries.is_empty() {
            self.next = 0
        }
    }
}
pub fn demo(n: usize) -> Vec<Task> {
    demo_in(n, Language::Zh)
}
pub fn demo_in(n: usize, lang: Language) -> Vec<Task> {
    (0..n)
        .map(|i| Task {
            key: code(i),
            id: format!("00000000-0000-4000-8000-{i:012}"),
            turn: format!("00000000-0000-4000-8001-{i:012}"),
            title: lang.text(DEMO_TITLES[i % DEMO_TITLES.len()]).into(),
            answering: false,
            percent: [76, 42, 89, 31, 57, 18][i % 6],
            status: [
                Status::Run,
                Status::Stuck,
                Status::Run,
                Status::Wait,
                Status::Slow,
                Status::Run,
            ][i % 6],
            quiet_s: 198,
            ended_at: 0,
            start: i as i64 + 1,
            plan: None,
            work: 6,
            project: String::new(),
        })
        .collect()
}
