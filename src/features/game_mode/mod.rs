//! Foreground full-screen policy. No window identity or task text is retained.
use super::progress::{Ms, Status, Task};
use crate::shared::geometry::Rect;

const PROBE_MS: Ms = 350;
const NOTICE_MS: Ms = 2400;

// Native hosts supply actual display bounds (not the work area).
pub fn covers_display(window: Rect, screen: Rect) -> bool {
    const EDGE: f32 = 1.;
    screen.w > 0.
        && screen.h > 0.
        && window.x <= screen.x + EDGE
        && window.y <= screen.y + EDGE
        && window.right() >= screen.right() - EDGE
        && window.bottom() >= screen.bottom() - EDGE
}

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct Notice {
    pub done: usize,
    pub failed: usize,
    pub stopped: usize,
}

#[derive(Default)]
pub struct GameMode {
    active: bool,
    next_probe: Ms,
    leaving: bool,
    notice: Notice,
    until: Ms,
}

impl GameMode {
    pub fn active(&self) -> bool {
        self.active
    }

    // Hide on the first positive reading. Require two negative readings to
    // avoid flashing the capsule during a display or Space transition.
    pub fn poll(&mut self, t: Ms, enabled: bool, detect: impl FnOnce() -> bool) -> bool {
        if enabled && t < self.next_probe {
            return false;
        }
        self.next_probe = if enabled { t + PROBE_MS } else { 0 };
        let full = enabled && detect();
        if self.active && enabled && !full && !self.leaving {
            self.leaving = true;
            return false;
        }
        self.leaving = false;
        let changed = self.active != full;
        if changed {
            self.active = full;
            self.notice = Notice::default();
            self.until = 0;
        }
        changed
    }

    pub fn observe(&mut self, before: &[Task], after: &[Task], t: Ms) {
        if !self.active {
            return;
        }
        let mut pending = self.notice(t).unwrap_or_default();
        for task in after.iter().filter(|task| task.status.ended()) {
            // No replay when attaching to a session or entering full screen.
            if !before
                .iter()
                .any(|old| old.id == task.id && old.turn == task.turn && !old.status.ended())
            {
                continue;
            }
            match task.status {
                Status::Failed => pending.failed += 1,
                Status::Done => pending.done += 1,
                Status::Stop => pending.stopped += 1,
                _ => continue,
            }
            // New completions within a burst share one fixed time window.
            if t >= self.until {
                self.until = t + NOTICE_MS;
            }
        }
        self.notice = pending;
    }

    pub fn notice(&self, t: Ms) -> Option<Notice> {
        (self.active && t < self.until).then_some(self.notice)
    }

    pub fn delay(&self, t: Ms, normal: u32) -> u32 {
        let mut wait = normal;
        if self.next_probe > 0 {
            wait = wait.min((self.next_probe - t).max(1) as u32);
        }
        if self.notice(t).is_some() {
            wait = wait.min((self.until - t) as u32);
        }
        wait
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shared::{geometry::rect, settings::Config};

    fn sample(id: &str, status: Status) -> Task {
        Task {
            key: id.into(),
            id: id.into(),
            turn: "turn1".into(),
            title: "private".into(),
            project: "private".into(),
            status,
            percent: 1,
            answering: false,
            quiet_s: 0,
            ended_at: 0,
            start: 1,
            plan: None,
            work: 0,
        }
    }
    #[test]
    fn display_coverage_handles_secondary_screens_and_ignores_title_bars() {
        let screen = rect(-1920., -500., 1920., 1080.);
        assert!(covers_display(screen, screen));
        assert!(covers_display(rect(-1921., -500., 1922., 1080.), screen));
        assert!(!covers_display(rect(-1920., -475., 1920., 1055.), screen));
        assert!(!covers_display(rect(-1920., -500., 1920., 1040.), screen));
        assert!(!covers_display(rect(0., 0., 1920., 1080.), screen));
        assert!(!covers_display(Rect::default(), Rect::default()));
    }
    #[test]
    fn old_settings_enable_game_mode_and_disable_skips_all_probes() {
        let cfg: Config = serde_json::from_str(r#"{"scale":130,"pin":false}"#).unwrap();
        assert!(cfg.game_mode && !cfg.pin && cfg.scale == 130);
        let mut game = GameMode::default();
        assert!(!game.poll(0, false, || panic!("disabled")));
        assert!(game.poll(1, true, || true));
        assert!(!game.poll(10, true, || panic!("too soon")));
        assert!(game.poll(11, false, || panic!("disabled")));
        assert!(!game.active());
    }
    #[test]
    fn exit_debounces_a_transient_missing_foreground_and_clears_alerts() {
        let mut g = GameMode::default();
        g.poll(0, true, || true);
        g.observe(&[sample("a", Status::Run)], &[sample("a", Status::Done)], 8);
        assert!(g.notice(9).is_some());
        assert!(!g.poll(350, true, || false));
        assert!(!g.poll(700, true, || true));
        assert!(!g.poll(1050, true, || false));
        assert!(g.poll(1400, true, || false));
        assert!(!g.active() && g.notice(1401).is_none());
    }
    #[test]
    fn only_new_terminal_transitions_can_surface_in_fullscreen() {
        let mut g = GameMode::default();
        let before = [sample("a", Status::Run)];
        g.observe(&before, &[sample("a", Status::Failed)], 0);
        g.poll(0, true, || true);
        for state in [
            Status::Run,
            Status::Slow,
            Status::Stuck,
            Status::Sync,
            Status::Wait,
        ] {
            g.observe(&before, &[sample("a", state)], 5);
        }
        let mut other = sample("a", Status::Done);
        other.turn = "other".to_string();
        g.observe(&before, &[other], 6);
        g.observe(&[], &[sample("a", Status::Done)], 7);
        assert!(g.notice(9).is_none());
        let ended = [sample("a", Status::Failed)];
        g.observe(&before, &ended, 10);
        g.observe(&ended, &ended, 40);
        assert_eq!(g.notice(40).unwrap().failed, 1);
        assert!(g.notice(2410).is_none());
        g.observe(&ended, &ended, 2420);
        assert!(g.notice(2421).is_none());
    }
    #[test]
    fn simultaneous_endings_coalesce_without_extending_the_deadline() {
        let mut g = GameMode::default();
        g.poll(0, true, || true);
        let running = [
            sample("a", Status::Run),
            sample("b", Status::Wait),
            sample("c", Status::Run),
        ];
        let next = [
            sample("a", Status::Done),
            sample("b", Status::Failed),
            sample("c", Status::Run),
        ];
        g.observe(&running, &next, 10);
        g.observe(&next, &[sample("c", Status::Stop)], 2300);
        assert_eq!(
            g.notice(2409),
            Some(Notice {
                done: 1,
                failed: 1,
                stopped: 1
            })
        );
        assert_eq!(g.delay(2409, 1000), 1);
        assert!(g.notice(2410).is_none());
    }
}
