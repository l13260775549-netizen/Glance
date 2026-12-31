use super::*;
use serde_json::{json, Value};

const AG_ID: &str = "11111111-2222-4333-8444-555555555555";

fn event(client: Client, payload: &Value) -> Option<Event> {
    parse(client, &serde_json::to_vec(payload).unwrap())
}

#[test]
fn kimi_only_observes_the_main_native_cli_turn() {
    let mut p = json!({"hook_event_name":"TurnStarted", "client_type":"kimi_code_cli",
        "agent_id":"main","cwd":"/repo","session_id":"s1","turn_id":7,"prompt":"PRIVATE"});
    let read = |p: &Value| event(Client::Kimi, p).unwrap();
    assert_eq!(read(&p).phase, Phase::Start);
    assert_eq!(read(&p).turn.as_deref(), Some("7"));
    assert!(event(Client::Qwen, &p).is_none());
    assert_eq!(response(Client::Kimi, b"{}"), "");
    p["hook_event_name"] = json!("PermissionRequest");
    assert_eq!(read(&p).phase, Phase::Waiting);
    p["hook_event_name"] = json!("PostToolUse");
    p["tool_call_id"] = json!("tool-1");
    assert_eq!(read(&p).tool_id.as_deref(), Some("tool-1"));
    p["hook_event_name"] = json!("Stop");
    assert_eq!(read(&p).phase, Phase::Stopped);
    p["finish_reason"] = json!("stop");
    assert_eq!(read(&p).phase, Phase::Success);
    for (k, v) in [
        ("agent_id", "sub"),
        ("client_type", "claude_code"),
        ("session_id", "?"),
        ("transcript_path", "/home/.claude/s"),
    ] {
        let mut bad = p.clone();
        bad[k] = json!(v);
        assert!(event(Client::Kimi, &bad).is_none());
    }
}

#[test]
fn qwen_respects_stop_uncertainty_and_rejects_foreign_events() {
    let mut p = json!({"hook_event_name":"UserPromptSubmit","session_id":"s1","cwd":"/tmp",
        "transcript_path":"/home/.qwen/log","permission_mode":"default","timestamp":"2026-12-31T01:00:00Z","prompt_id":"p1"});
    let read = |p: &Value| event(Client::Qwen, p).unwrap();
    assert_eq!(read(&p).phase, Phase::Start);
    assert_eq!(read(&p).turn.as_deref(), Some("p1"));
    assert!(event(Client::Kimi, &p).is_none());
    assert_eq!(response(Client::Qwen, b"{}"), "");
    p["hook_event_name"] = json!("PostToolUse");
    p["tool_use_id"] = json!("tool-1");
    assert_eq!(read(&p).tool_id.as_deref(), Some("tool-1"));
    p["hook_event_name"] = json!("Stop");
    assert_eq!(read(&p).phase, Phase::Stopped);
    p["hook_event_name"] = json!("StopFailure");
    assert_eq!(read(&p).phase, Phase::Failed);
    for (k, v) in [
        ("agent_id", "sub"),
        ("source_type", "claude_code"),
        ("timestamp", ""),
        ("transcript_path", "/home/.claude/s"),
    ] {
        let mut bad = p.clone();
        bad[k] = json!(v);
        assert!(event(Client::Qwen, &bad).is_none());
    }
}

#[test]
fn antigravity_understands_loop_boundaries_and_background_work() {
    let mut p = json!({"conversationId": AG_ID, "hookEventName":"SessionStart",
        "workspacePaths":["/repo"], "rootConversationId":AG_ID,
        "transcriptPath":"/home/me/.gemini/antigravity-ide/brain/x/.system_generated/logs/transcript.jsonl"});
    let ag = |p: &Value| event(Client::Antigravity, p).unwrap().phase;
    assert_eq!(ag(&p), Phase::SessionStart);
    p["hookEventName"] = json!("PreInvocation");
    p["invocationNum"] = json!(0);
    assert_eq!(ag(&p), Phase::Start);
    p["invocationNum"] = json!(1);
    assert_eq!(ag(&p), Phase::Activity);
    p["hookEventName"] = json!("PreToolUse");
    p["toolCall"] = json!({"id":"toolu_1","name":"run_command","args":{"command":"private"}});
    let e = event(Client::Antigravity, &p).unwrap();
    assert_eq!(e.session, AG_ID);
    assert!(e.turn.is_none());
    assert_eq!(e.tool_id.as_deref(), Some("toolu_1"));
    assert_eq!(e.phase, Phase::ToolStart);
    p["hookEventName"] = json!("PostToolUse");
    assert_eq!(ag(&p), Phase::ToolEnd);
    p["hookEventName"] = json!("Stop");
    p["terminationReason"] = json!("NO_TOOL_CALL");
    assert_eq!(ag(&p), Phase::Stopped);
    p["fullyIdle"] = json!(false);
    assert_eq!(ag(&p), Phase::Activity);
    p["fullyIdle"] = json!(true);
    assert_eq!(ag(&p), Phase::Success);
    p["error"] = json!("private");
    assert_eq!(ag(&p), Phase::Failed);
    p["error"] = json!("");
    assert_eq!(
        response(Client::Antigravity, &serde_json::to_vec(&p).unwrap()),
        r#"{"decision":"stop"}"#
    );
    for (why, expected) in [
        ("ERROR", Phase::Failed),
        ("USER_CANCELED", Phase::Cancelled),
        ("MAX_TOKEN_BUDGET_EXCEEDED", Phase::Failed),
        ("TERMINAL_CUSTOM_HOOK", Phase::Stopped),
    ] {
        p["terminationReason"] = json!(why);
        assert_eq!(ag(&p), expected);
    }
    p["rootConversationId"] = json!("22222222-2222-4333-8444-555555555555");
    assert!(event(Client::Antigravity, &p).is_none());
}

#[test]
fn grok_terminal_requires_native_fields_and_distinguishes_session_shutdown() {
    let mut p = json!({"hookEventName":"user_prompt_submit","hook_event_name":"UserPromptSubmit",
        "sessionId":"s1","session_id":"s1","promptId":"t1","workspaceRoot":"/repo",
        "prompt":"private","modelId":"model"});
    let terminal = |p: &Value| event(Client::Grok, p).unwrap();
    assert_eq!(terminal(&p).phase, Phase::Start);
    assert_eq!(terminal(&p).turn.as_deref(), Some("t1"));
    p["hook_event_name"] = Value::Null;
    p["notificationType"] = json!("permission_prompt");
    p["toolUseId"] = json!("tool_1");
    for (name, expected) in [
        ("pre_tool_use", Phase::ToolStart),
        ("notification", Phase::Waiting),
        ("post_tool_use_failure", Phase::ToolEnd),
        ("stop_failure", Phase::Failed),
        ("stop_cancelled", Phase::Cancelled),
        ("session_end", Phase::Stopped),
        ("stop", Phase::Stopped),
    ] {
        p["hookEventName"] = json!(name);
        assert_eq!(terminal(&p).phase, expected);
    }
    p["reason"] = json!("end_turn");
    assert_eq!(terminal(&p).phase, Phase::Success);
    p["promptId"] = Value::Null;
    assert_eq!(terminal(&p).phase, Phase::Stopped);
    p["subagentType"] = json!("explore");
    assert!(event(Client::Grok, &p).is_none());
}

#[test]
fn grok_desktop_correlates_generations_and_never_decides_tool_permissions() {
    let mut p = json!({"hook_event_name":"beforeSubmitPrompt","conversation_id":"conv1",
        "generation_id":"gen1","cursor_version":"1.7.2","workspace_roots":["/repo"],
        "user_email":"private", "prompt":"private"});
    let desktop = |p: &Value| event(Client::GrokDesktop, p).unwrap();
    let reply = |p: &Value| response(Client::GrokDesktop, &serde_json::to_vec(p).unwrap());
    assert_eq!(desktop(&p).phase, Phase::Start);
    assert_eq!(reply(&p), r#"{"continue":true}"#);
    p["hook_event_name"] = json!("preToolUse");
    assert!(event(Client::GrokDesktop, &p).is_none());
    assert_eq!(reply(&p), "{}");
    p["hook_event_name"] = json!("postToolUseFailure");
    p["tool_use_id"] = json!("abc");
    let tool = desktop(&p);
    assert_eq!(tool.turn.as_deref(), Some("gen1"));
    assert_eq!(tool.phase, Phase::ToolEnd);
    p["hook_event_name"] = json!("stop");
    for (status, phase) in [
        ("completed", Phase::Success),
        ("error", Phase::Failed),
        ("aborted", Phase::Cancelled),
        ("unknown", Phase::Stopped),
    ] {
        p["status"] = json!(status);
        assert_eq!(desktop(&p).phase, phase);
        assert_eq!(reply(&p), "{}");
    }
    p["generation_id"] = Value::Null;
    assert!(event(Client::GrokDesktop, &p).is_none());
}

#[test]
fn rejects_claude_untrusted_sources_cross_client_fields_and_unsafe_ids() {
    for client in [Client::Grok, Client::Antigravity, Client::GrokDesktop] {
        assert!(parse(client, b"{").is_none());
        assert!(event(client, &json!({"phase":"done","percent":100})).is_none());
        assert!(event(
            client,
            &json!({"hook_event_name":"Stop","session_id":"s1",
            "transcript_path":"/home/me/.claude/projects/x"})
        )
        .is_none());
    }
    let p = json!({"hookEventName":"stop","sessionId":"s1","workspaceRoot":"/repo",
        "promptId":"p1","reason":"end_turn"});
    for (field, value) in [
        (
            "transcriptPath",
            r"C:\Users\Someone\.Claude\projects\private.jsonl",
        ),
        ("transcript_path", "/tmp/.claude/projects/s1.jsonl"),
        ("clientIdentifier", "Claude-Code"),
        ("hook_event_name", "SessionEnd"),
        ("session_id", "other"),
        ("sessionId", "../../other"),
        ("promptId", ""),
    ] {
        let mut bad = p.clone();
        bad[field] = json!(value);
        assert!(event(Client::Grok, &bad).is_none(), "{field}");
    }
    assert!(event(Client::Antigravity, &p).is_none());
    assert!(event(Client::GrokDesktop, &p).is_none());
    let mut oversized = p;
    oversized["sessionId"] = json!("x".repeat(129));
    assert!(event(Client::Grok, &oversized).is_none());
}
