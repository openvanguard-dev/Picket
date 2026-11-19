use std::collections::BTreeMap;
use std::path::PathBuf;

use picket_protocol::{Decision, EventKind, RequestKind};
use serde_json::{Value, json};

use super::*;
use crate::{Adapter, HookContext, HookOutcome};

const FIXTURES: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../tests/fixtures/codex/docs-derived"
);

fn fixture(name: &str) -> Value {
    let path = PathBuf::from(FIXTURES).join(name);
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path:?}: {e}"));
    serde_json::from_str(&text).unwrap()
}

fn ctx() -> HookContext {
    HookContext {
        new_id: "00000000-0000-4000-8000-000000000002".into(),
        now: "2026-11-19T10:15:30.123Z".into(),
        terminal: None,
    }
}

fn parse_fixture(name: &str) -> HookOutcome {
    let payload = fixture(name);
    let event_name = payload["hook_event_name"].as_str().unwrap().to_owned();
    CodexAdapter.parse(&event_name, &payload, &ctx()).unwrap()
}

enum Expect {
    Event(EventKind),
    Request(RequestKind),
}

const TABLE: &[(&str, Expect)] = &[
    ("session-start.json", Expect::Event(EventKind::SessionStart)),
    ("session-end.json", Expect::Event(EventKind::SessionEnd)),
    (
        "user-prompt-submit.json",
        Expect::Event(EventKind::PromptSubmitted),
    ),
    (
        "pre-tool-use-bash.json",
        Expect::Event(EventKind::ToolStarted),
    ),
    (
        "post-tool-use-bash.json",
        Expect::Event(EventKind::ToolFinished),
    ),
    ("stop.json", Expect::Event(EventKind::TurnDone)),
    ("interrupt.json", Expect::Event(EventKind::TurnDone)),
    (
        "permission-request-bash.json",
        Expect::Request(RequestKind::Permission),
    ),
    (
        "permission-request-apply-patch.json",
        Expect::Request(RequestKind::Permission),
    ),
    (
        "permission-request-mcp.json",
        Expect::Request(RequestKind::Permission),
    ),
];

#[test]
fn every_fixture_is_in_the_table() {
    let files: Vec<String> = std::fs::read_dir(FIXTURES)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|n| n.ends_with(".json"))
        .collect();
    for f in &files {
        assert!(
            TABLE.iter().any(|(n, _)| n == f),
            "fixture {f} has no table entry"
        );
    }
    assert_eq!(files.len(), TABLE.len());
}

#[test]
fn table_driven_fixture_parse() {
    for (name, expect) in TABLE {
        let payload = fixture(name);
        let outcome = parse_fixture(name);
        let (session, data) = match (expect, &outcome) {
            (Expect::Event(kind), HookOutcome::Event(ev)) => {
                assert_eq!(ev.kind, *kind, "{name}");
                (&ev.session, ev.data.as_ref().unwrap())
            }
            (Expect::Request(kind), HookOutcome::Request(req)) => {
                assert_eq!(req.kind, *kind, "{name}");
                assert_eq!(req.timeout_ms, 600_000, "{name}");
                (&req.session, req.data.as_ref().unwrap())
            }
            _ => panic!("{name}: unexpected outcome {outcome:?}"),
        };
        assert_eq!(session.agent, "codex", "{name}");
        assert_eq!(session.id, "thr_123", "{name}");
        assert_eq!(session.project.as_deref(), Some("api-service"), "{name}");
        assert_eq!(
            data.transcript_path.as_deref(),
            payload["transcript_path"].as_str(),
            "{name}"
        );
    }
}

#[test]
fn tool_events_carry_tool_fields() {
    let HookOutcome::Event(ev) = parse_fixture("pre-tool-use-bash.json") else {
        panic!()
    };
    let data = ev.data.unwrap();
    assert_eq!(data.tool.as_deref(), Some("Bash"));
    assert_eq!(data.tool_use_id.as_deref(), Some("call_abc123"));
    assert_eq!(
        data.tool_input,
        Some(json!({"command": "cargo test --workspace"}))
    );
}

#[test]
fn stop_with_null_transcript() {
    let HookOutcome::Event(ev) = parse_fixture("stop.json") else {
        panic!()
    };
    let data = ev.data.unwrap();
    assert_eq!(data.message.as_deref(), Some("All 12 tests pass."));
    assert_eq!(data.transcript_path, None);
}

#[test]
fn interrupt_is_titled() {
    let HookOutcome::Event(ev) = parse_fixture("interrupt.json") else {
        panic!()
    };
    assert_eq!(ev.title.as_deref(), Some("Interrupted"));
}

#[test]
fn unknown_events_are_ignored() {
    let payload = json!({"session_id": "s", "cwd": "/x"});
    for name in [
        "PreCompact",
        "SubagentStart",
        "PreModelRequest",
        "Notification",
    ] {
        assert_eq!(
            CodexAdapter.parse(name, &payload, &ctx()).unwrap(),
            HookOutcome::Ignore
        );
    }
}

fn request(name: &str) -> picket_protocol::Request {
    match parse_fixture(name) {
        HookOutcome::Request(r) => r,
        other => panic!("{other:?}"),
    }
}

#[test]
fn permission_summaries() {
    let summary = |n| request(n).permission.unwrap().summary;
    assert_eq!(
        summary("permission-request-bash.json"),
        "Run: cargo test --workspace"
    );
    assert_eq!(
        summary("permission-request-apply-patch.json"),
        "Edit src/lib.rs (+1 more)"
    );
    assert_eq!(
        summary("permission-request-mcp.json"),
        "Use mcp__filesystem__read_file"
    );
    assert_eq!(
        super::summarize("Bash", &json!({"command": ["bash", "-lc", "ls"]})),
        "Run: bash -lc ls"
    );
    assert_eq!(super::summarize("apply_patch", &json!({})), "Apply a patch");
}

fn render(req: &picket_protocol::Request, d: Decision) -> Option<Value> {
    CodexAdapter
        .render_decision(req, &d)
        .map(|s| serde_json::from_str(&s).unwrap())
}

#[test]
fn render_permission_matches_docs() {
    let req = request("permission-request-bash.json");
    assert_eq!(
        render(
            &req,
            Decision::Allow {
                updated_input: None
            }
        ),
        Some(fixture("expected-output/permission-allow.json"))
    );
    // updatedInput "fails closed" in Codex, so it is never emitted.
    assert_eq!(
        render(
            &req,
            Decision::Allow {
                updated_input: Some(json!({"command": "ls"}))
            }
        ),
        Some(fixture("expected-output/permission-allow.json"))
    );
    assert_eq!(
        render(
            &req,
            Decision::Deny {
                message: Some("Blocked by repository policy.".into())
            }
        ),
        Some(fixture("expected-output/permission-deny.json"))
    );
}

#[test]
fn render_other_decisions_print_nothing() {
    let req = request("permission-request-bash.json");
    assert_eq!(render(&req, Decision::Defer), None);
    assert_eq!(
        render(
            &req,
            Decision::Answer {
                answers: BTreeMap::new()
            }
        ),
        None
    );
    let mut question = req.clone();
    question.kind = RequestKind::Question;
    assert_eq!(
        render(
            &question,
            Decision::Allow {
                updated_input: None
            }
        ),
        None
    );
}
