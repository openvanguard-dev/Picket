use std::collections::BTreeMap;
use std::io::Write;
use std::path::PathBuf;

use picket_protocol::{Decision, EventKind, RequestKind, Terminal};
use serde_json::{Value, json};

use super::*;
use crate::{Adapter, HookContext, HookOutcome};

const FIXTURES: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../tests/fixtures/claude/2.1.328"
);

fn fixture(name: &str) -> Value {
    let path = PathBuf::from(FIXTURES).join(name);
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path:?}: {e}"));
    serde_json::from_str(&text).unwrap()
}

fn ctx() -> HookContext {
    HookContext {
        new_id: "00000000-0000-4000-8000-000000000001".into(),
        now: "2026-11-19T10:15:30.123Z".into(),
        terminal: Some(Terminal {
            app: Some("iTerm.app".into()),
            tty: Some("/dev/ttys004".into()),
            pid: Some(4242),
        }),
    }
}

fn parse_fixture(name: &str) -> HookOutcome {
    let payload = fixture(name);
    let event_name = payload["hook_event_name"].as_str().unwrap().to_owned();
    ClaudeAdapter.parse(&event_name, &payload, &ctx()).unwrap()
}

/// Expected shape of a parsed fixture.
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
        "pre-tool-use-write.json",
        Expect::Event(EventKind::ToolStarted),
    ),
    (
        "post-tool-use-write.json",
        Expect::Event(EventKind::ToolFinished),
    ),
    (
        "post-tool-use-askuserquestion.json",
        Expect::Event(EventKind::ToolFinished),
    ),
    ("stop.json", Expect::Event(EventKind::TurnDone)),
    (
        "pre-tool-use-askuserquestion.json",
        Expect::Request(RequestKind::Question),
    ),
    (
        "permission-request-bash.json",
        Expect::Request(RequestKind::Permission),
    ),
    (
        "permission-request-write.json",
        Expect::Request(RequestKind::Permission),
    ),
];

#[test]
fn every_fixture_is_in_the_table() {
    let mut files: Vec<String> = std::fs::read_dir(FIXTURES)
        .unwrap()
        .map(|e| e.unwrap())
        .filter(|e| e.file_type().unwrap().is_file())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.ends_with(".json"))
        .collect();
    files.sort();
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
                assert_eq!(req.timeout_ms, kind.default_timeout_ms(), "{name}");
                (&req.session, req.data.as_ref().unwrap())
            }
            _ => panic!("{name}: unexpected outcome {outcome:?}"),
        };
        assert_eq!(session.agent, "claude", "{name}");
        assert_eq!(
            session.id,
            payload["session_id"].as_str().unwrap(),
            "{name}"
        );
        assert_eq!(session.cwd, "/tmp/picket-fixture/proj", "{name}");
        assert_eq!(session.project.as_deref(), Some("proj"), "{name}");
        assert_eq!(session.terminal, ctx().terminal, "{name}");
        assert_eq!(
            data.transcript_path.as_deref(),
            payload["transcript_path"].as_str(),
            "{name}"
        );
    }
}

#[test]
fn ids_and_timestamps_come_from_context() {
    let HookOutcome::Event(ev) = parse_fixture("session-start.json") else {
        panic!()
    };
    assert_eq!(ev.id, ctx().new_id);
    assert_eq!(ev.ts, ctx().now);
}

#[test]
fn tool_events_carry_tool_fields() {
    for name in ["pre-tool-use-write.json", "post-tool-use-write.json"] {
        let payload = fixture(name);
        let HookOutcome::Event(ev) = parse_fixture(name) else {
            panic!()
        };
        let data = ev.data.unwrap();
        assert_eq!(data.tool.as_deref(), Some("Write"));
        assert_eq!(
            data.tool_use_id.as_deref(),
            Some("toolu_01GKNJFGJ1RPmcpiWV8oA9xU")
        );
        assert_eq!(data.tool_input.as_ref(), Some(&payload["tool_input"]));
    }
}

#[test]
fn stop_maps_last_assistant_message() {
    let HookOutcome::Event(ev) = parse_fixture("stop.json") else {
        panic!()
    };
    assert!(
        ev.data
            .unwrap()
            .message
            .unwrap()
            .starts_with("You picked blue")
    );
}

#[test]
fn stop_truncates_long_multibyte_message() {
    let mut payload = fixture("stop.json");
    payload["last_assistant_message"] = json!("🙂".repeat(800));
    let HookOutcome::Event(ev) = ClaudeAdapter.parse("Stop", &payload, &ctx()).unwrap() else {
        panic!()
    };
    let msg = ev.data.unwrap().message.unwrap();
    assert_eq!(msg.chars().count(), 501);
}

#[test]
fn notification_maps_type_and_message() {
    let payload = json!({
        "session_id": "s1", "cwd": "/a/b", "transcript_path": "/t.jsonl",
        "hook_event_name": "Notification",
        "notification_type": "permission_prompt", "message": "Claude needs your permission"
    });
    let HookOutcome::Event(ev) = ClaudeAdapter
        .parse("Notification", &payload, &ctx())
        .unwrap()
    else {
        panic!()
    };
    assert_eq!(ev.kind, EventKind::Notification);
    let data = ev.data.unwrap();
    assert_eq!(data.notification_type.as_deref(), Some("permission_prompt"));
    assert_eq!(
        data.message.as_deref(),
        Some("Claude needs your permission")
    );
}

// ---- subagents (2.1.353) ----

const FIXTURES_353: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../tests/fixtures/claude/2.1.353"
);

fn parse_353(name: &str) -> picket_protocol::Event {
    let path = PathBuf::from(FIXTURES_353).join(name);
    let payload: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    let event_name = payload["hook_event_name"].as_str().unwrap().to_owned();
    match ClaudeAdapter.parse(&event_name, &payload, &ctx()).unwrap() {
        HookOutcome::Event(ev) => ev,
        other => panic!("{name}: {other:?}"),
    }
}

#[test]
fn subagent_start_and_stop() {
    let start = parse_353("subagent-start.json");
    assert_eq!(start.kind, EventKind::SubagentStarted);
    let d = start.data.unwrap();
    assert_eq!(d.agent_id.as_deref(), Some("abadb15c98a28235c"));
    assert_eq!(d.agent_type.as_deref(), Some("general-purpose"));

    let stop = parse_353("subagent-stop.json");
    assert_eq!(stop.kind, EventKind::SubagentFinished);
    let d = stop.data.unwrap();
    assert_eq!(d.agent_id.as_deref(), Some("abadb15c98a28235c"));
    assert!(
        d.agent_transcript_path
            .unwrap()
            .ends_with("/SESSION/subagents/agent-abadb15c98a28235c.jsonl")
    );
}

#[test]
fn tool_events_inside_a_subagent_carry_its_id() {
    let ev = parse_353("pre-tool-use-in-subagent.json");
    assert_eq!(ev.kind, EventKind::ToolStarted);
    let d = ev.data.unwrap();
    assert_eq!(d.tool.as_deref(), Some("Bash"));
    assert_eq!(d.agent_id.as_deref(), Some("abadb15c98a28235c"));
    // The parent's own Agent tool call has no agent id.
    let parent = parse_353("post-tool-use-agent.json");
    assert_eq!(parent.data.unwrap().agent_id, None);
}

#[test]
fn stop_lists_running_background_subagents() {
    let ev = parse_353("stop-background-subagent.json");
    assert_eq!(ev.kind, EventKind::TurnDone);
    assert_eq!(
        ev.data.unwrap().running_agents,
        Some(vec!["ac9ce53ae6366621d".to_owned()])
    );
    // 2.1.328's Stop has an empty list; a payload without the field reports nothing.
    let HookOutcome::Event(old) = parse_fixture("stop.json") else {
        panic!()
    };
    assert_eq!(old.data.unwrap().running_agents, Some(vec![]));
    let bare = json!({"session_id": "s", "cwd": "/x", "hook_event_name": "Stop"});
    let HookOutcome::Event(ev) = ClaudeAdapter.parse("Stop", &bare, &ctx()).unwrap() else {
        panic!()
    };
    assert_eq!(ev.data.unwrap().running_agents, None);
}

#[test]
fn unknown_event_is_ignored() {
    let payload = json!({"session_id": "s", "cwd": "/x"});
    assert_eq!(
        ClaudeAdapter.parse("PreCompact", &payload, &ctx()).unwrap(),
        HookOutcome::Ignore
    );
}

#[test]
fn missing_session_id_is_bad_payload() {
    let payload = json!({"cwd": "/x", "hook_event_name": "Stop"});
    assert!(ClaudeAdapter.parse("Stop", &payload, &ctx()).is_err());
}

#[test]
fn question_request_copies_questions() {
    let HookOutcome::Request(req) = parse_fixture("pre-tool-use-askuserquestion.json") else {
        panic!()
    };
    let qs = &req.question.as_ref().unwrap().questions;
    assert_eq!(qs.len(), 1);
    assert_eq!(qs[0].question, "Which color should the file contain?");
    assert_eq!(qs[0].header.as_deref(), Some("Color"));
    assert!(!qs[0].multi_select);
    let labels: Vec<_> = qs[0].options.iter().map(|o| o.label.as_str()).collect();
    assert_eq!(labels, ["red", "blue"]);
    assert_eq!(
        qs[0].options[0].description.as_deref(),
        Some("Write \"red\" to color.txt")
    );
    assert_eq!(req.timeout_ms, 120_000);
    let data = req.data.unwrap();
    assert_eq!(
        data.tool_use_id.as_deref(),
        Some("toolu_01J4PLnXJyo5cPkRhVWakMh8")
    );
}

#[test]
fn permission_summaries() {
    let HookOutcome::Request(bash) = parse_fixture("permission-request-bash.json") else {
        panic!()
    };
    let p = bash.permission.unwrap();
    assert_eq!(p.tool, "Bash");
    assert_eq!(
        p.summary,
        "Run: python3 -c \"open('perm.txt','w').write('allowed-by-hook')\""
    );
    assert_eq!(bash.timeout_ms, 600_000);
    assert_eq!(bash.data.unwrap().tool.as_deref(), Some("Bash"));

    let HookOutcome::Request(write) = parse_fixture("permission-request-write.json") else {
        panic!()
    };
    assert_eq!(
        write.permission.unwrap().summary,
        "Edit /tmp/picket-fixture/proj/color.txt"
    );

    assert_eq!(
        summarize("WebFetch", &json!({"url": "https://example.com"})),
        "Fetch https://example.com"
    );
    assert_eq!(
        summarize("MultiEdit", &json!({"file_path": "/a"})),
        "Edit /a"
    );
    assert_eq!(summarize("Glob", &json!({})), "Use Glob");
}

#[test]
fn exit_plan_mode_is_plan_request() {
    let payload = json!({
        "session_id": "s", "cwd": "/w/proj", "transcript_path": "/t.jsonl",
        "hook_event_name": "PermissionRequest",
        "tool_name": "ExitPlanMode", "tool_input": {"plan": "# Plan\n1. do it"}
    });
    let HookOutcome::Request(req) = ClaudeAdapter
        .parse("PermissionRequest", &payload, &ctx())
        .unwrap()
    else {
        panic!()
    };
    assert_eq!(req.kind, RequestKind::Plan);
    assert_eq!(req.plan.as_ref().unwrap().markdown, "# Plan\n1. do it");
    assert_eq!(req.timeout_ms, 120_000);
    // Plan answers use PermissionRequest output.
    let out = ClaudeAdapter
        .render_decision(
            &req,
            &Decision::Allow {
                updated_input: None,
            },
        )
        .unwrap();
    assert_eq!(
        serde_json::from_str::<Value>(&out).unwrap(),
        fixture("expected-output/permission-allow.json")
    );
}

fn request(name: &str) -> picket_protocol::Request {
    match parse_fixture(name) {
        HookOutcome::Request(r) => r,
        other => panic!("{other:?}"),
    }
}

fn render(req: &picket_protocol::Request, d: Decision) -> Option<Value> {
    ClaudeAdapter
        .render_decision(req, &d)
        .map(|s| serde_json::from_str(&s).unwrap())
}

#[test]
fn render_permission_allow_matches_fixture() {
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
}

#[test]
fn render_permission_deny_matches_fixture() {
    let req = request("permission-request-bash.json");
    let d = Decision::Deny {
        message: Some("Denied from Picket spike".into()),
    };
    assert_eq!(
        render(&req, d),
        Some(fixture("expected-output/permission-deny.json"))
    );
}

#[test]
fn render_permission_deny_default_message() {
    let req = request("permission-request-write.json");
    let out = render(&req, Decision::Deny { message: None }).unwrap();
    assert_eq!(
        out["hookSpecificOutput"]["decision"]["message"],
        "Denied from Picket"
    );
}

#[test]
fn render_permission_defer_and_answer_print_nothing() {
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
}

#[test]
fn render_question_answer_matches_fixture() {
    let req = request("pre-tool-use-askuserquestion.json");
    let answers = BTreeMap::from([(
        "Which color should the file contain?".to_owned(),
        "blue".to_owned(),
    )]);
    assert_eq!(
        render(
            &req,
            Decision::Answer {
                answers: answers.clone()
            }
        ),
        Some(fixture("expected-output/askuserquestion-answer.json"))
    );

    // Without the verbatim tool_input, the typed questions reproduce the same output.
    let mut typed_only = req.clone();
    typed_only.data.as_mut().unwrap().tool_input = None;
    assert_eq!(
        render(&typed_only, Decision::Answer { answers }),
        Some(fixture("expected-output/askuserquestion-answer.json"))
    );
}

#[test]
fn render_question_other_decisions() {
    let req = request("pre-tool-use-askuserquestion.json");
    assert_eq!(render(&req, Decision::Defer), None);
    assert_eq!(
        render(
            &req,
            Decision::Allow {
                updated_input: None
            }
        ),
        None
    );
    assert_eq!(
        render(
            &req,
            Decision::Deny {
                message: Some("no thanks".into())
            }
        ),
        Some(json!({"hookSpecificOutput": {
            "hookEventName": "PreToolUse",
            "permissionDecision": "deny",
            "permissionDecisionReason": "no thanks"
        }}))
    );
}

// ---- transcript_has_result ----

struct TempFile(PathBuf);

impl TempFile {
    fn new(contents: &[u8]) -> Self {
        let path =
            std::env::temp_dir().join(format!("picket-transcript-{}.jsonl", uuid::Uuid::new_v4()));
        std::fs::File::create(&path)
            .unwrap()
            .write_all(contents)
            .unwrap();
        TempFile(path)
    }
}

impl Drop for TempFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

fn result_line(id: &str, is_error: bool) -> String {
    json!({
        "type": "user",
        "message": {"role": "user", "content": [
            {"type": "tool_result", "tool_use_id": id, "is_error": is_error,
             "content": "The user doesn't want to proceed with this tool use."}
        ]}
    })
    .to_string()
}

fn tool_use_line(id: &str) -> String {
    json!({
        "type": "assistant",
        "message": {"role": "assistant", "content": [
            {"type": "tool_use", "id": id, "name": "Bash", "input": {"command": "ls"}}
        ]}
    })
    .to_string()
}

#[test]
fn transcript_match() {
    let body = format!(
        "{}\n{}\n{}\n",
        json!({"type": "user", "message": {"role": "user", "content": "hi"}}),
        tool_use_line("toolu_A"),
        result_line("toolu_A", true)
    );
    let f = TempFile::new(body.as_bytes());
    assert!(transcript_has_result(&f.0, "toolu_A").unwrap());
}

#[test]
fn transcript_no_match() {
    // The tool_use itself mentions the id but is not a tool_result.
    let body = format!(
        "{}\n{}\n",
        tool_use_line("toolu_A"),
        result_line("toolu_B", false)
    );
    let f = TempFile::new(body.as_bytes());
    assert!(!transcript_has_result(&f.0, "toolu_A").unwrap());
    assert!(transcript_has_result(&f.0, "toolu_B").unwrap());
}

#[test]
fn transcript_malformed_lines_are_skipped() {
    let mut body = Vec::new();
    body.extend_from_slice(b"not json toolu_A\n");
    body.extend_from_slice(b"\xff\xfe invalid utf8 toolu_A\n");
    body.extend_from_slice(b"{\"message\": {\"content\": \"toolu_A\"}}\n");
    body.extend_from_slice(b"\n");
    body.extend_from_slice(result_line("toolu_A", false).as_bytes());
    body.push(b'\n');
    let f = TempFile::new(&body);
    assert!(transcript_has_result(&f.0, "toolu_A").unwrap());
}

#[test]
fn transcript_partial_last_line() {
    let full = result_line("toolu_A", true);
    let partial = &full[..full.len() / 2];
    let body = format!("{}\n{partial}", tool_use_line("toolu_A"));
    let f = TempFile::new(body.as_bytes());
    assert!(!transcript_has_result(&f.0, "toolu_A").unwrap());

    // A complete last line without a trailing newline still counts.
    let f = TempFile::new(full.as_bytes());
    assert!(transcript_has_result(&f.0, "toolu_A").unwrap());
}

#[test]
fn transcript_missing_file_is_error() {
    let path = std::env::temp_dir().join(format!("picket-missing-{}.jsonl", uuid::Uuid::new_v4()));
    assert!(transcript_has_result(&path, "toolu_A").is_err());
}
