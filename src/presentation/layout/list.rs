//! Completion reminders and scrollable task rows.
use super::*;
impl View {
    // A completion should never open a full-height list on its own. A single
    // banner is followed by up to three short rows, with overflow behind +N.
    pub(super) fn reminder(&self, maxw: f32, maxh: f32, scale: f32) -> Layout {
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
    pub(super) fn list(&self, maxw: f32, maxh: f32, scale: f32, ended: bool) -> Layout {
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
}
