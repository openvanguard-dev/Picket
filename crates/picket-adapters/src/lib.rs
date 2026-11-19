//! Agent adapters: translate agent hook payloads into Picket protocol messages
//! and Picket decisions back into agent-specific hook output.
//!
//! See `spec/protocol.md` §7 (Claude mapping) and `docs/contracts-phase1.md`.

use picket_protocol::{Decision, Event, Request, Terminal};

pub mod claude;
pub mod codex;
mod common;

/// Per-invocation context supplied by the hook client.
#[derive(Debug, Clone, Default)]
pub struct HookContext {
    /// UUID v4 for the event/request id (caller generates).
    pub new_id: String,
    /// RFC 3339 UTC timestamp.
    pub now: String,
    /// Best-effort terminal info for the agent process.
    pub terminal: Option<Terminal>,
}

/// What a hook payload maps to.
#[derive(Debug, Clone, PartialEq)]
pub enum HookOutcome {
    /// A non-blocking status event.
    Event(Event),
    /// A blocking request that waits for a decision.
    Request(Request),
    /// Unknown or irrelevant hook event.
    Ignore,
}

/// Errors while parsing an agent hook payload.
#[derive(Debug, thiserror::Error)]
pub enum AdapterError {
    /// The payload is missing a required field or has the wrong shape.
    #[error("bad hook payload: {0}")]
    BadPayload(String),
}

/// An agent-specific translator between hook payloads and the Picket protocol.
pub trait Adapter: Send + Sync {
    /// Agent id, e.g. `"claude"`.
    fn agent(&self) -> &'static str;
    /// Map one hook invocation (`event_name` + stdin `payload`) to an outcome.
    fn parse(
        &self,
        event_name: &str,
        payload: &serde_json::Value,
        ctx: &HookContext,
    ) -> Result<HookOutcome, AdapterError>;
    /// Agent-specific stdout for a decision; `None` means print nothing (defer).
    fn render_decision(&self, request: &Request, decision: &Decision) -> Option<String>;
}

/// The adapter for `agent` (`"claude"` or `"codex"`), if supported.
pub fn adapter_for(agent: &str) -> Option<Box<dyn Adapter>> {
    match agent {
        "claude" => Some(Box::new(claude::ClaudeAdapter)),
        "codex" => Some(Box::new(codex::CodexAdapter)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adapter_for_known_and_unknown() {
        assert_eq!(adapter_for("claude").unwrap().agent(), "claude");
        assert_eq!(adapter_for("codex").unwrap().agent(), "codex");
        assert!(adapter_for("gemini").is_none());
    }
}
