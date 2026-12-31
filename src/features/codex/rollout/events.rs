//! Decode complete JSON records and update one turn's metadata.
use super::Head;
use crate::features::progress::{is_id, Ms, Sample, Stage};
use crate::features::progress::{Signal as Kind, Timeline};
use serde::Deserialize;
use std::collections::HashMap;
use time::{format_description::well_known::Rfc3339, OffsetDateTime};

#[derive(Deserialize, Default)]
#[serde(default)]
struct Event<'a> {
    timestamp: &'a str,
    #[serde(borrow, rename = "type")]
    kind: &'a str,
    #[serde(borrow)]
    payload: Payload<'a>,
}
#[derive(Deserialize, Default)]
#[serde(default)]
struct Payload<'a> {
    id: Option<&'a str>,
    name: Option<&'a str>,
    role: Option<&'a str>,
    phase: Option<&'a str>,
    delivery: Option<&'a str>,
    call_id: Option<&'a str>,
    item: Option<Item<'a>>,
    turn_id: &'a str,
    #[serde(rename = "type")]
    kind: &'a str,
    started_at: Option<i64>,
    source: Option<serde_json::Value>,
    thread_source: Option<&'a str>,
    #[serde(borrow)]
    plan: Option<Vec<Step<'a>>>,
}
#[derive(Deserialize)]
struct Step<'a> {
    status: &'a str,
}
#[derive(Deserialize)]
struct Item<'a> {
    #[serde(rename = "type")]
    kind: &'a str,
    phase: Option<&'a str>,
    delivery: Option<&'a str>,
}

fn count_plan(steps: &[Step<'_>]) -> Option<(u32, u32)> {
    if steps.is_empty()
        || steps.len() > 1024
        || steps.iter().any(|s| {
            !matches!(
                s.status,
                "completed" | "in_progress" | "inProgress" | "pending"
            )
        })
    {
        return None;
    }
    Some((
        steps.iter().filter(|s| s.status == "completed").count() as u32,
        steps.len() as u32,
    ))
}

// Called only after verifying the event type, exact built-in name and turn.
// A tool output or a user message quoting a plan can never set the estimate.
fn call_plan(line: &[u8]) -> Option<(u32, u32)> {
    #[derive(Deserialize)]
    struct Call {
        payload: Args,
    }
    #[derive(Deserialize)]
    struct Args {
        arguments: String,
    }
    #[derive(Deserialize)]
    struct Plan<'a> {
        #[serde(borrow)]
        plan: Vec<Step<'a>>,
    }
    let args = serde_json::from_slice::<Call>(line).ok()?.payload.arguments;
    let plan = serde_json::from_str::<Plan<'_>>(&args).ok()?;
    count_plan(&plan.plan)
}

fn stamp(s: &str) -> Ms {
    OffsetDateTime::parse(s, &Rfc3339)
        .map(|v| (v.unix_timestamp_nanos() / 1_000_000) as i64)
        .unwrap_or(0)
}

#[derive(Default)]
pub(super) struct Events {
    pub(super) meta: bool,
    pub(super) reject: bool,
    pub(super) sample: Sample,
    timeline: Timeline,
    calls: HashMap<String, Ms>,
    pub(super) plan_only: bool,
    pub(super) plan_at: Ms,
}

impl Events {
    pub(super) fn new(plan_only: bool) -> Self {
        Self {
            plan_only,
            ..Default::default()
        }
    }

    pub(super) fn evidence_sample(&mut self) -> Option<Sample> {
        if !self.sample.valid() {
            return None;
        }
        self.sample.evidence = self.timeline.evidence();
        Some(self.sample.clone())
    }

    fn read_header(&mut self, kind: &str, p: &Payload<'_>, head: &Head) {
        let source = p
            .source
            .as_ref()
            .and_then(|s| {
                s.as_str()
                    .or_else(|| s.get("custom").and_then(|x| x.as_str()))
            })
            .unwrap_or("");
        self.reject = kind != "session_meta"
            || p.id != Some(head.id.as_str())
            || !is_id(&head.id)
            || !matches!(
                source,
                "cli" | "vscode" | "desktop" | "appServer" | "app_server" | "chatgpt" | "atlas"
            )
            || p.thread_source
                .is_some_and(|s| s != "user" && !s.is_empty());
        self.meta = true;
    }

    fn start(&mut self, head: &Head, p: &Payload<'_>, when: Ms) {
        self.timeline = Timeline::default();
        self.plan_at = 0;
        self.calls.clear();
        self.sample = Sample {
            id: head.id.clone(),
            turn: p.turn_id.to_owned(),
            title: head.title.clone(),
            project: head.project.clone(),
            stage: Stage::Working,
            start: p
                .started_at
                .filter(|s| *s > 0)
                .map(|s| if s < 10_000_000_000 { s * 1000 } else { s })
                .unwrap_or(when),
            seen: when,
            ..Default::default()
        };
    }

    pub(super) fn line(&mut self, line: &[u8], head: &Head) {
        if self.reject {
            return;
        }
        if self.plan_only && self.meta {
            let Ok(header) = std::str::from_utf8(line) else {
                return;
            };
            if ![
                "task_started",
                "plan_update",
                "update_plan",
                "task_complete",
                "turn_aborted",
                "task_failed",
            ]
            .iter()
            .any(|k| header.contains(k))
            {
                return;
            }
        }
        let Ok(e) = serde_json::from_slice::<Event<'_>>(line) else {
            return;
        };
        let p = e.payload;
        if !self.meta {
            self.read_header(e.kind, &p, head);
            return;
        }
        if e.kind != "event_msg" && e.kind != "response_item" {
            return;
        }
        let when = stamp(e.timestamp);
        if when <= 0 {
            return;
        }
        if e.kind == "event_msg" && p.kind == "task_started" && is_id(p.turn_id) {
            self.start(head, &p, when);
            return;
        }
        let r = &mut self.sample;
        if r.turn.is_empty() || r.stage.ended() || (!p.turn_id.is_empty() && p.turn_id != r.turn) {
            return;
        }
        let plan = match (e.kind, p.kind) {
            ("event_msg", "plan_update" | "turn_plan_updated") => {
                p.plan.as_deref().and_then(count_plan)
            }
            ("response_item", "function_call")
                if matches!(p.name, Some("update_plan" | "functions.update_plan")) =>
            {
                call_plan(line)
            }
            _ => None,
        };
        if let Some(progress) = plan {
            r.plan = Some(progress);
            self.plan_at = when;
            r.seen = r.seen.max(when);
            return;
        }
        self.apply(e.kind, p, when);
    }

    fn apply(&mut self, kind: &str, p: Payload<'_>, when: Ms) {
        let r = &mut self.sample;
        match (kind, p.kind) {
            ("event_msg", "task_complete" | "turn_aborted" | "task_failed")
                if p.turn_id == r.turn =>
            {
                r.stage = Stage::parse(p.kind)
            }
            _ if self.plan_only => return,
            (
                "event_msg",
                "request_user_input"
                | "exec_approval_request"
                | "apply_patch_approval_request"
                | "request_permissions",
            ) => r.stage = Stage::Waiting,
            ("event_msg", "user_message" | "user_input_response" | "approval_response") => {
                r.stage = Stage::Working;
                r.answering = false;
            }
            ("event_msg", "item_completed")
                if p.item.as_ref().is_some_and(|v| v.kind == "AgentMessage") =>
            {
                let item = p.item.unwrap();
                r.answering = matches!(item.phase, Some("final_answer" | "finalAnswer"))
                    && item.delivery.is_none();
                self.timeline.record(r.start, when, 0, Kind::Message);
                r.stage = Stage::Working
            }
            ("response_item", "message") if p.role == Some("assistant") => {
                // The paired item_completed event carries delivery metadata.
                // Raw messages can be async, so are not sufficient for a finish signal.
                self.timeline.record(r.start, when, 0, Kind::Message);
                r.stage = Stage::Working;
            }
            ("event_msg", "agent_message") => {
                self.timeline.record(r.start, when, 0, Kind::Message);
                r.answering = p.phase == Some("final_answer") && p.delivery.is_none();
                r.stage = Stage::Working
            }
            ("response_item", "reasoning") => {
                self.timeline.record(r.start, when, 0, Kind::Thought);
                r.answering = false;
                r.stage = Stage::Working
            }
            ("response_item", "function_call" | "custom_tool_call") => {
                if let Some(id) = p
                    .call_id
                    .filter(|s| s.len() <= 160 && self.calls.len() < 64)
                {
                    self.calls.insert(id.into(), when);
                }
                r.live_tool = true;
                r.answering = false;
                r.stage = Stage::Working
            }
            (
                "response_item",
                "function_call_output" | "custom_tool_call_output" | "web_search_call",
            ) => {
                let began = p
                    .call_id
                    .and_then(|id| self.calls.remove(id))
                    .unwrap_or(when);
                self.timeline
                    .record(r.start, when, when.saturating_sub(began), Kind::Work);
                r.work = r.work.saturating_add(1);
                r.live_tool = !self.calls.is_empty();
                r.answering = false;
                r.stage = Stage::Working
            }
            _ => return,
        }
        r.seen = r.seen.max(when);
    }
}
