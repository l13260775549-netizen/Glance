use crate::i18n::Msg;
use crate::{draw::*, geometry::*, layout::*, model::*};
use tiny_skia::{FillRule, Mask, Pixmap, PixmapPaint, Transform};

fn tone(colors: &Palette, s: Status) -> u32 {
    match s {
        Status::Run => colors.accent,
        Status::Done => colors.success,
        Status::Wait => colors.warning,
        Status::Sync | Status::Stop => colors.secondary,
        _ => colors.alert,
    }
}
fn bar(c: &mut Canvas, b: Rect, p: f32, status: Status) {
    let colors = c.colors;
    c.shape(b, b.h / 2., colors.ink, 34);
    let fill = rect(b.x, b.y, (b.w * p / 100.).clamp(b.h.min(b.w), b.w), b.h);
    if status == Status::Run {
        c.grad(
            fill,
            b.h / 2.,
            &[(0., colors.fill[0], 255), (1., colors.fill[1], 255)],
            (b.x, b.y),
            (fill.right(), b.y),
        )
    } else {
        let col = match status {
            Status::Done => colors.success_fill,
            Status::Wait if colors.light => 0xd77c08,
            s if s.alert() => colors.alert_fill,
            _ => tone(colors, status),
        };
        c.shape(fill, b.h / 2., col, 255)
    }
}
fn badge(c: &mut Canvas, x: f32, y: f32, size: f32, status: Status) {
    if status == Status::Done {
        c.check(x, y, size / 2.);
        return;
    }
    let colors = c.colors;
    let col = if status.alert() {
        colors.alert_fill
    } else {
        tone(colors, status)
    };
    c.circle(x, y, size / 2., col, 255);
    match status {
        Status::Wait | Status::Sync => {
            for dx in [-1., 1.] {
                c.shape(
                    rect(
                        x + dx * size * 0.115 - size * 0.062,
                        y - size * 0.20,
                        size * 0.124,
                        size * 0.40,
                    ),
                    size * 0.056,
                    colors.on_accent,
                    255,
                )
            }
        }
        _ => {
            c.line(
                &[(x, y - size * 0.235), (x, y + size * 0.015)],
                (size * 0.135).max(1.25),
                colors.on_accent,
                255,
            );
            c.circle(x, y + size * 0.222, size * 0.075, colors.on_accent, 255)
        }
    }
}

// A tool count has no known denominator. Show it as activity in the list,
// never as a percentage or a partly filled bar.
fn status_line(c: &mut Canvas, b: Rect, font: f32, status: Status, text: &str) {
    let col = tone(c.colors, status);
    let x = b.x + font * 0.5;
    if status == Status::Run {
        c.circle(x, b.cy(), font * 0.49, col, 38);
        c.circle(x, b.cy(), font * 0.25, col, 255);
    } else {
        badge(c, x, b.cy(), font, status);
    }
    let pad = font * 1.35;
    c.control(
        text,
        rect(b.x + pad, b.y, b.w - pad, b.h),
        font,
        false,
        col,
        LEFT,
    )
}

/// Keep the previous foreground while the shell resizes. The avatar is a
/// separate element so it moves between anchors instead of blinking or doubling.
#[derive(Default)]
pub struct Layers {
    front: Option<Layer>,
    back: Option<Layer>,
}
struct Layer {
    pix: Pixmap,
    face: Option<Rect>,
    density: f32,
}
pub struct Frame {
    pub size: (f32, f32),
    pub density: f32,
    pub fraction: f32,
    pub invalid: bool,
}
impl Layers {
    pub fn compose(&mut self, v: &View, l: &Layout, text: &mut Text, frame: Frame) -> Pixmap {
        let Frame {
            size,
            density,
            fraction,
            invalid,
        } = frame;
        text.set_language(v.lang());
        let changing = self.front.as_ref().is_none_or(|b| {
            b.pix.width() != (l.w * density).round() as u32
                || b.pix.height() != (l.h * density).round() as u32
                || b.density != density
        });
        if changing && fraction < 1. {
            self.back = self.front.take()
        }
        if changing || invalid {
            let mut layer = Canvas::new(l.w, l.h, density, text, v.appearance);
            paint(v, l, &mut layer);
            let face = l
                .elements
                .iter()
                .find(|e| matches!(e.kind, Kind::Face))
                .map(|e| e.b);
            self.front = Some(Layer {
                pix: layer.pix,
                face,
                density,
            });
        }
        if fraction >= 1. {
            self.back = None
        }
        let front = self.front.as_ref().expect("current foreground");
        let mut bg = Canvas::new(size.0, size.1, density, text, v.appearance);
        let r = l.r.min(size.0 / 2.).min(size.1 / 2.);
        bg.glass(r, v.cfg.transparency, v.reduce_transparency, v.native_blur);
        let mask = if self.back.is_some() {
            let mut m = Mask::new(bg.pix.width(), bg.pix.height()).unwrap();
            if let Some(path) =
                crate::draw::rounded(rect(0., 0., size.0, size.1).inset(0.75), r - 0.75)
            {
                m.fill_path(
                    &path,
                    FillRule::Winding,
                    true,
                    Transform::from_scale(density, density),
                );
            }
            Some(m)
        } else {
            None
        };
        let mut blend = |items: &Layer, opacity: f32| {
            if opacity <= 0. {
                return;
            }
            let x = ((bg.pix.width() as f32 - items.pix.width() as f32) * 0.5).round() as i32;
            let y = ((bg.pix.height() as f32 - items.pix.height() as f32) * 0.5).round() as i32;
            let p = PixmapPaint {
                opacity,
                ..Default::default()
            };
            bg.pix.draw_pixmap(
                x,
                y,
                items.pix.as_ref(),
                &p,
                Transform::identity(),
                mask.as_ref(),
            );
        };
        let a = if self.back.is_none() {
            1.
        } else {
            (fraction / 0.66).clamp(0., 1.)
        };
        let fade = a * a * (3. - 2. * a);
        if let Some(old) = self.back.as_ref() {
            blend(old, 1. - fade)
        }
        blend(front, fade);
        let previous = self.back.as_ref().and_then(|p| p.face);
        let b = match (previous, front.face) {
            (Some(prev), Some(cur)) => {
                let f = 1. - (1. - fraction).powi(3);
                let mix = |a: f32, b: f32| a + (b - a) * f;
                Some(rect(
                    mix(prev.x, cur.x),
                    mix(prev.y, cur.y),
                    mix(prev.w, cur.w),
                    mix(prev.h, cur.h),
                ))
            }
            (Some(old), None) if fade < 0.5 => Some(old),
            (None, Some(_)) if self.back.is_some() && fade < 0.5 => None,
            (_, result) => result,
        };
        if let Some(b) = b.filter(|b| b.right() <= size.0 + 1. && b.bottom() <= size.1 + 1.) {
            bg.avatar(b, v.avatar.as_ref());
            if v.hot == Action::Avatar {
                bg.rim(
                    b,
                    if v.avatar.is_some() {
                        b.w * 0.5
                    } else {
                        b.w * 0.3
                    },
                    1.35,
                    0.97,
                )
            }
        }
        bg.pix
    }
}
pub fn render(
    v: &View,
    l: &Layout,
    text: &mut Text,
    density: f32,
    size: (f32, f32),
    fraction: f32,
) -> Pixmap {
    Layers::default().compose(
        v,
        l,
        text,
        Frame {
            size,
            density,
            fraction,
            invalid: true,
        },
    )
}

fn paint(v: &View, l: &Layout, c: &mut Canvas<'_>) {
    let colors = c.colors;
    let s = l.scale;
    let lang = v.lang();
    for e in &l.elements {
        let b = e.b;
        let (x, y) = (b.cx(), b.cy());
        let hot = e.action == v.hot && e.action != Action::None;
        match &e.kind {
            Kind::Face => {}
            Kind::PreviewFace => c.avatar(
                b,
                if v.draft_reset {
                    None
                } else {
                    v.draft.as_ref().or(v.avatar.as_ref())
                },
            ),
            Kind::Wave => {
                let w = (s * 32.).clamp(22., b.w * 0.76);
                let h = w * 0.56;
                for (i, height) in [0.31, 1., 0.44, 0.78, 0.91, 0.63].into_iter().enumerate() {
                    let line = w * 0.104;
                    let dx = i as f32 * 0.18 * w;
                    c.shape(
                        rect(x - w / 2. + dx, y - height * h / 2., line, h * height),
                        line / 2.,
                        if v.online {
                            colors.pulse
                        } else {
                            colors.secondary
                        },
                        255,
                    );
                }
            }
            Kind::Rule => c.shape(b, 0.5, colors.ink, 31),
            Kind::Tile(i) => {
                let t = &v.tasks[*i];
                let pad = if b.w > 130. * s { 9.5 * s } else { 5. * s }.max(4.);
                let width = b.w - 2. * pad;
                // Hook tiles share ShowList with the arrow. Highlight only
                // the arrow so hovering it doesn't light up every hook tile.
                if hot && e.action != Action::ShowList {
                    c.shape(b.inset(3.5 * s), 16. * s, colors.ink, 12)
                }
                let f = l.font;
                if t.status_only() {
                    c.control(
                        &t.display_title(lang),
                        rect(b.x + pad, y - 1.26 * f, width, 1.26 * f),
                        f,
                        true,
                        colors.ink,
                        LEFT,
                    );
                    status_line(
                        c,
                        rect(b.x + pad, y, width, 1.26 * f),
                        (f * 0.9).max(11.),
                        t.status,
                        t.status.label(lang),
                    );
                    continue;
                }
                let col = tone(colors, t.status);
                let top = y - (f * 0.48).max(6. * s);
                let number = c.percent(&v.progress_label(t), b.right() - pad, top, f, col);
                let bad = t.status != Status::Run;
                let delta = if bad { f + 3.5 * s } else { 0. };
                if bad {
                    badge(c, b.x + pad + f / 2., top, f, t.status)
                }
                c.label(
                    &t.display_title(lang),
                    rect(
                        b.x + pad + delta,
                        top - f,
                        width - number - delta - (5. * s).max(3.),
                        2. * f,
                    ),
                    f,
                    true,
                    colors.ink,
                    LEFT,
                );
                let height = (s * 4.).max(3.);
                let p = v.progress(t);
                bar(c, rect(b.x + pad, y + f * 0.63, width, height), p, t.status)
            }
            Kind::Row(i) => {
                let t = &v.tasks[*i];
                let col = tone(colors, t.status);
                let pad = (s * 22.).max(15.);
                let left = b.x + pad;
                let right = b.right() - pad;
                let f = (s * 14.).max(12.);
                let lines = &l.titles[*i];
                let dy = f * 1.33;
                let line_count = lines
                    .len()
                    .min((1. + (b.h - (s * 68.).max(57.)) / dy).round().max(1.) as usize);
                let extra = (line_count - 1) as f32 * dy;
                let base = b.h - extra;
                let y1 = b.y + base * if t.status_only() { 0.32 } else { 0.275 };
                if hot {
                    c.shape(b.inset(s * 5.), 17. * s, colors.ink, 13)
                }
                let key = f * 1.28;
                c.shape(
                    rect(left, y1 - key / 2., key, key),
                    0.36 * key,
                    colors.ink,
                    24,
                );
                c.label(
                    &t.key,
                    rect(left, y1 - key / 2., key, key),
                    (f * 0.78)
                        .max(10.5)
                        .min(key * 1.45 / t.key.len().max(1) as f32),
                    true,
                    colors.secondary,
                    MID,
                );
                let name = left + key + 7. * s;
                let reserved = if t.status_only() { 0. } else { f * 3.55 };
                for (j, line) in lines.iter().take(line_count).enumerate() {
                    c.label(
                        line,
                        rect(
                            name,
                            y1 - f + j as f32 * dy,
                            right - name - reserved,
                            2. * f,
                        ),
                        f,
                        true,
                        colors.ink,
                        LEFT,
                    );
                }
                if t.status_only() {
                    let status = t.status.label(lang);
                    let detail = match t.status {
                        Status::Run if t.work > 0 => format!("{status} · {}", lang.actions(t.work)),
                        Status::Slow | Status::Stuck => t.reason(lang),
                        _ => status.to_owned(),
                    };
                    status_line(
                        c,
                        rect(left, b.y + extra + base * 0.54, right - left, base * 0.30),
                        (12. * s).max(12.),
                        t.status,
                        &detail,
                    );
                    continue;
                }
                c.percent(&v.progress_label(t), right, y1, f * 1.05, col);
                let p = v.progress(t);
                bar(
                    c,
                    rect(
                        left,
                        b.y + extra + base * 0.51,
                        right - left,
                        (s * 4.).max(3.),
                    ),
                    p,
                    t.status,
                );
                let desc = if t.status == Status::Done && v.number(t) < 100 {
                    lang.text(Msg::Finishing).to_string()
                } else {
                    t.reason(lang)
                };
                c.control(
                    &desc,
                    rect(left, b.y + extra + base * 0.616, right - left, base * 0.285),
                    (12. * s).max(12.),
                    false,
                    if t.status == Status::Run {
                        colors.secondary
                    } else {
                        col
                    },
                    LEFT,
                )
            }
            Kind::Finish(i) => {
                let t = &v.tasks[*i];
                let good = t.status == Status::Done;
                let left = if b.y < 0.1 { b.h * 0.92 } else { 22. * s };
                let radius = b.h * 0.237;
                let right = b.right() - b.h * 0.87;
                let cx = b.right() - b.h * 0.45;
                let filling = good && v.number(t) < 100;
                if good {
                    if filling {
                        c.circle(cx, y, radius, colors.success_fill, 38);
                        c.circle(cx, y, radius * 0.38, colors.success_fill, 250);
                    } else {
                        c.check(cx, y, radius)
                    }
                    bar(
                        c,
                        rect(left, b.y + b.h * 0.827, right - left, (s * 3.).max(2.)),
                        v.progress(t),
                        t.status,
                    );
                } else {
                    badge(c, cx, y, radius * 2., t.status)
                }
                let f = (s * 13.5).max(12.);
                let label = if filling {
                    lang.text(Msg::Finishing)
                } else {
                    t.status.label(lang)
                };
                let line = rect(left, b.y + b.h * 0.135, right - left, b.h * 0.277);
                let color = tone(colors, t.status);
                if t.status_only() {
                    c.control(label, line, f, true, color, LEFT);
                } else {
                    // Keep the percentage intact even on a narrow work area.
                    let percentage = v.progress_label(t);
                    let info = format!("{label}  {percentage}");
                    let size = c.text.fit_size(&info, line.w, f, c.scale, true);
                    if c.text.measure(&info, size * c.scale, true) <= line.w * c.scale + 0.5 {
                        c.label(&info, line, size, true, color, LEFT);
                    } else {
                        let reserved = c.percent(&percentage, right, line.cy(), size, color);
                        c.label(
                            label,
                            Rect {
                                w: (line.w - reserved - 5.).max(0.),
                                ..line
                            },
                            size,
                            true,
                            color,
                            LEFT,
                        );
                    }
                }
                c.label(
                    &t.display_title(lang),
                    rect(left, b.y + b.h * 0.387, right - left, b.h * 0.39),
                    (s * 18.).max(14.),
                    true,
                    colors.ink,
                    LEFT,
                )
            }
            Kind::More(n, red, wait) => {
                let both = *red > 0 && *wait > 0;
                let warn = *red + *wait > 0;
                let d = (s * 33.).max(24.);
                if !warn {
                    c.circle(x, y, d * 0.5, colors.ink, if hot { 43 } else { 23 })
                }
                let text = format!("+{n}");
                let shift = if warn { l.font * 0.62 } else { 0. };
                c.label(
                    &text,
                    rect(b.x, y - l.font - shift, b.w, l.font * 2.),
                    l.font,
                    true,
                    colors.ink,
                    MID,
                );
                if warn {
                    let f = (s * 11.).max(10.);
                    for (i, (v, col)) in [(*red, colors.alert), (*wait, colors.warning)]
                        .into_iter()
                        .enumerate()
                    {
                        if v == 0 {
                            continue;
                        }
                        let cx = x + if both {
                            (i as f32 - 0.5) * f * 1.77
                        } else {
                            0.
                        };
                        let cy = y + l.font * 0.75;
                        c.circle(cx - f * 0.44, cy, f * 0.245, col, 255);
                        c.label(
                            &v.to_string(),
                            rect(cx - f * 0.04, cy - f, 1.5 * f, 2. * f),
                            f,
                            true,
                            col,
                            LEFT,
                        )
                    }
                }
            }
            Kind::Expand(up) => {
                if hot {
                    c.circle(x, y, b.h.min(b.w) * 0.36, colors.ink, 18)
                }
                c.arrow(x, y, (s * 4.65).max(3.75), *up);
            }
            Kind::Close => c.close(x, y, 13.),
            Kind::Label(s, f, bold, col, align) => c.control(s, b, *f, *bold, *col, *align),
            Kind::Button(label, accent) => {
                c.shape(
                    b,
                    b.h / 2.,
                    if *accent { colors.accent } else { colors.ink },
                    if *accent {
                        255
                    } else if hot {
                        42
                    } else {
                        19
                    },
                );
                c.control(
                    label,
                    b.inset(4.),
                    12.7,
                    true,
                    if *accent {
                        colors.on_accent
                    } else if e.action == Action::Quit {
                        colors.alert
                    } else {
                        colors.ink
                    },
                    MID,
                )
            }
            Kind::Segment(label, active) => {
                if *active && colors.light {
                    c.shape(b.inset(1.3), b.h / 2. - 1.3, 0, 16);
                    c.shape(b.inset(2.), b.h / 2. - 2., WHITE, 239);
                } else if *active || hot {
                    c.shape(
                        b.inset(2.),
                        b.h / 2. - 2.,
                        colors.ink,
                        if *active { 44 } else { 23 },
                    )
                }
                c.control(
                    label,
                    b.inset(4.),
                    12.6,
                    *active,
                    if *active {
                        colors.ink
                    } else {
                        colors.secondary
                    },
                    MID,
                )
            }
            Kind::Slider(f) => {
                let l = b.x + 7.;
                let width = b.w - 14.;
                let k = l + f * width;
                c.shape(rect(l, y - 2.25, width, 4.5), 2.25, colors.ink, 43);
                c.shape(rect(l, y - 2.25, width * f, 4.5), 2.25, colors.fill[0], 255);
                c.circle(k, y + 0.5, 9., 0x000000, 53);
                c.circle(k, y, if hot { 8.6 } else { 7.6 }, WHITE, 255)
            }
            Kind::Switch(on) => {
                let width = 35.;
                let d = 20.;
                let left = b.right() - width;
                c.shape(
                    rect(left, y - d / 2., width, d),
                    d / 2.,
                    if *on { 0x34c759 } else { colors.ink },
                    if *on { 255 } else { 51 },
                );
                let cx = if *on {
                    b.right() - d / 2.
                } else {
                    left + d / 2.
                };
                c.circle(cx, y + 0.6, d / 2. - 1., 0, 34);
                c.circle(cx, y, d / 2. - 1.8, WHITE, 255)
            }
            Kind::Scroll(start, len) => c.shape(
                rect(b.x, b.y + start * b.h, b.w, b.h * len),
                1.5,
                colors.ink,
                100,
            ),
        }
    }
}
