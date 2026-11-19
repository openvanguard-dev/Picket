//! The committed JSON Schemas in `spec/schemas/` must match the Rust types, cover every
//! message `type` in `spec/protocol.md` §3–§4, and accept the spec's example messages.

use std::collections::BTreeSet;

use picket_protocol::decode_line;
use serde_json::{Value, json};

#[allow(dead_code)]
#[path = "../src/bin/gen-schemas.rs"]
mod generator;

fn load(name: &str) -> Value {
    let path = generator::schema_dir().join(name);
    let text =
        std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
    serde_json::from_str(&text).unwrap()
}

#[test]
fn committed_schemas_match_types() {
    for (name, expected) in generator::all_schemas() {
        let path = generator::schema_dir().join(name);
        let actual = std::fs::read_to_string(&path).unwrap_or_default();
        assert!(
            actual == expected,
            "{name} is stale; run `cargo run -p picket-protocol --bin gen-schemas` and commit the result"
        );
    }
}

/// Message `type` tags listed in the tables of spec §3 (client → daemon) and §4 (daemon → client).
fn spec_type_tags() -> BTreeSet<String> {
    let spec = std::fs::read_to_string(generator::schema_dir().join("../protocol.md")).unwrap();
    let start = spec.find("## 3.").expect("spec §3");
    let end = spec.find("## 5.").expect("spec §5");
    spec[start..end]
        .lines()
        .filter_map(|l| l.strip_prefix("| `"))
        .filter_map(|l| l.split('`').next())
        .map(str::to_owned)
        .collect()
}

fn schema_type_tags(schema: &Value) -> BTreeSet<String> {
    schema["oneOf"]
        .as_array()
        .expect("Message schema is a oneOf")
        .iter()
        .map(|b| {
            b["properties"]["type"]["const"]
                .as_str()
                .expect("branch has a type const")
                .to_owned()
        })
        .collect()
}

#[test]
fn message_schema_covers_every_spec_type() {
    let spec = spec_type_tags();
    assert_eq!(spec.len(), 16, "unexpected spec tables: {spec:?}");
    assert_eq!(schema_type_tags(&load("message.schema.json")), spec);
}

// ---- a small structural validator for the JSON Schema subset schemars emits ----

fn resolve<'a>(root: &'a Value, r: &str) -> &'a Value {
    let name = r
        .strip_prefix("#/$defs/")
        .unwrap_or_else(|| panic!("unsupported $ref {r}"));
    &root["$defs"][name]
}

fn type_matches(t: &str, v: &Value) -> bool {
    match t {
        "object" => v.is_object(),
        "array" => v.is_array(),
        "string" => v.is_string(),
        "boolean" => v.is_boolean(),
        "null" => v.is_null(),
        "number" => v.is_number(),
        "integer" => v.is_i64() || v.is_u64(),
        other => panic!("unsupported type {other}"),
    }
}

fn validate(root: &Value, schema: &Value, v: &Value) -> Result<(), String> {
    let s = match schema {
        Value::Bool(true) => return Ok(()),
        Value::Bool(false) => return Err("schema is false".into()),
        Value::Object(s) => s,
        other => panic!("bad schema {other}"),
    };
    if let Some(r) = s.get("$ref").and_then(Value::as_str) {
        validate(root, resolve(root, r), v)?;
    }
    if let Some(t) = s.get("type") {
        let ok = match t {
            Value::String(t) => type_matches(t, v),
            Value::Array(ts) => ts.iter().any(|t| type_matches(t.as_str().unwrap(), v)),
            _ => panic!("bad type {t}"),
        };
        if !ok {
            return Err(format!("{v} is not of type {t}"));
        }
    }
    if let Some(c) = s.get("const")
        && c != v
    {
        return Err(format!("{v} != const {c}"));
    }
    if let Some(e) = s.get("enum").and_then(Value::as_array)
        && !e.contains(v)
    {
        return Err(format!("{v} not in enum"));
    }
    if let (Some(min), Some(n)) = (s.get("minimum").and_then(Value::as_f64), v.as_f64())
        && n < min
    {
        return Err(format!("{n} < minimum {min}"));
    }
    if let Some(obj) = v.as_object() {
        for key in s
            .get("required")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            if !obj.contains_key(key.as_str().unwrap()) {
                return Err(format!("missing required field {key}"));
            }
        }
        let props = s.get("properties").and_then(Value::as_object);
        for (k, val) in obj {
            match props.and_then(|p| p.get(k)) {
                Some(ps) => validate(root, ps, val).map_err(|e| format!("{k}: {e}"))?,
                None => {
                    if let Some(ap) = s.get("additionalProperties") {
                        validate(root, ap, val).map_err(|e| format!("{k}: {e}"))?;
                    }
                }
            }
        }
    }
    if let (Some(items), Some(arr)) = (s.get("items"), v.as_array()) {
        for (i, item) in arr.iter().enumerate() {
            validate(root, items, item).map_err(|e| format!("[{i}]: {e}"))?;
        }
    }
    if let Some(any) = s.get("anyOf").and_then(Value::as_array)
        && !any.iter().any(|b| validate(root, b, v).is_ok())
    {
        return Err(format!("{v} matches no anyOf branch"));
    }
    if let Some(one) = s.get("oneOf").and_then(Value::as_array) {
        let errs: Vec<String> = one
            .iter()
            .filter_map(|b| validate(root, b, v).err())
            .collect();
        let matched = one.len() - errs.len();
        if matched != 1 {
            return Err(format!("{v} matches {matched} oneOf branches"));
        }
    }
    Ok(())
}

fn check_valid(schema: &Value, v: &Value) {
    if let Err(e) = validate(schema, schema, v) {
        panic!("schema rejected {v}: {e}");
    }
}

fn session() -> Value {
    json!({"agent": "claude", "id": "db953c6b", "cwd": "/path/to/project", "project": "api-service",
           "branch": "main", "terminal": {"app": "iTerm.app", "tty": "/dev/ttys004", "pid": 4242}})
}

fn request() -> Value {
    json!({"type": "request", "id": "2f1c6a8e-0000-4000-8000-000000000001", "ts": "2026-11-19T10:15:30.123Z",
           "session": session(), "kind": "permission", "timeoutMs": 600000,
           "permission": {"tool": "Bash", "input": {"command": "python3 -c 'print(1)'"},
                          "summary": "Run: python3 -c …"}})
}

fn event() -> Value {
    json!({"type": "event", "id": "e1", "ts": "2026-11-19T10:15:31.000Z", "session": session(),
           "kind": "turn-done", "data": {"message": "All done."}})
}

/// One example per message type, following spec/protocol.md §2–§4.
fn spec_examples() -> Vec<Value> {
    let mut req_view = request();
    req_view.as_object_mut().unwrap().remove("type");
    let mut ev_view = event();
    ev_view.as_object_mut().unwrap().remove("type");
    let mut view = session();
    view["state"] = json!("needs-permission");
    view["lastEventAt"] = json!("2026-11-19T10:15:30.123Z");
    vec![
        json!({"type": "hello", "protocol": "picket/0.1", "role": "ui", "client": {"name": "picket-app", "version": "0.1.0"}}),
        event(),
        request(),
        json!({"type": "request", "id": "q1", "ts": "2026-11-19T10:15:30.123Z", "session": session(),
               "kind": "question", "timeoutMs": 120000,
               "question": {"questions": [{"question": "Which color?", "header": "Color", "multiSelect": false,
                                           "options": [{"label": "red", "description": "Warm"}, {"label": "blue"}]}]}}),
        json!({"type": "request", "id": "p1", "ts": "2026-11-19T10:15:30.123Z", "session": session(),
               "kind": "plan", "timeoutMs": 120000, "plan": {"markdown": "1. Do it"}}),
        json!({"type": "subscribe"}),
        json!({"type": "response", "requestId": "r1", "decision": {"kind": "allow"}}),
        json!({"type": "response", "requestId": "r1", "decision": {"kind": "allow", "updatedInput": {"x": 1}}}),
        json!({"type": "response", "requestId": "r1", "decision": {"kind": "deny", "message": "Denied from Picket"}}),
        json!({"type": "response", "requestId": "q1", "decision": {"kind": "answer", "answers": {"Which color?": "red"}}}),
        json!({"type": "response", "requestId": "q1", "decision": {"kind": "defer"}}),
        json!({"type": "list"}),
        json!({"type": "welcome", "protocol": "picket/0.1", "daemon": {"version": "0.1.0"}}),
        json!({"type": "decision", "requestId": "r1", "decision": {"kind": "deny"}}),
        json!({"type": "cancel", "requestId": "r1", "reason": "resolved-elsewhere"}),
        json!({"type": "snapshot", "sessions": [view.clone()], "pending": [req_view.clone()]}),
        json!({"type": "session-updated", "session": view}),
        json!({"type": "request-added", "request": req_view}),
        json!({"type": "request-resolved", "requestId": "r1", "resolution": "cancelled", "reason": "timeout"}),
        json!({"type": "event-added", "event": ev_view}),
        json!({"type": "ack", "requestId": "r1"}),
        json!({"type": "error", "code": "already-resolved", "message": "already resolved", "requestId": "r1"}),
    ]
}

#[test]
fn spec_examples_validate_and_decode() {
    let schema = load("message.schema.json");
    let examples = spec_examples();
    let covered: BTreeSet<String> = examples
        .iter()
        .map(|e| e["type"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(
        covered,
        spec_type_tags(),
        "every spec message type needs an example"
    );
    for ex in &examples {
        check_valid(&schema, ex);
        decode_line(&ex.to_string()).unwrap_or_else(|e| panic!("decode {ex}: {e}"));
    }
}

#[test]
fn invalid_messages_are_rejected() {
    let schema = load("message.schema.json");
    for bad in [
        json!({"type": "nope"}),
        json!({"type": "ack"}),
        json!({"type": "response", "requestId": "r1", "decision": {"kind": "maybe"}}),
        json!({"type": "cancel", "requestId": "r1", "reason": "bored"}),
        json!({"type": "hello", "protocol": "picket/0.1", "role": "admin", "client": {"name": "x", "version": "1"}}),
        json!({"type": "request", "id": "r", "ts": "t", "session": {"agent": "claude"}, "kind": "plan", "timeoutMs": 1}),
    ] {
        assert!(
            validate(&schema, &schema, &bad).is_err(),
            "schema accepted {bad}"
        );
        assert!(
            decode_line(&bad.to_string()).is_err(),
            "serde accepted {bad}"
        );
    }
}

#[test]
fn component_schemas_validate() {
    let decision = load("decision.schema.json");
    check_valid(&decision, &json!({"kind": "answer", "answers": {"Q": "A"}}));
    assert!(validate(&decision, &decision, &json!({"kind": "answer"})).is_err());

    let session_schema = load("session.schema.json");
    check_valid(&session_schema, &session());
    assert!(
        validate(
            &session_schema,
            &session_schema,
            &json!({"agent": "claude"})
        )
        .is_err()
    );

    let mut req = request();
    req.as_object_mut().unwrap().remove("type");
    check_valid(&load("request.schema.json"), &req);

    let mut ev = event();
    ev.as_object_mut().unwrap().remove("type");
    check_valid(&load("event.schema.json"), &ev);
}
