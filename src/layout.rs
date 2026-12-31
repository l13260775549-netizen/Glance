use crate::{
    config::{Config, Launch},
    draw::*,
    geometry::*,
    i18n::{Language, Msg},
    model::*,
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
        let side = self.cfg.pos.vertical;
        let n = self.tasks.len();
        let ended = self.tasks.iter().any(|t| t.status.ended());
        if n == 0 {
            let open = self.hover || self.page == Page::List || !self.online;
            let face = if open {
                (s * 31.).max(23.)
            } else {
                (s * 24.).max(19.)
            };
            let h = (if open { 54. * s } else { 40. * s }).max(face + 10.);
            let w = if open {
                (s * 222.).max(187.)
            } else {
                (s * 162.).max(102.)
            }
            .min(maxw);
            if side && !open {
                let mut l = Layout::new(h, (s * 118.).max(89.).min(maxh), h / 2., s);
                l.add(
                    rect((l.w - face) / 2., (h - face) / 2., face, face),
                    Kind::Face,
                    Action::Avatar,
                );
                l.item(rect(0., l.h - h, h, h), Kind::Wave);
                return l;
            }
            let mut l = Layout::new(w, h, h / 2., s);
            let x = (h - face) / 2. + s * 1.5;
            l.add(
                rect(x, (h - face) / 2., face, face),
                Kind::Face,
                Action::Avatar,
            );
            let wave = (s * 49.).max(31.);
            l.item(rect(w - wave - 3. * s, 0., wave, h), Kind::Wave);
            if open {
                l.label(
                    rect(x + face + s * 4., 0., w - wave - x - face - s * 8., h),
                    if self.online {
                        self.lang().text(Msg::Idle)
                    } else {
                        self.lang().text(Msg::Sync)
                    },
                    l.font,
                    true,
                    if self.online {
                        self.appearance.palette().ink
                    } else {
                        self.appearance.palette().secondary
                    },
                    MID,
                )
            }
            return l;
        }
        if self.page == Page::List {
            return self.list(maxw, maxh, s, ended);
        }
        if ended {
            return self.reminder(maxw, maxh, s);
        }
        let h = (s * 58.).max(43.);
        let face = (s * 34.).max(22.);
        let tile = (s * 156.).max(122.);
        let arrow = (s * 37.).max(26.);
        let first = (h + 6. * s).max(face + 14.);
        let row = (s * 48.).max(37.);
        let mut visible = n.min(3);
        if side && maxh >= first + row + arrow + if n > 1 { 42. } else { 0. } {
            let top = first - 3. * s;
            let bottom = arrow;
            let more = (s * 38.).max(32.);
            while visible > 1
                && top + row * visible as f32 + bottom + if visible < n { more } else { 0. } > maxh
            {
                visible -= 1
            }
            let w = (s * 182.).max(146.).min(maxw);
            let h = (top + row * visible as f32 + bottom + if visible < n { more } else { 0. })
                .min(maxh);
            let mut l = Layout::new(w, h, 32. * s, s);
            l.visible = visible;
            l.add(
                rect((w - face) / 2., (top - face) / 2., face, face),
                Kind::Face,
                Action::Avatar,
            );
            for (i, t) in self.tasks[..visible].iter().enumerate() {
                let y = top + i as f32 * row;
                l.add(
                    rect(4. * s, y, w - 8. * s, row),
                    Kind::Tile(i),
                    task_action(t, false),
                );
                if i > 0 {
                    l.item(rect(15. * s, y, w - 30. * s, 0.75), Kind::Rule)
                }
            }
            if visible < n {
                self.more(
                    &mut l,
                    visible,
                    rect(5. * s, top + visible as f32 * row, w - 10. * s, more),
                )
            }
            l.add(
                rect(0., l.h - bottom, w, bottom),
                Kind::Expand(false),
                Action::ShowList,
            );
            return l;
        }
        let more = (s * 55.).max(43.);
        while visible > 1
            && first + tile * visible as f32 + arrow + if n > visible { more } else { 0. } > maxw
        {
            visible -= 1
        }
        let item_w = if n == 1 { (s * 193.).max(127.) } else { tile };
        let extra = if visible < n { more } else { 0. };
        let mut w = (first + item_w * visible as f32 + extra + arrow).min(maxw);
        let mut leading = first;
        let mut end = arrow;
        if w - leading - end - extra < 107. && n > 1 {
            end = 0.
        }
        if w - leading - end - extra < 98. {
            leading = (w - 98. - end - extra).max(0.);
        }
        if leading < face + 4. {
            leading = 0.;
            w = w.min(item_w * visible as f32 + extra + end)
        }
        let cell = (w - leading - end - extra) / visible as f32;
        let mut l = Layout::new(w, h, h / 2., s);
        l.visible = visible;
        if leading > 0. {
            l.add(
                rect((leading - face) / 2., (h - face) / 2., face, face),
                Kind::Face,
                Action::Avatar,
            )
        }
        for (i, t) in self.tasks[..visible].iter().enumerate() {
            let x = leading + i as f32 * cell;
            l.add(rect(x, 0., cell, h), Kind::Tile(i), task_action(t, false));
            if i > 0 {
                l.item(rect(x, h * 0.265, 0.8, h * 0.47), Kind::Rule)
            }
        }
        if visible < n {
            self.more(&mut l, visible, rect(w - end - extra, 0., extra, h))
        }
        if end > 0. {
            l.add(
                rect(w - end, 0., end, h),
                Kind::Expand(false),
                Action::ShowList,
            )
        }
        l
    }
    fn more(&self, l: &mut Layout, visible: usize, b: Rect) {
        let hidden = &self.tasks[visible..];
        let red = hidden.iter().filter(|t| t.status.alert()).count();
        let amber = hidden.iter().filter(|t| t.status == Status::Wait).count();
        l.add(b, Kind::More(hidden.len(), red, amber), Action::ShowList);
    }
    // A completion should never open a full-height list on its own. A single
    // banner is followed by up to three short rows, with overflow behind +N.
    fn reminder(&self, maxw: f32, maxh: f32, scale: f32) -> Layout {
        let lead = self
            .tasks
            .iter()
            .enumerate()
            .filter(|(_, task)| task.status.ended())
            .max_by_key(|(_, task)| task.ended_at)
            .expect("reminder requires a terminal task")
            .0;
        let others: Vec<_> = (0..self.tasks.len()).filter(|i| *i != lead).collect();
        let single = others.is_empty();
        let s = scale
            .min(maxw / 266.)
            .min(maxh / if single { 90. } else { 148. });
        let w = (354. * s).max(if single { 259. } else { 288. }).min(maxw);
        let banner = (84. * s).max(62.);
        let row = (48. * s).max(40.);
        let pad = (10. * s).max(7.);
        let foot = if single { 0. } else { pad };
        let cols = if w >= 276. { 2 } else { 1 };
        let rows = (((maxh - banner - foot) / row).floor() as usize)
            .clamp(1, 3)
            .min(others.len().div_ceil(cols));
        let slots = rows * cols;
        let overflow = others.len() > slots;
        let visible = if overflow { slots - 1 } else { others.len() };
        let h = banner + row * rows as f32 + foot;
        let mut l = Layout::new(w, h, if single { h / 2. } else { (s * 32.).max(19.) }, s);
        l.ended = true;
        l.visible = visible + 1;
        l.add(
            rect(0., 0., w, banner),
            Kind::Finish(lead),
            task_action(&self.tasks[lead], false),
        );
        let face = (47. * s).max(32.);
        let start = (banner - face) * 0.5;
        l.add(rect(start, start, face, face), Kind::Face, Action::Avatar);
        for r in 0..rows {
            let y = banner + r as f32 * row;
            l.item(rect(1.8 * pad, y, w - 3.6 * pad, 0.75), Kind::Rule);
            let count = cols.min(others.len() - r * cols);
            let cell = (w - 2. * pad) / count as f32;
            for j in 0..count {
                let index = r * cols + j;
                let b = rect(pad + j as f32 * cell, y, cell, row);
                if j > 0 {
                    l.item(rect(b.x, y + row * 0.24, 0.75, row * 0.52), Kind::Rule)
                }
                if index < visible {
                    let id = others[index];
                    l.add(b, Kind::Tile(id), task_action(&self.tasks[id], false));
                } else {
                    let hidden = &others[visible..];
                    let red = hidden
                        .iter()
                        .filter(|i| self.tasks[**i].status.alert())
                        .count();
                    let wait = hidden
                        .iter()
                        .filter(|i| self.tasks[**i].status == Status::Wait)
                        .count();
                    l.add(b, Kind::More(hidden.len(), red, wait), Action::ShowList);
                }
            }
        }
        l
    }
    fn list(&self, maxw: f32, maxh: f32, scale: f32, ended: bool) -> Layout {
        let s = scale.min(maxw / 266.).min(maxh / 103.);
        let w = (390. * s).max(295.).min(maxw);
        let head = (s * 55.).max(40.);
        let foot = (13. * s).max(9.);
        let row = (s * 68.).max(57.);
        let f = (s * 14.).max(12.);
        let pad = (s * 22.).max(15.);
        let width = (w - 2. * pad - f * 4.83 - 7. * s - 1.).max(f * 3.);
        let mixed = self.tasks.iter().any(|t| t.provider().is_some());
        let titles: Vec<_> = self
            .tasks
            .iter()
            .map(|t| {
                let mut title = t.display_title(self.lang());
                if mixed && t.provider().is_none() {
                    title = format!("Codex · {title}").into();
                }
                let width = if t.status_only() {
                    width + f * 3.55
                } else {
                    width
                };
                wrap_title(&title, width, f, self.lang())
            })
            .collect();
        let indices: Vec<_> = (0..self.tasks.len()).collect();
        // Each row can independently grow to fit a long title.
        let cap = (maxh - head - foot).max(1.);
        let heights: Vec<_> = indices
            .iter()
            .map(|i| (row + (titles[*i].len() - 1) as f32 * f * 1.33).min(cap))
            .collect();
        let fit = |it: &mut dyn Iterator<Item = &f32>| {
            let mut used = 0.;
            let mut n = 0;
            for &height in it {
                if n == 12 || used + height > cap + 0.1 {
                    break;
                }
                used += height;
                n += 1;
            }
            (n.max(1), used)
        };
        let (last_page, _) = fit(&mut heights.iter().rev());
        let offset = self.scroll.min(indices.len() - last_page);
        let (visible, body) = fit(&mut heights[offset..].iter());
        let h = (head + body + foot).min(maxh);
        let mut l = Layout::new(w, h, (32. * s).max(19.), s);
        l.ended = ended;
        l.visible = visible;
        l.offset = offset;
        l.list_len = indices.len();
        l.titles = titles;
        {
            let face = (s * 31.).max(23.);
            let pad = (head - face) / 2. + s * 3.;
            l.add(
                rect(pad, (head - face) / 2., face, face),
                Kind::Face,
                Action::Avatar,
            );
            let left = pad + face + 10. * s;
            l.label(
                rect(left, 0., w - left - 74. * s, head),
                &format!("{}  ·  {}", self.lang().text(Msg::Tasks), indices.len()),
                (14.5 * s).max(13.),
                true,
                self.appearance.palette().ink,
                LEFT,
            );
            l.add(
                rect(w - 51. * s, 0., 45. * s, head),
                Kind::Expand(true),
                Action::Close,
            );
        }
        let mut next_y = head;
        for &i in &indices[offset..offset + visible] {
            let row = heights[i];
            let y = next_y;
            next_y += row;
            let t = &self.tasks[i];
            let b = rect(0., y, w, row);
            l.item(rect(20. * s, y, w - 40. * s, 0.75), Kind::Rule);
            l.add(b, Kind::Row(i), task_action(t, true))
        }
        if indices.len() > visible {
            l.item(
                rect(w - 7., head + 8., 3., (body - 16.).max(8.)),
                Kind::Scroll(
                    offset as f32 / indices.len() as f32,
                    visible as f32 / indices.len() as f32,
                ),
            )
        }
        l
    }

    fn settings(&self, maxw: f32, maxh: f32) -> Layout {
        let lang = self.lang();
        let w = 384f32.min(maxw);
        let h = 488f32.min(maxh);
        let mut l = Layout::new(w, h, 29., 1.);
        let pad = (w * 0.055).clamp(10., 21.);
        let main = w - 2. * pad;
        let fy = |y: f32| y * h / 488.;
        l.add(rect(18., fy(15.), 36., 36.), Kind::Face, Action::Avatar);
        l.label(
            rect(66., fy(12.), w - 120., fy(24.)),
            lang.text(Msg::Settings),
            16.,
            true,
            self.appearance.palette().ink,
            LEFT,
        );
        let text = if let Some(note) = self.note {
            lang.text(note).to_owned()
        } else if self.online {
            lang.read_only(self.tasks.len())
        } else {
            self.lang().text(Msg::Sync).into()
        };
        l.label(
            rect(66., fy(35.), w - 117., fy(18.)),
            &text,
            12.,
            false,
            if self.note.is_none() {
                self.appearance.palette().secondary
            } else {
                self.appearance.palette().warning
            },
            LEFT,
        );
        l.add(rect(w - 48., fy(14.), 36., 36.), Kind::Close, Action::Close);
        l.item(rect(pad, fy(65.), main, 1.), Kind::Rule);
        for (i, (label, val, frac, action)) in [
            (
                lang.text(Msg::Size),
                self.cfg.scale,
                (self.cfg.scale as f32 - 60.) / 140.,
                Action::Zoom,
            ),
            (
                lang.text(Msg::Glass),
                self.cfg.transparency as u16,
                self.cfg.transparency as f32 / 100.,
                Action::Glass,
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let y = 77. + i as f32 * 55.;
            l.label(
                rect(pad, fy(y), main - 68., fy(21.)),
                label,
                13.,
                true,
                self.appearance.palette().ink,
                LEFT,
            );
            l.label(
                rect(pad, fy(y), main, fy(21.)),
                &format!("{val}%"),
                13.5,
                true,
                self.appearance.palette().accent,
                RIGHT,
            );
            l.add(
                rect(pad, fy(y + 21.), main, fy(25.)),
                Kind::Slider(frac),
                action,
            )
        }
        l.item(rect(pad, fy(188.), main, 1.), Kind::Rule);
        for (i, (label, value, action)) in [
            (lang.text(Msg::AlwaysOnTop), self.cfg.pin, Action::Pin),
            (lang.text(Msg::Lock), self.cfg.locked, Action::Lock),
            (
                lang.text(Msg::ReduceMotion),
                self.cfg.reduce_motion,
                Action::Motion,
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let y = fy(195. + i as f32 * 33.);
            l.label(
                rect(pad, y, main - 49., fy(33.)),
                label,
                13.,
                false,
                self.appearance.palette().ink,
                LEFT,
            );
            l.add(rect(pad, y, main, fy(33.)), Kind::Switch(value), action);
        }
        l.item(rect(pad, fy(301.), main, 1.), Kind::Rule);
        l.label(
            rect(pad, fy(307.), main, fy(26.)),
            lang.text(Msg::Launch),
            13.,
            true,
            self.appearance.palette().ink,
            LEFT,
        );
        let labels = [
            (lang.text(Msg::Manual), Launch::Manual),
            (lang.text(Msg::Login), Launch::Login),
            (lang.text(Msg::Follow), Launch::Follow),
        ];
        l.item(rect(pad, fy(335.), main, fy(32.)), Kind::Button("", false));
        for (i, (label, m)) in labels.into_iter().enumerate() {
            let bw = main / 3.;
            l.add(
                rect(pad + bw * i as f32, fy(335.), bw, fy(32.)),
                Kind::Segment(label, self.cfg.launch == m),
                Action::Launch(m),
            )
        }
        l.label(
            rect(pad, fy(371.), main, fy(26.)),
            lang.text(Msg::Language),
            13.,
            true,
            self.appearance.palette().ink,
            LEFT,
        );
        if self.cfg.language.is_none() {
            l.label(
                rect(pad, fy(371.), main, fy(26.)),
                lang.native_name(),
                12.,
                false,
                self.appearance.palette().secondary,
                RIGHT,
            );
        }
        l.item(rect(pad, fy(399.), main, fy(32.)), Kind::Button("", false));
        let bw = main / (Language::ALL.len() + 1) as f32;
        for (i, choice) in std::iter::once(None)
            .chain(Language::ALL.map(Some))
            .enumerate()
        {
            let name = choice
                .map(Language::native_name)
                .unwrap_or_else(|| lang.text(Msg::System));
            l.add(
                rect(pad + bw * i as f32, fy(399.), bw, fy(32.)),
                Kind::Segment(name, self.cfg.language == choice),
                Action::Language(choice),
            );
        }
        for (i, (label, a)) in [
            (lang.text(Msg::ResetLook), Action::Reset),
            (lang.text(Msg::MoveTop), Action::Position),
            (lang.text(Msg::Quit), Action::Quit),
        ]
        .into_iter()
        .enumerate()
        {
            let bw = (main - 14.) / 3.;
            l.add(
                rect(pad + (bw + 7.) * i as f32, fy(443.), bw, fy(30.)),
                Kind::Button(label, false),
                a,
            );
        }
        l
    }
    fn profile(&self, maxw: f32, maxh: f32) -> Layout {
        let lang = self.lang();
        let w = 362f32.min(maxw);
        let h = 284f32.min(maxh);
        let mut l = Layout::new(w, h, 30., 1.);
        let x = w / 2.;
        let side = 18.;
        l.label(
            rect(side, 10., w - 2. * side, 36.),
            lang.text(Msg::Avatar),
            16.,
            true,
            self.appearance.palette().ink,
            MID,
        );
        l.add(rect(w - 47., 10., 35., 35.), Kind::Close, Action::Cancel);
        let size = (h - 196.).clamp(36., 83.);
        l.add(
            rect(x - size / 2., 54., size, size),
            Kind::PreviewFace,
            Action::Pick,
        );
        l.label(
            rect(8., h - 141., w - 16., 26.),
            lang.text(self.note.unwrap_or(Msg::AvatarHelp)),
            12.,
            false,
            if self.note.is_none() {
                self.appearance.palette().secondary
            } else {
                self.appearance.palette().warning
            },
            MID,
        );
        let bw = (w - 2. * side - 14.) / 3.;
        for (i, (s, a)) in [
            (lang.text(Msg::Pick), Action::Pick),
            (lang.text(Msg::Paste), Action::Paste),
            (lang.text(Msg::Restore), Action::Restore),
        ]
        .into_iter()
        .enumerate()
        {
            l.add(
                rect(side + (bw + 7.) * i as f32, h - 106., bw, 34.),
                Kind::Button(s, false),
                a,
            )
        }
        let bw = (w - 2. * side - 9.) / 2.;
        l.add(
            rect(side, h - 55., bw, 36.),
            Kind::Button(lang.text(Msg::Cancel), false),
            Action::Cancel,
        );
        l.add(
            rect(side + bw + 9., h - 55., bw, 36.),
            Kind::Button(lang.text(Msg::Apply), true),
            Action::Apply,
        );
        l
    }
    fn link_panel(&self, maxw: f32) -> Layout {
        let lang = self.lang();
        let w = 344f32.min(maxw);
        let mut l = Layout::new(w, 146., 24., 1.);
        l.label(
            rect(18., 13., w - 36., 30.),
            lang.text(Msg::LinkFailed),
            16.,
            true,
            self.appearance.palette().ink,
            LEFT,
        );
        l.label(
            rect(18., 44., w - 36., 25.),
            lang.text(Msg::LinkHelp),
            13.,
            false,
            self.appearance.palette().secondary,
            LEFT,
        );
        let bw = (w - 46.) / 2.;
        l.add(
            rect(18., 89., bw, 36.),
            Kind::Button(lang.text(Msg::Close), false),
            Action::Close,
        );
        l.add(
            rect(28. + bw, 89., bw, 36.),
            Kind::Button(lang.text(Msg::CopyLink), true),
            Action::Copy,
        );
        l
    }
}
