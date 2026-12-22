//! Claude Code adapter, verified against Claude Code 2.1.328 (subagent events and
//! transcript usage: 2.1.353).
//!
//! Mapping: `spec/protocol.md` §7. Payloads: `tests/fixtures/claude/2.1.328/` and
//! `tests/fixtures/claude/2.1.353/`.
//! Verified outputs: `tests/fixtures/claude/2.1.328/expected-output/`.
//!
//! Unverified parts are marked inline: `ExitPlanMode` → `plan`, the
//! `Notification` payload, and denying an AskUserQuestion via `PreToolUse`.

use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::Path;

use picket_protocol::{
    Decision, EventData, EventKind, Permission, Plan, Question, QuestionOption, QuestionSet,
    Request, RequestKind,
};
use serde_json::{Value, json};

use crate::common::{self, MAX_MESSAGE_CHARS, opt_string, req_str};
use crate::{Adapter, AdapterError, HookContext, HookOutcome};

pub mod usage;

const AGENT: &str = "claude";
const ASK_USER_QUESTION: &str = "AskUserQuestion";
const EXIT_PLAN_MODE: &str = "ExitPlanMode";
/// Message used when a deny decision carries none.
pub(crate) const DEFAULT_DENY_MESSAGE: &str = "Denied from Picket";

/// The Claude Code adapter.
#[derive(Debug, Clone, Copy, Default)]
pub struct ClaudeAdapter;

impl Adapter for ClaudeAdapter {
    fn agent(&self) -> &'static str {
        AGENT
    }

    fn parse(
        &self,
        event_name: &str,
        payload: &Value,
        ctx: &HookContext,
    ) -> Result<HookOutcome, AdapterError> {
        let kind = match event_name {
            "SessionStart" => EventKind::SessionStart,
            "SessionEnd" => EventKind::SessionEnd,
            "UserPromptSubmit" => EventKind::PromptSubmitted,
            "PreToolUse" => {
                if req_str(payload, "tool_name")? == ASK_USER_QUESTION {
                    return question_request(payload, ctx).map(HookOutcome::Request);
                }
                EventKind::ToolStarted
            }
            "PermissionRequest" => {
                return permission_request(payload, ctx).map(HookOutcome::Request);
            }
            "PostToolUse" => EventKind::ToolFinished,
            "Notification" => EventKind::Notification,
            "Stop" => EventKind::TurnDone,
            "SubagentStart" => EventKind::SubagentStarted,
            "SubagentStop" => EventKind::SubagentFinished,
            _ => return Ok(HookOutcome::Ignore),
        };

        let session = common::session(AGENT, payload, ctx)?;
        // Present on subagent events and on tool events fired inside a subagent (2.1.353).
        let mut data = EventData {
            transcript_path: opt_string(payload, "transcript_path"),
            agent_id: opt_string(payload, "agent_id"),
            agent_type: opt_string(payload, "agent_type"),
            ..EventData::default()
        };
        match kind {
            EventKind::ToolStarted | EventKind::ToolFinished => {
                data.tool = Some(req_str(payload, "tool_name")?.to_owned());
                data.tool_use_id = opt_string(payload, "tool_use_id");
                data.tool_input = payload.get("tool_input").cloned();
            }
            // Notification payload is unverified on 2.1.328 (never fired in the spike);
            // field names follow the Claude Code hooks docs.
            EventKind::Notification => {
                data.notification_type = opt_string(payload, "notification_type");
                data.message = opt_string(payload, "message");
            }
            EventKind::TurnDone => {
                data.message = opt_string(payload, "last_assistant_message")
                    .map(|m| common::truncate_chars(&m, MAX_MESSAGE_CHARS));
                data.running_agents = running_agents(payload);
            }
            EventKind::SubagentFinished => {
                data.agent_transcript_path = opt_string(payload, "agent_transcript_path");
            }
            _ => {}
        }
        Ok(HookOutcome::Event(common::event(
            ctx, session, kind, None, data,
        )))
    }

    fn render_decision(&self, request: &Request, decision: &Decision) -> Option<String> {
        let out = match request.kind {
            RequestKind::Permission | RequestKind::Plan => render_permission(decision)?,
            RequestKind::Question => render_question(request, decision)?,
        };
        Some(out.to_string())
    }
}

/// Ids of background subagents still running, from `Stop`'s `background_tasks`
/// (verified on 2.1.353). `None` when the field is missing.
fn running_agents(payload: &Value) -> Option<Vec<String>> {
    let tasks = payload.get("background_tasks")?.as_array()?;
    Some(
        tasks
            .iter()
            .filter(|t| {
                t.get("type").and_then(Value::as_str) == Some("subagent")
                    && t.get("status").and_then(Value::as_str) == Some("running")
            })
            .filter_map(|t| t.get("id").and_then(Value::as_str).map(str::to_owned))
            .collect(),
    )
}

/// `PermissionRequest` → `permission` (or `plan` for `ExitPlanMode`).
fn permission_request(payload: &Value, ctx: &HookContext) -> Result<Request, AdapterError> {
    let session = common::session(AGENT, payload, ctx)?;
    let tool = req_str(payload, "tool_name")?.to_owned();
    let input = payload.get("tool_input").cloned().unwrap_or(Value::Null);
    let mut data = EventData {
        tool: Some(tool.clone()),
        transcript_path: opt_string(payload, "transcript_path"),
        ..EventData::default()
    };

    let (kind, permission, plan) = if tool == EXIT_PLAN_MODE {
        // UNVERIFIED: ExitPlanMode reaching PermissionRequest with `tool_input.plan`
        // was not captured in the 2.1.328 spike. Answered with the same
        // PermissionRequest allow/deny output as any other tool.
        let markdown = input
            .get("plan")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned();
        data.tool_input = Some(input);
        (RequestKind::Plan, None, Some(Plan { markdown }))
    } else {
        let summary = summarize(&tool, &input);
        (
            RequestKind::Permission,
            Some(Permission {
                tool,
                input,
                summary,
            }),
            None,
        )
    };

    Ok(Request {
        id: ctx.new_id.clone(),
        ts: ctx.now.clone(),
        session,
        kind,
        timeout_ms: kind.default_timeout_ms(),
        permission,
        question: None,
        plan,
        data: Some(data),
    })
}

/// `PreToolUse` for AskUserQuestion → `question`.
fn question_request(payload: &Value, ctx: &HookContext) -> Result<Request, AdapterError> {
    let session = common::session(AGENT, payload, ctx)?;
    let input = payload
        .get("tool_input")
        .ok_or_else(|| AdapterError::BadPayload("missing `tool_input`".into()))?;
    let questions = input
        .get("questions")
        .and_then(Value::as_array)
        .ok_or_else(|| AdapterError::BadPayload("missing `tool_input.questions`".into()))?
        .iter()
        .map(parse_question)
        .collect::<Result<Vec<_>, _>>()?;

    Ok(Request {
        id: ctx.new_id.clone(),
        ts: ctx.now.clone(),
        session,
        kind: RequestKind::Question,
        timeout_ms: RequestKind::Question.default_timeout_ms(),
        permission: None,
        question: Some(QuestionSet { questions }),
        plan: None,
        data: Some(EventData {
            tool: Some(ASK_USER_QUESTION.to_owned()),
            tool_use_id: opt_string(payload, "tool_use_id"),
            // Kept verbatim so the answer can echo the original questions exactly.
            tool_input: Some(input.clone()),
            transcript_path: opt_string(payload, "transcript_path"),
            ..EventData::default()
        }),
    })
}

fn parse_question(q: &Value) -> Result<Question, AdapterError> {
    let question = req_str(q, "question")?.to_owned();
    let options = q
        .get("options")
        .and_then(Value::as_array)
        .map(|opts| {
            opts.iter()
                .filter_map(|o| {
                    Some(QuestionOption {
                        label: o.get("label")?.as_str()?.to_owned(),
                        description: opt_string(o, "description"),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    Ok(Question {
        question,
        header: opt_string(q, "header"),
        multi_select: q
            .get("multiSelect")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        options,
    })
}

/// Human summary for a permission prompt.
fn summarize(tool: &str, input: &Value) -> String {
    let field = |k: &str| input.get(k).and_then(Value::as_str);
    match tool {
        "Bash" => match field("command") {
            Some(cmd) => format!("Run: {}", common::one_line(cmd)),
            None => "Run a shell command".to_owned(),
        },
        "Write" | "Edit" | "MultiEdit" => match field("file_path") {
            Some(path) => format!("Edit {path}"),
            None => format!("Use {tool}"),
        },
        "WebFetch" => match field("url") {
            Some(url) => format!("Fetch {url}"),
            None => format!("Use {tool}"),
        },
        _ => format!("Use {tool}"),
    }
}

/// `PermissionRequest` output (verified for allow and deny on 2.1.328).
fn render_permission(decision: &Decision) -> Option<Value> {
    let decision = match decision {
        Decision::Allow { .. } => json!({ "behavior": "allow" }),
        Decision::Deny { message } => json!({
            "behavior": "deny",
            "message": message.as_deref().unwrap_or(DEFAULT_DENY_MESSAGE),
        }),
        Decision::Answer { .. } | Decision::Defer => return None,
    };
    Some(json!({
        "hookSpecificOutput": { "hookEventName": "PermissionRequest", "decision": decision }
    }))
}

/// AskUserQuestion `PreToolUse` output (answer verified on 2.1.328).
fn render_question(request: &Request, decision: &Decision) -> Option<Value> {
    let hook = match decision {
        Decision::Answer { answers } => {
            let mut input = original_questions(request)?;
            input.insert("answers".into(), json!(answers));
            json!({
                "hookEventName": "PreToolUse",
                "permissionDecision": "allow",
                "updatedInput": input,
            })
        }
        // An allow is only meaningful when it carries answers in `updatedInput`.
        Decision::Allow {
            updated_input: Some(input),
        } if input.get("answers").is_some_and(Value::is_object) => json!({
            "hookEventName": "PreToolUse",
            "permissionDecision": "allow",
            "updatedInput": input,
        }),
        // UNVERIFIED: denying AskUserQuestion via PreToolUse `permissionDecision: "deny"`
        // follows the Claude Code hooks docs; not captured in the 2.1.328 spike.
        Decision::Deny { message } => json!({
            "hookEventName": "PreToolUse",
            "permissionDecision": "deny",
            "permissionDecisionReason": message.as_deref().unwrap_or(DEFAULT_DENY_MESSAGE),
        }),
        Decision::Allow { .. } | Decision::Defer => return None,
    };
    Some(json!({ "hookSpecificOutput": hook }))
}

/// The original AskUserQuestion input (verbatim when available) as a JSON object.
fn original_questions(request: &Request) -> Option<serde_json::Map<String, Value>> {
    let raw = request
        .data
        .as_ref()
        .and_then(|d| d.tool_input.as_ref())
        .and_then(Value::as_object);
    match raw {
        Some(obj) => {
            let mut obj = obj.clone();
            obj.remove("answers");
            Some(obj)
        }
        None => serde_json::to_value(request.question.as_ref()?)
            .ok()?
            .as_object()
            .cloned(),
    }
}

/// True when the transcript contains a `tool_result` for `tool_use_id`
/// (the user answered the tool call in the terminal, Yes or No).
///
/// Scans JSONL entries for `message.content[] = {type: "tool_result", tool_use_id}`.
/// Non-JSON lines, invalid UTF-8 and a partially written last line are skipped.
pub fn transcript_has_result(transcript_path: &Path, tool_use_id: &str) -> std::io::Result<bool> {
    let mut reader = BufReader::with_capacity(64 * 1024, File::open(transcript_path)?);
    let needle = tool_use_id.as_bytes();
    let mut line = Vec::new();
    loop {
        line.clear();
        if reader.read_until(b'\n', &mut line)? == 0 {
            return Ok(false);
        }
        // Cheap pre-filter: only parse lines that mention the id at all.
        if needle.is_empty() || !contains(&line, needle) {
            continue;
        }
        let Ok(entry) = serde_json::from_slice::<Value>(&line) else {
            continue;
        };
        if entry_has_result(&entry, tool_use_id) {
            return Ok(true);
        }
    }
}

fn entry_has_result(entry: &Value, tool_use_id: &str) -> bool {
    entry
        .get("message")
        .and_then(|m| m.get("content"))
        .and_then(Value::as_array)
        .is_some_and(|items| {
            items.iter().any(|item| {
                item.get("type").and_then(Value::as_str) == Some("tool_result")
                    && item.get("tool_use_id").and_then(Value::as_str) == Some(tool_use_id)
            })
        })
}

fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    haystack.windows(needle.len()).any(|w| w == needle)
}

#[cfg(test)]
mod tests;
