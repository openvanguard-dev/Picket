//! Facade over the agent adapters (`picket-adapters`, workstream C/D).
//!
//! The rest of the binary only calls [`parse_hook`], [`render`] and
//! [`transcript_has_result`], plus the [`HookContext`] / [`HookOutcome`] types,
//! which mirror the contract API in `docs/contracts-phase1.md`.
//!
//! TEMP until picket-adapters merges: the adapter crate is still a stub in this
//! worktree, so a minimal Claude mapping (spec §7 + expected-output fixtures)
//! lives in [`temp_claude`]. At merge, replace everything below the facade with:
//!
//! ```ignore
//! pub use picket_adapters::{HookContext, HookOutcome};
//! pub fn parse_hook(agent: &str, event: &str, payload: &Value, ctx: &HookContext) -> anyhow::Result<HookOutcome> {
//!     let a = picket_adapters::adapter_for(agent).ok_or_else(|| anyhow::anyhow!("unknown agent {agent}"))?;
//!     Ok(a.parse(event, payload, ctx)?)
//! }
//! pub fn render(agent: &str, req: &Request, d: &Decision) -> Option<String> {
//!     picket_adapters::adapter_for(agent)?.render_decision(req, d)
//! }
//! pub fn transcript_has_result(p: &Path, id: &str) -> std::io::Result<bool> {
//!     picket_adapters::claude::transcript_has_result(p, id)
//! }
//! ```

use std::path::Path;

// TEMP until picket-adapters merges: the crate is a stub here and unused.
use picket_adapters as _;
use picket_protocol::{Decision, Event, Request, Terminal};
use serde_json::Value;

/// Per-invocation context the hook hands to the adapter (contract type).
// TEMP until picket-adapters merges: use picket_adapters::HookContext.
#[derive(Debug, Clone)]
pub struct HookContext {
    /// UUID v4 for the event/request id.
    pub new_id: String,
    /// RFC 3339 UTC timestamp.
    pub now: String,
    pub terminal: Option<Terminal>,
}

/// What a hook invocation turns into (contract type).
// TEMP until picket-adapters merges: use picket_adapters::HookOutcome.
#[derive(Debug, Clone)]
pub enum HookOutcome {
    Event(Event),
    Request(Request),
    Ignore,
}

/// Parses an agent hook payload into a protocol message.
pub fn parse_hook(
    agent: &str,
    event: &str,
    payload: &Value,
    ctx: &HookContext,
) -> anyhow::Result<HookOutcome> {
    match agent {
        "claude" => temp_claude::parse(event, payload, ctx),
        other => anyhow::bail!("no adapter for agent {other:?}"),
    }
}

/// Agent-specific stdout for a decision; `None` means print nothing.
pub fn render(agent: &str, request: &Request, decision: &Decision) -> Option<String> {
    match agent {
        "claude" => temp_claude::render(request, decision),
        _ => None,
    }
}

/// True when the Claude transcript has a `tool_result` for `tool_use_id`.
pub fn transcript_has_result(transcript: &Path, tool_use_id: &str) -> std::io::Result<bool> {
    temp_claude::transcript_has_result(transcript, tool_use_id)
}

/// TEMP until picket-adapters merges: minimal Claude Code 2.1.328 mapping.
mod temp_claude {
    use std::io::BufRead;
    use std::path::Path;

    use picket_protocol::{
        Decision, Event, EventData, EventKind, Permission, Plan, Question, QuestionOption,
        QuestionSet, Request, RequestKind, Session,
    };
    use serde_json::{Value, json};

    use super::{HookContext, HookOutcome};

    fn s(v: &Value, k: &str) -> Option<String> {
        v.get(k).and_then(Value::as_str).map(str::to_owned)
    }

    fn session(p: &Value, ctx: &HookContext) -> anyhow::Result<Session> {
        Ok(Session {
            agent: "claude".into(),
            id: s(p, "session_id").ok_or_else(|| anyhow::anyhow!("missing session_id"))?,
            cwd: s(p, "cwd").unwrap_or_default(),
            project: None,
            branch: None,
            terminal: ctx.terminal.clone(),
        })
    }

    fn data(p: &Value) -> EventData {
        EventData {
            tool: s(p, "tool_name"),
            tool_use_id: s(p, "tool_use_id"),
            tool_input: p.get("tool_input").cloned(),
            transcript_path: s(p, "transcript_path"),
            ..Default::default()
        }
    }

    pub fn parse(name: &str, p: &Value, ctx: &HookContext) -> anyhow::Result<HookOutcome> {
        let event = |kind: EventKind, data: Option<EventData>| -> anyhow::Result<HookOutcome> {
            Ok(HookOutcome::Event(Event {
                id: ctx.new_id.clone(),
                ts: ctx.now.clone(),
                session: session(p, ctx)?,
                kind,
                title: None,
                detail: None,
                data,
            }))
        };
        let tool = s(p, "tool_name").unwrap_or_default();
        let base = EventData {
            transcript_path: s(p, "transcript_path"),
            ..Default::default()
        };
        match name {
            "SessionStart" => event(EventKind::SessionStart, Some(base)),
            "SessionEnd" => event(EventKind::SessionEnd, Some(base)),
            "UserPromptSubmit" => event(EventKind::PromptSubmitted, Some(base)),
            "PostToolUse" => event(EventKind::ToolFinished, Some(data(p))),
            "Stop" => event(
                EventKind::TurnDone,
                Some(EventData {
                    message: s(p, "last_assistant_message"),
                    ..base
                }),
            ),
            "Notification" => event(
                EventKind::Notification,
                Some(EventData {
                    message: s(p, "message"),
                    notification_type: s(p, "notification_type"),
                    ..base
                }),
            ),
            "PreToolUse" if tool == "AskUserQuestion" => {
                let questions = p
                    .pointer("/tool_input/questions")
                    .and_then(Value::as_array)
                    .ok_or_else(|| anyhow::anyhow!("AskUserQuestion without questions"))?
                    .iter()
                    .map(question)
                    .collect();
                request(p, ctx, RequestKind::Question, |r| {
                    r.question = Some(QuestionSet { questions })
                })
            }
            "PreToolUse" => event(EventKind::ToolStarted, Some(data(p))),
            "PermissionRequest" if tool == "ExitPlanMode" => {
                let markdown = p
                    .pointer("/tool_input/plan")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_owned();
                request(p, ctx, RequestKind::Plan, |r| {
                    r.plan = Some(Plan { markdown })
                })
            }
            "PermissionRequest" => {
                let input = p.get("tool_input").cloned().unwrap_or(Value::Null);
                let summary = summarize(&tool, &input);
                request(p, ctx, RequestKind::Permission, |r| {
                    r.permission = Some(Permission {
                        tool: tool.clone(),
                        input,
                        summary,
                    })
                })
            }
            _ => Ok(HookOutcome::Ignore),
        }
    }

    fn request(
        p: &Value,
        ctx: &HookContext,
        kind: RequestKind,
        fill: impl FnOnce(&mut Request),
    ) -> anyhow::Result<HookOutcome> {
        let mut r = Request {
            id: ctx.new_id.clone(),
            ts: ctx.now.clone(),
            session: session(p, ctx)?,
            kind,
            timeout_ms: kind.default_timeout_ms(),
            permission: None,
            question: None,
            plan: None,
            data: Some(data(p)),
        };
        fill(&mut r);
        Ok(HookOutcome::Request(r))
    }

    fn question(q: &Value) -> Question {
        Question {
            question: s(q, "question").unwrap_or_default(),
            header: s(q, "header"),
            multi_select: q
                .get("multiSelect")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            options: q
                .get("options")
                .and_then(Value::as_array)
                .map(|opts| {
                    opts.iter()
                        .map(|o| QuestionOption {
                            label: s(o, "label").unwrap_or_default(),
                            description: s(o, "description"),
                        })
                        .collect()
                })
                .unwrap_or_default(),
        }
    }

    fn summarize(tool: &str, input: &Value) -> String {
        let field = |k: &str| input.get(k).and_then(Value::as_str);
        let text = match (tool, field("command"), field("file_path")) {
            ("Bash", Some(c), _) => format!("Run: {c}"),
            (_, _, Some(f)) => format!("{tool}: {f}"),
            _ => format!("{tool}: {input}"),
        };
        if text.chars().count() > 200 {
            let cut: String = text.chars().take(199).collect();
            format!("{cut}…")
        } else {
            text
        }
    }

    pub fn render(req: &Request, d: &Decision) -> Option<String> {
        let out = match (req.kind, d) {
            (_, Decision::Defer) => return None,
            (RequestKind::Permission | RequestKind::Plan, Decision::Allow { updated_input }) => {
                let mut decision = json!({"behavior": "allow"});
                if let Some(u) = updated_input {
                    decision["updatedInput"] = u.clone();
                }
                json!({"hookSpecificOutput": {"hookEventName": "PermissionRequest", "decision": decision}})
            }
            (RequestKind::Permission | RequestKind::Plan, Decision::Deny { message }) => json!({
                "hookSpecificOutput": {"hookEventName": "PermissionRequest", "decision": {
                    "behavior": "deny",
                    "message": message.as_deref().unwrap_or("Denied from Picket"),
                }}
            }),
            (RequestKind::Question, Decision::Answer { answers }) => {
                let questions = req
                    .data
                    .as_ref()
                    .and_then(|d| d.tool_input.as_ref())
                    .and_then(|i| i.get("questions").cloned())
                    .or_else(|| {
                        req.question
                            .as_ref()
                            .and_then(|q| serde_json::to_value(&q.questions).ok())
                    })
                    .unwrap_or(Value::Array(vec![]));
                json!({"hookSpecificOutput": {
                    "hookEventName": "PreToolUse",
                    "permissionDecision": "allow",
                    "updatedInput": {"questions": questions, "answers": answers},
                }})
            }
            (RequestKind::Question, Decision::Deny { message }) => json!({
                "hookSpecificOutput": {
                    "hookEventName": "PreToolUse",
                    "permissionDecision": "deny",
                    "permissionDecisionReason": message.as_deref().unwrap_or("Denied from Picket"),
                }
            }),
            _ => return None,
        };
        Some(out.to_string())
    }

    pub fn transcript_has_result(path: &Path, tool_use_id: &str) -> std::io::Result<bool> {
        let file = std::io::BufReader::new(std::fs::File::open(path)?);
        for line in file.lines() {
            let line = line?;
            if !line.contains(tool_use_id) {
                continue;
            }
            let Ok(v) = serde_json::from_str::<Value>(&line) else {
                continue;
            };
            let content = v.pointer("/message/content").and_then(Value::as_array);
            let hit = content.into_iter().flatten().any(|c| {
                c.get("type").and_then(Value::as_str) == Some("tool_result")
                    && c.get("tool_use_id").and_then(Value::as_str) == Some(tool_use_id)
            });
            if hit {
                return Ok(true);
            }
        }
        Ok(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use picket_protocol::RequestKind;
    use std::collections::BTreeMap;

    fn fixture(name: &str) -> Value {
        let p = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/fixtures/claude/2.1.328")
            .join(name);
        serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap()
    }

    fn ctx() -> HookContext {
        HookContext {
            new_id: "id1".into(),
            now: "2026-11-19T10:15:30.123Z".into(),
            terminal: None,
        }
    }

    fn req(name: &str, event: &str) -> Request {
        match parse_hook("claude", event, &fixture(name), &ctx()).unwrap() {
            HookOutcome::Request(r) => r,
            o => panic!("expected request, got {o:?}"),
        }
    }

    fn rendered(r: &Request, d: Decision) -> Value {
        serde_json::from_str(&render("claude", r, &d).unwrap()).unwrap()
    }

    #[test]
    fn permission_outputs_match_fixtures() {
        let r = req("permission-request-bash.json", "PermissionRequest");
        assert_eq!(r.kind, RequestKind::Permission);
        assert_eq!(r.timeout_ms, 600_000);
        assert_eq!(
            rendered(
                &r,
                Decision::Allow {
                    updated_input: None
                }
            ),
            fixture("expected-output/permission-allow.json")
        );
        let deny = Decision::Deny {
            message: Some("Denied from Picket spike".into()),
        };
        assert_eq!(
            rendered(&r, deny),
            fixture("expected-output/permission-deny.json")
        );
        assert_eq!(render("claude", &r, &Decision::Defer), None);
    }

    #[test]
    fn question_output_matches_fixture() {
        let r = req("pre-tool-use-askuserquestion.json", "PreToolUse");
        assert_eq!(r.kind, RequestKind::Question);
        assert_eq!(r.timeout_ms, 120_000);
        let q = &r.question.as_ref().unwrap().questions[0];
        let answers = BTreeMap::from([(q.question.clone(), "blue".to_string())]);
        assert_eq!(
            rendered(&r, Decision::Answer { answers }),
            fixture("expected-output/askuserquestion-answer.json")
        );
    }

    #[test]
    fn events() {
        let kind = |f: &str, e: &str| match parse_hook("claude", e, &fixture(f), &ctx()).unwrap() {
            HookOutcome::Event(ev) => ev.kind,
            o => panic!("{o:?}"),
        };
        use picket_protocol::EventKind::*;
        assert_eq!(kind("stop.json", "Stop"), TurnDone);
        assert_eq!(kind("pre-tool-use-write.json", "PreToolUse"), ToolStarted);
        assert_eq!(
            kind("post-tool-use-write.json", "PostToolUse"),
            ToolFinished
        );
        assert_eq!(kind("session-end.json", "SessionEnd"), SessionEnd);
        assert!(matches!(
            parse_hook("claude", "Weird", &fixture("stop.json"), &ctx()).unwrap(),
            HookOutcome::Ignore
        ));
    }
}
