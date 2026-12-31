use super::{code, step_percent, Ms, Sample, Stage, Status, Task};
use std::collections::HashMap;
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
            e.apply(&r, at, seen, online, wake);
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

impl Entry {
    fn apply(&mut self, r: &Sample, at: Ms, seen: Ms, online: bool, wake: bool) {
        if self.expiry > 0 {
            return;
        }
        let t = &mut self.task;
        // Preserve user titles verbatim. Only generate a missing label in the view.
        t.title = if r.title.is_empty() {
            r.project.clone()
        } else {
            r.title.clone()
        };
        if seen > self.last_seen || wake || matches!(t.status, Status::Sync | Status::Wait) {
            self.quiet_since = if wake || matches!(t.status, Status::Sync | Status::Wait) {
                at
            } else {
                seen
            };
        }
        if !online || r.stage == Stage::Unknown {
            t.status = Status::Sync;
            return;
        }
        self.lost = 0;
        if matches!(r.stage, Stage::Working | Stage::Done) || self.last_seen == 0 {
            let plan = r.plan.filter(|(d, n)| *n > 0 && d <= n);
            if self.last_seen > 0 && plan.is_some() && plan != t.plan {
                // An existing step can be edited without a new timestamp.
                self.quiet_since = at;
            }
            let next = match (r.stage, plan) {
                (Stage::Working, Some((d, n))) => {
                    PlanAnchor::project(&mut self.plan_anchor, t.percent, d, n)
                }
                _ => r.progress(),
            };
            t.percent = t.percent.max(next);
            t.plan = plan;
            t.answering = r.answering && !r.live_tool && plan.is_none();
        }
        self.last_seen = seen.max(self.last_seen);
        t.work = r.work;
        let idle = at.saturating_sub(self.quiet_since).max(0);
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
            self.expiry = at + HOLD;
        }
    }
}
