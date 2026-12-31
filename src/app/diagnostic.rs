//! Deterministic UI checks. No user profile or real task names are loaded here.
use crate::shared::i18n::{Language, Msg};
use crate::{
    app::fixture, features::progress::*, presentation::draw, presentation::layout::*,
    presentation::paint, shared::geometry::*,
};
use std::{io, path::Path};

pub fn samples(folder: &Path, lang: Language) -> io::Result<()> {
    let mut fonts = draw::Text::default();
    let mut count = 0;
    for (appearance, folder) in [
        (draw::Appearance::Light, folder.to_owned()),
        (draw::Appearance::Dark, folder.join("dark")),
    ] {
        std::fs::create_dir_all(&folder)?;
        for (name, n, page, side, scale) in [
            ("idle", 0, Page::Mini, false, 100),
            ("hover", 0, Page::Mini, false, 100),
            ("one", 1, Page::Mini, false, 100),
            ("three", 3, Page::Mini, false, 100),
            ("platforms", 5, Page::Mini, false, 100),
            ("platforms-list", 5, Page::List, false, 100),
            ("six", 6, Page::Mini, false, 100),
            ("list", 6, Page::List, false, 100),
            ("long", 3, Page::List, false, 100),
            ("vertical", 6, Page::Mini, true, 100),
            ("small", 6, Page::Mini, false, 60),
            ("large", 3, Page::Mini, false, 200),
            ("finishing", 1, Page::Mini, false, 100),
            ("done", 1, Page::Mini, false, 100),
            ("mixed", 3, Page::Mini, true, 100),
            ("many", 15, Page::Mini, false, 100),
            ("settings", 2, Page::Settings, false, 100),
            ("avatar", 0, Page::Avatar, false, 100),
            ("offline", 0, Page::Mini, false, 100),
            ("link", 1, Page::Link, false, 100),
        ] {
            let mut v = View {
                appearance,
                tasks: if matches!(name, "platforms" | "platforms-list") {
                    platform_demo(lang)
                } else {
                    demo_in(n, lang)
                },
                system_language: lang,
                page,
                hover: name == "hover",
                online: name != "offline",
                ..Default::default()
            };
            if matches!(name, "finishing" | "done" | "mixed" | "many") {
                v.tasks[0].status = Status::Done;
                v.tasks[0].percent = 100;
            }
            if name == "finishing" {
                v.displayed.insert(v.tasks[0].key.clone(), 90.);
            }
            if name == "long" {
                v.tasks[0].title = lang.text(Msg::LongDemo).into();
                v.tasks[1].title = lang.text(Msg::DisplaysDemo).into();
            }
            v.cfg.scale = scale;
            v.cfg.pos.vertical = side;
            let l = v.layout(rect(0., 0., 1512., 910.));
            let p = paint::render(&v, &l, &mut fonts, 2., (l.w, l.h), 1.);
            draw::image_of(&p)
                .save(folder.join(format!("{name}.png")))
                .map_err(io::Error::other)?;
            count += 1;
        }
    }
    std::fs::write(folder.join("icon.png"), draw::BADGE)?;
    println!(
        "lang={} rendered={count} cjk={}",
        lang.code(),
        fonts.has_cjk()
    );
    Ok(())
}
pub fn bench(n: usize) {
    let mut text = draw::Text::default();
    fixture::benchmark(n, |tasks| {
        let v = View {
            online: true,
            tasks: tasks.into(),
            ..Default::default()
        };
        let l = v.layout(Screen::default().logical());
        let pix = paint::render(&v, &l, &mut text, 2., (l.w, l.h), 1.);
        std::hint::black_box(pix);
    });
}

/// Commit one synthetic milestone at a time and time the whole app path up to
/// the first native submission containing a changed number. No Codex writes.
/// Test all rows in the expanded list when some are hidden in compact mode.
pub fn native_benchmark(mut host: impl crate::presentation::Native, n: usize) -> io::Result<()> {
    use crate::{app::desktop::Desk, features::observer::Watch};
    use std::time::{Duration, Instant};
    let started = Instant::now();
    let mut batches = Vec::new();
    for size in [1usize, 3, 6] {
        let file = fixture::Fixture::new(size);
        let tmp = tempfile::tempdir()?;
        let mut desk = Desk::new(tmp.path().to_owned(), true, host.screens());
        desk.v.native_blur = host.native_blur();
        desk.v.appearance = host.appearance();
        if size > 3 {
            desk.page(Page::List);
        }
        let mut samples = Vec::new();
        let mut observed = Vec::new();
        let watch = Watch::start(file.tmp.path().to_owned(), host.wake());
        let mut last = Instant::now();
        let mut writes = 0;
        let mut measured = 0usize;
        loop {
            if last.elapsed() > Duration::from_secs(4) {
                return Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    "no task change received",
                ));
            }
            if let Some(update) = watch.take() {
                if update.tasks.len() != size || !update.online {
                    return Err(io::Error::other("unexpected live task count"));
                }
                let count = update.tasks.iter().map(|t| t.work as usize).sum::<usize>();
                if count != writes {
                    continue;
                }
                let t = started.elapsed().as_millis() as i64;
                let index = writes.saturating_sub(1) % size;
                let old = desk.v.tasks.get(index).map(|task| desk.v.number(task));
                let expected = update.tasks[index].percent;
                if writes > 0 && old != Some(expected) {
                    observed.push(last.elapsed().as_micros() as u64);
                }
                desk.update(update, t);
                let mut stamp = t;
                loop {
                    if let Some(pix) = desk.render(stamp) {
                        host.present(
                            desk.frame,
                            desk.layout.r * desk.screen.unit,
                            desk.screen,
                            true,
                            &pix,
                        );
                        host.set_visible(true);
                    }
                    let value = desk.v.number(&desk.v.tasks[index]);
                    if writes == 0 || old == Some(expected) {
                        break;
                    }
                    if value != old.unwrap() {
                        if index >= desk.layout.visible {
                            return Err(io::Error::other("benchmark row not visible"));
                        }
                        samples.push(last.elapsed().as_micros() as u64);
                        measured += 1;
                        break;
                    }
                    if last.elapsed() > Duration::from_secs(3) {
                        return Err(io::Error::other("number did not advance"));
                    }
                    let _ = host.events(16, false, false);
                    stamp = started.elapsed().as_millis() as i64;
                }
                if !host.verify(0) {
                    return Err(io::Error::other("invalid native window"));
                }
                if writes == n {
                    break;
                }
                file.milestone(writes % size, writes + 1, writes / size + 2);
                writes += 1;
                last = Instant::now();
            }
            let _ = host.events(260, false, false);
        }
        if measured < 1 {
            return Err(io::Error::other("no numeric change was displayed"));
        }
        samples.sort_unstable();
        observed.sort_unstable();
        let entry = serde_json::json!({"tasks":size,"commits":writes,"numeric_changes":measured,
            "reader_p95_ms":observed[(measured*95).div_ceil(100)-1] as f64/1000.,
            "p50_ms":samples[measured/2] as f64/1000.,"p95_ms":samples[(measured*95).div_ceil(100)-1] as f64/1000.,
            "max_ms":samples[measured-1]as f64/1000.});
        println!("{entry}");
        batches.push(entry);
    }
    if let Some(path) = std::env::var_os("ISLAND_BENCH_REPORT") {
        std::fs::write(path, serde_json::to_vec_pretty(&batches)?)?
    }
    Ok(())
}

pub(crate) fn probe() {
    let mut db = crate::features::codex::Reader::new(crate::features::codex::home());
    let mut ledger = crate::features::progress::Ledger::default();
    let start = std::time::Instant::now();
    let at = crate::features::progress::now();
    match db.poll(at, &[], true) {
        Ok(v) => {
            ledger.update(v, at, true);
            let elapsed = start.elapsed().as_micros();
            println!(
                "{}",
                serde_json::json!({"source":db.kind,"read_us":elapsed,"tasks":ledger.tasks().into_iter().map(|t|(t.key,t.percent,t.status,t.work)).collect::<Vec<_>>()})
            )
        }
        Err(err) => {
            eprintln!("read failed: {err}");
            std::process::exit(1)
        }
    }
}
