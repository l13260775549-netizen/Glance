//! Progress uses completed observations, never wall-clock ticks, tokens or text.
//! A burst of concurrent tool calls is one piece of evidence, not N milestones.
use crate::shared::Ms;
use std::collections::BTreeMap;

const BATCH: Ms = 2_500;
const DAY: Ms = 86_400_000;

/// Durations of already completed turns in this conversation. The upper
/// quartile keeps a long-running project from being dominated by quick replies.
#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub struct History {
    median: Ms,
    upper: Ms,
}
impl History {
    pub fn previous(times: &mut [Ms]) -> Self {
        if times.len() < 3 {
            return Self::default();
        }
        times.sort_unstable();
        Self {
            median: times[times.len() / 2],
            upper: times[(times.len() * 3).div_ceil(4) - 1],
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Thought,
    Message,
    Work,
    Output,
    Parallel,
}

#[derive(Clone, Default)]
struct Batch {
    at: Ms,
    measured: Ms,
    phases: u8,
    thought: Ms,
    output: bool,
    parallel: bool,
}

const THOUGHT: u8 = 1;
const MESSAGE: u8 = 2;
const WORK: u8 = 4;

/// Key by source time, so a delayed database update and a cold read give the
/// same result. Only bounded numeric summaries are retained for this turn.
#[derive(Clone, Default)]
pub struct Timeline(BTreeMap<Ms, Batch>);

impl Timeline {
    pub fn record(&mut self, start: Ms, at: Ms, duration: Ms, kind: Kind) {
        if at < start || at <= 0 {
            return;
        }
        let dt = at.saturating_sub(start).min(DAY);
        let group = self.0.entry(dt / BATCH).or_default();
        group.at = dt.max(group.at);
        let duration = duration.clamp(0, 120_000);
        group.measured = group.measured.max(duration);
        group.phases |= match kind {
            Kind::Thought => {
                group.thought = group.thought.max(duration);
                THOUGHT
            }
            Kind::Message => MESSAGE,
            Kind::Work | Kind::Output => WORK,
            Kind::Parallel => 0,
        };
        group.output |= kind == Kind::Output;
        group.parallel |= kind == Kind::Parallel;
    }

    pub fn merge_child(&mut self, offset: Ms, child: &Self) {
        // A child that begins five minutes in must contribute at minute five.
        // Union the time buckets in the parent's clock, so two children doing
        // the same work at the same time still contribute only one interval.
        for b in child.0.values() {
            let at = offset.saturating_add(b.at).clamp(0, DAY);
            let group = self.0.entry(at / BATCH).or_default();
            group.at = group.at.max(at);
            group.measured = group.measured.max(b.measured);
            group.thought = group.thought.max(b.thought);
            group.phases |= b.phases;
            group.output |= b.output;
            group.parallel = true;
        }
    }

    pub fn evidence(&self) -> Evidence {
        self.summarize(History::default())
    }

    pub fn summarize(&self, prior: History) -> Evidence {
        let mut e = Evidence::default();
        for b in self.0.values() {
            if b.parallel && e.fork.is_none() {
                e.fork = Some((e.active, e.estimate(prior)));
            }
            // Do not charge a long unknown gap (approval, sleep, disconnect)
            // to the next tool. A timed operation can account for its own time.
            let bound = if e.batches == 0 { 12_000 } else { 35_000 };
            let observed = (b.at - e.elapsed).min(bound.max(b.measured));
            e.active += observed;
            e.thought += observed.min(b.thought);
            e.elapsed = b.at;
            e.batches += 1;
            e.phases |= b.phases;
            e.work += u32::from(b.phases & WORK != 0);
            e.outputs += u32::from(b.output);
        }
        e
    }
}

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct Evidence {
    elapsed: Ms,
    active: Ms,
    thought: Ms,
    phases: u8,
    batches: u32,
    work: u32,
    outputs: u32,
    fork: Option<(Ms, u8)>,
}

impl Evidence {
    pub fn estimate(self, prior: History) -> u8 {
        if self.batches == 0 {
            return 1;
        }
        let active = self.active as f64 / 1000.;
        // Shrink a noisy median towards a common prior. A quick clarification
        // in a long thread, or one unusually long command, must not dominate.
        let history = if prior.median > 0 {
            (prior.median.clamp(45_000, 720_000) as f64 / 180_000.).cbrt()
        } else {
            1.
        };
        // References are the active seconds around the midpoint, not deadlines.
        // Parallel turns usually encompass more work. The operation contribution
        // is bounded even when many tools arrive with identical timestamps.
        let reference = if self.fork.is_some() { 145. } else { 38. } * history;
        let credited = self.work as f64 * 1.6 + (self.batches - self.work) as f64 * 0.45;
        let effort = active * 0.84 + credited.min(active * 0.25);
        let ratio = (effort / reference).powf(0.75);
        let mut score = 1. + 97. * ratio / (1. + ratio);
        // For a conversation with substantial long turns, blend the ordinary
        // rate with that longer time scale. Both remain monotone. Parallel jobs
        // already have a larger reference, so give the correction less weight.
        let upper = prior.upper.min(14_400_000) as f64 / 1000.;
        if upper > 300. {
            let weight =
                ((upper - 300.) / 1500.).min(0.60) * if self.fork.is_some() { 0.4 } else { 1. };
            let extended = 1. + 97. * effort / (effort + (upper * 0.48).max(reference));
            score += weight * (extended - score).min(0.);
        }
        // Finishing an output-producing phase is more informative than another
        // command. Repeating the same phase cannot stack this adjustment.
        if self.outputs > 0 {
            score += 0.12 * (98. - score);
        }
        // Sustain resolution on long turns with many distinct active batches.
        // A prolonged gap or repeated polling alone cannot unlock the tail.
        let long_run = ((active - 300.) / 2100.).clamp(0., 0.35);
        score += long_run * (98. - score);
        // Distinct kinds across separate batches are stronger evidence than
        // rerunning the same tool. For a direct reply we may only observe a
        // completed reasoning interval. These allowances never stack and
        // cannot accelerate the first ten seconds of ordinary activity.
        let changes = self.phases.count_ones().min(self.batches).saturating_sub(1);
        let allowance = if self.outputs > 0 {
            16.
        } else if self.phases == THOUGHT && self.fork.is_none() {
            (self.thought as f64 / 500.).min(16.)
        } else {
            8. * changes as f64
        };
        let ceiling = 1.
            + 0.8 * active.min(10.)
            + (active - 10.).clamp(0., 10.)
            + (active - 20.).max(0.) * 0.73
            + (active - 10.).max(0.).min(allowance);
        score = score.min(ceiling);
        if let Some((before, percent)) = self.fork {
            // Changing time scales mid-turn can leave the estimate below its
            // previous high for minutes. Keep earned progress and let later
            // evidence advance through the remaining range at the slower rate.
            let since = (self.active - before) as f64 / 1000.;
            let remaining = (97 - percent) as f64;
            let floor = percent as f64 + remaining * since / (since + 4. * reference);
            score = score.max(floor);
        }
        score.round().clamp(2., 97.) as u8
    }
}
