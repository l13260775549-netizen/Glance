use super::*;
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
    a.history = crate::features::progress::History::previous(&mut [
        100_000, 90_000, 110_000, 120_000, 125_000,
    ]);
    b.history = crate::features::progress::History::previous(&mut [
        100_000, 90_000, 110_000, 1_500_000, 2_400_000,
    ]);
    c.history = crate::features::progress::History::previous(&mut [
        118_000, 120_000, 110_000, 100_000, 86_400_000,
    ]);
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
        crate::features::progress::History::previous(&mut [60_000, 30_000, 2_400_000])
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
