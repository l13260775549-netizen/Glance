use super::*;
#[test]
fn visible_labels_are_plain_percentages_and_honor_reduced_motion() {
    let tmp = tempfile::tempdir().unwrap();
    let mut d = fixture_desk(tmp.path(), 1);
    let mut tasks = demo(1);
    assert_eq!(d.v.progress_label(&tasks[0]), "76%");
    for status in [
        Status::Run,
        Status::Slow,
        Status::Stuck,
        Status::Wait,
        Status::Sync,
        Status::Failed,
        Status::Stop,
        Status::Done,
    ] {
        tasks[0].status = status;
        for p in 1..=100 {
            tasks[0].percent = p;
            for plan in [None, Some((3, 4))] {
                tasks[0].plan = plan;
                assert_eq!(d.v.progress_label(&tasks[0]), format!("{p}%"));
            }
        }
    }
    tasks[0].percent = 75;
    tasks[0].plan = Some((3, 4));
    assert_eq!(d.v.progress_label(&tasks[0]), "75%");
    d.system_reduce = true;
    tasks[0].status = Status::Done;
    tasks[0].percent = 100;
    d.update(
        Update {
            tasks,
            online: true,
            adapter: "test",
        },
        100,
    );
    d.render(100).unwrap();
    assert_eq!(d.v.progress_label(&d.v.tasks[0]), "100%");
    assert!(d.v.displayed.is_empty());
}

#[test]
fn finish_frame_renders_intermediate_numbers_and_a_filling_bar() {
    let tmp = tempfile::tempdir().unwrap();
    let mut d = fixture_desk(tmp.path(), 1);
    let mut tasks = demo(1);
    tasks[0].status = Status::Done;
    tasks[0].percent = 100;
    d.update(
        Update {
            tasks,
            online: true,
            adapter: "test",
        },
        1000,
    );
    let mut numbers = vec![];
    let mut pixels = vec![];
    let mut prior_ms = 1000;
    for ms in [1000, 1160, 1278, 1380, 1460, 1500, 1556] {
        for frame in ((prior_ms + 16)..ms).step_by(16) {
            d.render(frame).unwrap();
        }
        prior_ms = ms;
        let p = d.render(ms).unwrap();
        let number = d.v.number(&d.v.tasks[0]);
        numbers.push(number);
        if ms >= 1460 {
            // After the shell settles, only the label and progress painting change.
            pixels.push(p.data().to_vec());
        }
    }
    assert_eq!(numbers[0], 76);
    assert_eq!(numbers[2], 88);
    assert_eq!(numbers.last().copied(), Some(100));
    assert!(numbers[1..6].iter().all(|v| *v > 76 && *v < 100));
    assert!(pixels.windows(2).all(|p| p[0] != p[1]));
    assert_eq!(pixels[0].len(), pixels[1].len());
}

#[test]
fn a_slow_native_compositor_cannot_skip_the_finish_after_a_pause() {
    let tmp = tempfile::tempdir().unwrap();
    let mut d = fixture_desk(tmp.path(), 1);
    let mut tasks = demo(1);
    tasks[0].percent = 80;
    d.update(
        Update {
            tasks: tasks.clone(),
            online: true,
            adapter: "test",
        },
        200,
    );
    d.render(600);
    tasks[0].status = Status::Done;
    tasks[0].percent = 100;
    d.update(
        Update {
            tasks,
            online: true,
            adapter: "test",
        },
        1000,
    );
    // Replay two delayed submissions measured on the Windows build, then
    // resume at ordinary speed. No early finish, no 87 -> 100 jump.
    let mut seen = Vec::new();
    for elapsed in [0, 222, 706, 723, 740, 757, 774, 791, 808, 825, 842] {
        d.render(1000 + elapsed);
        seen.push(d.v.number(&d.v.tasks[0]));
    }
    assert_eq!(seen[0], 80);
    assert_eq!(seen.last(), Some(&100));
    assert!(
        seen.windows(2).all(|p| p[1] >= p[0] && p[1] - p[0] <= 3),
        "{seen:?}"
    );
    assert!(seen.iter().any(|v| (90..=94).contains(v)));
    assert!(seen.iter().any(|v| (95..=99).contains(v)));
    assert!(d.v.displayed.is_empty());
}

#[test]
fn several_slow_frames_do_not_look_like_a_system_resume() {
    let tmp = tempfile::tempdir().unwrap();
    // Replay the actual timestamps seen when a parallel build slowed down
    // the Windows compositor. The model result stays complete throughout.
    for times in [[0, 906, 1739, 1755], [0, 483, 1126, 1628]] {
        let mut d = fixture_desk(tmp.path(), 1);
        let mut tasks = demo(1);
        tasks[0].percent = 80;
        d.update(
            Update {
                tasks: tasks.clone(),
                online: true,
                adapter: "test",
            },
            200,
        );
        d.render(600);
        tasks[0].status = Status::Done;
        tasks[0].percent = 100;
        d.update(
            Update {
                tasks,
                online: true,
                adapter: "test",
            },
            1000,
        );
        let mut numbers = Vec::new();
        for elapsed in times.into_iter().chain((times[3] + 16..=2200).step_by(16)) {
            d.render(1000 + elapsed);
            assert_eq!(d.v.tasks[0].percent, 100);
            let number = d.v.number(&d.v.tasks[0]);
            numbers.push(number);
            if number == 100 {
                break;
            }
        }
        assert_eq!(numbers.first(), Some(&80));
        assert_eq!(numbers.last(), Some(&100));
        assert!(numbers.len() > 4 && numbers[3] < 100, "{numbers:?}");
        assert!(
            numbers.windows(2).all(|w| w[0] <= w[1] && w[1] - w[0] < 10),
            "{numbers:?}"
        );
        assert!(d.v.displayed.is_empty());
    }
}

#[test]
fn final_message_keeps_moving_into_success_and_wake_up_shows_the_result() {
    let tmp = tempfile::tempdir().unwrap();
    let mut d = fixture_desk(tmp.path(), 1);
    let mut tasks = demo(1);
    tasks[0].answering = true;
    tasks[0].percent = 98;
    d.update(
        Update {
            tasks: tasks.clone(),
            online: true,
            adapter: "test",
        },
        200,
    );
    for ms in (200..=408).step_by(16) {
        d.render(ms);
    }
    let visible = d.v.number(&d.v.tasks[0]);
    assert!((80..90).contains(&visible));
    tasks[0].status = Status::Done;
    tasks[0].percent = 100;
    d.update(
        Update {
            tasks,
            online: true,
            adapter: "test",
        },
        410,
    );
    d.render(410);
    assert_eq!(d.v.number(&d.v.tasks[0]), visible);
    d.render(1750);
    assert_eq!(d.v.number(&d.v.tasks[0]), 100);
    assert!(d.v.displayed.is_empty());
}

#[test]
fn failed_and_waiting_tasks_never_run_a_finish_animation() {
    let tmp = tempfile::tempdir().unwrap();
    for status in [Status::Wait, Status::Sync, Status::Failed, Status::Stop] {
        let mut d = fixture_desk(tmp.path(), 1);
        let mut tasks = demo(1);
        tasks[0].status = status;
        tasks[0].percent = 78;
        d.update(
            Update {
                tasks,
                online: status != Status::Sync,
                adapter: "test",
            },
            200,
        );
        d.render(200);
        assert!(d.v.displayed.is_empty());
        assert_eq!(d.v.number(&d.v.tasks[0]), 78);
    }
}

#[test]
fn glass_keeps_the_system_material_visible_and_respects_accessibility() {
    use crate::presentation::draw::{valid_surface, Appearance, Canvas, Text};
    let mut text = Text::default();
    for appearance in [Appearance::Light, Appearance::Dark] {
        for native in [false, true] {
            let mut last = 255;
            for value in 0..=100 {
                let mut c = Canvas::new(142., 40., 1., &mut text, appearance);
                c.glass(20., value, false, native);
                let a = c.pix.pixel(71, 20).unwrap().alpha();
                assert!(a <= last);
                if value == 0 {
                    assert_eq!(a, 255);
                }
                if native && value == 20 {
                    assert!((95..=135).contains(&a));
                }
                if native && value == 100 {
                    assert!(a < 40);
                }
                if !native {
                    assert!(a >= 215);
                }
                assert!(
                    !valid_surface(&c.pix),
                    "a blank shell must not pass the native check"
                );
                last = a;
            }
            let mut c = Canvas::new(142., 40., 1., &mut text, appearance);
            c.glass(20., 100, true, native);
            assert_eq!(c.pix.pixel(71, 20).unwrap().alpha(), 255);
            assert_eq!(c.pix.pixel(0, 0).unwrap().alpha(), 0);
        }
    }
}

#[test]
fn unblurred_glass_preserves_text_contrast_over_black_and_white() {
    use crate::presentation::draw::{Appearance, Canvas, Text};
    fn luminance(rgb: [u8; 3]) -> f64 {
        let [r, g, b] = rgb.map(|value| {
            let v = f64::from(value) / 255.;
            if v <= 0.04045 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        });
        0.2126 * r + 0.7152 * g + 0.0722 * b
    }
    let mut text = Text::default();
    for appearance in [Appearance::Light, Appearance::Dark] {
        let p = appearance.palette();
        let mut c = Canvas::new(300., 58., 2., &mut text, appearance);
        c.glass(29., 100, false, false);
        for (x, y) in [(78, 22), (170, 50), (300, 58), (500, 94)] {
            let bg = c.pix.pixel(x, y).unwrap();
            for desktop in [0, 255] {
                let add = if desktop == 0 { 0 } else { 255 - bg.alpha() };
                let back = luminance([bg.red() + add, bg.green() + add, bg.blue() + add]);
                for ink in [p.ink, p.secondary, p.accent, p.success, p.alert, p.warning] {
                    let [_, r, g, b] = ink.to_be_bytes();
                    let front = luminance([r, g, b]);
                    let contrast = (front.max(back) + 0.05) / (front.min(back) + 0.05);
                    assert!(
                        contrast >= 4.5,
                        "{appearance:?} / {ink:06x} at {x},{y}: {contrast:.2}"
                    );
                }
            }
        }
    }
}

#[test]
fn percentage_columns_keep_titles_still_and_digits_inside_at_every_scale() {
    use crate::presentation::draw::{Appearance, Canvas, Text};
    let mut text = Text::default();
    for density in [1., 1.25, 1.5, 2.] {
        for font in [12., 13., 14.7, 26., 29.4] {
            let mut c = Canvas::new(114., 48., density, &mut text, Appearance::Light);
            let width = c.percent("1%", 104., 24., font, 0);
            for p in 1..=100 {
                let slot = c.percent(&format!("{p}%"), 104., 24., font, 0);
                if p < 100 {
                    assert_eq!(slot, width);
                }
                assert!(slot <= font * 3.35);
            }
            let start = (104. - font * 3.35) * density - 1.;
            for (idx, px) in c
                .pix
                .pixels()
                .iter()
                .enumerate()
                .filter(|(_, px)| px.alpha() > 0)
            {
                let x = (idx % c.pix.width() as usize) as f32;
                assert!(
                    x >= start && x <= 104. * density + 1.,
                    "x={x} alpha={}",
                    px.alpha()
                );
            }
        }
    }
}

#[test]
fn both_appearances_preserve_foreground_and_task_actions() {
    use crate::presentation::draw::{valid_surface, Appearance, Text};
    let mut text = Text::default();
    for (size, scale, side, page) in [
        (0, 100, false, Page::Mini),
        (1, 60, false, Page::Mini),
        (3, 100, false, Page::Mini),
        (6, 200, true, Page::Mini),
        (6, 100, false, Page::List),
        (1, 100, false, Page::Settings),
    ] {
        let mut v = View {
            tasks: demo(size),
            page,
            online: true,
            native_blur: true,
            ..View::default()
        };
        v.cfg.scale = scale;
        v.cfg.pos.vertical = side;
        v.cfg.transparency = 100;
        let original = v.layout(Screen::default().logical());
        for appearance in [Appearance::Light, Appearance::Dark] {
            v.appearance = appearance;
            let l = v.layout(Screen::default().logical());
            assert_eq!((original.w, original.h, original.r), (l.w, l.h, l.r));
            for e in &original.elements {
                let pt = Point::new(e.b.cx(), e.b.cy());
                assert_eq!(original.hit(pt), l.hit(pt));
            }
            let pix = crate::presentation::paint::render(&v, &l, &mut text, 2., (l.w, l.h), 1.);
            assert!(valid_surface(&pix), "{appearance:?} / {page:?} / {size}");
        }
    }
}

#[test]
fn visible_progress_continues_from_current_frame_and_is_independent_per_task() {
    let tmp = tempfile::tempdir().unwrap();
    let mut d = fixture_desk(tmp.path(), 2);
    let mut v = demo(2);
    v[0].percent = 88;
    v[1].status = Status::Run;
    let push = |d: &mut Desk, tasks: &[Task], at| {
        d.update(
            Update {
                tasks: tasks.to_vec(),
                online: true,
                adapter: "test",
            },
            at,
        );
        d.render(at).unwrap()
    };
    push(&mut d, &v, 500);
    d.render(555).unwrap();
    let start = d.v.progress(&v[0]);
    assert!(start > 76. && start < 88.);
    v[0].percent = 100;
    v[0].status = Status::Done;
    v[0].ended_at = 560;
    push(&mut d, &v, 560);
    assert_eq!(d.v.progress(&v[0]), start);
    // Data consumers already have the terminal state; the animation is visual only.
    assert_eq!(d.v.tasks[0].percent, 100);
    assert_eq!(d.v.tasks[0].status, Status::Done);
    let mut samples = vec![];
    for t in (580..=1220).step_by(20) {
        if t % 80 == 20 {
            v[1].percent += 1;
            push(&mut d, &v, t);
        } else {
            d.render(t);
        }
        samples.push(d.v.number(&v[0]));
    }
    assert!(samples.windows(2).all(|p| p[1] >= p[0]));
    assert!(samples.iter().any(|p| *p >= 90 && *p <= 94));
    assert!(samples.iter().any(|p| *p >= 95 && *p < 100));
    assert!(samples[19] < 100);
    assert_eq!(samples.last().copied(), Some(100));
    d.render(1600);
    assert!(d.v.displayed.is_empty());
    assert!(d.render(2000).is_none());
}
