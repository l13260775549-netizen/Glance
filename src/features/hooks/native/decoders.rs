//! Convert provider-specific wire fields to the common event lifecycle.
use super::{Event, Payload, Phase, TurnId};

// https://www.kimi.com/code/docs/en/kimi-code-cli/customization/hooks.html
// Main-agent turns and session-level shutdown use different payloads.
pub(super) fn kimi(p: Payload) -> Option<Event> {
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
pub(super) fn qwen(p: Payload) -> Option<Event> {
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
pub(super) fn antigravity(p: Payload) -> Option<Event> {
    let session = p.conversation_id?;
    if !crate::features::progress::is_id(&session)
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
pub(super) fn terminal(p: Payload) -> Option<Event> {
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
pub(super) fn desktop(p: Payload) -> Option<Event> {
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
