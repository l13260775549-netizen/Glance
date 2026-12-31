use super::*;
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
