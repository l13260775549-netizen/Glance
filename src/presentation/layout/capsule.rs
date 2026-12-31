//! Idle and active capsule geometry in either orientation.
use super::*;
impl View {
    pub(super) fn idle(&self, maxw: f32, maxh: f32, s: f32) -> Layout {
        let side = self.cfg.pos.vertical;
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
        l
    }
    pub(super) fn compact(&self, maxw: f32, maxh: f32, s: f32) -> Layout {
        let side = self.cfg.pos.vertical;
        let n = self.tasks.len();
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
}
