//! Codex CLI adapter. **Not yet verified against a live Codex**: built from
//! the official hooks docs, <https://developers.openai.com/codex/hooks.md>
//! (308-redirects to <https://learn.chatgpt.com/docs/hooks.md>), read 2026-11-19.
//! Wire schemas: <https://github.com/openai/codex/tree/main/codex-rs/hooks/schema/generated>.
//! Fixtures: `tests/fixtures/codex/docs-derived/` (synthetic, derived from the docs).
//!
//! Assumptions, all from the docs page above:
//! - Common stdin fields are `session_id`, `transcript_path` (`string | null`),
//!   `cwd`, `hook_event_name`, `model` ("Common input fields").
//! - `PreToolUse` / `PostToolUse` carry `tool_name`, `tool_use_id`, `tool_input`
//!   (`tool_response` on Post). `PermissionRequest` carries `tool_name` and
//!   `tool_input` but **no** `tool_use_id`, like Claude.
//! - Tool names are canonical: `Bash`, `apply_patch`, MCP `mcp__server__tool`.
//!   `Bash` and `apply_patch` put their text in `tool_input.command`.
//! - `PermissionRequest` output is `{"hookSpecificOutput":{"hookEventName":
//!   "PermissionRequest","decision":{"behavior":"allow"}}}`, or `"deny"` plus
//!   `message`. `updatedInput`, `updatedPermissions` and `interrupt` "fail closed
//!   today", so they are never emitted. No output = normal approval prompt.
//! - `Stop` carries `last_assistant_message` (`string | null`).
//! - `Interrupt` (user interrupted the active turn) is mapped to `turn-done`, so
//!   it clears pending requests of the session (protocol rule 5b).
//! - There is no `Notification` hook and no AskUserQuestion / plan equivalent,
//!   so only `permission` requests exist; other decisions render nothing.
//! - `transcript_path` is filled for completeness, but the docs say the
//!   transcript format "isn't a stable interface", so Codex has no resolution
//!   watcher (`claude::transcript_has_result` must not be used for it).
//! - Docs note `Stop` treats *plain text* stdout as invalid; Picket prints
//!   nothing for events, which we assume is accepted.

use picket_protocol::{Decision, EventData, EventKind, Permission, Request, RequestKind};
use serde_json::{Value, json};

use crate::claude::DEFAULT_DENY_MESSAGE;
use crate::common::{self, MAX_MESSAGE_CHARS, opt_string, req_str};
use crate::{Adapter, AdapterError, HookContext, HookOutcome};

const AGENT: &str = "codex";

/// The Codex CLI adapter (docs-derived, unverified).
#[derive(Debug, Clone, Copy, Default)]
pub struct CodexAdapter;

impl Adapter for CodexAdapter {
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
            "PreToolUse" => EventKind::ToolStarted,
            "PostToolUse" => EventKind::ToolFinished,
            "Stop" | "Interrupt" => EventKind::TurnDone,
            "PermissionRequest" => {
                return permission_request(payload, ctx).map(HookOutcome::Request);
            }
            _ => return Ok(HookOutcome::Ignore),
        };

        let session = common::session(AGENT, payload, ctx)?;
        let mut data = EventData {
            transcript_path: opt_string(payload, "transcript_path"),
            ..EventData::default()
        };
        let mut title = None;
        match kind {
            EventKind::ToolStarted | EventKind::ToolFinished => {
                data.tool = Some(req_str(payload, "tool_name")?.to_owned());
                data.tool_use_id = opt_string(payload, "tool_use_id");
                data.tool_input = payload.get("tool_input").cloned();
            }
            EventKind::TurnDone if event_name == "Interrupt" => {
                title = Some("Interrupted".to_owned());
            }
            EventKind::TurnDone => {
                data.message = opt_string(payload, "last_assistant_message")
                    .map(|m| common::truncate_chars(&m, MAX_MESSAGE_CHARS));
            }
            _ => {}
        }
        Ok(HookOutcome::Event(common::event(
            ctx, session, kind, title, data,
        )))
    }

    fn render_decision(&self, request: &Request, decision: &Decision) -> Option<String> {
        if request.kind != RequestKind::Permission {
            return None;
        }
        let decision = match decision {
            Decision::Allow { .. } => json!({ "behavior": "allow" }),
            Decision::Deny { message } => json!({
                "behavior": "deny",
                "message": message.as_deref().unwrap_or(DEFAULT_DENY_MESSAGE),
            }),
            Decision::Answer { .. } | Decision::Defer => return None,
        };
        Some(
            json!({
                "hookSpecificOutput": { "hookEventName": "PermissionRequest", "decision": decision }
            })
            .to_string(),
        )
    }
}

fn permission_request(payload: &Value, ctx: &HookContext) -> Result<Request, AdapterError> {
    let session = common::session(AGENT, payload, ctx)?;
    let tool = req_str(payload, "tool_name")?.to_owned();
    let input = payload.get("tool_input").cloned().unwrap_or(Value::Null);
    let summary = summarize(&tool, &input);
    Ok(Request {
        id: ctx.new_id.clone(),
        ts: ctx.now.clone(),
        session,
        kind: RequestKind::Permission,
        timeout_ms: RequestKind::Permission.default_timeout_ms(),
        permission: Some(Permission {
            tool: tool.clone(),
            input,
            summary,
        }),
        question: None,
        plan: None,
        data: Some(EventData {
            tool: Some(tool),
            transcript_path: opt_string(payload, "transcript_path"),
            ..EventData::default()
        }),
    })
}

/// The `tool_input.command` text; joins an argv array defensively.
fn command_text(input: &Value) -> Option<String> {
    match input.get("command")? {
        Value::String(s) => Some(s.clone()),
        Value::Array(parts) => Some(
            parts
                .iter()
                .filter_map(Value::as_str)
                .collect::<Vec<_>>()
                .join(" "),
        ),
        _ => None,
    }
}

/// Human summary for a permission prompt.
fn summarize(tool: &str, input: &Value) -> String {
    match tool {
        "Bash" => match command_text(input) {
            Some(cmd) => format!("Run: {}", common::one_line(&cmd)),
            None => "Run a shell command".to_owned(),
        },
        "apply_patch" => {
            let files = command_text(input)
                .map(|p| patch_files(&p))
                .unwrap_or_default();
            match files.as_slice() {
                [] => "Apply a patch".to_owned(),
                [one] => format!("Edit {one}"),
                [first, rest @ ..] => format!("Edit {first} (+{} more)", rest.len()),
            }
        }
        _ => format!("Use {tool}"),
    }
}

/// Paths named by `*** Add/Update/Delete File: <path>` lines of an apply_patch body.
fn patch_files(patch: &str) -> Vec<String> {
    patch
        .lines()
        .filter_map(|l| {
            ["*** Add File: ", "*** Update File: ", "*** Delete File: "]
                .iter()
                .find_map(|p| l.strip_prefix(p))
        })
        .map(|p| p.trim().to_owned())
        .collect()
}

#[cfg(test)]
mod tests;
