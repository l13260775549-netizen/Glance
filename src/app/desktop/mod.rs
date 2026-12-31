//! Window controller, host contract, menu actions and persisted preferences.
mod diagnostics;
mod input;
mod render;
mod runtime;

pub use runtime::run;

use crate::{
    features::observer::Update,
    features::progress::*,
    infrastructure::storage::*,
    presentation::draw,
    presentation::layout::*,
    shared::geometry::*,
    shared::i18n::{Language, Msg, DEMO_TITLES},
    shared::settings::*,
};
use image::RgbaImage;
use std::{io, path::PathBuf};
use tiny_skia::Pixmap;

use crate::presentation::{Event, Native};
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
#[derive(Clone, Copy, Debug)]
pub enum Mode {
    Real,
    Measure(u64),
    Demo(usize, Option<Language>),
    Platforms(Option<Language>),
    Smoke(Option<Language>),
}

pub struct Desk {
    pub v: View,
    pub layout: Layout,
    pub frame: Rect,
    pub screen: Screen,
    screens: Vec<Screen>,
    input: input::Interaction,
    renderer: render::Renderer,
    dirty: bool,
    pub preferences: PathBuf,
    avatar_page: Page,
    login_notice: Option<Msg>,
    pub system_reduce: bool,
    preview: bool,
    last_save: Option<Ms>,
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
            input: Default::default(),
            renderer: Default::default(),
            dirty: true,
            preferences: dir,
            avatar_page: Page::Mini,
            login_notice: None,
            system_reduce: false,
            preview,
            last_save: None,
        };
        desk.set_screens(screens);
        desk
    }
    fn refresh_language(&mut self) {
        self.input.tip = None;
        self.input.hover_since = self.renderer.last_render();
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
        self.input.tip = None;
        let previous = std::mem::replace(&mut self.v.tasks, event.tasks);
        self.v.online = event.online;
        let reduced = self.v.cfg.reduce_motion || self.system_reduce;
        self.renderer.update(&mut self.v, &previous, reduced, ms);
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
        self.input.tip = None;
        self.input.hover_since = self.renderer.last_render();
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
