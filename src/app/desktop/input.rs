//! Pointer tracking, drag state and keyboard/menu dispatch.
use super::*;
#[derive(Clone)]
struct Press {
    at: Point,
    origin: Rect,
    action: Action,
    moved: bool,
    may_drag: bool,
    unit: f32,
}

#[derive(Default)]
pub(super) struct Interaction {
    press: Option<Press>,
    pub(super) hover_since: Ms,
    pub(super) tip: Option<String>,
}
impl Interaction {
    pub(super) fn pressed(&self) -> bool {
        self.press.is_some()
    }
    pub(super) fn dragging(&self) -> bool {
        self.press.as_ref().is_some_and(|p| p.moved && p.may_drag)
    }
}
impl Desk {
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
            Action::GameMode => self.v.cfg.game_mode = !self.v.cfg.game_mode,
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
        let local = self.point(p);
        if let Some(press) = &mut self.input.press {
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
            self.input.hover_since = ms;
            self.input.tip = None;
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
                let a = if self.renderer.fraction(ms) < 0.35 {
                    Action::None
                } else {
                    self.layout.hit(at)
                };
                if matches!(a, Action::Zoom | Action::Glass) {
                    self.set_slider(&a, at)
                }
                self.input.press = Some(Press {
                    at: p,
                    origin: self.frame,
                    action: a,
                    moved: false,
                    unit: self.screen.unit,
                    may_drag: matches!(self.v.page, Page::Mini | Page::List),
                });
                self.input.tip = None;
            }
            Event::Up(p) => {
                if let Some(saved) = self.input.press.take() {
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
                self.input.press = None;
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
                if self.v.page != Page::Mini && self.input.press.is_none() {
                    self.page(Page::Mini)
                }
            }
            Event::Escape => {
                self.input.press = None;
                self.page(if self.v.page == Page::Avatar {
                    self.avatar_page
                } else {
                    Page::Mini
                })
            }
            Event::Focus(f) => {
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
}
