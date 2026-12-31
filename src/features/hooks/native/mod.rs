//! Read only the metadata needed to recognize native hook events. The caller
//! verifies the invoking process separately. No client can submit a percentage.
mod decoders;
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
        Client::Antigravity => decoders::antigravity(p)?,
        Client::Grok => decoders::terminal(p)?,
        Client::GrokDesktop => decoders::desktop(p)?,
        Client::Kimi => decoders::kimi(p)?,
        Client::Qwen => decoders::qwen(p)?,
    };
    (valid_id(&event.session)
        && event.turn.as_deref().is_none_or(valid_id)
        && event.tool_id.as_deref().is_none_or(valid_id))
    .then_some(event)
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
mod tests;
