//! Paint the three task presentations and shared progress indicators.
use crate::shared::i18n::Msg;
use crate::{
    features::progress::*, presentation::draw::*, presentation::layout::*, shared::geometry::*,
};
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

pub(super) fn tile(v: &View, l: &Layout, c: &mut Canvas<'_>, b: Rect, i: usize, highlight: bool) {
    let y = b.cy();
    let colors = c.colors;
    let s = l.scale;
    let lang = v.lang();
    let t = &v.tasks[i];
    let pad = if b.w > 130. * s { 9.5 * s } else { 5. * s }.max(4.);
    let width = b.w - 2. * pad;
    // Hook tiles share ShowList with the arrow. Highlight only
    // the arrow so hovering it doesn't light up every hook tile.
    if highlight {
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
        return;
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
pub(super) fn row(v: &View, l: &Layout, c: &mut Canvas<'_>, b: Rect, i: usize, hot: bool) {
    let colors = c.colors;
    let s = l.scale;
    let lang = v.lang();
    let t = &v.tasks[i];
    let col = tone(colors, t.status);
    let pad = (s * 22.).max(15.);
    let left = b.x + pad;
    let right = b.right() - pad;
    let f = (s * 14.).max(12.);
    let lines = &l.titles[i];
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
        return;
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
pub(super) fn finish(v: &View, l: &Layout, c: &mut Canvas<'_>, b: Rect, i: usize) {
    let y = b.cy();
    let colors = c.colors;
    let s = l.scale;
    let lang = v.lang();
    let t = &v.tasks[i];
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
