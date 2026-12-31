//! Synthetic databases, always created under a fresh temporary directory.
use crate::{features::observer::Watch, features::progress::*};
use rusqlite::{params, Connection};
use std::{
    sync::mpsc,
    time::{Duration, Instant},
};
pub struct Fixture {
    pub tmp: tempfile::TempDir,
    pub state: Connection,
    pub history: Connection,
}
pub fn thread_id(i: usize) -> String {
    format!("11111111-1111-4111-8111-{i:012}")
}
pub fn turn_id(i: usize) -> String {
    format!("22222222-2222-4222-8222-{i:012}")
}
impl Fixture {
    pub fn new(n: usize) -> Self {
        let tmp = tempfile::tempdir().unwrap();
        let state = Connection::open(tmp.path().join("state_5.sqlite")).unwrap();
        let history = Connection::open(tmp.path().join("thread_history_1.sqlite")).unwrap();
        state.execute_batch("PRAGMA journal_mode=WAL;
        CREATE TABLE threads(id TEXT PRIMARY KEY,name TEXT,title TEXT,rollout_path TEXT,updated_at_ms INTEGER,source TEXT,
         agent_path TEXT,attached_thread_parent_id TEXT,thread_source TEXT,archived INTEGER DEFAULT 0,cwd TEXT);
        CREATE INDEX recent ON threads(updated_at_ms);").unwrap();
        history.execute_batch("PRAGMA journal_mode=WAL;
         CREATE TABLE thread_turns(thread_id TEXT,turn_id TEXT,status TEXT,started_at INTEGER,duration_ms INTEGER,rollout_ordinal INTEGER);
         CREATE UNIQUE INDEX turns ON thread_turns(thread_id,rollout_ordinal);
         CREATE TABLE thread_items(thread_id TEXT,turn_id TEXT,item_type TEXT,created_at_ms INTEGER,started_at_ms INTEGER,completed_at_ms INTEGER,
         rollout_ordinal INTEGER,updated_at_ordinal INTEGER,item_json TEXT DEFAULT '{}');
         CREATE INDEX items ON thread_items(thread_id,turn_id,updated_at_ordinal);").unwrap();
        let f = Self {
            tmp,
            state,
            history,
        };
        let t = now();
        for (i, task) in demo(n).iter().enumerate() {
            f.add(i, &task.title, t - 60000 + 1000 * i as i64);
        }
        f
    }
    pub fn add(&self, i: usize, name: &str, at: Ms) {
        self.state.execute("INSERT INTO threads(id,name,updated_at_ms,source,thread_source,cwd) VALUES(?,?,?,'vscode','user','/test/glance')",
          params![thread_id(i),name,at]).unwrap();
        self.history
            .execute(
                "INSERT INTO thread_turns VALUES(?,?,'inProgress',?,NULL,1)",
                params![thread_id(i), turn_id(i), at / 1000],
            )
            .unwrap();
    }
    pub fn item(&self, i: usize, n: i64, kind: &str) {
        self.history
            .execute(
                "INSERT INTO thread_items VALUES(?1,?2,?3,?4,?4,?4,?5,?5,'{}')",
                params![thread_id(i), turn_id(i), kind, now(), n],
            )
            .unwrap();
    }
    // Commit a known plan fraction with the operation, so the display latency
    // benchmark never depends on how many events the estimator groups together.
    pub fn milestone(&self, index: usize, seq: usize, count: usize) {
        let steps = (0..100)
            .map(|i| {
                if i < count.min(99) {
                    serde_json::json!({"status":"completed"})
                } else {
                    serde_json::json!({"status":"pending"})
                }
            })
            .collect::<Vec<_>>();
        let plan = serde_json::json!({"plan":steps}).to_string();
        let tx = self.history.unchecked_transaction().unwrap();
        self.item(index, (seq * 2) as i64, "commandExecution");
        tx.execute(
            "INSERT INTO thread_items VALUES(?1,?2,'planUpdate',?3,?3,?3,?4,?4,?5)",
            params![thread_id(index), turn_id(index), now(), seq * 2 + 1, plan],
        )
        .unwrap();
        tx.commit().unwrap();
    }
    #[cfg(test)]
    pub fn stage(&self, i: usize, s: &str) {
        self.history
            .execute(
                "UPDATE thread_turns SET status=? WHERE thread_id=?",
                params![s, thread_id(i)],
            )
            .unwrap();
    }
}

pub fn benchmark(count: usize, mut render: impl FnMut(&[Task])) {
    for n in [1, 3, 6] {
        let f = Fixture::new(n);
        let (tx, rx) = mpsc::channel();
        let watch = Watch::start(f.tmp.path().to_owned(), move || {
            let _ = tx.send(());
        });
        rx.recv_timeout(Duration::from_secs(5))
            .expect("initial observation");
        let initial = watch.take().unwrap();
        assert_eq!(initial.tasks.len(), n);
        assert!(initial.online);
        render(&initial.tasks);
        let mut samples = Vec::new();
        for i in 0..count {
            let index = i % n;
            f.item(index, i as i64 + 1, "commandExecution");
            let start = Instant::now();
            loop {
                rx.recv_timeout(Duration::from_secs(6)).expect("WAL event");
                let update = watch.take().unwrap();
                if update.tasks[index].work as usize == i / n + 1 {
                    render(&update.tasks);
                    samples.push(start.elapsed().as_micros() / 1000);
                    break;
                }
            }
        }
        samples.sort_unstable();
        println!(
            "{}",
            serde_json::json!({"tasks":n,"samples":count,"p50_ms":samples[count/2],"p95_ms":samples[(count*95).div_ceil(100)-1],"max_ms":samples[count-1]})
        );
    }
}
