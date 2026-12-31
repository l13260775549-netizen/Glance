use super::*;
use crate::{
    features::mcp::Snapshot,
    presentation::draw::{Text, FALLBACK},
    shared::i18n::{
        Language::{self, *},
        Msg, MENU,
    },
};

#[test]
fn app_window_tray_settings_and_quit_use_the_same_localized_name() {
    for lang in Language::ALL {
        let name = if lang == Zh { "余光" } else { "Glance" };
        assert_eq!(lang.text(Msg::App), name);
        for key in [Msg::Settings, Msg::MenuSettings, Msg::Tray, Msg::MenuQuit] {
            assert!(lang.text(key).contains(name), "{lang:?} {key:?}");
        }
        assert!(lang.text(Msg::Tray).encode_utf16().count() < 128);
    }
}

#[test]
fn regional_variants_and_ordered_system_preferences() {
    for (tag, want) in [
        ("zh-Hans-CN", Zh),
        ("zh_TW", Zh),
        ("en_GB.UTF-8", En),
        ("JA-jp", Ja),
        ("de-AT", De),
        (" de_CH@euro ", De),
    ] {
        assert_eq!(Language::from_tag(tag), Some(want));
    }
    assert_eq!(Language::preferred(["fr-FR", "ja-JP", "de"]), Ja);
    assert_eq!(Language::preferred(["", "fr-CA", "de-CH"]), De);
    assert_eq!(Language::preferred(["fr", "x-en", "jaaaa"]), En);
    assert_eq!(Language::preferred(Vec::<String>::new()), En);
}

#[test]
fn legacy_or_unknown_language_keeps_the_rest_of_the_profile() {
    let tmp = tempfile::tempdir().unwrap();
    let file = tmp.path().join("settings.json");
    let old = Config {
        scale: 168,
        transparency: 73,
        pin: false,
        locked: true,
        launch: Launch::Follow,
        ..Config::default()
    };
    old.save(tmp.path()).unwrap();
    let mut data = serde_json::to_value(&old).unwrap();
    assert!(data.get("language").is_none());
    assert_eq!(Config::load(tmp.path()), old);
    for bad in [json!("es"), json!(""), json!(4), json!(false), json!(null)] {
        data["language"] = bad;
        fs::write(&file, serde_json::to_vec(&data).unwrap()).unwrap();
        assert_eq!(Config::load(tmp.path()), old);
    }
    for language in Language::ALL {
        let cfg = Config {
            language: Some(language),
            ..old.clone()
        };
        cfg.save(tmp.path()).unwrap();
        assert_eq!(Config::load(tmp.path()), cfg);
    }
}

#[test]
fn clicking_language_changes_the_current_panel_and_persists_without_touching_tasks() {
    let tmp = tempfile::tempdir().unwrap();
    let mut d = fixture_desk(tmp.path(), 6);
    d.set_system_language(Zh);
    d.v.cfg.locked = true;
    d.v.cfg.transparency = 74;
    d.v.cfg.scale = 113;
    let tasks = d.v.tasks.clone();
    d.event(Event::Menu, 100);
    d.render(105);
    d.render(600);
    assert_eq!(d.v.lang(), Zh);
    for (i, choice) in [Some(En), Some(Ja), Some(De), Some(Zh), None]
        .into_iter()
        .enumerate()
    {
        let when = 700 + i as i64 * 100;
        let p = find(&d, |a| *a == Action::Language(choice));
        d.event(Event::Down(p), when);
        d.event(Event::Up(p), when + 5);
        d.render(when + 20);
        let expected = choice.unwrap_or(De);
        assert_eq!(d.v.lang(), expected);
        assert_eq!(d.v.page, Page::Settings);
        assert_eq!(d.v.tasks, tasks);
        let saved = Config::load(tmp.path());
        assert_eq!(saved.language, choice);
        assert!(saved.locked);
        assert_eq!((saved.transparency, saved.scale), (74, 113));
        let selected: Vec<_> = d
            .layout
            .elements
            .iter()
            .filter(|e| {
                matches!(e.action, Action::Language(_)) && matches!(e.kind, Kind::Segment(_, true))
            })
            .collect();
        assert_eq!(selected.len(), 1);
        assert_eq!(selected[0].action, Action::Language(choice));
        assert!(d
            .layout
            .elements
            .iter()
            .any(|e| matches!(&e.kind,Kind::Label(s,..) if s==expected.text(Msg::Settings))));
        d.set_system_language(De);
        assert_eq!(d.v.lang(), expected);
    }
    d.set_system_language(En);
    assert_eq!(d.v.lang(), En);
    d.exec(Action::Language(Some(Ja)));
    d.exec(Action::Reset);
    assert_eq!(Config::load(tmp.path()).language, Some(Ja));
    let mut reopened = fixture_desk(tmp.path(), 1);
    reopened.set_system_language(Zh);
    assert_eq!(reopened.v.lang(), Ja);
}

#[test]
fn all_strings_are_translated_and_have_a_bundled_glyph() {
    use ab_glyph::{Font, FontRef};
    let fallback = FontRef::try_from_slice(FALLBACK).unwrap();
    for language in Language::ALL {
        let mut values = vec![
            language.native_name().to_owned(),
            language.elapsed(123),
            language.steps(1, 7),
            language.actions(1),
            language.actions(23),
            language.read_only(1),
            language.read_only(19),
        ];
        for &key in Msg::ALL {
            let s = language.text(key);
            assert!(!s.trim().is_empty(), "{language:?} {key:?}");
            values.push(s.into());
        }
        for value in values {
            for ch in value.chars() {
                if matches!(language, En | De) {
                    assert!(
                        !matches!(ch, '\u{3000}'..='\u{9fff}'),
                        "{language:?} {value}"
                    );
                }
                assert_ne!(fallback.glyph_id(ch).0, 0, "{language:?} {value} {ch}");
            }
        }
    }
}
#[test]
fn native_menu_commands_are_identical_in_all_locales() {
    let mut seen = std::collections::BTreeSet::new();
    for (tag, key) in MENU {
        let action = Action::from_menu(tag as isize);
        assert_eq!(action.is_some(), key.is_some());
        if let Some(key) = key {
            assert!(seen.insert(tag));
            for l in Language::ALL {
                assert!(!l.text(key).contains('&'));
            }
            assert_eq!(action == Some(Action::Quit), key == Msg::MenuQuit);
            assert_eq!(action == Some(Action::Settings), key == Msg::MenuSettings);
        }
    }
    assert_eq!(seen.len(), 8);
    assert_eq!(Action::from_menu(8), Some(Action::GameMode));
    for bad in [-1, 0, 9, 10, 100] {
        assert_eq!(Action::from_menu(bad), None)
    }
}

#[test]
fn hook_tasks_show_local_status_and_never_offer_codex_links() {
    let area = Screen::default().logical();
    let mut text = Text::default();
    for lang in Language::ALL {
        let mut view = View {
            tasks: crate::features::progress::platform_demo(lang),
            system_language: lang,
            online: true,
            ..Default::default()
        };
        assert_eq!(view.tasks[0].provider(), None);
        assert_eq!(view.tasks[1].provider(), Some("Antigravity"));
        assert_eq!(view.tasks[2].provider(), Some("Grok"));
        assert_eq!(view.tasks[2].status, Status::Wait);
        assert_eq!(view.tasks[3].provider(), Some("Qwen"));
        assert_eq!(view.tasks[4].provider(), Some("Kimi"));
        view.page = Page::List;
        let list = view.layout(area);
        for (i, task) in view.tasks.iter().enumerate().skip(1) {
            assert!(task.status_only());
            assert!(list
                .elements
                .iter()
                .any(|e| { matches!(e.kind, Kind::Row(j) if j == i) && e.action == Action::None }));
        }
        // Exercise the three-tile compact layout in both orientations.
        view.tasks.truncate(3);
        for status in [
            Status::Run,
            Status::Wait,
            Status::Failed,
            Status::Stop,
            Status::Done,
        ] {
            view.tasks[1].status = status;
            view.tasks[1].percent = if status == Status::Done { 100 } else { 1 };
            let label = view.progress_label(&view.tasks[1]);
            if status == Status::Done {
                assert_eq!(label, "100%");
            } else {
                assert_eq!(label, status.label(lang));
            }
            for (page, side) in [(Page::Mini, false), (Page::Mini, true), (Page::List, false)] {
                view.cfg.pos.vertical = side;
                view.cfg.scale = 60;
                view.page = page;
                let l = view.layout(area);
                let mut seen = vec![];
                for e in &l.elements {
                    if let Kind::Tile(i) | Kind::Finish(i) | Kind::Row(i) = e.kind {
                        seen.push(i);
                        if i == 0 {
                            assert!(matches!(e.action, Action::Jump(..)));
                        } else if page == Page::List {
                            assert_eq!(e.action, Action::None);
                        } else {
                            assert_eq!(e.action, Action::ShowList);
                        }
                    }
                }
                seen.sort_unstable();
                assert_eq!(seen, [0, 1, 2]);
                let render = |v: &View, text: &mut Text| {
                    crate::presentation::paint::render(v, &l, text, 1., (l.w, l.h), 1.)
                };
                let first = render(&view, &mut text);
                // A stale interpolation value must not leak into any hook task
                // tile, list row or terminal notification.
                for task in view.tasks.iter().filter(|t| t.status_only()) {
                    view.displayed.insert(task.key.clone(), 78.);
                }
                let second = render(&view, &mut text);
                assert!(
                    first.data() == second.data(),
                    "{lang:?} {page:?} {status:?}"
                );
                view.displayed.clear();
            }
        }
    }
}

#[test]
fn dynamic_text_respects_language_and_keeps_user_titles() {
    assert!(En.read_only(1).ends_with("1 task"));
    assert!(En.read_only(0).ends_with("0 tasks"));
    assert!(De.read_only(1).ends_with("1 Aufgabe"));
    assert!(De.read_only(2).ends_with("2 Aufgaben"));
    assert_eq!(De.actions(1), "1 Aktion ausgeführt");
    assert_eq!(En.actions(2), "2 actions completed");
    assert_eq!(Ja.elapsed(125), "2分5秒");
    let mut task = demo(1).pop().unwrap();
    task.plan = Some((1, 4));
    task.percent = 25;
    for l in Language::ALL {
        assert_eq!(task.reason(l), l.steps(1, 4));
        assert_eq!(task.display_title(l), task.title);
    }
    task.title.clear();
    assert_eq!(task.display_title(Ja), "タスク A");
    assert_eq!(task.display_title(De), "Aufgabe A");
    task.percent = 38;
    assert!(task.reason(En).ends_with("Plan updated"));
    task.plan = Some((4, 4));
    assert!(task.reason(Ja).ends_with("完了待ち"));
    task.status = Status::Wait;
    assert_eq!(task.reason(En), "Waiting for approval or input");
    task.status = Status::Stuck;
    task.quiet_s = 125;
    assert_eq!(task.reason(De), "Kein Fortschritt · 2 Min. 5 Sek.");
    task.status = Status::Done;
    assert_eq!(task.reason(Zh), "任务已完成");
}

#[test]
fn localizing_the_window_never_changes_the_mcp_snapshot() {
    let mut reference = None;
    for l in Language::ALL {
        let tmp = tempfile::tempdir().unwrap();
        let mut snapshot = Snapshot::new(tmp.path());
        let tasks = demo_in(6, l);
        snapshot.publish(&tasks);
        let data = fs::read(tmp.path().join("progress.json")).unwrap();
        assert!(data.is_ascii());
        assert_eq!(reference.get_or_insert_with(|| data.clone()), &data);
        let rows: Vec<(String, u8, Status)> = serde_json::from_slice(&data).unwrap();
        assert_eq!(rows.len(), 6);
        for (t, (k, p, s)) in tasks.iter().zip(rows) {
            assert_eq!((t.key.as_str(), t.percent, t.status), (k.as_str(), p, s));
        }
    }
}

#[test]
fn translated_controls_and_notices_fit_at_common_display_densities() {
    let mut fonts = Text::default();
    let mut problems = Vec::new();
    for lang in Language::ALL {
        fonts.set_language(lang);
        let mut v = View {
            system_language: lang,
            online: true,
            tasks: demo_in(6, lang),
            ..Default::default()
        };
        for page in [
            Page::Settings,
            Page::Avatar,
            Page::Link,
            Page::List,
            Page::Mini,
        ] {
            v.page = page;
            let notes: &[Option<Msg>] = match page {
                Page::Settings => &[None, Some(Msg::SettingsFailed), Some(Msg::LaunchFailed)],
                Page::Avatar => &[
                    None,
                    Some(Msg::AvatarFailed),
                    Some(Msg::ImageSize),
                    Some(Msg::ImageLimit),
                    Some(Msg::ImageUnreadable),
                    Some(Msg::ImageFormat),
                    Some(Msg::ImagePixels),
                    Some(Msg::ImageDecode),
                    Some(Msg::ImageMissing),
                    Some(Msg::ClipboardBusy),
                    Some(Msg::ClipboardEmpty),
                    Some(Msg::ClipboardFormat),
                ],
                _ => &[None],
            };
            if page == Page::Mini {
                v.tasks.clear();
                v.hover = true;
            }
            for &note in notes {
                v.note = note;
                for width in [320., 384., 1512.] {
                    for scale in [60, 100, 200] {
                        v.cfg.scale = scale;
                        v.online = scale != 60;
                        let layout = v.layout(rect(0., 0., width, 850.));
                        for el in &layout.elements {
                            let (label, sz, bold, pad) = match &el.kind {
                                Kind::Label(t, f, b, ..) => (t.as_str(), *f, *b, 0.),
                                Kind::Button(t, ..) => (*t, 12.7, true, 8.),
                                Kind::Segment(t, ..) => (*t, 12.6, true, 8.),
                                _ => continue,
                            };
                            for density in [1., 1.25, 1.5, 2.] {
                                let avail = el.b.w - pad;
                                let fit = fonts.fit_size(label, avail, sz, density, bold);
                                let used = fonts.measure(label, fit * density, bold);
                                if used > avail * density + 0.5 {
                                    problems.push(format!("{lang:?} {page:?} {label} at {width}/{scale}: {:.1} > {avail:.1}",used/density));
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    problems.sort();
    problems.dedup();
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

#[test]
fn completion_text_and_percentage_fit_even_at_minimum_scale() {
    let mut fonts = Text::default();
    for lang in Language::ALL {
        fonts.set_language(lang);
        let mut v = View {
            system_language: lang,
            online: true,
            tasks: demo_in(1, lang),
            ..Default::default()
        };
        v.tasks[0].status = Status::Done;
        for scale in [60, 75, 93, 100, 150, 200] {
            v.cfg.scale = scale;
            for width in [320., 1440.] {
                let l = v.layout(rect(0., 0., width, 850.));
                let line = l.w - l.h * 1.79;
                for (message, p) in [
                    (Msg::Finishing, 99),
                    (Msg::Done, 100),
                    (Msg::Failed, 88),
                    (Msg::Stopped, 68),
                ] {
                    let text = format!("{}  {p}%", lang.text(message));
                    for density in [1., 1.25, 2.] {
                        let size =
                            fonts.fit_size(&text, line, (l.scale * 13.5).max(12.), density, true);
                        let used = fonts.measure(&text, size * density, true);
                        assert!(
                            used <= line * density + 0.5,
                            "{text} {scale} {width} {density}: {used} > {}",
                            line * density
                        );
                    }
                }
            }
        }
    }
}
