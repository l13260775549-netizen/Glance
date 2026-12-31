use crate::{
    config::*,
    desktop::{Command, Desk, Event},
    estimate::{Kind as Signal, Timeline},
    fixture::*,
    geometry::*,
    layout::*,
    model::*,
    source::Reader,
    watch::Update,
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
#[test]
fn progress_is_gated_by_real_events() {
    let mut r = sample(0);
    assert_eq!(r.progress(), 1);
    r.seen += 120_000;
    assert_eq!(r.progress(), 1);
    r.work = 1;
    let mut history = Timeline::default();
    history.record(r.start, r.seen, 900, Signal::Work);
    r.evidence = history.evidence();
    assert!((2..100).contains(&r.progress()));
    r.work = u32::MAX;
    r.seen += 100_000_000;
    assert!(r.progress() < 100);
    r.plan = Some((5, 5));
    assert!(r.progress() < 100);
    r.stage = Stage::Done;
    assert_eq!(r.progress(), 100);
}
#[test]
fn progress_is_monotone_and_stops_on_wait() {
    let mut r = sample(0);
    r.plan = Some((2, 4));
    let mut l = Ledger::default();
    l.update(vec![r.clone()], ZERO, true);
    let p = l.tasks()[0].percent;
    assert!((45..=55).contains(&p));
    r.plan = Some((1, 12));
    tick(&mut l, &r, 10, 80);
    assert_eq!(l.tasks()[0].percent, p);
    r.plan = Some((12, 12));
    r.stage = Stage::Waiting;
    tick(&mut l, &r, 90, 280);
    assert_eq!(l.tasks()[0].percent, p);
    assert_eq!(l.tasks()[0].status, Status::Wait);
    r.stage = Stage::Working;
    l.update(vec![r], ZERO + 285_000, true);
    assert_eq!(l.tasks()[0].status, Status::Run);
}
#[test]
fn alerts_wait_for_samples_freeze_and_recover() {
    let mut l = Ledger::default();
    let mut r = sample(0);
    tick(&mut l, &r, 0, 90);
    assert_eq!(l.tasks()[0].status, Status::Run);
    r.step_median = 20_000;
    tick(&mut l, &r, 100, 110);
    assert_eq!(l.tasks()[0].status, Status::Slow);
    let p = l.tasks()[0].percent;
    tick(&mut l, &r, 120, 180);
    assert_eq!(l.tasks()[0].status, Status::Stuck);
    assert_eq!(l.tasks()[0].percent, p);
    r.seen = ZERO + 185_000;
    r.work = 1;
    l.update(vec![r], ZERO + 186_000, true);
    assert_eq!(l.tasks()[0].status, Status::Run);
}
#[test]
fn long_operation_extends_threshold() {
    let mut l = Ledger::default();
    let mut r = sample(0);
    r.live_tool = true;
    r.step_median = 150_000;
    tick(&mut l, &r, 0, 400);
    assert_eq!(l.tasks()[0].status, Status::Run);
    tick(&mut l, &r, 410, 450);
    assert_eq!(l.tasks()[0].status, Status::Stuck)
}
#[test]
fn disconnected_sleep_does_not_invent_an_alert() {
    let mut l = Ledger::default();
    let mut r = sample(0);
    r.work = 3;
    tick(&mut l, &r, 0, 170);
    let p = l.tasks()[0].percent;
    l.update(vec![], ZERO + 171000, false);
    assert_eq!(l.tasks()[0].status, Status::Sync);
    assert_eq!(l.tasks()[0].percent, p);
    tick(&mut l, &r, 180, 200);
    assert_eq!(l.tasks()[0].status, Status::Run);
    tick(&mut l, &r, 900, 990);
    assert_eq!(l.tasks()[0].status, Status::Run);
}
#[test]
fn completion_is_per_turn_and_expires() {
    let rows: Vec<_> = (0..6).rev().map(sample).collect();
    let mut l = Ledger::default();
    l.update(rows.clone(), ZERO + 100, true);
    let order: Vec<_> = l.tasks().iter().map(|t| t.id.clone()).collect();
    assert_eq!(order, (0..6).map(thread_id).collect::<Vec<_>>());
    let mut done = rows;
    done[4].stage = Stage::Done;
    done[0].stage = Stage::Failed;
    done[1].stage = Stage::Cancelled;
    l.update(done.clone(), ZERO + 500, true);
    assert_eq!(l.tasks()[1].percent, 100);
    assert_eq!(l.tasks()[5].status, Status::Failed);
    assert!(l.tasks()[4].percent < 100);
    l.update(done.clone(), ZERO + 500 + HOLD - 1, true);
    assert_eq!(l.tasks().len(), 6);
    l.update(done.clone(), ZERO + 500 + HOLD, true);
    assert_eq!(l.tasks().len(), 3);
    assert_eq!(l.tasks()[1].key, "C");
    done[4].stage = Stage::Working;
    done[4].turn = turn_id(88);
    done[4].start = ZERO + 5000;
    l.update(done, ZERO + 5000, true);
    assert_eq!(l.tasks().last().unwrap().percent, 1)
}
#[test]
fn cold_boot_ignores_history_and_phantoms() {
    let mut l = Ledger::default();
    let mut old = sample(2);
    old.stage = Stage::Done;
    let mut past = sample(3);
    past.start -= 3_600_000;
    past.seen = past.start;
    let mut bad = sample(4);
    bad.turn = "ignored".into();
    l.update(
        vec![old, past, bad, sample(0), sample(0)],
        ZERO + 1000,
        true,
    );
    assert_eq!(l.tasks().len(), 1);
}
#[test]
fn duplicate_titles_and_url_validation() {
    let mut l = Ledger::default();
    let a = sample(0);
    let mut b = sample(1);
    b.title = a.title.clone();
    l.update(vec![a, b], ZERO + 10, true);
    assert_ne!(l.tasks()[0].title, l.tasks()[1].title);
    assert_eq!(
        link(&thread_id(2)).unwrap(),
        format!("codex://threads/{}", thread_id(2))
    );
    for bad in [
        "https://example.org",
        "../",
        "00000000-0000-1111-2222-44444444444/",
        "aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa?param",
        "",
    ] {
        assert!(link(bad).is_none())
    }
}
#[test]
fn sqlite_incremental_live_read_is_private() {
    let f = Fixture::new(3);
    let mut d = Reader::new(f.tmp.path().into());
    let t = now();
    let dir = f.tmp.path();
    let prefs = fs::read(dir.join("state_5.sqlite")).unwrap();
    let before = f.state.total_changes();
    let rows = d.poll(t, &[], true).unwrap();
    assert_eq!(rows.len(), 3);
    assert_eq!(d.kind, "sqlite");
    let ids = (0..3).map(thread_id).collect::<Vec<_>>();
    f.item(0, 1, "commandExecution");
    f.item(0, 2, "token_count");
    f.item(2, 1, "agentMessage");
    for _ in 0..4 {
        let r = d.poll(t + 100, &ids, true).unwrap();
        assert_eq!(r.iter().find(|r| r.id == ids[0]).unwrap().work, 1);
    }
    f.stage(1, "completed");
    let r = d.poll(t + 1000, &ids, false).unwrap();
    assert_eq!(r.iter().filter(|s| s.stage == Stage::Done).count(), 1);
    assert_eq!(fs::read(dir.join("state_5.sqlite")).unwrap(), prefs);
    assert_eq!(f.state.total_changes(), before);
}
#[test]
fn actual_subagent_does_not_finish_main_task() {
    let f = Fixture::new(3);
    f.state
        .execute(
            "UPDATE threads SET source=?1,thread_source='subagent',agent_path='child' WHERE id=?2",
            params![
                json!({"subagent":{"thread_spawn":{"parent_thread_id":thread_id(0)}}}).to_string(),
                thread_id(1)
            ],
        )
        .unwrap();
    f.state
        .execute(
            "UPDATE threads SET thread_source='guardian_review' WHERE id=?",
            [thread_id(2)],
        )
        .unwrap();
    f.item(1, 1, "fileChange");
    f.stage(1, "completed");
    let r = Reader::new(f.tmp.path().into())
        .poll(now(), &[], true)
        .unwrap();
    assert_eq!(r.len(), 1);
    assert_eq!(r[0].work, 1);
    assert_eq!(r[0].stage, Stage::Working);
}
#[test]
fn structured_plan_and_pending_command() {
    let f = Fixture::new(1);
    f.item(0, 1, "planUpdate");
    f.item(0, 2, "commandExecution");
    f.history
        .execute(
            "UPDATE thread_items SET item_json=? WHERE rollout_ordinal=1",
            [r#"{"plan":[{"status":"completed"},{"status":"pending"}]}"#],
        )
        .unwrap();
    f.history
        .execute(
            "UPDATE thread_items SET completed_at_ms=NULL WHERE rollout_ordinal=2",
            [],
        )
        .unwrap();
    let mut d = Reader::new(f.tmp.path().into());
    let rows = d.poll(now(), &[], false).unwrap();
    assert_eq!(rows[0].plan, Some((1, 2)));
    assert!(rows[0].live_tool);
    assert_eq!(rows[0].work, 0);
    f.history.execute("UPDATE thread_items SET completed_at_ms=?,updated_at_ordinal=3 WHERE rollout_ordinal=2",[now()]).unwrap();
    let r = d.poll(now(), &[], false).unwrap();
    assert!(!r[0].live_tool);
    assert_eq!(r[0].work, 1)
}
#[test]
fn rollout_compat_partial_lines_and_large_payloads() {
    let f = Fixture::new(1);
    drop(f.history);
    fs::remove_file(f.tmp.path().join("thread_history_1.sqlite")).unwrap();
    let dir = f.tmp.path().join("sessions");
    fs::create_dir(&dir).unwrap();
    let path = dir.join("rollout-test.jsonl");
    f.state
        .execute(
            "UPDATE threads SET rollout_path=?",
            [path.to_string_lossy()],
        )
        .unwrap();
    let mut out = fs::File::create(path).unwrap();
    let t = time::OffsetDateTime::now_utc()
        .format(&time::format_description::well_known::Rfc3339)
        .unwrap();
    let record = |kind: &str, payload: serde_json::Value| {
        json!({"timestamp":t,"type":kind,"payload":payload}).to_string()
    };
    writeln!(
        out,
        "{}",
        record("session_meta", json!({"id":thread_id(0),"source":"vscode"}))
    )
    .unwrap();
    writeln!(
        out,
        "{}",
        record(
            "event_msg",
            json!({"type":"task_started","turn_id":turn_id(0)})
        )
    )
    .unwrap();
    writeln!(
        out,
        "{}",
        record(
            "response_item",
            json!({"type":"message","content":"X".repeat(180000)})
        )
    )
    .unwrap();
    writeln!(
        out,
        "{}",
        record(
            "event_msg",
            json!({"type":"task_complete","turn_id":turn_id(44)})
        )
    )
    .unwrap();
    let finish = record(
        "event_msg",
        json!({"type":"task_complete","turn_id":turn_id(0)}),
    );
    out.write_all(&finish.as_bytes()[..22]).unwrap();
    let mut d = Reader::new(f.tmp.path().into());
    let a = d.poll(now(), &[], true).unwrap();
    assert_eq!(a.len(), 1);
    assert_eq!(a[0].stage, Stage::Working);
    writeln!(out, "{}", &finish[22..]).unwrap();
    let b = d.poll(now(), &[thread_id(0)], true).unwrap();
    assert_eq!(b[0].stage, Stage::Done);
}
#[test]
fn settings_isolated_corrupt_and_limits() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("settings.json");
    fs::write(&path, "broken").unwrap();
    assert_eq!(Config::load(tmp.path()), Config::default());
    fs::write(
        &path,
        r#"{"scale":20,"transparency":205,"pin":false,"locked":true}"#,
    )
    .unwrap();
    let mut cfg = Config::load(tmp.path());
    assert_eq!((cfg.scale, cfg.transparency), (60, 100));
    assert!(!cfg.pin && cfg.locked);
    cfg.pos.edge = Edge::Right;
    cfg.launch = Launch::Follow;
    cfg.save(tmp.path()).unwrap();
    assert_eq!(Config::load(tmp.path()), cfg);
    let hold = lock(tmp.path()).unwrap();
    assert!(lock(tmp.path()).is_err());
    drop(hold);
    assert!(lock(tmp.path()).is_ok())
}
#[test]
fn avatar_allowed_formats_only_and_source_unmodified() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let orig = image::RgbaImage::from_fn(17, 11, |x, _| image::Rgba([x as u8, 4, 6, 255]));
    for format in [
        image::ImageFormat::Png,
        image::ImageFormat::Jpeg,
        image::ImageFormat::WebP,
    ] {
        let mut buf = Cursor::new(vec![]);
        image::DynamicImage::ImageRgba8(orig.clone())
            .write_to(&mut buf, format)
            .unwrap();
        let path = dir.join("original");
        fs::write(&path, buf.get_ref()).unwrap();
        let p = read_avatar(&path).unwrap();
        assert_eq!(p.dimensions(), (256, 256));
        save_avatar(dir, Some(&p)).unwrap();
        save_avatar(dir, None).unwrap();
        assert!(!dir.join("avatar.png").exists());
        assert_eq!(&fs::read(&path).unwrap(), buf.get_ref())
    }
    assert!(decode_avatar(b"not an image").is_err())
}
#[test]
fn clipboard_validates_stride_and_orientation() {
    let mut bytes = vec![0; 56];
    bytes[0] = 40;
    bytes[4] = 2;
    bytes[8] = 2;
    bytes[14] = 24;
    bytes[40..46].copy_from_slice(&[0, 0, 255, 0, 0, 255]);
    bytes[48..54].copy_from_slice(&[255, 0, 0, 255, 0, 0]);
    let pic = crate::clipboard::dib(&bytes).unwrap();
    assert!(pic[(0, 0)][2] > 245);
    assert!(pic[(0, 255)][0] > 245);
    assert!(crate::clipboard::dib(&bytes[..48]).is_err());
    bytes[6] = 255;
    assert!(crate::clipboard::dib(&bytes).is_err())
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
#[test]
fn drag_and_lock_never_misfire() {
    let dir = tempfile::tempdir().unwrap();
    let mut d = fixture_desk(dir.path(), 3);
    let click = find(&d, |a| matches!(a, Action::Jump(..)));
    d.event(Event::Down(click), 10);
    let dest = Point::new(28., 330.);
    d.event(Event::Move(dest), 20);
    d.render(25);
    assert_eq!(d.event(Event::Up(dest), 30), Command::None);
    assert!(d.v.cfg.pos.vertical);
    assert_eq!(d.v.cfg.pos.edge, Edge::Left);
    d.exec(Action::Lock);
    d.render(400);
    let before = d.v.cfg.pos;
    let click = find(&d, |a| matches!(a, Action::Jump(..)));
    let move_to = Point::new(350., 155.);
    d.event(Event::Down(click), 600);
    d.event(Event::Move(move_to), 620);
    assert_eq!(d.event(Event::Up(move_to), 640), Command::None);
    assert_eq!(d.v.cfg.pos, before);
    d.event(Event::Down(click), 700);
    assert_eq!(
        d.event(Event::Up(click), 710),
        Command::Open(link(&d.v.tasks[0].id).unwrap())
    );
}
#[test]
fn race_between_press_and_release_is_safe() {
    let dir = tempfile::tempdir().unwrap();
    let mut d = fixture_desk(dir.path(), 2);
    let click = find(&d, |a| matches!(a, Action::Jump(..)));
    d.event(Event::Down(click), 1);
    let mut rows = demo(2);
    rows[0].turn = turn_id(72);
    d.update(
        Update {
            online: true,
            adapter: "test",
            tasks: rows,
        },
        30,
    );
    assert_eq!(d.event(Event::Up(click), 35), Command::None);
    d.render(400);
    let avatar = find(&d, |a| a == &Action::Avatar);
    d.event(Event::Down(avatar), 500);
    assert_eq!(d.event(Event::Up(avatar), 501), Command::None);
    assert_eq!(d.v.page, Page::Avatar);
}
#[test]
fn every_visible_task_opens_its_own_chat() {
    let dir = tempfile::tempdir().unwrap();
    let mut d = fixture_desk(dir.path(), 6);
    for i in 0..6 {
        d.page(Page::List);
        d.render(600);
        d.render(1000);
        let id = d.v.tasks[i].id.clone();
        let p = find(&d, |a| matches!(a,Action::Jump(k,_) if *k==id));
        d.event(Event::Down(p), 1200);
        assert_eq!(
            d.event(Event::Up(p), 1201),
            Command::Open(link(&id).unwrap())
        );
    }
}
#[test]
fn pin_lock_sliders_restore_and_alt_scroll_persist() {
    let dir = tempfile::tempdir().unwrap();
    let mut d = fixture_desk(dir.path(), 1);
    d.event(Event::Menu, 100);
    d.render(105);
    d.render(600);
    assert_eq!(d.v.page, Page::Settings);
    for a in [Action::Pin, Action::Lock, Action::Motion] {
        d.exec(a);
    }
    assert!(!d.v.cfg.pin && d.v.cfg.locked && d.v.cfg.reduce_motion);
    for a in [Action::Zoom, Action::Glass] {
        let p = find(&d, |b| *b == a);
        d.event(Event::Down(p), 601);
        let far = Point::new(p.x + 300., p.y);
        d.event(Event::Move(far), 606);
        d.event(Event::Up(far), 610);
    }
    let c = Config::load(dir.path());
    assert_eq!((c.scale, c.transparency), (200, 100));
    assert_eq!(d.v.tasks[0].percent, 76);
    d.exec(Action::Reset);
    d.event(Event::Escape, 900);
    d.event(Event::Wheel(-1., true), 1000);
    d.render(1400);
    assert_eq!(Config::load(dir.path()).scale, 99);
    assert_eq!(d.v.cfg.transparency, 20);
}
#[test]
fn avatar_preview_cancel_apply_reset() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let mut d = fixture_desk(root, 0);
    let source = root.join("face.png");
    crate::draw::icon(96).save(&source).unwrap();
    d.event(Event::Drop(source.clone()), 150);
    assert_eq!(d.v.page, Page::Avatar);
    assert!(d.v.draft.is_some() && d.v.avatar.is_none());
    d.exec(Action::Cancel);
    assert!(!root.join("avatar.png").exists());
    assert!(d.v.draft.is_none());
    d.event(Event::Drop(source.clone()), 200);
    d.exec(Action::Apply);
    assert!(d.v.avatar.is_some());
    let mut d = fixture_desk(root, 3);
    assert!(d.v.avatar.is_some());
    d.exec(Action::Avatar);
    d.exec(Action::Restore);
    d.exec(Action::Apply);
    assert!(d.v.avatar.is_none() && !root.join("avatar.png").exists() && source.is_file())
}
#[test]
fn geometry_all_sides_and_monitor_unplug() {
    let screen = Screen::default();
    let mut pos = Position::default();
    for (x, y, edge) in [
        (800., 8., Edge::Top),
        (1399., 300., Edge::Right),
        (400., 865., Edge::Bottom),
        (40., 550., Edge::Left),
        (710., 420., Edge::Free),
    ] {
        pos = screen.dock(Point::new(x, y), pos, 190., 58.);
        assert_eq!(pos.edge, edge);
        let b = screen.frame(pos, 750., 400.);
        assert!(b.x >= 8. && b.y >= 8. && b.right() <= 1432. && b.bottom() <= 866.)
    }
    let portrait = Screen {
        id: 22,
        area: rect(-1000., -330., 1000., 1740.),
        unit: 1.25,
        pixels: 1.25,
    };
    pos = portrait.dock(Point::new(-500., 500.), pos, 180., 55.);
    assert!(pos.vertical);
    assert_eq!(pos.edge, Edge::Free);
    let dir = tempfile::tempdir().unwrap();
    let mut d = fixture_desk(dir.path(), 1);
    d.v.cfg.pos = pos;
    d.v.cfg.locked = true;
    d.set_screens(vec![screen, portrait]);
    d.render(5);
    assert!(d.frame.right() < 0.);
    d.set_screens(vec![screen]);
    d.render(7);
    assert!(d.frame.x > 0. && d.v.cfg.locked && !d.v.cfg.pos.vertical);
}
#[test]
fn multitask_layout_limits_and_alert_counts() {
    for w in [320., 640., 1920.] {
        for zoom in [60, 100, 200] {
            for side in [false, true] {
                let mut view = View {
                    tasks: demo(6),
                    online: true,
                    ..Default::default()
                };
                view.cfg.scale = zoom;
                view.cfg.pos.vertical = side;
                let l = view.layout(rect(0., 0., w, 650.));
                assert!(l.w <= w && l.h <= 650. && l.font >= 12.);
                assert!((1..=3).contains(&l.visible));
                let hidden = &view.tasks[l.visible..];
                let info = l
                    .elements
                    .iter()
                    .find_map(|e| {
                        if let Kind::More(n, r, a) = e.kind {
                            Some((n, r, a))
                        } else {
                            None
                        }
                    })
                    .unwrap();
                assert_eq!(
                    info,
                    (
                        hidden.len(),
                        hidden.iter().filter(|t| t.status.alert()).count(),
                        hidden.iter().filter(|t| t.status == Status::Wait).count()
                    )
                );
                for e in &l.elements {
                    assert!(
                        e.b.right() <= l.w + 1.
                            && e.b.bottom() <= l.h + 1.
                            && e.b.x >= -0.5
                            && e.b.y >= -0.5,
                        "{e:?}"
                    );
                    if let Kind::Tile(_) = e.kind {
                        assert!(e.b.w >= 90., "{e:?}")
                    }
                }
            }
        }
    }
}
#[test]
fn list_scroll_and_more_finds_hidden_items() {
    let dir = tempfile::tempdir().unwrap();
    let mut d = fixture_desk(dir.path(), 28);
    d.exec(Action::ShowList);
    d.render(1);
    d.render(600);
    assert!(d.layout.visible < 28);
    for t in 0..30 {
        d.event(Event::Wheel(-1., false), 601 + t);
        d.render(640 + t);
    }
    assert_eq!(d.layout.offset, 28 - d.layout.visible);
    assert!(d
        .layout
        .elements
        .iter()
        .any(|e| matches!(e.kind, Kind::Row(27))));
    d.event(Event::Outside, 700);
    assert_eq!(d.v.page, Page::Mini);
}
#[test]
fn animation_anchor_and_reduce_motion() {
    let mut m = Motion::default();
    m.target(162., 40., 0, false, false, false);
    assert!(!m.active(0));
    m.target(354., 84., 1, true, false, false);
    assert_eq!(m.current(1), (162., 40.));
    assert!(m.active(460));
    let middle = m.current(130);
    assert!(middle.0 > 162. && middle.0 < 354. && middle.1 > 40.);
    let p = Position {
        edge: Edge::Right,
        ..Default::default()
    };
    let s = Screen::default();
    let prior = s.frame(p, 162., 40.);
    for t in 1..460 {
        let (w, h) = m.current(t);
        let b = s.frame(p, w, h);
        assert_eq!(b.right(), prior.right())
    }
    assert_eq!(m.current(461), (354., 84.));
    m.target(162., 40., 500, false, true, false);
    assert_eq!(m.current(501), (162., 40.));
    assert!(!m.active(610))
}
#[test]
fn render_stops_at_rest_and_transparency_only_affects_base() {
    let tmp = tempfile::tempdir().unwrap();
    let mut d = fixture_desk(tmp.path(), 0);
    assert!(d.render(1500).is_none());
    d.event(Event::Focus(true), 1800);
    d.render(1801);
    let initial = d.frame.w;
    d.render(2300);
    assert!(d.frame.w > initial);
    assert!(d.render(5000).is_none());
    let mut fonts = crate::draw::Text::default();
    let mut view = View {
        online: true,
        tasks: demo(1),
        native_blur: true,
        ..Default::default()
    };
    let l = view.layout(Screen::default().logical());
    let mut masks = vec![];
    for transparency in [0, 20, 100] {
        view.cfg.transparency = transparency;
        let p = crate::paint::render(&view, &l, &mut fonts, 2., (l.w, l.h), 1.);
        assert_eq!(p.pixel(65, 57).unwrap().alpha(), 255);
        masks.push(p.pixel(200, 15).unwrap().alpha());
        assert_eq!(p.pixel(0, 0).unwrap().alpha(), 0)
    }
    assert!(masks[0] > masks[1] && masks[1] > masks[2]);
    assert_eq!(view.tasks[0].percent, 76)
}

#[test]
fn back_to_back_turns_keep_the_confirmed_result() {
    let f = Fixture::new(1);
    let mut reader = Reader::new(f.tmp.path().to_owned());
    let mut ledger = Ledger::default();
    let at = now();
    let first = reader.poll(at, &[], true).unwrap();
    ledger.update(first, at, true);
    f.stage(0, "completed");
    f.history
        .execute(
            "INSERT INTO thread_turns VALUES(?,?,'inProgress',?,NULL,2)",
            params![thread_id(0), turn_id(22), at / 1000],
        )
        .unwrap();
    let second = reader.poll(at + 100, &ledger.active_ids(), true).unwrap();
    ledger.update(second, at + 100, true);
    let tasks = ledger.tasks();
    assert_eq!(tasks.len(), 2);
    assert_eq!(tasks[0].status, Status::Done);
    assert_eq!(tasks[0].percent, 100);
    assert_eq!(tasks[1].turn, turn_id(22));
    assert!(tasks[1].percent < 100)
}
#[test]
fn offline_does_not_drop_active_task_or_mark_it_done() {
    let mut ledger = Ledger::default();
    ledger.update(vec![sample(0)], ZERO + 10, true);
    for i in 1..301 {
        ledger.update(vec![], ZERO + i * 1000, false)
    }
    assert_eq!(ledger.tasks().len(), 1);
    assert_eq!(ledger.tasks()[0].status, Status::Sync);
    let mut r = sample(0);
    r.work = 4;
    r.seen = ZERO + 312000;
    ledger.update(vec![r], ZERO + 312000, true);
    assert_eq!(ledger.tasks()[0].status, Status::Run);
}
#[test]
fn dragging_slider_past_minimum_stops_at_zero() {
    let tmp = tempfile::tempdir().unwrap();
    let mut d = fixture_desk(tmp.path(), 1);
    d.exec(Action::Settings);
    d.render(50);
    d.render(500);
    let p = find(&d, |a| matches!(a, Action::Glass));
    let q = Point::new(p.x - 500., p.y);
    d.event(Event::Down(p), 600);
    d.event(Event::Up(q), 620);
    assert_eq!(d.v.cfg.transparency, 0);
    assert_eq!(d.v.tasks.len(), 1)
}

#[test]
fn progress_merges_bursts_without_swallowing_later_milestones() {
    let mut path = Timeline::default();
    let mut r = sample(0);
    path.record(ZERO, ZERO + 1000, 10, Signal::Work);
    let first = path.evidence();
    for i in 0..300 {
        path.record(ZERO, ZERO + 1000, 10, Signal::Work);
        r.work = i + 1;
        r.evidence = path.evidence();
        assert_eq!(r.evidence, first);
        assert!(r.progress() <= 3);
    }
    let mut ticks = Vec::new();
    for i in 1..=240 {
        let at = ZERO + i * 5000;
        path.record(ZERO, at, 100, Signal::Work);
        r.evidence = path.evidence();
        r.seen = at;
        ticks.push(r.progress());
    }
    assert!(ticks.windows(2).all(|p| p[1] >= p[0]));
    assert!(ticks[1] <= 10);
    assert!(ticks[3] < 20);
    assert!(ticks[11] < 50);
    assert!(ticks[119] > ticks[59] && ticks[239] > ticks[119]);
    assert!((83..=97).contains(&ticks[239]));
    ticks.dedup();
    assert!(ticks.len() >= 36, "insufficient resolution: {ticks:?}");
}

#[test]
fn early_limit_covers_all_kinds_and_later_distinct_phases_count_once() {
    let measure = |kinds: &[Signal], dt| {
        let mut observed = Timeline::default();
        for (i, kind) in kinds.iter().enumerate() {
            let at = dt * (i + 1) as i64 / kinds.len() as i64;
            observed.record(ZERO, ZERO + at, at, *kind);
        }
        observed.evidence().estimate(Default::default())
    };
    for ms in [1_000, 5_000, 10_000] {
        for signals in [
            vec![Signal::Thought],
            vec![Signal::Message, Signal::Work, Signal::Output],
            vec![Signal::Parallel, Signal::Work, Signal::Output],
            vec![Signal::Work; 300],
        ] {
            assert!(measure(&signals, ms) <= 1 + (ms / 1_000 * 8 / 10).max(1) as u8);
        }
    }
    let repeats = measure(&[Signal::Work; 10], 20_000);
    let stages = measure(&[Signal::Thought, Signal::Message, Signal::Work], 20_000);
    assert!(repeats < stages && stages < 30);
    assert_eq!(stages, measure(&[Signal::Work, Signal::Output], 20_000));
    assert_eq!(stages, measure(&[Signal::Thought], 20_000));
    assert_eq!(repeats, measure(&[Signal::Work; 300], 20_000));
}

#[test]
fn one_late_event_does_not_bank_a_silent_hour() {
    let mut events = Timeline::default();
    events.record(ZERO, ZERO + 3_600_000, 5, Signal::Work);
    let mut r = sample(0);
    r.seen += 3_600_000;
    r.evidence = events.evidence();
    assert!(r.progress() <= 12);
    let p = r.progress();
    r.seen += 900_000;
    r.work = 1000;
    assert_eq!(p, r.progress());
    let mut confirmed = Timeline::default();
    confirmed.record(ZERO, ZERO + 3_600_000, 90_000, Signal::Work);
    r.evidence = confirmed.evidence();
    assert!(r.progress() > p);
}

#[test]
fn normal_plan_uses_exact_fractions_and_only_success_reaches_100() {
    let mut l = Ledger::default();
    let mut r = sample(0);
    for (i, n) in [1, 25, 50, 75, 99].into_iter().enumerate() {
        r.plan = Some((i as u32, 4));
        r.work = 500;
        r.seen += 3_000;
        l.update(vec![r.clone()], r.seen, true);
        assert_eq!(l.tasks()[0].percent, n);
        assert_eq!(r.progress(), n);
    }
    r.stage = Stage::Done;
    l.update(vec![r.clone()], r.seen + 50, true);
    assert_eq!(l.tasks()[0].percent, 100);
    r.stage = Stage::Working;
    for (done, total, expected) in [(1, 3, 33), (2, 3, 67), (1, 1, 99), (u32::MAX, u32::MAX, 99)] {
        r.plan = Some((done, total));
        assert_eq!(r.progress(), expected);
    }
}

#[test]
fn expanded_plan_uses_remaining_steps_without_a_long_plateau() {
    let mut l = Ledger::default();
    let mut r = sample(0);
    let mut path = vec![];
    for (done, total) in [(2, 4), (1, 12), (2, 12), (3, 12), (11, 12), (12, 12)] {
        r.plan = Some((done, total));
        r.seen += 5000;
        l.update(vec![r.clone()], r.seen, true);
        path.push(l.tasks()[0].percent);
    }
    assert_eq!(&path[..2], &[50, 50]);
    assert!(path[1..].windows(2).all(|s| s[1] > s[0]), "{path:?}");
    assert_eq!(path[5], 99);
}

#[test]
fn no_speculative_gain_on_failure_cancellation_or_disconnect() {
    for (stage, online) in [
        (Stage::Cancelled, true),
        (Stage::Failed, true),
        (Stage::Working, false),
    ] {
        let mut l = Ledger::default();
        let mut r = sample(0);
        r.plan = Some((1, 4));
        l.update(vec![r.clone()], ZERO, true);
        r.stage = stage;
        r.plan = Some((4, 4));
        r.answering = true;
        l.update(vec![r], ZERO + 2000, online);
        assert_eq!(l.tasks()[0].percent, 25);
        assert_ne!(l.tasks()[0].status, Status::Done);
    }
}

#[test]
fn sqlite_phase_ignores_intermediate_delivery_and_follow_up_work() {
    let f = Fixture::new(6);
    let mut db = Reader::new(f.tmp.path().into());
    for (i, data) in [
        r#"{"phase":"final_answer","delivery":"async"}"#,
        r#"{"phase":"commentary"}"#,
        r#"{"phase":"partial_answer"}"#,
        r#"{"phase":"final_answer","delivery":null}"#,
        r#"{"phase":"final_answer"}"#,
        r#"{"phase":"final_answer"}"#,
    ]
    .into_iter()
    .enumerate()
    {
        f.item(i, 1, "agentMessage");
        f.history
            .execute(
                "UPDATE thread_items SET item_json=?1 WHERE thread_id=?2",
                params![data, thread_id(i)],
            )
            .unwrap();
    }
    f.item(4, 2, "commandExecution");
    f.item(5, 2, "commandExecution");
    f.history.execute("UPDATE thread_items SET completed_at_ms=NULL, rollout_ordinal=0 WHERE thread_id=?1 AND rollout_ordinal=2",[thread_id(5)]).unwrap();
    let rows = db.poll(now(), &[], true).unwrap();
    assert_eq!(rows.len(), 6);
    for r in rows {
        if r.id == thread_id(3) {
            assert_eq!(r.progress(), 98);
            assert!(r.answering);
        } else {
            assert!(
                r.progress() < 50,
                "async, partial, pending and superseded finishes are weak evidence"
            );
        }
    }
}

#[test]
fn sqlite_same_ordinal_change_is_counted_once_and_does_not_advance_on_poll() {
    let f = Fixture::new(1);
    f.item(0, 1, "commandExecution");
    f.item(0, 2, "commandExecution");
    f.history
        .execute(
            "UPDATE thread_items SET completed_at_ms=NULL WHERE rollout_ordinal=1",
            [],
        )
        .unwrap();
    let mut db = Reader::new(f.tmp.path().into());
    let at = now();
    let rows = db.poll(at, &[], true).unwrap();
    assert_eq!(rows[0].work, 1);
    assert!(rows[0].live_tool);
    f.history
        .execute(
            "UPDATE thread_items SET completed_at_ms=started_at_ms+100 WHERE rollout_ordinal=1",
            [],
        )
        .unwrap();
    let actual = db.poll(at + 200, &[], true).unwrap();
    assert_eq!(actual[0].work, 2);
    assert!(!actual[0].live_tool);
    let cold = Reader::new(f.tmp.path().into())
        .poll(at + 200, &[], true)
        .unwrap();
    assert_eq!(actual[0].evidence, cold[0].evidence);
    for i in 1..=10 {
        let again = db.poll(at + i * 500, &[], true).unwrap();
        assert_eq!(actual, again);
    }
}

#[test]
fn early_mcp_or_tool_flood_stays_low_and_matches_cold_read() {
    let f = Fixture::new(2);
    let at = now() / 1000 * 1000;
    f.history
        .execute("UPDATE thread_turns SET started_at=?", [at / 1000 - 5])
        .unwrap();
    let mut db = Reader::new(f.tmp.path().into());
    for j in 0..300 {
        let kind = if j % 2 == 0 {
            "mcpToolCall"
        } else {
            "commandExecution"
        };
        f.history
            .execute(
                "INSERT INTO thread_items VALUES (?1,?2,?3,?4,?4,?4,?5,?5,'{}')",
                params![thread_id(0), turn_id(0), kind, at - 300 + j, j],
            )
            .unwrap();
        if j % 50 == 0 {
            let hot = db.poll(at, &[], false).unwrap();
            assert!(hot.iter().all(|r| r.progress() <= 6));
        }
    }
    let hot = db.poll(at, &[], true).unwrap();
    let cold = Reader::new(f.tmp.path().into())
        .poll(at, &[], true)
        .unwrap();
    let first = hot.iter().find(|r| r.id == thread_id(0)).unwrap();
    assert_eq!(hot, cold);
    assert_eq!(first.work, 300);
    assert!((2..=6).contains(&first.progress()));
    assert_eq!(
        hot.iter()
            .find(|r| r.id == thread_id(1))
            .unwrap()
            .progress(),
        1
    );
}

#[test]
fn actions_outside_current_shell_are_never_clickable() {
    let dir = tempfile::tempdir().unwrap();
    let mut d = fixture_desk(dir.path(), 6);
    d.page(Page::List);
    d.render(10);
    let p = find(&d, |a| matches!(a, Action::Jump(..)));
    assert!(!d.frame.contains(p));
    d.event(Event::Down(p), 11);
    assert_eq!(d.event(Event::Up(p), 12), Command::None);
    d.render(550);
    let point = Point::new(d.frame.x + 1., d.frame.y + 1.);
    d.event(Event::Down(point), 551);
    assert_eq!(d.event(Event::Up(point), 553), Command::None);
}
#[test]
fn avatar_does_not_flash_during_expansion() {
    let dir = tempfile::tempdir().unwrap();
    let mut d = fixture_desk(dir.path(), 0);
    d.update(
        Update {
            online: true,
            tasks: demo(1),
            adapter: "test",
        },
        10,
    );
    for t in [10, 14, 45, 101, 161, 228, 330, 342] {
        if let Some(pix) = d.render(t) {
            // The indigo field remains visible while the kitten badge grows.
            let indigo = pix
                .pixels()
                .iter()
                .filter(|p| p.red() < 95 && p.green() < 115 && p.blue() > 185 && p.alpha() > 210)
                .count();
            assert!(indigo > 180, "missing avatar at {t} ms");
        }
    }
}

#[test]
fn observer_reopens_after_the_app_returns() {
    use std::{sync::mpsc, time::Duration};
    let f = Fixture::new(3);
    let (tx, rx) = mpsc::channel();
    let w = crate::watch::Watch::start(f.tmp.path().into(), move || {
        let _ = tx.send(());
    });
    let read = || {
        rx.recv_timeout(Duration::from_secs(5)).unwrap();
        w.take().unwrap()
    };
    let initial = read();
    assert_eq!(initial.tasks.len(), 3);
    w.set_online(false);
    let frozen = read();
    assert!(!frozen.online);
    assert!(frozen.tasks.iter().all(|t| t.status == Status::Sync));
    f.item(0, 1, "commandExecution");
    f.stage(2, "completed");
    w.set_online(true);
    let returned = read();
    assert!(returned.online);
    assert_eq!(returned.tasks[0].work, 1);
    assert_eq!(returned.tasks[2].status, Status::Done);
}
#[test]
fn simultaneous_completion_keeps_running_siblings() {
    let f = Fixture::new(6);
    let mut reader = Reader::new(f.tmp.path().to_owned());
    let mut ledger = Ledger::default();
    let t = now();
    ledger.update(reader.poll(t, &[], true).unwrap(), t, true);
    f.stage(1, "completed");
    f.stage(3, "completed");
    f.stage(5, "interrupted");
    ledger.update(
        reader.poll(t + 500, &ledger.active_ids(), true).unwrap(),
        t + 500,
        true,
    );
    assert_eq!(ledger.tasks().len(), 6);
    assert_eq!(
        ledger.tasks().iter().filter(|t| t.percent == 100).count(),
        2
    );
    let view = View {
        tasks: ledger.tasks(),
        online: true,
        ..Default::default()
    };
    let l = view.layout(Screen::default().logical());
    assert!(l.ended);
    assert_eq!(l.visible, 6);
    for t in &view.tasks {
        assert!(l
            .elements
            .iter()
            .any(|el| el.action == Action::Jump(t.id.clone(), t.turn.clone())))
    }
    ledger.expire(t + HOLD + 501);
    assert_eq!(
        ledger
            .tasks()
            .iter()
            .map(|t| t.key.as_str())
            .collect::<Vec<_>>(),
        vec!["A", "C", "E"]
    );
}
#[test]
fn busy_state_never_blocks_the_writer_or_modifies_it() {
    let tmp = tempfile::tempdir().unwrap();
    let db = rusqlite::Connection::open(tmp.path().join("state_5.sqlite")).unwrap();
    db.execute_batch("PRAGMA journal_mode=DELETE; CREATE TABLE threads(id TEXT,updated_at INTEGER);BEGIN EXCLUSIVE;INSERT INTO threads VALUES('t',1);").unwrap();
    let start = std::time::Instant::now();
    let mut reader = Reader::new(tmp.path().to_owned());
    assert!(reader.poll(now(), &[], true).is_err());
    assert!(start.elapsed() < std::time::Duration::from_millis(300));
    db.execute_batch("COMMIT;").unwrap();
    assert_eq!(db.total_changes(), 1);
}

#[test]
fn mixed_adapter_indexes_only_the_missing_session_and_handles_long_control_records() {
    let f = Fixture::new(2);
    f.history
        .execute("DELETE FROM thread_turns WHERE thread_id=?", [thread_id(1)])
        .unwrap();
    let root = f.tmp.path().join("sessions");
    fs::create_dir(&root).unwrap();
    let path = root.join("only-this-one.jsonl");
    f.state
        .execute(
            "UPDATE threads SET rollout_path=? WHERE id=?",
            params![path.to_string_lossy(), thread_id(1)],
        )
        .unwrap();
    let mut file = fs::File::create(&path).unwrap();
    let at = time::OffsetDateTime::now_utc()
        .format(&time::format_description::well_known::Rfc3339)
        .unwrap();
    let rec =
        |k: &str, v: serde_json::Value| json!({"type":k,"payload":v,"timestamp":at}).to_string();
    writeln!(
        file,
        "{}",
        rec(
            "session_meta",
            json!({"source":"vscode","id":thread_id(1),"padding":"A".repeat(89000)})
        )
    )
    .unwrap();
    writeln!(
        file,
        "{}",
        rec(
            "event_msg",
            json!({"type":"task_started","turn_id":turn_id(1)})
        )
    )
    .unwrap();
    let mut db = Reader::new(f.tmp.path().to_owned());
    let rows = db.poll(now(), &[], true).unwrap();
    assert_eq!(db.kind, "mixed");
    assert_eq!(rows.len(), 2);
    let ids = vec![thread_id(0), thread_id(1)];
    writeln!(
        file,
        "{}",
        rec(
            "response_item",
            json!({"type":"function_call_output","output":"a".repeat(880000)})
        )
    )
    .unwrap();
    writeln!(file,r#"{{"timestamp":"{at}","type":"event_msg","payload":{{"type":"task_complete","turn_id":"{}","last_agent_message":"{}"}}}}"#,turn_id(1),"A".repeat(130000)).unwrap();
    let refreshed = db.poll(now(), &ids, false).unwrap();
    assert_eq!(
        refreshed.iter().find(|s| s.id == ids[1]).unwrap().stage,
        Stage::Done
    );
    assert_eq!(
        refreshed.iter().find(|s| s.id == ids[0]).unwrap().stage,
        Stage::Working
    );
}
#[test]
fn late_tool_completion_with_same_ordinal_counts_once() {
    let f = Fixture::new(1);
    f.item(0, 1, "commandExecution");
    f.history
        .execute("UPDATE thread_items SET completed_at_ms=NULL", [])
        .unwrap();
    let mut db = Reader::new(f.tmp.path().to_owned());
    assert!(db.poll(now(), &[], false).unwrap()[0].live_tool);
    f.history
        .execute("UPDATE thread_items SET completed_at_ms=?", [now()])
        .unwrap();
    for _ in 0..3 {
        let rows = db.poll(now(), &[], true).unwrap();
        assert!(!rows[0].live_tool);
        assert_eq!(rows[0].work, 1);
    }
}
#[test]
fn long_names_wrap_with_numbers_out_of_the_way() {
    let mut view = View {
        tasks: demo(12),
        page: Page::List,
        online: true,
        ..Default::default()
    };
    view.tasks[1].title = "Update multi-monitor layout for Windows and macOS".into();
    view.tasks[0].title = "实现桌面端并行任务进度显示并验证不同尺寸下的会话跳转".into();
    for scale in [60, 100, 200] {
        view.cfg.scale = scale;
        let l = view.layout(rect(0., 0., 810., 720.));
        assert!(l.titles[0].len() >= 2);
        assert_eq!(l.titles[0].concat(), view.tasks[0].title);
        assert!(l.titles[1].iter().any(|s| s.contains("Windows")));
        let mut y = 0.;
        for e in l.elements.iter().filter(|e| matches!(e.kind, Kind::Row(_))) {
            assert!(e.b.y >= y - 0.1);
            y = e.b.bottom();
            assert!(y <= l.h + 0.5)
        }
    }
}

#[test]
fn hover_keeps_click_target_at_every_dock_edge() {
    let dir = tempfile::tempdir().unwrap();
    for edge in [Edge::Bottom, Edge::Top, Edge::Left, Edge::Right, Edge::Free] {
        let mut d = fixture_desk(dir.path(), 3);
        d.v.cfg.pos = Position {
            edge,
            vertical: edge.side(),
            x: 0.5,
            y: 0.5,
            ..Position::default()
        };
        d.update(
            Update {
                online: true,
                tasks: demo(3),
                adapter: "test",
            },
            1,
        );
        d.render(1);
        d.render(401);
        let first = |a: &Action| matches!(a, Action::Jump(..));
        let original = find(&d, first);
        let height = d.layout.h;
        d.event(Event::Move(original), 420);
        d.render(421);
        d.render(1020);
        d.render(1450);
        assert!(d.layout.h > height, "missing hint {edge:?}");
        assert!(
            find(&d, first).distance(original) < 1.1,
            "target moved on {edge:?}"
        );
        d.event(Event::Down(original), 1460);
        assert_eq!(
            d.event(Event::Up(original), 1470),
            Command::Open(link(&d.v.tasks[0].id).unwrap())
        );
    }
}

#[test]
fn reminder_prefers_fresh_completion_and_bounds_the_rest() {
    for scale in [60, 100, 200] {
        for (w, h) in [(228., 120.), (320., 460.), (1400., 850.)] {
            let mut v = View {
                tasks: demo(48),
                online: true,
                ..View::default()
            };
            v.cfg.scale = scale;
            for (i, t) in [(15, 1500), (0, 2300), (31, 3000)] {
                v.tasks[i].status = Status::Done;
                v.tasks[i].percent = 100;
                v.tasks[i].ended_at = t;
            }
            let l = v.layout(rect(0., 0., w, h));
            assert!(l.visible <= 7 && l.h <= h + 0.5 && l.w <= w + 0.5);
            assert!(l
                .elements
                .iter()
                .any(|e| matches!(e.kind, Kind::Finish(31))));
            assert!(l
                .elements
                .iter()
                .any(|e| matches!(e.kind,Kind::More(n,_,_) if n+l.visible==48)
                    && e.action == Action::ShowList));
            assert_eq!(
                l.elements
                    .iter()
                    .filter(|e| matches!(e.action, Action::Jump(..)))
                    .count(),
                l.visible
            );
            for e in &l.elements {
                assert!(
                    e.b.bottom() <= l.h + 0.5 && e.b.right() <= l.w + 0.5,
                    "{scale} {w} {e:?}"
                );
            }
            if scale == 100 && w == 1400. {
                assert!(l.h <= 240.);
            }
        }
    }
}

#[test]
fn detects_indices_created_or_upgraded_while_the_window_is_running() {
    let scratch = tempfile::tempdir().unwrap();
    let root = scratch.path();
    fs::create_dir(root.join("sessions")).unwrap();
    let f = Fixture::new(2);
    let save = |db: &rusqlite::Connection, name: &str| {
        db.execute(
            "VACUUM INTO ?1",
            [root.join(name).to_string_lossy().as_ref()],
        )
        .unwrap();
    };
    let mut reader = Reader::new(root.into());
    let t = now();
    assert!(reader.poll(t, &[], false).unwrap().is_empty());
    save(&f.state, "state_5.sqlite");
    assert!(reader.poll(t + 3100, &[], false).unwrap().is_empty());
    assert_eq!(reader.kind, "rollout");
    save(&f.history, "thread_history_1.sqlite");
    let rows = reader.poll(t + 6200, &[], false).unwrap();
    assert_eq!(reader.kind, "sqlite");
    assert_eq!(rows.len(), 2);
    f.item(0, 1, "commandExecution");
    f.stage(1, "completed");
    save(&f.history, "thread_history_2.sqlite");
    let ids = [thread_id(0), thread_id(1)];
    let rows = reader.poll(t + 9300, &ids, false).unwrap();
    assert_eq!(rows.iter().find(|r| r.id == ids[0]).unwrap().work, 1);
    assert_eq!(
        rows.iter().find(|r| r.id == ids[1]).unwrap().stage,
        Stage::Done
    );
    // New state schema version automatically takes precedence over the prior index.
    f.state
        .execute(
            "UPDATE threads SET name='revision 2' WHERE id=?1",
            [&ids[0]],
        )
        .unwrap();
    save(&f.state, "state_6.sqlite");
    let rows = reader.poll(t + 12400, &ids, false).unwrap();
    assert_eq!(
        rows.iter().find(|r| r.id == ids[0]).unwrap().title,
        "revision 2"
    );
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
fn actual_plan_calls_join_the_matching_sqlite_turn_only() {
    let f = Fixture::new(1);
    f.history
        .execute(
            "ALTER TABLE thread_turns ADD COLUMN rollout_byte_offset INTEGER",
            [],
        )
        .unwrap();
    let dir = f.tmp.path().join("sessions");
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join("rollout-test.jsonl");
    f.state
        .execute(
            "UPDATE threads SET rollout_path=?",
            [path.to_string_lossy()],
        )
        .unwrap();
    let mut file = fs::File::create(&path).unwrap();
    let t = time::OffsetDateTime::now_utc()
        .format(&time::format_description::well_known::Rfc3339)
        .unwrap();
    let ev =
        |ty: &str, p: serde_json::Value| json!({"timestamp":t,"type":ty,"payload":p}).to_string();
    let call = |name: &str, d: usize| {
        let steps: Vec<_> = (0..4)
            .map(|n| json!({"step":"private","status":if n<d {"completed"}else{"pending"}}))
            .collect();
        ev(
            "response_item",
            json!({"type":"function_call","id":null,"name":name,"arguments":json!({"plan":steps}).to_string()}),
        )
    };
    writeln!(
        file,
        "{}",
        ev("session_meta", json!({"id":thread_id(0),"source":"vscode"}))
    )
    .unwrap();
    writeln!(
        file,
        "{}",
        ev(
            "event_msg",
            json!({"type":"task_started","turn_id":turn_id(4)})
        )
    )
    .unwrap();
    writeln!(file, "{}", call("update_plan", 4)).unwrap();
    let offset = file.metadata().unwrap().len() as i64;
    f.history
        .execute("UPDATE thread_turns SET rollout_byte_offset=?", [offset])
        .unwrap();
    writeln!(
        file,
        "{}",
        ev(
            "event_msg",
            json!({"type":"task_started","turn_id":turn_id(0)})
        )
    )
    .unwrap();
    writeln!(file, "{}", call("not_update_plan", 4)).unwrap();
    writeln!(
        file,
        "{}",
        ev(
            "event_msg",
            json!({"type":"user_message","message":call("update_plan",4)})
        )
    )
    .unwrap();
    let mut db = Reader::new(f.tmp.path().into());
    let at = now();
    assert_eq!(db.poll(at, &[], false).unwrap()[0].plan, None);
    // A partial JSON record, then a change with no database write.
    let first = call("update_plan", 1);
    write!(file, "{}", &first[..20]).unwrap();
    assert_eq!(db.poll(at + 100, &[], false).unwrap()[0].plan, None);
    writeln!(file, "{}", &first[20..]).unwrap();
    let r = db.poll(at + 200, &[], false).unwrap();
    assert_eq!(r[0].plan, Some((1, 4)));
    assert_eq!(r[0].progress(), 25);
    assert_eq!(r[0].work, 0);
    writeln!(file, "{}", call("functions.update_plan", 2)).unwrap();
    assert_eq!(db.poll(at + 300, &[], false).unwrap()[0].progress(), 50);
    // The plan is now outside the last 512 KiB. Reopening in the middle of
    // the same task should recover its steps ahead of the large result.
    writeln!(
        file,
        "{}",
        ev(
            "response_item",
            json!({"type":"function_call_output","output":"x".repeat(900_000)})
        )
    )
    .unwrap();
    let mut reopened = Reader::new(f.tmp.path().into());
    assert_eq!(
        reopened.poll(at + 330, &[], false).unwrap()[0].plan,
        Some((2, 4))
    );
    writeln!(file, "{}", call("update_plan", 3)).unwrap();
    assert_eq!(
        reopened.poll(at + 360, &[], false).unwrap()[0].plan,
        Some((3, 4))
    );
    assert_eq!(db.poll(at + 360, &[], false).unwrap()[0].plan, Some((3, 4)));
    writeln!(
        file,
        "{}",
        ev(
            "event_msg",
            json!({"type":"turn_plan_updated","turn_id":turn_id(9),"plan":[{"status":"completed"}]})
        )
    )
    .unwrap();
    assert_eq!(db.poll(at + 400, &[], false).unwrap()[0].progress(), 75);
    writeln!(
        file,
        "{}",
        ev(
            "event_msg",
            json!({"type":"task_started","turn_id":turn_id(9)})
        )
    )
    .unwrap();
    writeln!(file, "{}", call("update_plan", 4)).unwrap();
    assert_eq!(db.poll(at + 500, &[], false).unwrap()[0].progress(), 75);
}

#[test]
fn malformed_or_freetext_plans_and_tool_outputs_never_set_completion() {
    for plan in [
        json!("1. finish"),
        json!([]),
        json!([null]),
        json!([{"status":"completed"},"x"]),
        json!([{"status":"done"}]),
        json!([{"status":"completed"},{"text":"unrecognized"}]),
    ] {
        let f = Fixture::new(1);
        f.item(0, 1, "planUpdate");
        f.item(0, 2, "mcpToolCall");
        f.history
            .execute(
                "UPDATE thread_items SET item_json=? WHERE rollout_ordinal=1",
                [json!({"plan":plan}).to_string()],
            )
            .unwrap();
        f.history
            .execute(
                "UPDATE thread_items SET item_json=? WHERE rollout_ordinal=2",
                [json!({"plan":[{"status":"completed"}],"phase":"final_answer"}).to_string()],
            )
            .unwrap();
        let r = Reader::new(f.tmp.path().into())
            .poll(now(), &[], true)
            .unwrap();
        assert!(r[0].plan.is_none());
        assert!(!r[0].answering);
        assert!(r[0].progress() < 20);
    }
}

#[test]
fn structured_nested_plan_notification_matches_direct_plan() {
    let f = Fixture::new(1);
    f.item(0, 1, "turn/plan/updated");
    f.history.execute("UPDATE thread_items SET item_json=?",
        [json!({"params":{"plan":[{"status":"completed"},{"status":"inProgress"},{"status":"pending"}]}}).to_string()]).unwrap();
    let r = Reader::new(f.tmp.path().into())
        .poll(now(), &[], true)
        .unwrap();
    assert_eq!(r[0].plan, Some((1, 3)));
    assert_eq!(r[0].progress(), 33);
}

#[test]
fn short_chats_do_not_erase_a_pattern_of_long_project_work() {
    let mut path = Timeline::default();
    for j in 1..=60 {
        path.record(ZERO, ZERO + j * 10_000, 200, Signal::Work);
    }
    let mut a = sample(0);
    a.evidence = path.evidence();
    let mut b = a.clone();
    let mut c = a.clone();
    a.history =
        crate::estimate::History::previous(&mut [100_000, 90_000, 110_000, 120_000, 125_000]);
    b.history =
        crate::estimate::History::previous(&mut [100_000, 90_000, 110_000, 1_500_000, 2_400_000]);
    c.history =
        crate::estimate::History::previous(&mut [118_000, 120_000, 110_000, 100_000, 86_400_000]);
    assert!(b.progress() + 8 < a.progress());
    assert!(b.progress() + 8 < c.progress());
    let mut vals = vec![];
    for i in 61..=200 {
        path.record(ZERO, ZERO + i * 10_000, 300, Signal::Work);
        b.evidence = path.evidence();
        vals.push(b.progress());
    }
    assert!(vals.windows(2).all(|p| p[1] >= p[0]));
    assert!(vals[139] > vals[0] + 6);
    assert!(vals[139] < 98);
}

#[test]
fn cancelled_and_failed_tools_do_not_look_like_progress() {
    let f = Fixture::new(1);
    for (idx, (kind, state)) in [
        ("commandExecution", r#"{"exitCode":1,"status":"completed"}"#),
        ("fileChange", r#"{"status":"declined"}"#),
        ("mcpToolCall", r#"{"status":"failed"}"#),
        ("imageGeneration", r#"{"status":"failed"}"#),
    ]
    .into_iter()
    .enumerate()
    {
        f.item(0, idx as i64, kind);
        f.history
            .execute(
                "UPDATE thread_items SET item_json=?1 WHERE rollout_ordinal=?2",
                params![state, idx],
            )
            .unwrap();
    }
    let mut db = Reader::new(f.tmp.path().into());
    let r = db.poll(now(), &[], true).unwrap();
    assert_eq!(r[0].work, 0);
    assert_eq!(r[0].progress(), 1);
    assert_eq!(r[0].stage, Stage::Working);
    f.item(0, 5, "commandExecution");
    let r = db.poll(now(), &[], true).unwrap();
    assert_eq!(r[0].work, 1);
    assert!(r[0].progress() > 1);
}

#[test]
fn current_turn_and_failed_turns_never_leak_into_duration_history() {
    let f = Fixture::new(1);
    for (i, status, dur) in [
        (1, "completed", 60_000),
        (2, "completed", 30_000),
        (3, "completed", 2_400_000),
        (4, "failed", 1_200_000),
    ] {
        f.history
            .execute(
                "INSERT INTO thread_turns VALUES(?,?,?,?,?,?)",
                params![thread_id(0), turn_id(i), status, 1, dur, -(i as i64)],
            )
            .unwrap();
    }
    f.history
        .execute(
            "UPDATE thread_turns SET duration_ms=9999999 WHERE rollout_ordinal=1",
            [],
        )
        .unwrap();
    let r = Reader::new(f.tmp.path().into())
        .poll(now(), &[], true)
        .unwrap();
    assert_eq!(
        r[0].history,
        crate::estimate::History::previous(&mut [60_000, 30_000, 2_400_000])
    );
}

#[test]
fn plan_edited_in_place_behind_a_newer_command_refreshes_progress_and_alert() {
    let f = Fixture::new(1);
    f.item(0, 1, "planUpdate");
    f.item(0, 2, "commandExecution");
    let revise = |k: usize| {
        let steps: Vec<_> = (0..4)
            .map(|i| json!({"status": if i<k {"completed"}else{"pending"}}))
            .collect();
        f.history
            .execute(
                "UPDATE thread_items SET item_json=?1 WHERE rollout_ordinal=1",
                [json!({"plan":steps}).to_string()],
            )
            .unwrap();
    };
    revise(1);
    let mut db = Reader::new(f.tmp.path().into());
    let at = now();
    let mut l = Ledger::default();
    let rows = db.poll(at, &[], false).unwrap();
    l.update(rows.clone(), at, true);
    assert_eq!(l.tasks()[0].percent, 25);
    for i in 1..=20 {
        l.update(rows.clone(), at + 10_000 * i, true);
    }
    assert_eq!(l.tasks()[0].status, Status::Stuck);
    revise(2);
    let next = db.poll(at + 200_100, &[], false).unwrap();
    l.update(next, at + 200_100, true);
    assert_eq!(l.tasks()[0].status, Status::Run);
    assert_eq!(l.tasks()[0].percent, 50);
    assert_eq!(l.tasks()[0].work, 1);
}

#[test]
fn failed_old_pending_row_is_not_credited_by_compatibility_poll() {
    let f = Fixture::new(1);
    f.item(0, 1, "commandExecution");
    f.item(0, 2, "reasoning");
    f.history
        .execute(
            "UPDATE thread_items SET completed_at_ms=NULL WHERE rollout_ordinal=1",
            [],
        )
        .unwrap();
    let mut db = Reader::new(f.tmp.path().into());
    let at = now();
    let prior = db.poll(at, &[], true).unwrap();
    assert!(prior[0].live_tool);
    f.history.execute("UPDATE thread_items SET completed_at_ms=started_at_ms+5,item_json=? WHERE rollout_ordinal=1",[r#"{"status":"failed","exitCode":2}"#]).unwrap();
    let result = db.poll(at + 100, &[], true).unwrap();
    assert!(!result[0].live_tool);
    assert_eq!(result[0].work, 0);
    assert_eq!(result[0].progress(), prior[0].progress());
}

#[test]
fn updates_in_place_recover_all_pending_work_and_messages_once() {
    let f = Fixture::new(1);
    for n in 1..=48 {
        f.item(
            0,
            n,
            if n == 1 {
                "fileChange"
            } else {
                "commandExecution"
            },
        );
    }
    f.item(0, 49, "reasoning");
    f.item(0, 50, "agentMessage");
    f.history
        .execute("UPDATE thread_items SET completed_at_ms=NULL", [])
        .unwrap();
    let at = now();
    let mut db = Reader::new(f.tmp.path().into());
    let initial = db.poll(at, &[], true).unwrap();
    assert_eq!(initial[0].progress(), 1);
    assert!(initial[0].live_tool);
    f.history
        .execute(
            "UPDATE thread_items SET completed_at_ms=started_at_ms+10,
       item_json=CASE WHEN rollout_ordinal=1 THEN '{\"status\":\"completed\"}' ELSE '{}' END
       WHERE rollout_ordinal<50",
            [],
        )
        .unwrap();
    let closed = db.poll(at + 100, &[], true).unwrap();
    assert_eq!(closed[0].work, 48);
    assert!(!closed[0].live_tool);
    assert!(!closed[0].answering);
    assert_eq!(
        closed,
        Reader::new(f.tmp.path().into())
            .poll(at + 100, &[], true)
            .unwrap()
    );
    f.history
        .execute(
            "UPDATE thread_items SET item_json=? WHERE rollout_ordinal=50",
            [r#"{"phase":"final_answer"}"#],
        )
        .unwrap();
    assert!(db.poll(at + 110, &[], true).unwrap()[0].progress() < 98);
    f.history
        .execute(
            "UPDATE thread_items SET completed_at_ms=started_at_ms+120 WHERE rollout_ordinal=50",
            [],
        )
        .unwrap();
    let updated = db.poll(at + 200, &[], true).unwrap();
    assert_eq!(updated[0].progress(), 98);
    assert_eq!(updated[0].work, 48);
    assert_eq!(updated, db.poll(at + 350, &[], true).unwrap());
    assert_eq!(
        updated,
        Reader::new(f.tmp.path().into())
            .poll(at + 350, &[], true)
            .unwrap()
    );
}

#[test]
fn late_children_add_new_intervals_but_never_double_count_concurrent_work() {
    let mut parent = Timeline::default();
    for n in 1..=60 {
        parent.record(ZERO, ZERO + n * 5_000, 150, Signal::Work);
    }
    let pc = |t: &Timeline| t.evidence().estimate(Default::default());
    let base = pc(&parent);
    let mut child = Timeline::default();
    let mut progression = vec![base];
    for n in 1..=24 {
        child.record(ZERO, ZERO + n * 5_000, 150, Signal::Work);
        let mut union = parent.clone();
        union.merge_child(300_000, &child);
        let unique = union.evidence();
        for _ in 0..4 {
            union.merge_child(300_000, &child);
        }
        assert_eq!(unique, union.evidence());
        progression.push(pc(&union));
    }
    assert!(progression.windows(2).all(|w| w[0] <= w[1]));
    assert!(
        progression[12] > base && progression[24] > progression[12],
        "{progression:?}"
    );
    let mut resumed = parent.clone();
    resumed.record(ZERO, ZERO + 305_000, 150, Signal::Parallel);
    resumed.merge_child(300_000, &child);
    assert_eq!(pc(&resumed), progression[24]);
}

#[test]
fn sqlite_late_child_keeps_parent_advancing_even_before_parent_duration_is_matched() {
    let f = Fixture::new(2);
    let origin = now() / 1000 - 480;
    f.history
        .execute(
            "UPDATE thread_turns SET started_at=?1 WHERE thread_id=?2",
            params![origin, thread_id(0)],
        )
        .unwrap();
    f.history
        .execute(
            "UPDATE thread_turns SET started_at=?1 WHERE thread_id=?2",
            params![origin + 300, thread_id(1)],
        )
        .unwrap();
    f.state
        .execute(
            "UPDATE threads SET source=?1,thread_source='subagent',agent_path='child' WHERE id=?2",
            params![
                json!({"subagent":{"thread_spawn":{"parent_thread_id":thread_id(0)}}}).to_string(),
                thread_id(1)
            ],
        )
        .unwrap();
    let insert = |index: usize, n: i64, offset: i64| {
        let stamp = (origin + offset + n * 5) * 1000;
        f.history
            .execute(
                "INSERT INTO thread_items VALUES (?1,?2,'commandExecution',?3,?3,?3,?4,?4,'{}')",
                params![thread_id(index), turn_id(index), stamp, n],
            )
            .unwrap();
    };
    for i in 1..=60 {
        insert(0, i, 0);
    }
    let mut db = Reader::new(f.tmp.path().into());
    let initial = db.poll(now(), &[], true).unwrap();
    assert_eq!(initial.len(), 1);
    for i in 1..=24 {
        insert(1, i, 300);
    }
    let active = db.poll(now(), &[], true).unwrap();
    assert_eq!(active.len(), 1);
    assert_eq!(active[0].work, 84);
    assert!(active[0].progress() > initial[0].progress());
    assert_eq!(
        active,
        Reader::new(f.tmp.path().into())
            .poll(now(), &[], true)
            .unwrap()
    );
    f.stage(1, "completed");
    let after = db.poll(now(), &[], true).unwrap();
    assert_eq!(after[0].stage, Stage::Working);
    assert_eq!(active[0].progress(), after[0].progress());
}

#[test]
fn glass_keeps_the_system_material_visible_and_respects_accessibility() {
    use crate::draw::{valid_surface, Appearance, Canvas, Text};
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
    use crate::draw::{Appearance, Canvas, Text};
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
    use crate::draw::{Appearance, Canvas, Text};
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
    use crate::draw::{valid_surface, Appearance, Text};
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
            let pix = crate::paint::render(&v, &l, &mut text, 2., (l.w, l.h), 1.);
            assert!(valid_surface(&pix), "{appearance:?} / {page:?} / {size}");
        }
    }
}
mod brand;
mod languages;
mod walkthrough;
