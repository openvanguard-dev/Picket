//! Facade over the agent adapters in `picket-adapters`.
//!
//! The rest of the binary only calls [`parse_hook`], [`render`] and
//! [`transcript_has_result`], plus the [`HookContext`] / [`HookOutcome`] types and the
//! Claude transcript [`UsageTally`].

use std::path::Path;

/// Token usage read from Claude transcripts (read-only insight).
pub use picket_adapters::claude::usage::UsageTally;
pub use picket_adapters::{HookContext, HookOutcome};
use picket_protocol::{Decision, Request};
use serde_json::Value;

/// Parses an agent hook payload into a protocol message.
pub fn parse_hook(
    agent: &str,
    event: &str,
    payload: &Value,
    ctx: &HookContext,
) -> anyhow::Result<HookOutcome> {
    let adapter = picket_adapters::adapter_for(agent)
        .ok_or_else(|| anyhow::anyhow!("no adapter for agent {agent:?}"))?;
    Ok(adapter.parse(event, payload, ctx)?)
}

/// Agent-specific stdout for a decision; `None` means print nothing.
pub fn render(agent: &str, request: &Request, decision: &Decision) -> Option<String> {
    picket_adapters::adapter_for(agent)?.render_decision(request, decision)
}

/// True when the Claude transcript has a `tool_result` for `tool_use_id`.
pub fn transcript_has_result(transcript: &Path, tool_use_id: &str) -> std::io::Result<bool> {
    picket_adapters::claude::transcript_has_result(transcript, tool_use_id)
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
