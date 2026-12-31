use super::*;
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
fn observer_reopens_after_the_app_returns() {
    use std::{sync::mpsc, time::Duration};
    let f = Fixture::new(3);
    let (tx, rx) = mpsc::channel();
    let w = crate::features::observer::Watch::start(f.tmp.path().into(), move || {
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
