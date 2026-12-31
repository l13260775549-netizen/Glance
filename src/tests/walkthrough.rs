//! Capture the actual desktop renderer at deterministic times. No desktop
//! recording, user profile, database, chat deep link or model request.
use super::*;
use crate::{
    presentation::draw::{self, Appearance, Canvas, Text},
    shared::i18n::Language,
};
use tiny_skia::{Pixmap, Transform};

const WIDTH: f32 = 700.;
const HEIGHT: f32 = 208.;

fn demo_update(desk: &mut Desk, at: Ms, lang: Language, values: &[(u8, Status)]) {
    let mut tasks = demo_in(values.len(), lang);
    for (task, &(p, status)) in tasks.iter_mut().zip(values) {
        task.percent = p;
        task.status = status;
    }
    desk.update(
        Update {
            tasks,
            online: true,
            adapter: "demo",
        },
        at,
    );
}

fn stage(scale: f32) -> Pixmap {
    let mut fonts = Text::default();
    let mut bg = Canvas::new(WIDTH, HEIGHT, scale, &mut fonts, Appearance::Dark);
    bg.grad(
        rect(0., 0., WIDTH, HEIGHT),
        0.,
        &[
            (0., 0x101936, 255),
            (0.52, 0x254682, 255),
            (1., 0x141e48, 255),
        ],
        (0., HEIGHT),
        (WIDTH, 0.),
    );
    bg.pix
}

fn run(lang: Language, dir: Option<&Path>) {
    use Status::{Done, Run, Stuck};
    let tmp = tempfile::tempdir().unwrap();
    let density = if dir.is_some() { 1.5 } else { 1. };
    let display = Screen {
        pixels: density,
        ..Screen::default()
    };
    let mut desk = Desk::new(tmp.path().into(), true, vec![display]);
    desk.set_system_language(lang);
    desk.v.appearance = Appearance::Light;
    let backdrop = stage(density);
    let mut stamps = Vec::new();
    let mut between = false;
    for ms in (0..12_000).step_by(50) {
        match ms {
            0 => demo_update(&mut desk, ms, lang, &[]),
            650 => {
                desk.v.hover = true;
                demo_update(&mut desk, ms, lang, &[])
            }
            1550 => {
                desk.v.hover = false;
                demo_update(&mut desk, ms, lang, &[(24, Run)])
            }
            2300 => demo_update(&mut desk, ms, lang, &[(49, Run)]),
            3000 => demo_update(&mut desk, ms, lang, &[(65, Run)]),
            3700 => demo_update(&mut desk, ms, lang, &[(76, Run), (42, Run), (71, Run)]),
            4750 => demo_update(&mut desk, ms, lang, &[(82, Run), (42, Stuck), (89, Run)]),
            5850 => demo_update(&mut desk, ms, lang, &[(91, Run), (42, Stuck), (94, Run)]),
            6500 => demo_update(&mut desk, ms, lang, &[(100, Done), (42, Stuck), (94, Run)]),
            7950 => demo_update(&mut desk, ms, lang, &[(100, Done), (76, Run), (98, Run)]),
            8750 => demo_update(&mut desk, ms, lang, &[(100, Done), (97, Run), (100, Done)]),
            9450 => demo_update(
                &mut desk,
                ms,
                lang,
                &[(100, Done), (100, Done), (100, Done)],
            ),
            11200 => demo_update(&mut desk, ms, lang, &[]),
            _ => {}
        }
        if let Some(surface) = desk.render(ms) {
            assert!(surface.width() <= backdrop.width() && surface.height() <= backdrop.height());
            if (6500..7200).contains(&ms) {
                between |= (92..100).contains(&desk.v.number(&desk.v.tasks[0]));
            }
            if let Some(out) = dir {
                let mut frame = backdrop.clone();
                let x = (frame.width() - surface.width()) / 2;
                let y = (frame.height() - surface.height()) / 2;
                frame.draw_pixmap(
                    x as i32,
                    y as i32,
                    surface.as_ref(),
                    &Default::default(),
                    Transform::identity(),
                    None,
                );
                draw::image_of(&frame)
                    .save(out.join(format!("{ms:05}.png")))
                    .unwrap();
            }
            stamps.push(ms);
        }
        if ms == 5550 {
            assert_eq!(desk.v.tasks[1].status, Stuck);
        }
        if ms == 7400 {
            assert_eq!(desk.v.number(&desk.v.tasks[0]), 100);
        }
        if ms == 10500 {
            assert!(desk.v.tasks.iter().all(|t| desk.v.number(t) == 100));
        }
    }
    assert!(between && stamps.len() > 70 && desk.v.tasks.is_empty());
    assert!(!tmp.path().join("progress.json").exists());
    if let Some(out) = dir {
        stamps.push(12_000);
        let manifest = stamps
            .windows(2)
            .map(|p| format!("{:05}.png {}\n", p[0], p[1] - p[0]))
            .collect::<String>();
        fs::write(out.join("frames.txt"), manifest).unwrap();
    }
}

#[test]
fn walkthrough_renders_parallel_tasks_through_completion() {
    if std::env::var("GLANCE_CAPTURE").as_deref() == Ok("1") {
        for language in [Language::Zh, Language::En] {
            let path = Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("work/walkthrough")
                .join(language.code());
            fs::create_dir_all(&path).unwrap();
            run(language, Some(&path));
        }
    } else {
        run(Language::En, None);
    }
}
