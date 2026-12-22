//! Wire-format tests: the JSON in spec/protocol.md must decode to these types and round-trip.

use picket_protocol::*;
use serde_json::{Value, json};

fn round_trip(v: Value) -> Message {
    let line = v.to_string();
    let msg = decode_line(&line).unwrap_or_else(|e| panic!("decode {line}: {e}"));
    let back: Value = serde_json::from_str(encode_line(&msg).trim_end()).unwrap();
    assert_eq!(back, v, "round trip changed the message");
    msg
}

fn session() -> Value {
    json!({"agent": "claude", "id": "db953c6b", "cwd": "/tmp/p", "project": "p",
           "terminal": {"app": "iTerm.app", "pid": 4242}})
}

#[test]
fn hello_and_welcome() {
    let m = round_trip(
        json!({"type": "hello", "protocol": "picket/0.1", "role": "hook",
                              "client": {"name": "picket-hook", "version": "0.1.0"}}),
    );
    assert!(matches!(
        m,
        Message::Hello {
            role: Role::Hook,
            ..
        }
    ));
    round_trip(
        json!({"type": "welcome", "protocol": "picket/0.1", "daemon": {"version": "0.1.0"}}),
    );
}

#[test]
fn permission_request() {
    let m = round_trip(json!({
        "type": "request", "id": "r1", "ts": "2026-11-19T10:15:30.123Z", "session": session(),
        "kind": "permission", "timeoutMs": 600000,
        "permission": {"tool": "Bash", "input": {"command": "ls"}, "summary": "Run: ls"},
        "data": {"transcriptPath": "/x.jsonl"}
    }));
    let Message::Request(r) = m else { panic!() };
    assert_eq!(r.kind, RequestKind::Permission);
    assert!(!r.kind.blocks_terminal());
    assert_eq!(
        RequestKind::Question.default_timeout_ms(),
        DEFAULT_BLOCKING_TIMEOUT_MS
    );
}

#[test]
fn question_request_and_answer() {
    round_trip(json!({
        "type": "request", "id": "r2", "ts": "2026-11-19T10:15:30.123Z", "session": session(),
        "kind": "question", "timeoutMs": 120000,
        "question": {"questions": [{"question": "Which color?", "header": "Color", "multiSelect": false,
                     "options": [{"label": "red"}, {"label": "blue", "description": "Blue"}]}]}
    }));
    let m = round_trip(json!({"type": "response", "requestId": "r2",
                              "decision": {"kind": "answer", "answers": {"Which color?": "blue"}}}));
    let Message::Response {
        decision: Decision::Answer { answers },
        ..
    } = m
    else {
        panic!()
    };
    assert_eq!(answers["Which color?"], "blue");
}

#[test]
fn decisions() {
    for d in [
        json!({"kind": "allow"}),
        json!({"kind": "deny", "message": "no"}),
        json!({"kind": "defer"}),
    ] {
        round_trip(json!({"type": "decision", "requestId": "r1", "decision": d}));
    }
}

#[test]
fn events_and_daemon_messages() {
    round_trip(
        json!({"type": "event", "id": "e1", "ts": "2026-11-19T10:15:30.123Z", "session": session(),
                      "kind": "tool-started", "data": {"tool": "Bash", "toolUseId": "toolu_1", "toolInput": {"command": "ls"}}}),
    );
    round_trip(json!({"type": "cancel", "requestId": "r1", "reason": "resolved-elsewhere"}));
    round_trip(
        json!({"type": "request-resolved", "requestId": "r1", "resolution": "cancelled", "reason": "timeout"}),
    );
    round_trip(json!({"type": "subscribe"}));
    round_trip(json!({"type": "list"}));
    round_trip(json!({"type": "ack", "requestId": "r1"}));
    round_trip(
        json!({"type": "error", "code": "already-resolved", "message": "first response wins", "requestId": "r1"}),
    );
    round_trip(json!({"type": "snapshot", "pending": [], "sessions": [{
        "agent": "claude", "id": "s1", "cwd": "/tmp/p", "state": "needs-permission", "lastEventAt": "2026-11-19T10:15:30.123Z"}]}));
}

#[test]
fn ignores_unknown_fields_and_rejects_unknown_types() {
    assert!(decode_line(r#"{"type":"subscribe","future":1}"#).is_ok());
    assert!(decode_line(r#"{"type":"teleport"}"#).is_err());
}

#[test]
fn line_limit_and_versions() {
    let big = "x".repeat(MAX_LINE_BYTES + 1);
    assert!(matches!(decode_line(&big), Err(DecodeError::TooLong(_))));
    assert!(is_compatible("picket/0.9"));
    assert!(!is_compatible("picket/1.0"));
    assert!(!is_compatible("other/0.1"));
}

#[test]
fn subagent_events_and_session_activity() {
    let m = round_trip(json!({
        "type": "event", "id": "e1", "ts": "2026-11-19T10:15:30.123Z", "session": session(),
        "kind": "subagent-started", "data": {"agentId": "a1", "agentType": "Explore"}
    }));
    let Message::Event(ev) = m else { panic!() };
    assert_eq!(ev.kind, EventKind::SubagentStarted);
    round_trip(json!({
        "type": "event", "id": "e2", "ts": "2026-11-19T10:15:31.123Z", "session": session(),
        "kind": "subagent-finished",
        "data": {"agentId": "a1", "agentTranscriptPath": "/x/subagents/agent-a1.jsonl"}
    }));
    round_trip(json!({
        "type": "event", "id": "e3", "ts": "2026-11-19T10:15:32.123Z", "session": session(),
        "kind": "turn-done", "data": {"runningAgents": ["a2"]}
    }));

    let mut view = session();
    view["state"] = json!("working");
    view["lastEventAt"] = json!("2026-11-19T10:15:32.123Z");
    view["activity"] = json!({"subagentsRunning": 2,
        "tokens": {"input": 8, "output": 577, "cacheRead": 96737, "cacheWrite": 81277, "thinking": 289}});
    let m = round_trip(json!({"type": "session-updated", "session": view}));
    let Message::SessionUpdated { session: v } = m else {
        panic!()
    };
    let a = v.activity.unwrap();
    assert_eq!(a.subagents_running, 2);
    assert_eq!(a.tokens.unwrap().output, 577);

    // Activity without tokens (an agent whose usage Picket cannot read).
    let mut view = session();
    view["state"] = json!("working");
    view["lastEventAt"] = json!("2026-11-19T10:15:32.123Z");
    view["activity"] = json!({"subagentsRunning": 1});
    round_trip(json!({"type": "session-updated", "session": view}));
}
