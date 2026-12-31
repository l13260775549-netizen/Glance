//! Optional model-facing path. Nothing in the display loop calls this server.
use crate::{config, model::*, source};
use fs2::FileExt;
use serde_json::{json, Value};
use std::{
    fs,
    io::{self, BufRead, Read, Write},
    path::{Path, PathBuf},
};
/// Produce a copyable snippet only. Never alter the user's Codex configuration.
pub fn snippet(path: &Path) -> String {
    let command = serde_json::to_string(path.to_string_lossy().as_ref()).expect("string");
    format!("[mcp_servers.glance]\ncommand = {command}\nargs = [\"--mcp\"]\n")
}
type Summary = Vec<(String, u8, Status)>;
fn compact(tasks: &[Task]) -> Summary {
    tasks
        .iter()
        // The Codex integration has no access to other clients' activity.
        .filter(|t| t.provider().is_none())
        .map(|t| (t.key.clone(), t.percent, t.status))
        .collect()
}

// Only the three anonymous columns exposed by the MCP tool. No titles, paths or IDs.
// The lock is owned by the app, so a crash cannot make an old file appear live.
pub struct Snapshot {
    file: PathBuf,
    last: Option<Summary>,
    retry: Option<std::time::Instant>,
}
impl Snapshot {
    pub fn new(dir: &Path) -> Self {
        let mut current = Self {
            file: dir.join("progress.json"),
            last: None,
            retry: None,
        };
        current.publish(&[]);
        current
    }
    pub fn publish(&mut self, tasks: &[Task]) {
        self.retry = None;
        let data = compact(tasks);
        if self.last.as_ref() == Some(&data) {
            return;
        }
        if config::atomic(&self.file, &serde_json::to_vec(&data).unwrap()).is_ok() {
            self.last = Some(data);
        } else {
            // A reader can temporarily prevent a Windows file replacement.
            // A quiet task may never trigger another watcher notification.
            self.retry = Some(std::time::Instant::now() + std::time::Duration::from_millis(250));
        }
    }
    pub fn retry_delay(&mut self, tasks: &[Task], delay: u32) -> u32 {
        if self
            .retry
            .is_some_and(|due| due <= std::time::Instant::now())
        {
            self.publish(tasks);
        }
        self.retry.map_or(delay, |due| {
            delay.min(
                (due.saturating_duration_since(std::time::Instant::now())
                    .as_millis() as u32)
                    .max(1),
            )
        })
    }
}
impl Drop for Snapshot {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.file);
    }
}
fn active(dir: &Path) -> Option<Summary> {
    let file = fs::File::open(dir.join("instance.lock")).ok()?;
    match FileExt::try_lock_shared(&file) {
        Ok(()) => {
            let _ = FileExt::unlock(&file);
            return None;
        }
        Err(e) if e.raw_os_error() == fs2::lock_contended_error().raw_os_error() => {}
        Err(_) => return None,
    }
    let data = fs::read(dir.join("progress.json")).ok()?;
    let rows = serde_json::from_slice::<Summary>(&data).ok()?;
    rows.iter()
        .all(|(k, p, _)| {
            k.len() <= 6 && k.bytes().all(|b| b.is_ascii_uppercase()) && (1..=100).contains(p)
        })
        .then_some(rows)
}
fn current(ledger: &mut Ledger) -> Option<Summary> {
    if let Some(rows) = active(&config::profile()) {
        return Some(rows);
    }
    // An explicit call also works with no floating window. No background polling.
    let mut db = source::Reader::new(source::home());
    let t = now();
    let ids = ledger.active_ids();
    ledger.update(db.poll(t, &ids, true).ok()?, t, true);
    Some(compact(&ledger.tasks()))
}
fn err(id: &Value, n: i32, s: &str) -> Value {
    json!({"jsonrpc":"2.0","id":id,"error":{"code":n,"message":s}})
}
fn handle(v: &Value, read: impl FnOnce() -> Option<Summary>) -> Option<Value> {
    let id = &v["id"];
    if v["jsonrpc"] != "2.0" || !v["method"].is_string() {
        return Some(err(id, -32600, "Invalid request"));
    }
    v.get("id")?;
    let p = &v["params"];
    let result = match v["method"].as_str()? {
        "initialize" => {
            const SUPPORTED: [&str; 4] = ["2024-11-05", "2025-03-26", "2025-06-18", "2025-11-25"];
            let ver = p["protocolVersion"]
                .as_str()
                .filter(|s| SUPPORTED.contains(s))
                .unwrap_or(SUPPORTED[3]);
            json!({"protocolVersion":ver,"serverInfo":{"name":"Glance","version":env!("CARGO_PKG_VERSION")},"capabilities":{"tools":{}}})
        }
        "ping" => json!({}),
        "tools/list" => {
            json!({"tools":[{"name":"progress","description":"Local Codex [id,%,state].","inputSchema":{"type":"object","properties":{"id":{"type":"string"}},"additionalProperties":false},"annotations":{"readOnlyHint":true}}]})
        }
        "tools/call" if p["name"] == "progress" => {
            let args = &p["arguments"];
            if !args.is_null()
                && args
                    .as_object()
                    .is_none_or(|a| a.iter().any(|(k, v)| k != "id" || !v.is_string()))
            {
                return Some(err(id, -32602, "Invalid arguments"));
            }
            let key = args["id"].as_str();
            if let Some(mut rows) = read() {
                if let Some(k) = key {
                    rows.retain(|row| row.0.eq_ignore_ascii_case(k));
                }
                json!({"content":[{"type":"text","text":serde_json::to_string(&rows).unwrap()}]})
            } else {
                json!({"isError":true,"content":[{"type":"text","text":"offline"}]})
            }
        }
        "tools/call" => return Some(err(id, -32602, "Unknown tool")),
        _ => return Some(err(id, -32601, "Method not found")),
    };
    Some(json!({"jsonrpc":"2.0","id":id,"result":result}))
}
pub fn serve(input: impl BufRead, output: impl Write) -> io::Result<()> {
    let mut ledger = Ledger::default();
    serve_with(input, output, || current(&mut ledger))
}
fn serve_with(
    mut input: impl BufRead,
    mut output: impl Write,
    mut read: impl FnMut() -> Option<Summary>,
) -> io::Result<()> {
    let mut line = String::new();
    loop {
        line.clear();
        if (&mut input).take(65537).read_line(&mut line)? == 0 {
            return Ok(());
        }
        if line.len() > 65536 {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let result = match serde_json::from_str(&line) {
            Ok(v) => handle(&v, &mut read),
            Err(_) => Some(err(&Value::Null, -32700, "Parse error")),
        };
        if let Some(response) = result {
            writeln!(output, "{response}")?;
            output.flush()?;
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn recover_after_snapshot_write_failure_without_another_event() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("progress.json");
        fs::create_dir(&path).unwrap();
        let mut snap = Snapshot::new(tmp.path());
        let tasks = demo(2);
        snap.publish(&tasks);
        assert!(snap.retry.is_some());
        fs::remove_dir(&path).unwrap();
        snap.retry = Some(std::time::Instant::now());
        assert_eq!(snap.retry_delay(&tasks, 1500), 1500);
        let read: Summary = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
        assert_eq!(read, compact(&tasks));
        assert!(snap.retry.is_none());
    }
    #[test]
    fn codex_transport_never_includes_hook_clients() {
        let tasks = crate::diagnostic::platform_demo(crate::i18n::Language::En);
        let mut lines = String::from("{\n");
        for id in 0..1000 {
            let args = if id % 2 == 0 {
                json!({})
            } else {
                json!({"id":"B"})
            };
            let req = json!({"jsonrpc":"2.0","id":id,"method":"tools/call","params":{"name":"progress","arguments":args}});
            lines.push_str(&format!("{req}\n"));
        }
        let mut out = Vec::new();
        serve_with(lines.as_bytes(), &mut out, || Some(compact(&tasks))).unwrap();
        let rows = String::from_utf8(out).unwrap();
        assert_eq!(rows.lines().count(), 1001);
        assert!(!rows.contains("Grok") && !rows.contains("Antigravity"));
        for (i, row) in rows.lines().enumerate() {
            let v: Value = serde_json::from_str(row).unwrap();
            if i == 0 {
                assert_eq!(v["error"]["code"], -32700);
                continue;
            }
            let expected = if i % 2 == 1 {
                r#"[["A",76,"run"]]"#
            } else {
                "[]"
            };
            assert_eq!(v["result"]["content"][0]["text"], expected);
        }
    }
    #[test]
    fn server_and_exported_commands_use_glance() {
        let req = json!({"jsonrpc":"2.0","id":1,"method":"initialize"});
        let reply = handle(&req, || panic!()).unwrap();
        assert_eq!(reply["result"]["serverInfo"]["name"], "Glance");
        assert_eq!(
            reply["result"]["serverInfo"]["version"],
            env!("CARGO_PKG_VERSION")
        );
        for path in [
            "/My Apps/Glance.app/Contents/MacOS/Glance",
            r"C:\My Apps\Glance\Glance.exe",
        ] {
            let cfg = snippet(Path::new(path));
            let mut lines = cfg.lines();
            assert_eq!(lines.next(), Some("[mcp_servers.glance]"));
            let cmd = lines.next().unwrap().strip_prefix("command = ").unwrap();
            assert_eq!(serde_json::from_str::<String>(cmd).unwrap(), path);
            assert_eq!(lines.next(), Some(r#"args = ["--mcp"]"#));
            assert!(lines.next().is_none());
        }
    }
    #[test]
    fn compact_private() {
        let v = json!({"jsonrpc":"2.0","id":0,"method":"tools/call","params":{"name":"progress","arguments":{"id":"B"}}});
        let r = handle(&v, || Some(compact(&demo(6)))).unwrap();
        assert_eq!(r["result"]["content"][0]["text"], r#"[["B",42,"stuck"]]"#);
        assert!(!r.to_string().contains("00000000"));
    }
    #[test]
    fn discovery_does_not_poll() {
        for m in ["initialize", "tools/list", "ping", "nonsense"] {
            assert!(handle(&json!({"jsonrpc":"2.0","id":1,"method":m}), || panic!()).is_some())
        }
        assert!(handle(
            &json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
            || panic!()
        )
        .is_none())
    }
    #[test]
    fn dead_snapshot_ignored() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        let lock = config::lock(dir).unwrap();
        let mut snap = Snapshot::new(dir);
        snap.publish(&demo(3));
        assert_eq!(active(dir).unwrap().len(), 3);
        drop(lock);
        assert_eq!(active(dir), None);
        drop(snap);
        assert!(!dir.join("progress.json").exists());
    }
}
