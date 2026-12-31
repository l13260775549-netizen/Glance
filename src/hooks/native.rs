//! Read only the metadata needed to recognize native hook events. The caller
//! verifies the invoking process separately. No client can submit a percentage.
use super::{Client, Event, Phase};
use serde::Deserialize;

// Deliberately omit prompt, tool input/output, transcripts, email and model
// fields. A model running in a supported host does not identify its client.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Payload {
    hook_event_name: Option<String>,
    #[serde(rename = "hook_event_name")]
    snake_event: Option<String>,
    session_id: Option<String>,
    #[serde(rename = "session_id")]
    snake_session: Option<String>,
    #[serde(alias = "source", alias = "client", alias = "client_identifier")]
    client_identifier: Option<String>,
    transcript_path: Option<String>,
    #[serde(rename = "transcript_path")]
    snake_transcript: Option<String>,
    #[serde(alias = "subagent_id", alias = "subagentType", alias = "subagent_type")]
    subagent_id: Option<serde::de::IgnoredAny>,
    #[serde(rename = "agent_id")]
    agent: Option<String>,
    #[serde(rename = "client_type")]
    client_type: Option<String>,
    #[serde(rename = "source_type")]
    source_type: Option<String>,
    cwd: Option<String>,
    timestamp: Option<String>,
    #[serde(rename = "permission_mode")]
    permission: Option<String>,
    #[serde(rename = "prompt_id")]
    snake_prompt: Option<String>,
    #[serde(rename = "turn_id")]
    kimi_turn: Option<TurnId>,
    #[serde(rename = "finish_reason")]
    finish: Option<String>,
    #[serde(rename = "tool_call_id")]
    tool_call_id: Option<String>,
    // Antigravity
    conversation_id: Option<String>,
    root_conversation_id: Option<String>,
    invocation_num: Option<u64>,
    tool_call: Option<Tool>,
    termination_reason: Option<String>,
    fully_idle: Option<bool>,
    error: Option<String>,
    // Grok Build terminal
    workspace_root: Option<String>,
    prompt_id: Option<String>,
    tool_use_id: Option<String>,
    notification_type: Option<String>,
    reason: Option<String>,
    // Grok Build Agents Window
    #[serde(rename = "conversation_id")]
    snake_conversation: Option<String>,
    #[serde(rename = "generation_id")]
    generation: Option<String>,
    #[serde(rename = "tool_use_id")]
    snake_tool: Option<String>,
    #[serde(rename = "cursor_version")]
    version: Option<String>,
    #[serde(rename = "workspace_roots")]
    roots: Option<Vec<serde::de::IgnoredAny>>,
    status: Option<String>,
}

#[derive(Deserialize)]
struct Tool {
    id: String,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum TurnId {
    Text(String),
    Number(u64),
}

fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 128
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_.:".contains(&b))
        && id.bytes().any(|b| b.is_ascii_alphanumeric())
}

pub(super) fn parse(client: Client, input: &[u8]) -> Option<Event> {
    let p: Payload =
        serde_json::from_slice(input.strip_prefix(b"\xef\xbb\xbf").unwrap_or(input)).ok()?;
    if p.subagent_id.is_some()
        || (p.agent.is_some() && client != Client::Kimi)
        || [&p.client_type, &p.source_type]
            .into_iter()
            .flatten()
            .any(|s| s.to_ascii_lowercase().contains("claude"))
        || p.client_identifier
            .as_deref()
            .is_some_and(|s| s.to_ascii_lowercase().contains("claude"))
        || [p.transcript_path.as_deref(), p.snake_transcript.as_deref()]
            .into_iter()
            .flatten()
            .any(|path| {
                path.split(['/', '\\']).any(|part| {
                    let part = part.to_ascii_lowercase();
                    part.starts_with(".claude")
                        || matches!(part.as_str(), "claude" | "claude-code" | "claude code")
                })
            })
    {
        return None;
    }
    let event = match client {
        Client::Antigravity => antigravity(p)?,
        Client::Grok => terminal(p)?,
        Client::GrokDesktop => desktop(p)?,
        Client::Kimi => kimi(p)?,
        Client::Qwen => qwen(p)?,
    };
    (valid_id(&event.session)
        && event.turn.as_deref().is_none_or(valid_id)
        && event.tool_id.as_deref().is_none_or(valid_id))
    .then_some(event)
}

// https://www.kimi.com/code/docs/en/kimi-code-cli/customization/hooks.html
// Main-agent turns and session-level shutdown use different payloads.
fn kimi(p: Payload) -> Option<Event> {
    if p.client_type.as_deref() != Some("kimi_code_cli")
        || p.cwd?.is_empty()
        || p.hook_event_name.is_some()
        || p.session_id.is_some()
    {
        return None;
    }
    let name = p.snake_event.as_deref()?;
    if (name == "SessionEnd" && p.agent.is_some())
        || (name != "SessionEnd" && p.agent.as_deref() != Some("main"))
    {
        return None;
    }
    let turn = p.kimi_turn.map(|t| match t {
        TurnId::Text(t) => t,
        TurnId::Number(n) => n.to_string(),
    });
    let phase = match name {
        "TurnStarted" if turn.is_some() => Phase::Start,
        "PreToolUse" => Phase::ToolStart,
        "PostToolUse" | "PostToolUseFailure" => Phase::ToolEnd,
        "PermissionRequest" => Phase::Waiting,
        "PermissionResult" => Phase::Activity,
        "Stop" => match p.finish.as_deref() {
            Some("stop" | "end_turn") if turn.is_some() => Phase::Success,
            Some("error" | "length" | "max_tokens") => Phase::Failed,
            Some("cancelled" | "canceled") => Phase::Cancelled,
            _ => Phase::Stopped,
        },
        "SessionEnd" => Phase::Stopped,
        _ => return None,
    };
    Some(Event {
        session: p.snake_session?,
        turn,
        phase,
        tool_id: p.tool_call_id,
    })
}

// https://qwenlm.github.io/qwen-code-docs/en/users/features/hooks/
// The native project environment is checked independently in origin.rs.
// Stop is a continuation checkpoint, not evidence of successful completion.
fn qwen(p: Payload) -> Option<Event> {
    if p.client_type.is_some()
        || p.hook_event_name.is_some()
        || p.session_id.is_some()
        || p.cwd?.is_empty()
        || p.timestamp?.is_empty()
        || p.permission?.is_empty()
        || p.snake_transcript.is_none()
        || p.snake_conversation.is_some()
    {
        return None;
    }
    let phase = match p.snake_event.as_deref()? {
        "UserPromptSubmit" => Phase::Start,
        "PreToolUse" => Phase::ToolStart,
        "PostToolUse" | "PostToolUseFailure" => Phase::ToolEnd,
        "StopFailure" => Phase::Failed,
        "Stop" | "SessionEnd" => Phase::Stopped,
        _ => return None,
    };
    Some(Event {
        session: p.snake_session?,
        turn: p.snake_prompt,
        phase,
        tool_id: p.snake_tool,
    })
}

// https://antigravity.google/docs/hooks/ — invocationNum counts model calls,
// not user turns. A Stop with background work outstanding is not a completion.
fn antigravity(p: Payload) -> Option<Event> {
    let session = p.conversation_id?;
    if !crate::model::is_id(&session)
        || p.root_conversation_id
            .as_ref()
            .is_some_and(|root| *root != session)
        || p.snake_event.is_some()
        || p.session_id.is_some()
        || p.snake_session.is_some()
    {
        return None;
    }
    let name = p.hook_event_name.as_deref()?;
    let phase = match name {
        "SessionStart" => Phase::SessionStart,
        "PreInvocation" if p.invocation_num == Some(0) => Phase::Start,
        "PreInvocation" | "PostInvocation" => Phase::Activity,
        "PreToolUse" => Phase::ToolStart,
        "PostToolUse" => Phase::ToolEnd,
        "Stop" => match p.termination_reason.as_deref() {
            Some("USER_CANCELED") => Phase::Cancelled,
            _ if p.error.as_deref().is_some_and(|s| !s.is_empty()) => Phase::Failed,
            Some(
                "ERROR"
                | "MAX_INVOCATIONS"
                | "MAX_FORCED_INVOCATIONS"
                | "MAX_TOKEN_BUDGET_EXCEEDED",
            ) => Phase::Failed,
            _ if p.fully_idle == Some(false) => Phase::Activity,
            Some("NO_TOOL_CALL") if p.fully_idle == Some(true) => Phase::Success,
            _ => Phase::Stopped,
        },
        _ => return None,
    };
    let tool_id = if matches!(phase, Phase::ToolStart | Phase::ToolEnd) {
        Some(p.tool_call?.id)
    } else {
        None
    };
    Some(Event {
        session,
        turn: None,
        phase,
        tool_id,
    })
}

// xai-org/grok-build, xai-grok-hooks/src/event.rs. The native camelCase
// fields have additional snake_case aliases in recent versions. Never
// accept just the aliases, which other clients also emit.
fn terminal(p: Payload) -> Option<Event> {
    let session = p.session_id?;
    p.workspace_root?;
    if p.snake_session
        .as_ref()
        .is_some_and(|other| *other != session)
        || p.conversation_id.is_some()
        || p.snake_conversation.is_some()
    {
        return None;
    }
    let turn = p.prompt_id;
    let (alias, phase) = match p.hook_event_name.as_deref()? {
        "user_prompt_submit" | "UserPromptSubmit" => ("UserPromptSubmit", Phase::Start),
        "pre_tool_use" | "PreToolUse" => ("PreToolUse", Phase::ToolStart),
        "post_tool_use" | "PostToolUse" => ("PostToolUse", Phase::ToolEnd),
        "post_tool_use_failure" | "PostToolUseFailure" => ("PostToolUseFailure", Phase::ToolEnd),
        "notification" | "Notification"
            if p.notification_type.as_deref() == Some("permission_prompt") =>
        {
            ("Notification", Phase::Waiting)
        }
        "stop" | "Stop" if p.reason.as_deref() == Some("end_turn") && turn.is_some() => {
            ("Stop", Phase::Success)
        }
        "stop" | "Stop" => ("Stop", Phase::Stopped),
        "stop_failure" | "StopFailure" => ("StopFailure", Phase::Failed),
        "stop_cancelled" | "StopCancelled" => ("StopCancelled", Phase::Cancelled),
        "session_end" | "SessionEnd" => ("SessionEnd", Phase::Stopped),
        _ => return None,
    };
    if p.snake_event.as_deref().is_some_and(|other| other != alias) {
        return None;
    }
    let tool_id = if matches!(phase, Phase::ToolStart | Phase::ToolEnd) {
        // Older terminal clients can send an empty toolUseId.
        p.tool_use_id.filter(|id| !id.is_empty())
    } else {
        None
    };
    Some(Event {
        session,
        turn,
        phase,
        tool_id,
    })
}

// https://docs.grok.com/build/agents-window/hooks — each user submission
// gets a generation_id. The desktop product uses the Cursor wire format.
fn desktop(p: Payload) -> Option<Event> {
    let session = p.snake_conversation?;
    p.roots?;
    if p.version?.is_empty()
        || p.hook_event_name.is_some()
        || p.snake_session
            .as_ref()
            .is_some_and(|other| *other != session)
    {
        return None;
    }
    let (phase, tool_id) = match p.snake_event.as_deref()? {
        "beforeSubmitPrompt" => (Phase::Start, None),
        "postToolUse" | "postToolUseFailure" => (Phase::ToolEnd, Some(p.snake_tool?)),
        "stop" => (
            match p.status.as_deref() {
                Some("completed") => Phase::Success,
                Some("error") => Phase::Failed,
                Some("aborted") => Phase::Cancelled,
                _ => Phase::Stopped,
            },
            None,
        ),
        "sessionEnd" => (Phase::Stopped, None),
        _ => return None,
    };
    let turn = if p.snake_event.as_deref() == Some("sessionEnd") {
        None
    } else {
        Some(p.generation?)
    };
    Some(Event {
        session,
        turn,
        phase,
        tool_id,
    })
}

/// No tool approvals, changes to prompts or automatic continuations. Only
/// acknowledge a user's own desktop submission and let Antigravity stop.
pub(super) fn response(client: Client, input: &[u8]) -> &'static str {
    if matches!(client, Client::Kimi | Client::Qwen) {
        // Plain text on stdout could be injected into the model context.
        return "";
    }
    #[derive(Deserialize)]
    struct Header {
        #[serde(rename = "hookEventName")]
        ag: Option<String>,
        #[serde(rename = "hook_event_name")]
        desktop: Option<String>,
    }
    let Ok(h) =
        serde_json::from_slice::<Header>(input.strip_prefix(b"\xef\xbb\xbf").unwrap_or(input))
    else {
        return "{}";
    };
    match client {
        Client::GrokDesktop if h.desktop.as_deref() == Some("beforeSubmitPrompt") => {
            r#"{"continue":true}"#
        }
        Client::Antigravity if h.ag.as_deref() == Some("Stop") => r#"{"decision":"stop"}"#,
        _ => "{}",
    }
}

#[cfg(test)]
mod tests {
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
}
