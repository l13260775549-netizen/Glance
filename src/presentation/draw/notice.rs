//! A private, non-interactive result capsule. Deliberately takes no task text.
use super::{Appearance, Canvas, Text, LEFT};
use crate::{
    features::{game_mode::Notice, progress::Status},
    shared::{geometry::rect, i18n::Language},
};
use tiny_skia::Pixmap;

pub fn notice(
    summary: Notice,
    lang: Language,
    appearance: Appearance,
    density: f32,
    max_width: f32,
    text: &mut Text,
) -> (f32, Pixmap) {
    text.set_language(lang);
    let groups: Vec<_> = [
        (Status::Failed, summary.failed),
        (Status::Stop, summary.stopped),
        (Status::Done, summary.done),
    ]
    .into_iter()
    .filter(|(_, count)| *count > 0)
    .map(|(status, count)| {
        let word = status.label(lang);
        let label = if count > 1 {
            format!("{word} · {count}")
        } else {
            word.to_owned()
        };
        let width = text.measure(&label, 13., true).ceil() + 43.;
        (status, label, width)
    })
    .collect();
    let needed = groups.iter().map(|g| g.2).sum::<f32>() + 12.;
    let width = needed.min(max_width.max(1.));
    let mut c = Canvas::new(width, 38., density, text, appearance);
    c.glass(19., 0, true, false);
    let mut left = 6.;
    let scale = ((width - 12.) / (needed - 12.).max(1.)).clamp(0., 1.);
    for (status, label, size) in groups {
        let x = left + 14.;
        let color = match status {
            Status::Done => {
                c.check(x, 19., 8.5);
                c.colors.success
            }
            Status::Failed => {
                c.circle(x, 19., 8.5, c.colors.alert_fill, 255);
                c.line(&[(x, 14.), (x, 20.)], 2., c.colors.on_accent, 255);
                c.circle(x, 23., 1.2, c.colors.on_accent, 255);
                c.colors.alert
            }
            _ => {
                c.circle(x, 19., 8.5, c.colors.secondary, 255);
                c.shape(rect(x - 3.5, 15.5, 7., 7.), 1.5, c.colors.base, 255);
                c.colors.ink
            }
        };
        let span = size * scale;
        if span > 34. {
            c.control(
                &label,
                rect(left + 29., 0., span - 32., 38.),
                13.,
                true,
                color,
                LEFT,
            );
        }
        left += span;
    }
    (width, c.pix)
}

#[cfg(test)]
#[test]
fn private_notices_have_visible_content_and_clear_corners_in_every_language() {
    let mut text = Text::default();
    for lang in Language::ALL {
        for appearance in [Appearance::Light, Appearance::Dark] {
            for (name, groups) in [
                (
                    "done",
                    Notice {
                        done: 1,
                        ..Default::default()
                    },
                ),
                (
                    "failed",
                    Notice {
                        failed: 1,
                        ..Default::default()
                    },
                ),
                (
                    "stop",
                    Notice {
                        stopped: 1,
                        ..Default::default()
                    },
                ),
                (
                    "batch",
                    Notice {
                        done: 3,
                        stopped: 1,
                        failed: 2,
                    },
                ),
            ] {
                let (width, image) = notice(groups, lang, appearance, 2., 640., &mut text);
                assert!((60.0..=640.).contains(&width));
                if let Some(folder) = std::env::var_os("GLANCE_TEST_GAME_ART") {
                    let file = format!("{}-{appearance:?}-{name}.png", lang.code());
                    super::image_of(&image)
                        .save(std::path::Path::new(&folder).join(file))
                        .unwrap();
                }
                let (w, h) = (image.width(), image.height());
                for x in [0, w - 1] {
                    for y in [0, h - 1] {
                        assert_eq!(image.pixel(x, y).unwrap().alpha(), 0);
                    }
                }
                // Stopped tasks use a neutral square. Check contrast in the
                // icon and label separately, including monochrome pixels.
                let paper = image.pixel(w / 2, 8).unwrap().demultiply();
                assert!(paper.alpha() > 80);
                for bounds in [20..60, 70..w - 14] {
                    let mut count = 0;
                    for x in bounds {
                        for y in 18..h - 18 {
                            let p = image.pixel(x, y).unwrap().demultiply();
                            if p.alpha() > 215
                                && (p.red().abs_diff(paper.red()) > 60
                                    || p.green().abs_diff(paper.green()) > 60
                                    || p.blue().abs_diff(paper.blue()) > 60)
                            {
                                count += 1;
                            }
                        }
                    }
                    assert!(count > 65, "{lang:?} {appearance:?} {name}: {count}");
                }
            }
        }
    }
}
