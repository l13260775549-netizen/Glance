//! Settings, avatar selection and deep-link fallback panels.
use super::*;
impl View {
    pub(super) fn settings(&self, maxw: f32, maxh: f32) -> Layout {
        let lang = self.lang();
        let w = 384f32.min(maxw);
        let h = 521f32.min(maxh);
        let mut l = Layout::new(w, h, 29., 1.);
        let pad = (w * 0.055).clamp(10., 21.);
        let main = w - 2. * pad;
        let fy = |y: f32| y * h / 521.;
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
        self.appearance_controls(&mut l, pad, main, h);
        self.startup_and_language(&mut l, pad, main, h);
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
                rect(pad + (bw + 7.) * i as f32, fy(476.), bw, fy(30.)),
                Kind::Button(label, false),
                a,
            );
        }
        l
    }
    fn appearance_controls(&self, l: &mut Layout, pad: f32, main: f32, h: f32) {
        let lang = self.lang();
        let fy = |y: f32| y * h / 521.;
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
                lang.text(Msg::GameMode),
                self.cfg.game_mode,
                Action::GameMode,
            ),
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
        l.item(rect(pad, fy(334.), main, 1.), Kind::Rule);
    }
    fn startup_and_language(&self, l: &mut Layout, pad: f32, main: f32, h: f32) {
        let lang = self.lang();
        let fy = |y: f32| y * h / 521.;
        l.label(
            rect(pad, fy(340.), main, fy(26.)),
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
        l.item(rect(pad, fy(368.), main, fy(32.)), Kind::Button("", false));
        for (i, (label, m)) in labels.into_iter().enumerate() {
            let bw = main / 3.;
            l.add(
                rect(pad + bw * i as f32, fy(368.), bw, fy(32.)),
                Kind::Segment(label, self.cfg.launch == m),
                Action::Launch(m),
            )
        }
        l.label(
            rect(pad, fy(404.), main, fy(26.)),
            lang.text(Msg::Language),
            13.,
            true,
            self.appearance.palette().ink,
            LEFT,
        );
        if self.cfg.language.is_none() {
            l.label(
                rect(pad, fy(404.), main, fy(26.)),
                lang.native_name(),
                12.,
                false,
                self.appearance.palette().secondary,
                RIGHT,
            );
        }
        l.item(rect(pad, fy(432.), main, fy(32.)), Kind::Button("", false));
        let bw = main / (Language::ALL.len() + 1) as f32;
        for (i, choice) in std::iter::once(None)
            .chain(Language::ALL.map(Some))
            .enumerate()
        {
            let name = choice
                .map(Language::native_name)
                .unwrap_or_else(|| lang.text(Msg::System));
            l.add(
                rect(pad + bw * i as f32, fy(432.), bw, fy(32.)),
                Kind::Segment(name, self.cfg.language == choice),
                Action::Language(choice),
            );
        }
    }
    pub(super) fn profile(&self, maxw: f32, maxh: f32) -> Layout {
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
    pub(super) fn link_panel(&self, maxw: f32) -> Layout {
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
