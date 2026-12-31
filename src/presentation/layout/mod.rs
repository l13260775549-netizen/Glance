//! Shared view state, hit testing and layout selection.
mod capsule;
mod list;
mod panels;
use crate::{
    features::progress::*,
    presentation::draw::*,
    shared::geometry::*,
    shared::i18n::{Language, Msg},
    shared::settings::{Config, Launch},
};
use image::RgbaImage;
use std::collections::HashMap;

#[derive(Debug, Default, PartialEq, Clone, Copy)]
pub enum Page {
    #[default]
    Mini,
    List,
    Settings,
    Avatar,
    Link,
}
#[derive(Debug, Default, PartialEq, Clone)]
pub enum Action {
    #[default]
    None,
    Avatar,
    ShowList,
    Close,
    Settings,
    Pin,
    Lock,
    Motion,
    GameMode,
    Position,
    Reset,
    Launch(Launch),
    Language(Option<Language>),
    Zoom,
    Glass,
    Pick,
    Paste,
    Restore,
    Apply,
    Cancel,
    Quit,
    Jump(String, String),
    Copy,
}
impl Action {
    pub fn from_menu(tag: isize) -> Option<Self> {
        Some(match tag {
            1 => Self::ShowList,
            2 => Self::Settings,
            3 => Self::Pin,
            4 => Self::Lock,
            5 => Self::Position,
            6 => Self::Avatar,
            7 => Self::Quit,
            8 => Self::GameMode,
            _ => return None,
        })
    }
}
#[derive(Clone, Debug)]
pub enum Kind {
    Face,
    PreviewFace,
    Wave,
    Tile(usize),
    Row(usize),
    Finish(usize),
    More(usize, usize, usize),
    Expand(bool),
    Close,
    Label(String, f32, bool, u32, i8),
    Rule,
    Button(&'static str, bool),
    Segment(&'static str, bool),
    Slider(f32),
    Switch(bool),
    Scroll(f32, f32),
}
#[derive(Clone, Debug)]
pub struct Element {
    pub b: Rect,
    pub kind: Kind,
    pub action: Action,
}
#[derive(Default, Debug)]
pub struct Layout {
    pub w: f32,
    pub h: f32,
    pub r: f32,
    pub scale: f32,
    pub font: f32,
    pub elements: Vec<Element>,
    pub visible: usize,
    pub offset: usize,
    pub list_len: usize,
    pub titles: Vec<Vec<String>>,
    pub ended: bool,
}
impl Layout {
    fn new(w: f32, h: f32, r: f32, scale: f32) -> Self {
        Self {
            w: w.round(),
            h: h.round(),
            r: r.min(h / 2.).min(w / 2.),
            scale,
            font: (scale * 13.).max(12.),
            ..Default::default()
        }
    }
    fn add(&mut self, b: Rect, kind: Kind, action: Action) {
        self.elements.push(Element { b, kind, action })
    }
    fn item(&mut self, b: Rect, kind: Kind) {
        self.add(b, kind, Action::None)
    }
    fn label(&mut self, b: Rect, s: &str, size: f32, bold: bool, c: u32, align: i8) {
        self.item(b, Kind::Label(s.into(), size, bold, c, align))
    }
    pub fn hit(&self, p: Point) -> Action {
        self.elements
            .iter()
            .rev()
            .find(|e| e.action != Action::None && e.b.contains(p))
            .map(|e| e.action.clone())
            .unwrap_or_default()
    }
    pub fn slider(&self, a: &Action) -> Option<Rect> {
        self.elements
            .iter()
            .find(|e| &e.action == a && matches!(e.kind, Kind::Slider(_)))
            .map(|e| e.b)
    }
}
#[derive(Default)]
pub struct View {
    pub cfg: Config,
    pub tasks: Vec<Task>,
    pub page: Page,
    pub hover: bool,
    pub hot: Action,
    pub scroll: usize,
    pub online: bool,
    pub avatar: Option<RgbaImage>,
    pub draft: Option<RgbaImage>,
    pub draft_reset: bool,
    pub note: Option<Msg>,
    pub system_language: Language,
    pub url: String,
    pub reduce_transparency: bool,
    pub native_blur: bool,
    pub appearance: Appearance,
    pub displayed: HashMap<String, f32>,
}
fn task_action(t: &Task, expanded: bool) -> Action {
    // Only Codex supplies a verified deep link. Hook tasks open the local
    // details list and remain read-only there.
    if t.provider().is_none() && is_id(&t.id) {
        Action::Jump(t.id.clone(), t.turn.clone())
    } else if expanded {
        Action::None
    } else {
        Action::ShowList
    }
}
impl View {
    pub fn lang(&self) -> Language {
        self.cfg.language.unwrap_or(self.system_language)
    }

    pub fn progress(&self, task: &Task) -> f32 {
        self.displayed
            .get(&task.key)
            .copied()
            .unwrap_or(task.percent as f32)
    }

    pub fn number(&self, task: &Task) -> u8 {
        let value = self.progress(task);
        if value < 100. {
            (value.round() as u8).min(99)
        } else {
            100
        }
    }

    pub fn progress_label(&self, task: &Task) -> String {
        if task.status_only() {
            task.status.label(self.lang()).to_owned()
        } else {
            format!("{}%", self.number(task))
        }
    }

    pub fn layout(&self, area: Rect) -> Layout {
        let maxw = area.w.max(160.);
        let maxh = area.h.max(120.);
        match self.page {
            Page::Settings => return self.settings(maxw, maxh),
            Page::Avatar => return self.profile(maxw, maxh),
            Page::Link => return self.link_panel(maxw),
            _ => {}
        }
        let s = (self.cfg.scale as f32 / 100.)
            .min(maxw / 206.)
            .min(maxh / 86.);
        let ended = self.tasks.iter().any(|t| t.status.ended());
        if self.tasks.is_empty() {
            self.idle(maxw, maxh, s)
        } else if self.page == Page::List {
            self.list(maxw, maxh, s, ended)
        } else if ended {
            self.reminder(maxw, maxh, s)
        } else {
            self.compact(maxw, maxh, s)
        }
    }
    fn more(&self, l: &mut Layout, visible: usize, b: Rect) {
        let hidden = &self.tasks[visible..];
        let red = hidden.iter().filter(|t| t.status.alert()).count();
        let amber = hidden.iter().filter(|t| t.status == Status::Wait).count();
        l.add(b, Kind::More(hidden.len(), red, amber), Action::ShowList);
    }
}
