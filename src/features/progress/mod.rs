//! Read-only observations, displayed tasks and progress estimates.
mod estimate;
mod ledger;
mod samples;
use crate::shared::i18n::{Language, Msg};
pub(crate) use crate::shared::{now, Ms};
pub(crate) use estimate::{Evidence, History, Kind as Signal, Timeline};
pub(crate) use ledger::{Ledger, HOLD};
pub(crate) use samples::{demo, demo_in, platform_demo};
use serde::{Deserialize, Serialize};
use std::borrow::Cow;

use unicode_segmentation::UnicodeSegmentation;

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
        crate::shared::client::provider(&self.id)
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
