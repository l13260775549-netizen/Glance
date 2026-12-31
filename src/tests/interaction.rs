use super::*;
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
    assert!(d.v.cfg.game_mode);
    for a in [Action::Pin, Action::Lock, Action::Motion, Action::GameMode] {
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
    assert!(!c.game_mode);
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
    crate::presentation::draw::icon(96).save(&source).unwrap();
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
    let mut fonts = crate::presentation::draw::Text::default();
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
        let p = crate::presentation::paint::render(&view, &l, &mut fonts, 2., (l.w, l.h), 1.);
        assert_eq!(p.pixel(65, 57).unwrap().alpha(), 255);
        masks.push(p.pixel(200, 15).unwrap().alpha());
        assert_eq!(p.pixel(0, 0).unwrap().alpha(), 0)
    }
    assert!(masks[0] > masks[1] && masks[1] > masks[2]);
    assert_eq!(view.tasks[0].percent, 76)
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
