//! Drives the window, task watcher and event queue on one native host.
use super::diagnostics::{self, artificial, Diagnostics};
use super::*;
use crate::{features::codex as source, features::mcp::Snapshot, features::observer::Watch};
use std::time::Instant;

fn dispatch(desk: &mut Desk, host: &mut impl Native, cmd: Command) -> bool {
    match cmd {
        Command::Open(url) => {
            if !host.follow_link(&url) {
                desk.v.url = url;
                desk.page(Page::Link)
            }
        }
        Command::Clip(url) => {
            if host.copy(&url) {
                desk.page(Page::Mini)
            }
        }
        Command::Choose => {
            if let Some(path) = host.pick() {
                desk.avatar(read_avatar(&path))
            }
        }
        Command::Paste => desk.avatar(host.paste()),
        Command::Startup(mode) => {
            if desk.preview || host.startup(mode).is_ok() {
                desk.v.cfg.launch = mode;
                desk.save()
            } else {
                desk.v.note = Some(Msg::LaunchFailed)
            }
            desk.dirty = true
        }
        Command::Exit => return true,
        _ => {}
    }
    false
}

struct Environment {
    check: Ms,
    current: Language,
    visible: bool,
    codex: bool,
    seen_app: bool,
    received: bool,
}
impl Environment {
    fn sync(
        &mut self,
        desk: &mut Desk,
        host: &mut impl Native,
        watcher: Option<&Watch>,
        t: Ms,
        demo_mode: bool,
    ) {
        if t >= self.check {
            desk.set_screens(host.screens());
            if desk.v.page == Page::Settings || self.check < 0 {
                desk.set_system_language(crate::infrastructure::platform::system_language());
            }
            let appearance = host.appearance();
            if desk.v.appearance != appearance {
                desk.v.appearance = appearance;
                desk.dirty = true;
            }
            let (motion, opaque) = host.accessibility();
            if opaque != desk.v.reduce_transparency || motion != desk.system_reduce {
                desk.dirty = true
            }
            desk.system_reduce = motion;
            desk.v.reduce_transparency = opaque;
            let present = demo_mode || host.running();
            self.seen_app |= present;
            // A CLI installed by another manager may lack a GUI registration. Never
            // suppress its data unless a known desktop was observed shutting down.
            if let Some(w) = watcher {
                w.set_online(present || (!self.seen_app && desk.v.cfg.launch != Launch::Follow))
            }
            self.codex = present;
            self.check = t + 1600;
        }
        if self.current != desk.v.lang() {
            self.current = desk.v.lang();
            host.set_language(self.current);
        }
    }

    fn update_visibility(&mut self, desk: &mut Desk, host: &mut impl Native, t: Ms) {
        let show = (self.received || t >= 180)
            && (self.codex
                || desk.v.tasks.iter().any(|t| t.provider().is_some())
                || desk.v.page != Page::Mini
                || desk.v.cfg.launch != Launch::Follow);
        if show != self.visible {
            self.visible = show;
            desk.dirty = true;
            if !show {
                host.set_visible(false)
            }
        }
    }

    fn receive_events(
        &mut self,
        desk: &mut Desk,
        host: &mut impl Native,
        start: Instant,
        delay: u32,
        mode: Mode,
        diagnostics: &mut Diagnostics,
    ) -> bool {
        let smoke = matches!(mode, Mode::Smoke(_));
        let events = host.events(
            delay,
            desk.v.page != Page::Mini,
            desk.v.hover || desk.input.pressed(),
        );
        if (smoke || matches!(mode, Mode::Measure(_))) && self.visible && desk.v.page == Page::Mini
        {
            diagnostics.sample_focus(host);
        }
        let stamp = start.elapsed().as_millis() as Ms;
        for input in events {
            if smoke && !matches!(input, Event::End) {
                continue;
            }
            if matches!(
                input,
                Event::Display | Event::Menu | Event::Exec(Action::Settings)
            ) {
                self.check = -1;
            }
            let cmd = desk.event(input, stamp);
            if matches!(cmd, Command::Startup(_)) {
                self.check = -1;
            }
            if dispatch(desk, host, cmd) {
                return false;
            }
        }
        true
    }
}
pub fn run(mut host: impl Native, mode: Mode, dir: PathBuf, system: Language) -> io::Result<()> {
    let integration =
        matches!(mode, Mode::Measure(_)) && std::env::var_os("GLANCE_TEST_PROFILE").is_some();
    let mut report_pending = integration;
    let demo_mode = matches!(mode, Mode::Smoke(_) | Mode::Demo(..) | Mode::Platforms(_));
    let smoke = matches!(mode, Mode::Smoke(_));
    let mut desk = Desk::new(dir.clone(), demo_mode, host.screens());
    // Only repair a previously enabled login item in a normal, primary
    // instance. Demos, tests and isolated profiles never edit login settings.
    if matches!(mode, Mode::Real)
        && desk.v.cfg.launch != Launch::Manual
        && std::env::var_os("ISLAND_CONFIG_DIR").is_none()
        && crate::infrastructure::platform::migrate_login(desk.v.cfg.launch).is_err()
    {
        desk.login_notice = Some(Msg::LaunchFailed);
    }
    desk.v.native_blur = host.native_blur();
    desk.set_system_language(system);
    if let Mode::Demo(_, Some(lang)) | Mode::Smoke(Some(lang)) | Mode::Platforms(Some(lang)) = mode
    {
        // Diagnostic modes always use a disposable profile.
        desk.exec(Action::Language(Some(lang)));
    }
    let mut snapshot = (!demo_mode).then(|| Snapshot::new(&dir));
    let watcher =
        (!demo_mode).then(|| Watch::with_profile(source::home(), Some(dir.clone()), host.wake()));
    if let Mode::Demo(n, _) = mode {
        desk.update(artificial(demo_in(n, desk.v.lang())), 0)
    }
    if matches!(mode, Mode::Platforms(_)) {
        desk.update(
            artificial(crate::features::progress::platform_demo(desk.v.lang())),
            0,
        )
    }
    let start = Instant::now();
    let mut env = Environment {
        current: system,
        check: -1,
        visible: false,
        codex: true,
        seen_app: false,
        received: demo_mode,
    };
    let mut metrics = Diagnostics::default();
    loop {
        let t = start.elapsed().as_millis() as Ms;
        if let Mode::Measure(seconds) = mode {
            if t >= seconds as Ms * 1000 || (integration && dir.join("finish").is_file()) {
                break;
            }
        }
        env.sync(&mut desk, &mut host, watcher.as_ref(), t, demo_mode);
        if let Some(event) = watcher.as_ref().and_then(Watch::take) {
            env.received = true;
            if let Some(s) = &mut snapshot {
                s.publish(&event.tasks)
            }
            desk.update(event, t);
            report_pending = integration;
        }
        if smoke && metrics.smoke_complete(&mut desk, &mut host, t) {
            break;
        }
        env.update_visibility(&mut desk, &mut host, t);
        let mut delay = if env.received { 1300 } else { 90 };
        if env.visible {
            if let Some(pixels) = desk.render(t) {
                host.checks(desk.v.cfg.pin, desk.v.cfg.locked);
                host.present(
                    desk.frame,
                    desk.layout.r * desk.screen.unit,
                    desk.screen,
                    desk.v.cfg.pin,
                    &pixels,
                );
                host.set_visible(true);
                if report_pending {
                    diagnostics::export_hooks(&desk, &dir)?;
                    report_pending = false;
                }
                metrics.frame(&desk, t, smoke);
            }
            delay = desk.delay(t);
        }
        if env.visible && desk.renderer.animating() {
            delay = 16u32
                .saturating_sub((start.elapsed().as_millis() as Ms - t).max(0) as u32)
                .max(1)
        }
        if smoke {
            delay = metrics.next_delay(delay, t);
        }
        if let Some(s) = &mut snapshot {
            delay = s.retry_delay(&desk.v.tasks, delay);
        }
        if !env.receive_events(&mut desk, &mut host, start, delay, mode, &mut metrics) {
            break;
        }
    }
    if desk.last_save.is_some() {
        desk.save()
    }
    metrics.report(mode, start, &desk, &host, env.seen_app)
}
