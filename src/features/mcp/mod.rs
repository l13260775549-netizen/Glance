//! Optional model-facing path. Nothing in the display loop calls this server.
use crate::features::progress::Ledger;

use serde_json::{json, Value};
use std::{
    io::{self, BufRead, Read, Write},
    path::Path,
};
/// Produce a copyable snippet only. Never alter the user's Codex configuration.
pub fn snippet(path: &Path) -> String {
    let command = serde_json::to_string(path.to_string_lossy().as_ref()).expect("string");
    format!("[mcp_servers.glance]\ncommand = {command}\nargs = [\"--mcp\"]\n")
}
mod snapshot;
pub(crate) use snapshot::Snapshot;
use snapshot::{current, Summary};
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
    use super::snapshot::{active, compact};
    use super::*;
    use crate::{features::progress::*, infrastructure::storage as config};

    #[test]
    fn codex_transport_never_includes_hook_clients() {
        let tasks = crate::features::progress::platform_demo(crate::shared::i18n::Language::En);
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
