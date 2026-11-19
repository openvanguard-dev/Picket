//! Helpers shared by the adapters.

use std::path::Path;

use picket_protocol::{Event, EventData, EventKind, Session};
use serde_json::Value;

use crate::{AdapterError, HookContext};

/// Maximum characters kept from an assistant message in `turn-done`.
pub(crate) const MAX_MESSAGE_CHARS: usize = 500;

/// A required string field, or `BadPayload`.
pub(crate) fn req_str<'a>(payload: &'a Value, key: &str) -> Result<&'a str, AdapterError> {
    payload
        .get(key)
        .and_then(Value::as_str)
        .ok_or_else(|| AdapterError::BadPayload(format!("missing string field `{key}`")))
}

/// An optional string field (absent, null or non-string → `None`).
pub(crate) fn opt_string(payload: &Value, key: &str) -> Option<String> {
    payload.get(key).and_then(Value::as_str).map(str::to_owned)
}

/// Build the `Session` from the common `session_id` / `cwd` fields.
pub(crate) fn session(
    agent: &str,
    payload: &Value,
    ctx: &HookContext,
) -> Result<Session, AdapterError> {
    let id = req_str(payload, "session_id")?.to_owned();
    let cwd = req_str(payload, "cwd")?.to_owned();
    let project = Path::new(&cwd)
        .file_name()
        .map(|n| n.to_string_lossy().into_owned());
    Ok(Session {
        agent: agent.to_owned(),
        id,
        cwd,
        project,
        branch: None,
        terminal: ctx.terminal.clone(),
    })
}

/// Build an event with the given kind and data.
pub(crate) fn event(
    ctx: &HookContext,
    session: Session,
    kind: EventKind,
    title: Option<String>,
    data: EventData,
) -> Event {
    Event {
        id: ctx.new_id.clone(),
        ts: ctx.now.clone(),
        session,
        kind,
        title,
        detail: None,
        data: Some(data),
    }
}

/// Truncate to at most `max` characters (never splits a UTF-8 character).
pub(crate) fn truncate_chars(s: &str, max: usize) -> String {
    match s.char_indices().nth(max) {
        Some((idx, _)) => format!("{}…", &s[..idx]),
        None => s.to_owned(),
    }
}

/// First line of `s`, truncated for use in a one-line summary.
pub(crate) fn one_line(s: &str) -> String {
    let mut lines = s.trim().lines();
    let first = truncate_chars(lines.next().unwrap_or(""), 200);
    if lines.next().is_some() && !first.ends_with('…') {
        format!("{first} …")
    } else {
        first
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn truncate_is_char_safe() {
        let s = "日本語🙂".repeat(200);
        let t = truncate_chars(&s, 500);
        assert_eq!(t.chars().count(), 501); // 500 + ellipsis
        assert!(t.ends_with('…'));
        assert_eq!(truncate_chars("short", 500), "short");
    }

    #[test]
    fn one_line_marks_more_lines() {
        assert_eq!(one_line("ls\npwd"), "ls …");
        assert_eq!(one_line("ls"), "ls");
    }
}
