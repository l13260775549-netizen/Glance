use crate::{
    config::*,
    draw,
    geometry::*,
    i18n::{Language, Msg, DEMO_TITLES},
    layout::*,
    mcp::Snapshot,
    model::*,
    paint, source,
    watch::{Update, Watch},
};
use image::RgbaImage;
use std::{collections::HashMap, io, path::PathBuf, time::Instant};
use tiny_skia::Pixmap;

#[derive(Debug, Clone)]
pub enum Event {
    Move(Point),
    Down(Point),
    Up(Point),
    Menu,
    Wheel(f32, bool),
    Exec(Action),
    Drop(PathBuf),
    Escape,
    Outside,
    Display,
    Focus(bool),
    Paste,
    End,
}
pub trait Native {
    fn set_language(&mut self, lang: Language);
    fn screens(&self) -> Vec<Screen>;
    fn accessibility(&self) -> (bool, bool);
    fn native_blur(&self) -> bool;
    fn appearance(&mut self) -> draw::Appearance;
    fn wake(&self) -> Box<dyn Fn() + Send>;
    fn running(&self) -> bool;
    fn set_visible(&mut self, show: bool);
    fn present(&mut self, frame: Rect, radius: f32, screen: Screen, pin: bool, pixels: &Pixmap);
    fn events(&mut self, ms: u32, panel_open: bool, track: bool) -> Vec<Event>;
    fn pick(&mut self) -> Option<PathBuf>;
    fn paste(&mut self) -> Result<RgbaImage, Msg>;
    fn copy(&mut self, s: &str) -> bool;
    fn follow_link(&mut self, url: &str) -> bool;
    fn startup(&mut self, mode: Launch) -> io::Result<()>;
    fn verify(&mut self, index: usize) -> bool;
    fn association(&self) -> bool;
    fn holds_input_focus(&self) -> bool;
    fn checks(&mut self, _pin: bool, _locked: bool) {}
    fn material(&self) -> &'static str;
}
#[derive(Clone)]
struct Press {
    at: Point,
    origin: Rect,
    action: Action,
    moved: bool,
    may_drag: bool,
    unit: f32,
}
#[derive(Debug, PartialEq)]
pub enum Command {
    None,
    Open(String),
    Clip(String),
    Choose,
    Paste,
    Exit,
    Startup(Launch),
}
// Display interpolation is deliberately separate from the ledger and MCP.
// One task receiving a new event must not finish a sibling's animation.
const RESUME_GAP: Ms = 1_300;
// Leave time for the final 100% frame before the completion reminder expires.
const FINISH_DEADLINE: Ms = HOLD - 660;
struct Transition {
    from: f32,
    to: f32,
    start: Ms,
    span: Ms,
    finishing: bool,
}

impl Transition {
    fn value(&self, at: Ms, last_frame: Ms, last: f32) -> Option<f32> {
        let age = at.saturating_sub(self.start).max(0);
        let f = (age as f32 / self.span as f32).min(1.);
        let eased = if self.finishing {
            f * f * (3. - 2. * f)
        } else {
            1. - (1. - f).powi(3)
        };
        let target = self.from + (self.to - self.from) * eased;
        let gap = at.saturating_sub(last_frame.max(self.start));
        if self.finishing && gap < RESUME_GAP && age < FINISH_DEADLINE {
            // Several slow frames are different from one long suspension.
            // As the reminder approaches its deadline, allow larger steps.
            let distance = self.to - self.from;
            let catch_up =
                ((age - RESUME_GAP) as f32 / (FINISH_DEADLINE - RESUME_GAP) as f32).clamp(0., 1.);
            let limit = (last + (distance / 8.).max(1.)).max(self.from + distance * catch_up);
            if target > limit + 0.001 {
                return Some(limit);
            }
        }
        (f < 1.).then_some(target.max(last))
    }
}

pub struct Desk {
    pub v: View,
    pub layout: Layout,
    pub frame: Rect,
    pub screen: Screen,
    screens: Vec<Screen>,
    motion: Motion,
    dirty: bool,
    press: Option<Press>,
    pub preferences: PathBuf,
    avatar_page: Page,
    login_notice: Option<Msg>,
    pub system_reduce: bool,
    pointer: Option<Point>,
    focus: bool,
    hover_since: Ms,
    tip: Option<String>,
    tip_anchor: Option<(f32, bool)>,
    preview: bool,
    last_save: Option<Ms>,
    transitions: HashMap<String, Transition>,
    animating: bool,
    text: draw::Text,
    layers: paint::Layers,
    last_render: Ms,
}
impl Desk {
    pub fn new(dir: PathBuf, preview: bool, screens: Vec<Screen>) -> Self {
        let cfg = Config::load(&dir);
        let avatar = read_avatar(&dir.join("avatar.png")).ok();
        let mut desk = Self {
            v: View {
                cfg,
                avatar,
                ..Default::default()
            },
            layout: Layout::default(),
            frame: Rect::default(),
            screen: Screen::default(),
            screens: vec![],
            motion: Default::default(),
            dirty: true,
            press: None,
            preferences: dir,
            avatar_page: Page::Mini,
            login_notice: None,
            system_reduce: false,
            pointer: None,
            focus: false,
            hover_since: 0,
            tip: None,
            tip_anchor: None,
            preview,
            last_save: None,
            transitions: HashMap::new(),
            animating: false,
            text: Default::default(),
            layers: Default::default(),
            last_render: 0,
        };
        desk.set_screens(screens);
        desk
    }
    fn refresh_language(&mut self) {
        self.tip = None;
        self.hover_since = self.last_render;
        if self.preview {
            let lang = self.v.lang();
            for (i, task) in self.v.tasks.iter_mut().enumerate() {
                if task.provider().is_some() {
                    continue;
                }
                task.title = lang.text(DEMO_TITLES[i % DEMO_TITLES.len()]).into();
            }
        }
        self.dirty = true;
    }
    pub fn set_system_language(&mut self, lang: Language) {
        if lang != self.v.system_language {
            self.v.system_language = lang;
            if self.v.cfg.language.is_none() {
                self.refresh_language();
            }
        }
    }
    pub fn set_screens(&mut self, screens: Vec<Screen>) {
        if screens.is_empty() {
            return;
        }
        let mut pos = self.v.cfg.pos;
        let screen = screens
            .iter()
            .copied()
            .find(|s| s.id == pos.screen)
            .unwrap_or(screens[0]);
        if pos.edge == Edge::Free {
            pos.vertical = screen.area.h > screen.area.w
        }
        pos.screen = screen.id;
        self.v.cfg.pos = pos;
        if self.screen != screen {
            self.dirty = true
        }
        self.screens = screens;
        self.screen = screen;
    }
    pub fn update(&mut self, event: Update, ms: Ms) {
        self.tip = None;
        let previous = std::mem::replace(&mut self.v.tasks, event.tasks);
        self.v.online = event.online;
        let reduced = self.v.cfg.reduce_motion || self.system_reduce;
        let mut transitions = std::mem::take(&mut self.transitions);
        let shown = std::mem::take(&mut self.v.displayed);
        for t in &self.v.tasks {
            if t.provider().is_some()
                || reduced
                || !event.online
                || !matches!(t.status, Status::Run | Status::Done)
            {
                continue;
            }
            let Some(old) = previous.iter().find(|p| p.id == t.id && p.turn == t.turn) else {
                // Attach to an already running job at its observed position.
                continue;
            };
            let from = shown.get(&old.key).copied().unwrap_or(old.percent as f32);
            let to = t.percent as f32;
            let change = if t.percent > old.percent {
                let distance = (to - from).max(0.) as Ms;
                let finishing = t.status == Status::Done || (t.answering && t.percent == 98);
                let span = if finishing {
                    460 + (distance * 4).min(300)
                } else {
                    120 + (distance * 7).min(360)
                };
                Transition {
                    from,
                    to,
                    start: ms,
                    span,
                    finishing,
                }
            } else if let Some(running) = transitions.remove(&old.key).filter(|v| v.to == to) {
                running
            } else {
                continue;
            };
            self.v.displayed.insert(t.key.clone(), from);
            self.transitions.insert(t.key.clone(), change);
        }
        if self.v.tasks.is_empty() && self.v.page == Page::List {
            self.page(Page::Mini)
        }
        self.dirty = true;
    }
    pub fn page(&mut self, page: Page) {
        if page == Page::Avatar && self.v.page != Page::Avatar {
            self.avatar_page = self.v.page
        }
        if page != Page::Avatar {
            self.v.draft = None;
            self.v.draft_reset = false
        }
        self.v.page = page;
        self.v.scroll = 0;
        self.v.hot = Action::None;
        // An upgrade must never open settings on its own or interrupt a task.
        self.v.note = if page == Page::Settings {
            self.login_notice.take()
        } else {
            None
        };
        self.tip = None;
        self.hover_since = self.last_render;
        self.dirty = true;
    }
    pub fn avatar(&mut self, result: Result<RgbaImage, Msg>) {
        self.page(Page::Avatar);
        match result {
            Ok(img) => {
                self.v.draft = Some(img);
                self.v.draft_reset = false
            }
            Err(e) => self.v.note = Some(e),
        }
        self.dirty = true;
    }
    fn save(&mut self) {
        if self.v.cfg.save(&self.preferences).is_err() {
            self.v.note = Some(Msg::SettingsFailed)
        }
        self.last_save = None;
    }
    fn set_slider(&mut self, action: &Action, p: Point) {
        if let Some(b) = self.layout.slider(action) {
            let x = ((p.x - b.x - 7.) / (b.w - 14.)).clamp(0., 1.);
            if action == &Action::Zoom {
                self.v.cfg.scale = (60. + x * 140.).round() as u16
            } else {
                self.v.cfg.transparency = (100. * x).round() as u8
            }
            self.dirty = true
        }
    }
    fn point(&self, global: Point) -> Point {
        Point::new(
            (global.x - self.frame.cx()) / self.screen.unit + self.layout.w / 2.,
            (global.y - self.frame.cy()) / self.screen.unit + self.layout.h / 2.,
        )
    }
    pub fn exec(&mut self, a: Action) -> Command {
        let mut command = Command::None;
        self.v.note = None;
        let before = self.v.cfg.clone();
        match a {
            Action::Settings => self.page(Page::Settings),
            Action::ShowList => self.page(Page::List),
            Action::Close => self.page(Page::Mini),
            Action::Avatar => self.page(Page::Avatar),
            Action::Pick => command = Command::Choose,
            Action::Paste => command = Command::Paste,
            Action::Cancel => self.page(self.avatar_page),
            Action::Restore => {
                self.v.draft = None;
                self.v.draft_reset = true
            }
            Action::Apply => {
                if self.v.draft_reset || self.v.draft.is_some() {
                    if save_avatar(&self.preferences, self.v.draft.as_ref()).is_err() {
                        self.v.note = Some(Msg::AvatarFailed);
                        self.dirty = true;
                        return command;
                    }
                    self.v.avatar = self.v.draft.take()
                }
                self.page(self.avatar_page)
            }
            Action::Pin => self.v.cfg.pin = !self.v.cfg.pin,
            Action::Lock => self.v.cfg.locked = !self.v.cfg.locked,
            Action::Motion => self.v.cfg.reduce_motion = !self.v.cfg.reduce_motion,
            Action::Reset => {
                self.v.cfg.transparency = 20;
                self.v.cfg.scale = 100;
            }
            Action::Position => {
                self.v.cfg.pos = Position::default();
                self.set_screens(self.screens.clone())
            }
            Action::Launch(mode) => command = Command::Startup(mode),
            Action::Language(choice) => {
                self.v.cfg.language = choice;
                self.refresh_language();
            }
            Action::Quit => command = Command::Exit,
            Action::Jump(id, turn) => {
                if !self.preview && self.v.tasks.iter().any(|t| t.id == id && t.turn == turn) {
                    if let Some(url) = link(&id) {
                        self.page(Page::Mini);
                        command = Command::Open(url)
                    }
                }
            }
            Action::Copy if !self.v.url.is_empty() => command = Command::Clip(self.v.url.clone()),
            _ => {}
        }
        if before != self.v.cfg {
            self.save()
        }
        self.dirty = true;
        command
    }
    fn moving(&mut self, p: Point, ms: Ms) {
        self.pointer = Some(p);
        let local = self.point(p);
        if let Some(press) = &mut self.press {
            let d = press.at.distance(p) / press.unit;
            if d > 5. {
                press.moved = true
            }
            let saved = press.clone();
            if matches!(saved.action, Action::Zoom | Action::Glass) {
                self.set_slider(&saved.action, local);
                return;
            }
            if saved.moved && saved.may_drag && !self.v.cfg.locked {
                let scr = self
                    .screens
                    .iter()
                    .copied()
                    .find(|s| s.area.contains(p))
                    .unwrap_or(self.screen);
                let center = Point::new(
                    saved.origin.cx() + p.x - saved.at.x,
                    saved.origin.cy() + p.y - saved.at.y,
                );
                self.screen = scr;
                self.v.cfg.pos = scr.dock(
                    center,
                    self.v.cfg.pos,
                    saved.origin.w / saved.unit,
                    saved.origin.h / saved.unit,
                );
                self.dirty = true;
            }
            return;
        }
        let inside = self.frame.round_hit(p, self.layout.r * self.screen.unit);
        let hot = if inside {
            self.layout.hit(local)
        } else {
            Action::None
        };
        if self.v.hot != hot {
            self.v.hot = hot;
            self.hover_since = ms;
            self.tip = None;
            self.dirty = true
        }
        if self.v.hover != inside {
            self.v.hover = inside;
            self.dirty = true
        }
    }
    pub fn event(&mut self, input: Event, ms: Ms) -> Command {
        match input {
            Event::Exec(action) => return self.exec(action),
            Event::Move(p) => self.moving(p, ms),
            Event::Down(p) => {
                if !self.frame.round_hit(p, self.layout.r * self.screen.unit) {
                    return Command::None;
                }
                let at = self.point(p);
                let a = if self.motion.fraction(ms) < 0.35 {
                    Action::None
                } else {
                    self.layout.hit(at)
                };
                if matches!(a, Action::Zoom | Action::Glass) {
                    self.set_slider(&a, at)
                }
                self.press = Some(Press {
                    at: p,
                    origin: self.frame,
                    action: a,
                    moved: false,
                    unit: self.screen.unit,
                    may_drag: matches!(self.v.page, Page::Mini | Page::List),
                });
                self.tip = None;
            }
            Event::Up(p) => {
                if let Some(saved) = self.press.take() {
                    let local = self.point(p);
                    if matches!(saved.action, Action::Zoom | Action::Glass) {
                        self.set_slider(&saved.action, local);
                        self.save()
                    } else if saved.moved || p.distance(saved.at) > 5. * saved.unit {
                        if saved.may_drag && !self.v.cfg.locked {
                            self.save()
                        }
                    } else if self.layout.hit(local) == saved.action {
                        return self.exec(saved.action);
                    }
                }
            }
            Event::Menu => {
                self.press = None;
                self.page(if self.v.page == Page::Settings {
                    Page::Mini
                } else {
                    Page::Settings
                })
            }
            Event::Wheel(delta, alt) => {
                if alt {
                    self.v.cfg.scale = (self.v.cfg.scale as i32
                        + delta.round().clamp(-10., 10.) as i32)
                        .clamp(60, 200) as u16;
                    self.last_save = Some(ms + 250)
                } else if self.layout.list_len > self.layout.visible {
                    self.v.scroll = (self.layout.offset as i32 - delta.signum() as i32)
                        .clamp(0, (self.layout.list_len - self.layout.visible) as i32)
                        as usize
                }
                self.dirty = true
            }
            Event::Drop(path) => self.avatar(read_avatar(&path)),
            Event::Paste => {
                if self.v.page == Page::Avatar {
                    return Command::Paste;
                }
            }
            Event::Outside => {
                if self.v.page != Page::Mini && self.press.is_none() {
                    self.page(Page::Mini)
                }
            }
            Event::Escape => {
                self.press = None;
                self.page(if self.v.page == Page::Avatar {
                    self.avatar_page
                } else {
                    Page::Mini
                })
            }
            Event::Focus(f) => {
                self.focus = f;
                if self.v.tasks.is_empty() {
                    self.v.hover = f;
                    self.dirty = true
                }
            }
            Event::Display => self.dirty = true,
            Event::End => return Command::Exit,
        }
        Command::None
    }
    pub fn render(&mut self, t: Ms) -> Option<Pixmap> {
        if self.last_save.is_some_and(|a| t >= a) {
            self.save()
        }
        if self.v.page == Page::Mini
            && self.tip.is_none()
            && t - self.hover_since >= 550
            && self.press.is_none()
        {
            if let Action::Jump(_, ref turn) = self.v.hot {
                if let Some(task) = self
                    .v
                    .tasks
                    .iter()
                    .find(|task| &task.turn == turn && !task.status.ended())
                {
                    self.tip = Some(if self.layout.w < 290. {
                        task.reason(self.v.lang())
                    } else {
                        format!(
                            "{}  ·  {}",
                            task.display_title(self.v.lang()),
                            task.reason(self.v.lang())
                        )
                    });
                    self.dirty = true;
                }
            }
        }
        if !self.dirty && !self.animating {
            return None;
        }
        let invalid = self.dirty || !self.v.displayed.is_empty();
        let last_frame = std::mem::replace(&mut self.last_render, t);
        let reduced = self.v.cfg.reduce_motion || self.system_reduce;
        if self.dirty || self.layout.elements.is_empty() {
            self.layout = self.v.layout(self.screen.logical());
            self.tip_anchor = None;
            let l = &mut self.layout;
            if let Some(tip) = self
                .tip
                .as_ref()
                .filter(|_| self.v.page == Page::Mini && !l.ended && !self.v.tasks.is_empty())
            {
                if l.h + 28. <= self.screen.logical().h && l.w > 130. {
                    // Grow away from the pointer. In particular a bottom-docked
                    // row must remain directly under the original click target.
                    let base = self.screen.frame(self.v.cfg.pos, l.w, l.h);
                    let above = base.bottom() + 34. * self.screen.unit > self.screen.area.bottom();
                    self.tip_anchor = Some((l.h, above));
                    let y = if above {
                        for el in &mut l.elements {
                            el.b.y += 26.;
                        }
                        7.
                    } else {
                        l.h - 1.
                    };
                    l.h += 26.;
                    l.elements.push(Element {
                        b: rect(17., y, l.w - 34., 20.),
                        kind: Kind::Label(
                            tip.clone(),
                            12.,
                            false,
                            self.v.appearance.palette().secondary,
                            draw::MID,
                        ),
                        action: Action::None,
                    });
                }
            }
        }
        let l = &mut self.layout;
        self.transitions.retain(|key, change| {
            let Some(value) = self.v.displayed.get_mut(key) else {
                return false;
            };
            if let Some(n) = change.value(t, last_frame, *value).filter(|_| !reduced) {
                *value = n;
                true
            } else {
                self.v.displayed.remove(key);
                false
            }
        });
        let drag = self.press.as_ref().is_some_and(|p| p.moved && p.may_drag);
        self.motion.target(l.w, l.h, t, l.ended, reduced, drag);
        let (w, h) = self.motion.current(t);
        self.frame = self.screen.frame(self.v.cfg.pos, w, h);
        if let Some((base_h, above)) = self.tip_anchor {
            let base = self.screen.frame(self.v.cfg.pos, w, base_h);
            let area = self.screen.area.inset(8. * self.screen.unit);
            self.frame.y = if above {
                base.bottom() - self.frame.h
            } else {
                base.y
            }
            .clamp(area.y, (area.bottom() - self.frame.h).max(area.y))
            .round();
        }
        self.dirty = false;
        self.animating = self.motion.active(t) || !self.v.displayed.is_empty();
        Some(self.layers.compose(
            &self.v,
            l,
            &mut self.text,
            paint::Frame {
                size: (
                    self.frame.w / self.screen.unit,
                    self.frame.h / self.screen.unit,
                ),
                density: self.screen.pixels,
                fraction: self.motion.fraction(t),
                invalid,
            },
        ))
    }
    fn delay(&self, at: Ms) -> u32 {
        if self.animating {
            return 15;
        }
        if self.press.is_some() || self.v.page != Page::Mini {
            return 50;
        }
        if self.v.hover || self.last_save.is_some() {
            return 100;
        }
        if !self.v.online && at < 3000 {
            return 200;
        }
        1500
    }
}

#[derive(Clone, Copy, Debug)]
pub enum Mode {
    Real,
    Measure(u64),
    Demo(usize, Option<Language>),
    Platforms(Option<Language>),
    Smoke(Option<Language>),
}
fn artificial(tasks: Vec<Task>) -> Update {
    Update {
        tasks,
        online: true,
        adapter: "test",
    }
}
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
        && crate::platform::migrate_login(desk.v.cfg.launch).is_err()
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
    let mut current = system;
    let mut snapshot = (!demo_mode).then(|| Snapshot::new(&dir));
    let watcher =
        (!demo_mode).then(|| Watch::with_profile(source::home(), Some(dir.clone()), host.wake()));
    if let Mode::Demo(n, _) = mode {
        desk.update(artificial(demo_in(n, desk.v.lang())), 0)
    }
    if matches!(mode, Mode::Platforms(_)) {
        desk.update(
            artificial(crate::diagnostic::platform_demo(desk.v.lang())),
            0,
        )
    }
    let start = Instant::now();
    let mut check = -1;
    let mut visible = false;
    let mut codex = true;
    let mut seen_app = false;
    let mut received = demo_mode;
    let mut step = 0;
    let mut frames = 0;
    let mut due = 0;
    let mut success = 0;
    let mut passive_focus_samples = 0usize;
    let mut passive_focus_hits = 0usize;
    let mut finish_start = 0;
    let mut finish_frames = Vec::<(Ms, u8)>::new();
    let mut live = true;
    while live {
        let t = start.elapsed().as_millis() as Ms;
        if let Mode::Measure(seconds) = mode {
            if t >= seconds as Ms * 1000 || (integration && dir.join("finish").is_file()) {
                break;
            }
        }
        if t >= check {
            desk.set_screens(host.screens());
            if desk.v.page == Page::Settings || check < 0 {
                desk.set_system_language(crate::platform::system_language());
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
            seen_app |= present;
            // A CLI installed by another manager may lack a GUI registration. Never
            // suppress its data unless a known desktop was observed shutting down.
            if let Some(w) = &watcher {
                w.set_online(present || (!seen_app && desk.v.cfg.launch != Launch::Follow))
            }
            codex = present;
            check = t + 1600;
        }
        if current != desk.v.lang() {
            current = desk.v.lang();
            host.set_language(current);
        }
        if let Some(event) = watcher.as_ref().and_then(Watch::take) {
            received = true;
            if let Some(s) = &mut snapshot {
                s.publish(&event.tasks)
            }
            desk.update(event, t);
            report_pending = integration;
        }
        // On a slow desktop keep observing the actual finish until the frame
        // with 100% is submitted. An absent or stuck finish still fails.
        if smoke
            && step == 11
            && t >= due
            && t - finish_start <= FINISH_DEADLINE + RESUME_GAP
            && !desk.v.displayed.is_empty()
        {
            due = t + 16;
        }
        if smoke && t >= due {
            if step > 0 && host.verify(step) {
                success += 1
            }
            if step == 12 {
                break;
            }
            if step == 9 {
                finish_start = t;
            }
            smoke_step(&mut desk, step, t);
            step += 1;
            due = t + if step == 11 { 900 } else { 520 };
        }
        let show = (received || t >= 180)
            && (codex
                || desk.v.tasks.iter().any(|t| t.provider().is_some())
                || desk.v.page != Page::Mini
                || desk.v.cfg.launch != Launch::Follow);
        if show != visible {
            visible = show;
            desk.dirty = true;
            if !show {
                host.set_visible(false)
            }
        }
        let mut delay = if received { 1300 } else { 90 };
        if visible {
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
                    atomic(&dir.join("hook-state.json"), &serde_json::to_vec(&rows)?)?;
                    report_pending = false;
                }
                if smoke && (10..=11).contains(&step) {
                    // Test data only. Observe the number painted in this specific
                    // native frame, never an inferred value from the target.
                    let number = desk.v.number(&desk.v.tasks[0]);
                    if finish_frames.last().is_none_or(|p| p.1 != number) {
                        finish_frames.push((t - finish_start, number));
                    }
                }
                frames += 1;
            }
            delay = desk.delay(t);
        }
        if visible && desk.animating {
            delay = 16u32
                .saturating_sub((start.elapsed().as_millis() as Ms - t).max(0) as u32)
                .max(1)
        }
        if smoke {
            delay = delay.min((due - t).max(1) as u32)
        }
        if let Some(s) = &mut snapshot {
            delay = s.retry_delay(&desk.v.tasks, delay);
        }
        let events = host.events(
            delay,
            desk.v.page != Page::Mini,
            desk.v.hover || desk.press.is_some(),
        );
        // Diagnostics inspect our own window only, never keystrokes or the
        // identity of the application being used in the foreground.
        if (smoke || matches!(mode, Mode::Measure(_))) && visible && desk.v.page == Page::Mini {
            passive_focus_samples += 1;
            passive_focus_hits += usize::from(host.holds_input_focus());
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
                check = -1;
            }
            let cmd = desk.event(input, stamp);
            if matches!(cmd, Command::Startup(_)) {
                check = -1;
            }
            if dispatch(&mut desk, &mut host, cmd) {
                live = false;
                break;
            }
        }
    }
    if desk.last_save.is_some() {
        desk.save()
    }
    if matches!(mode, Mode::Measure(_)) {
        let data = serde_json::json!({"elapsed_ms":start.elapsed().as_millis(),"frames":frames,
            "live_tasks":desk.v.tasks.len(),"online":desk.v.online,"app_detected":seen_app,
            "registered":host.association(),"focus_samples":passive_focus_samples,"focus_hits":passive_focus_hits});
        println!("{data}");
        if let Some(path) = std::env::var_os("ISLAND_MEASURE_REPORT") {
            std::fs::write(path, data.to_string())?
        }
    }
    if smoke {
        let reduced = desk.system_reduce || desk.v.cfg.reduce_motion;
        let report = serde_json::json!({"lang":desk.v.lang().code(),"native_surfaces":success,"expected":12,"frames":frames,
            "finish_frames":finish_frames, "reduced_motion":reduced,
            "cjk":desk.text.has_cjk(),"native_blur":host.native_blur(),"material":host.material(),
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

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn login_migration_error_waits_for_settings_and_appears_once() {
        let temp = tempfile::tempdir().unwrap();
        let mut desk = Desk::new(temp.path().to_owned(), false, vec![Screen::default()]);
        desk.login_notice = Some(Msg::LaunchFailed);
        desk.page(Page::Mini);
        assert_eq!(desk.v.note, None);
        desk.page(Page::Settings);
        assert_eq!(desk.v.note, Some(Msg::LaunchFailed));
        desk.page(Page::Mini);
        desk.page(Page::Settings);
        assert_eq!(desk.v.note, None);
    }
}
