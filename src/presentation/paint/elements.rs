//! Draw each laid-out element once in its original z-order.
use super::tasks;
use crate::{presentation::draw::*, presentation::layout::*, shared::geometry::*};
pub(super) fn paint(v: &View, l: &Layout, c: &mut Canvas<'_>) {
    let colors = c.colors;
    let s = l.scale;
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
            Kind::Tile(i) => tasks::tile(v, l, c, b, *i, hot && e.action != Action::ShowList),
            Kind::Row(i) => tasks::row(v, l, c, b, *i, hot),
            Kind::Finish(i) => tasks::finish(v, l, c, b, *i),
            Kind::More(n, red, wait) => overflow(c, l, b, hot, *n, *red, *wait),
            Kind::Expand(up) => {
                if hot {
                    c.circle(x, y, b.h.min(b.w) * 0.36, colors.ink, 18)
                }
                c.arrow(x, y, (s * 4.65).max(3.75), *up);
            }
            Kind::Close => c.close(x, y, 13.),
            Kind::Label(s, f, bold, col, align) => c.control(s, b, *f, *bold, *col, *align),
            Kind::Button(label, accent) => button(c, e, hot, label, *accent),
            Kind::Segment(label, active) => segment(c, b, hot, label, *active),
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

fn overflow(c: &mut Canvas<'_>, l: &Layout, b: Rect, hot: bool, n: usize, red: usize, wait: usize) {
    let (x, y) = (b.cx(), b.cy());
    let colors = c.colors;
    let s = l.scale;
    let both = red > 0 && wait > 0;
    let warn = red + wait > 0;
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
        for (i, (v, col)) in [(red, colors.alert), (wait, colors.warning)]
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
fn button(c: &mut Canvas<'_>, e: &Element, hot: bool, label: &str, accent: bool) {
    let b = e.b;
    let colors = c.colors;
    c.shape(
        b,
        b.h / 2.,
        if accent { colors.accent } else { colors.ink },
        if accent {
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
        if accent {
            colors.on_accent
        } else if e.action == Action::Quit {
            colors.alert
        } else {
            colors.ink
        },
        MID,
    )
}
fn segment(c: &mut Canvas<'_>, b: Rect, hot: bool, label: &str, active: bool) {
    let colors = c.colors;
    if active && colors.light {
        c.shape(b.inset(1.3), b.h / 2. - 1.3, 0, 16);
        c.shape(b.inset(2.), b.h / 2. - 2., WHITE, 239);
    } else if active || hot {
        c.shape(
            b.inset(2.),
            b.h / 2. - 2.,
            colors.ink,
            if active { 44 } else { 23 },
        )
    }
    c.control(
        label,
        b.inset(4.),
        12.6,
        active,
        if active { colors.ink } else { colors.secondary },
        MID,
    )
}
