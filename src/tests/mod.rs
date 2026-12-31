use crate::{
    app::desktop::{Command, Desk},
    app::fixture::*,
    features::codex::Reader,
    features::observer::Update,
    features::progress::*,
    infrastructure::storage::*,
    presentation::layout::*,
    presentation::Event,
    shared::geometry::*,
    shared::settings::*,
};
use rusqlite::params;
use serde_json::json;
use std::{
    fs,
    io::{Cursor, Write},
    path::Path,
};
const ZERO: Ms = 1_780_000_000_000;
fn sample(i: usize) -> Sample {
    Sample {
        id: thread_id(i),
        turn: turn_id(i),
        title: format!("项目 {i}"),
        start: ZERO + i as Ms,
        seen: ZERO + i as Ms,
        ..Default::default()
    }
}
fn tick(l: &mut Ledger, r: &Sample, from: Ms, to: Ms) {
    for step in (from..=to).step_by(10) {
        l.update(vec![r.clone()], ZERO + step * 1000, true)
    }
}
fn fixture_desk(dir: &Path, n: usize) -> Desk {
    let mut desk = Desk::new(dir.to_owned(), false, vec![Screen::default()]);
    desk.update(
        Update {
            online: true,
            tasks: demo(n),
            adapter: "test",
        },
        0,
    );
    assert!(desk.render(0).is_some());
    desk
}
fn find(d: &Desk, which: impl Fn(&Action) -> bool) -> Point {
    let el = d
        .layout
        .elements
        .iter()
        .find(|e| which(&e.action))
        .expect("action");
    Point::new(
        d.frame.x + el.b.cx() * d.screen.unit,
        d.frame.y + el.b.cy() * d.screen.unit,
    )
}
mod brand;
mod history;
mod ingestion;
mod interaction;
mod languages;
mod progress;
mod rendering;
mod storage;
mod walkthrough;
