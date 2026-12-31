//! Smoke-test progression and opt-in observation of delivered native frames.
use super::render::{FINISH_DEADLINE, RESUME_GAP};
use super::*;
use std::{path::Path, time::Instant};

pub(super) fn artificial(tasks: Vec<Task>) -> Update {
    Update {
        tasks,
        online: true,
        adapter: "test",
    }
}

fn smoke_step(desk: &mut Desk, step: usize, t: Ms) {
    let lang = desk.v.lang();
    let demo = |n| demo_in(n, lang);
    match step {
        0 => desk.update(artificial(demo(0)), t),
        1 => desk.v.hover = true,
        2 => desk.update(artificial(demo(1)), t),
        3 => {
            let mut tasks = demo(6);
            tasks[0].percent = 80;
            desk.update(artificial(tasks), t);
        }
        4 => desk.page(Page::List),
        5 => {
            desk.page(Page::Mini);
            desk.v.cfg.pos.edge = Edge::Right;
            desk.v.cfg.pos.vertical = true
        }
        6 => {
            desk.v.cfg.pos = Position::default();
            desk.v.cfg.scale = 60;
        }
        7 => desk.page(Page::Settings),
        8 => {
            desk.page(Page::Avatar);
            desk.avatar(Ok(draw::icon(256)))
        }
        9 => {
            desk.page(Page::Mini);
            desk.v.cfg.scale = 100;
            let mut done = demo(3);
            done[0].percent = 100;
            done[0].status = Status::Done;
            desk.update(artificial(done), t)
        }
        10 => {
            let mut done = demo(1);
            done[0].percent = 100;
            done[0].status = Status::Done;
            desk.update(artificial(done), t)
        }
        _ => {
            // Finish on the vertical idle capsule. Step 0 covers horizontal idle.
            desk.v.cfg.pos.edge = Edge::Right;
            desk.v.cfg.pos.vertical = true;
            desk.v.hover = false;
            desk.update(artificial(demo(0)), t)
        }
    }
    desk.dirty = true
}

#[derive(Default)]
pub(super) struct Diagnostics {
    step: usize,
    frames: i32,
    due: Ms,
    success: i32,
    passive_focus_samples: usize,
    passive_focus_hits: usize,
    finish_start: Ms,
    finish_frames: Vec<(Ms, u8)>,
    last_game: Vec<u8>,
}

impl Diagnostics {
    pub(super) fn smoke_complete(
        &mut self,
        desk: &mut Desk,
        host: &mut impl Native,
        t: Ms,
    ) -> bool {
        // On a slow desktop keep observing the actual finish until the frame
        // with 100% is submitted. An absent or stuck finish still fails.
        if self.step == 11
            && t >= self.due
            && t - self.finish_start <= FINISH_DEADLINE + RESUME_GAP
            && !desk.v.displayed.is_empty()
        {
            self.due = t + 16;
        }
        if t >= self.due {
            if self.step > 0 && host.verify(self.step) {
                self.success += 1
            }
            if self.step == 12 {
                return true;
            }
            if self.step == 9 {
                self.finish_start = t;
            }
            smoke_step(desk, self.step, t);
            self.step += 1;
            self.due = t + if self.step == 11 { 900 } else { 520 };
        }
        false
    }
    pub(super) fn next_delay(&self, delay: u32, t: Ms) -> u32 {
        delay.min((self.due - t).max(1) as u32)
    }

    pub(super) fn frame(&mut self, desk: &Desk, t: Ms, smoke: bool) {
        if smoke && (10..=11).contains(&self.step) {
            // Test data only. Observe the number painted in this specific
            // native frame, never an inferred value from the target.
            let number = desk.v.number(&desk.v.tasks[0]);
            if self.finish_frames.last().is_none_or(|p| p.1 != number) {
                self.finish_frames.push((t - self.finish_start, number));
            }
        }
        self.frames += 1;
    }
    pub(super) fn export_game(
        &mut self,
        dir: &Path,
        host: &impl Native,
        active: bool,
        notice: Option<crate::features::game_mode::Notice>,
    ) -> io::Result<()> {
        let (visible, passive) = host.overlay_state();
        let n = notice.unwrap_or_default();
        let bytes = serde_json::to_vec(&serde_json::json!({
            "full":active, "visible":visible, "passive":passive, "focus":host.holds_input_focus(),
            "done":n.done, "failed":n.failed, "stopped":n.stopped
        }))?;
        if bytes != self.last_game {
            write_hook_state(&dir.join("game-state.json"), &bytes)?;
            self.last_game = bytes;
        }
        Ok(())
    }

    pub(super) fn sample_focus(&mut self, host: &impl Native) {
        // Diagnostics inspect our own window only, never keystrokes or the
        // identity of the application being used in the foreground.
        self.passive_focus_samples += 1;
        self.passive_focus_hits += usize::from(host.holds_input_focus());
    }

    pub(super) fn report(
        &self,
        mode: Mode,
        start: Instant,
        desk: &Desk,
        host: &impl Native,
        seen_app: bool,
    ) -> io::Result<()> {
        let Self {
            frames,
            success,
            passive_focus_samples,
            passive_focus_hits,
            ref finish_frames,
            ..
        } = *self;
        if matches!(mode, Mode::Measure(_)) {
            let data = serde_json::json!({"elapsed_ms":start.elapsed().as_millis(),"frames":frames,
            "live_tasks":desk.v.tasks.len(),"online":desk.v.online,"app_detected":seen_app,
            "registered":host.association(),"focus_samples":passive_focus_samples,"focus_hits":passive_focus_hits});
            println!("{data}");
            if let Some(path) = std::env::var_os("ISLAND_MEASURE_REPORT") {
                std::fs::write(path, data.to_string())?
            }
        }
        if matches!(mode, Mode::Smoke(_)) {
            let reduced = desk.system_reduce || desk.v.cfg.reduce_motion;
            let report = serde_json::json!({"lang":desk.v.lang().code(),"native_surfaces":success,"expected":12,"frames":frames,
            "finish_frames":finish_frames, "reduced_motion":reduced,
            "cjk":desk.renderer.has_cjk(),"native_blur":host.native_blur(),"material":host.material(),
            "appearance":format!("{:?}",desk.v.appearance),"opaque":desk.v.reduce_transparency,
            "codex_handler":host.association(),"focus_samples":passive_focus_samples,"focus_hits":passive_focus_hits});
            println!("{report}");
            if let Some(path) = std::env::var_os("ISLAND_SMOKE_REPORT") {
                std::fs::write(path, report.to_string())?
            }
            if success != 12 || frames < 12 {
                return Err(io::Error::other("native surface verification failed"));
            }
            if finish_frames.last().map(|v| v.1) != Some(100)
                || !finish_frames.windows(2).all(|p| p[1].1 > p[0].1)
                || (!reduced && (finish_frames.len() < 4 || finish_frames[0].1 != 80))
            {
                return Err(io::Error::other("native progress animation check failed"));
            }
        }
        Ok(())
    }
}
pub(super) fn export_hooks(desk: &Desk, dir: &Path) -> io::Result<()> {
    // Only test profiles export the sanitized view model, after
    // presenting a native frame. Never change hook admission.
    let rows: Vec<_> = desk
        .v
        .tasks
        .iter()
        .filter(|task| task.provider().is_some())
        .map(|task| {
            serde_json::json!({
                "source":task.id.split(':').next(),
                "key":task.key, "work":task.work, "status":task.status,
                "percent":(!task.status_only()).then_some(task.percent),
            })
        })
        .collect();
    write_hook_state(&dir.join("hook-state.json"), &serde_json::to_vec(&rows)?)
}

// Only the opt-in integration observer writes this file. A concurrent reader
// on Windows can briefly prevent the atomic rename. Keep the last complete
// snapshot visible and propagate persistent errors within the test deadline.
fn write_hook_state(path: &Path, bytes: &[u8]) -> io::Result<()> {
    #[cfg(windows)]
    for ms in [8, 16, 32, 64, 128, 256, 512] {
        match atomic(path, bytes) {
            Err(e) if matches!(e.raw_os_error(), Some(5 | 32 | 33)) => {
                std::thread::sleep(std::time::Duration::from_millis(ms));
            }
            result => return result,
        }
    }
    atomic(path, bytes)
}

#[cfg(all(test, windows))]
#[test]
fn hook_snapshot_survives_a_windows_reader_blocking_replacement() {
    use std::{fs, os::windows::fs::OpenOptionsExt, thread, time::Duration};

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("hook-state.json");
    fs::write(&path, b"[]").unwrap();
    let reader = fs::OpenOptions::new()
        .read(true)
        .share_mode(1)
        .open(&path)
        .unwrap();
    assert!(atomic(&path, b"blocked").is_err());
    assert_eq!(fs::read(&path).unwrap(), b"[]");
    let unlock = thread::spawn(move || {
        thread::sleep(Duration::from_millis(80));
        drop(reader);
    });
    write_hook_state(&path, b"[{}]").unwrap();
    unlock.join().unwrap();
    assert_eq!(fs::read(path).unwrap(), b"[{}]");
}
