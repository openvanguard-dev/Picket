//! Picket Protocol v0.1 message types. See `spec/protocol.md`.
//!
//! Wire format: newline-delimited JSON, one [`Message`] per line, fields in
//! camelCase, `type` and enum values in kebab-case. Unknown fields are ignored.

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Protocol identifier sent in `hello` / `welcome`.
pub const PROTOCOL: &str = "picket/0.1";
/// Maximum size of one encoded message line, in bytes.
pub const MAX_LINE_BYTES: usize = 1024 * 1024;
/// Default blocking budget for `permission` requests (terminal stays usable).
pub const DEFAULT_PERMISSION_TIMEOUT_MS: u64 = 600_000;
/// Default blocking budget for `question` / `plan` requests (terminal is held).
pub const DEFAULT_BLOCKING_TIMEOUT_MS: u64 = 120_000;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Role {
    Hook,
    Ui,
    Ctl,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ClientInfo {
    pub name: String,
    pub version: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct DaemonInfo {
    pub version: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, Default)]
#[serde(rename_all = "camelCase")]
pub struct Terminal {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub app: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tty: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pid: Option<u32>,
}

/// An agent session, keyed by `(agent, id)`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Session {
    pub agent: String,
    pub id: String,
    pub cwd: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub terminal: Option<Terminal>,
}

/// Daemon-owned session state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum SessionState {
    Working,
    NeedsPermission,
    Asking,
    PlanReview,
    Done,
    Idle,
    Ended,
}

/// Standard UI moods (Pip expressions). See `spec/ui-guidelines.md`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Mood {
    Idle,
    Working,
    NeedsPermission,
    Asking,
    PlanReview,
    Done,
    Denied,
    Timeout,
    Error,
    Offline,
    NoSessions,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SessionView {
    #[serde(flatten)]
    pub session: Session,
    pub state: SessionState,
    pub last_event_at: String,
    /// Read-only insight: running subagents and token usage, when known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub activity: Option<Activity>,
}

/// What a session is doing besides its state: subagents and token usage.
/// Display only; Picket never acts on these numbers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, Default)]
#[serde(rename_all = "camelCase")]
pub struct Activity {
    /// Subagents of this session that are running now.
    pub subagents_running: u32,
    /// Token usage of the session and all its subagents. Absent when the agent
    /// does not expose usage Picket can read.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tokens: Option<TokenUsage>,
}

/// Token counts summed over every model response of a session, each kind separately.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, Default)]
#[serde(rename_all = "camelCase")]
pub struct TokenUsage {
    /// Uncached input tokens.
    pub input: u64,
    /// Output tokens, thinking included.
    pub output: u64,
    /// Input tokens read from the prompt cache.
    pub cache_read: u64,
    /// Input tokens written to the prompt cache.
    pub cache_write: u64,
    /// The part of `output` spent on thinking.
    pub thinking: u64,
}

impl TokenUsage {
    pub fn add(&mut self, o: &TokenUsage) {
        self.input += o.input;
        self.output += o.output;
        self.cache_read += o.cache_read;
        self.cache_write += o.cache_write;
        self.thinking += o.thinking;
    }

    pub fn sub(&mut self, o: &TokenUsage) {
        self.input = self.input.saturating_sub(o.input);
        self.output = self.output.saturating_sub(o.output);
        self.cache_read = self.cache_read.saturating_sub(o.cache_read);
        self.cache_write = self.cache_write.saturating_sub(o.cache_write);
        self.thinking = self.thinking.saturating_sub(o.thinking);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum EventKind {
    SessionStart,
    SessionEnd,
    PromptSubmitted,
    ToolStarted,
    ToolFinished,
    TurnDone,
    Notification,
    SubagentStarted,
    SubagentFinished,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, Default)]
#[serde(rename_all = "camelCase")]
pub struct EventData {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool_use_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool_input: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notification_type: Option<String>,
    /// Agent-specific path a resolution watcher may tail (Claude: transcript JSONL).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transcript_path: Option<String>,
    /// The subagent this event belongs to (subagent events, and tool events inside one).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent_id: Option<String>,
    /// The subagent's type, such as `general-purpose` or `Explore`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent_type: Option<String>,
    /// On `turn-done`: ids of subagents still running in the background. Absent
    /// when the agent does not report it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub running_agents: Option<Vec<String>>,
    /// On `subagent-finished`: the subagent's own transcript (Claude: JSONL).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent_transcript_path: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Event {
    pub id: String,
    pub ts: String,
    pub session: Session,
    pub kind: EventKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data: Option<EventData>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum RequestKind {
    Permission,
    Question,
    Plan,
}

impl RequestKind {
    /// Default blocking budget for this kind (`spec/protocol.md` §5 rule 2).
    pub fn default_timeout_ms(self) -> u64 {
        match self {
            RequestKind::Permission => DEFAULT_PERMISSION_TIMEOUT_MS,
            RequestKind::Question | RequestKind::Plan => DEFAULT_BLOCKING_TIMEOUT_MS,
        }
    }

    /// Whether the agent's terminal is held while this request is pending.
    pub fn blocks_terminal(self) -> bool {
        !matches!(self, RequestKind::Permission)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Permission {
    pub tool: String,
    pub input: Value,
    pub summary: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct QuestionOption {
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Question {
    pub question: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub header: Option<String>,
    #[serde(default)]
    pub multi_select: bool,
    pub options: Vec<QuestionOption>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct QuestionSet {
    pub questions: Vec<Question>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Plan {
    pub markdown: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Request {
    pub id: String,
    pub ts: String,
    pub session: Session,
    pub kind: RequestKind,
    pub timeout_ms: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub permission: Option<Permission>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub question: Option<QuestionSet>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plan: Option<Plan>,
    /// Agent-specific hints for resolution matching (e.g. Claude `transcript_path`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data: Option<EventData>,
}

/// A UI's answer to a request.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(
    tag = "kind",
    rename_all = "kebab-case",
    rename_all_fields = "camelCase"
)]
pub enum Decision {
    Allow {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        updated_input: Option<Value>,
    },
    Deny {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        message: Option<String>,
    },
    /// Question text → chosen label or free text (multi-select joined with ", ").
    Answer { answers: BTreeMap<String, String> },
    /// "Answer in terminal": the hook prints nothing.
    Defer,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum CancelReason {
    ResolvedElsewhere,
    Timeout,
    SessionEnded,
    DaemonShutdown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Resolution {
    Allowed,
    Denied,
    Answered,
    Deferred,
    Cancelled,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum ErrorCode {
    VersionMismatch,
    BadMessage,
    UnknownRequest,
    AlreadyResolved,
    Internal,
}

/// Every message on the wire, tagged by `type`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(
    tag = "type",
    rename_all = "kebab-case",
    rename_all_fields = "camelCase"
)]
pub enum Message {
    // client → daemon
    Hello {
        protocol: String,
        role: Role,
        client: ClientInfo,
    },
    Event(Event),
    Request(Request),
    Subscribe,
    Response {
        request_id: String,
        decision: Decision,
    },
    List,
    // daemon → client
    Welcome {
        protocol: String,
        daemon: DaemonInfo,
    },
    Decision {
        request_id: String,
        decision: Decision,
    },
    Cancel {
        request_id: String,
        reason: CancelReason,
    },
    Snapshot {
        sessions: Vec<SessionView>,
        pending: Vec<Request>,
    },
    SessionUpdated {
        session: SessionView,
    },
    RequestAdded {
        request: Request,
    },
    RequestResolved {
        request_id: String,
        resolution: Resolution,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        reason: Option<CancelReason>,
    },
    EventAdded {
        event: Event,
    },
    Ack {
        request_id: String,
    },
    Error {
        code: ErrorCode,
        message: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        request_id: Option<String>,
    },
}

#[derive(Debug)]
pub enum DecodeError {
    TooLong(usize),
    Json(serde_json::Error),
}

impl std::fmt::Display for DecodeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            DecodeError::TooLong(n) => {
                write!(f, "message line is {n} bytes, limit is {MAX_LINE_BYTES}")
            }
            DecodeError::Json(e) => write!(f, "invalid message: {e}"),
        }
    }
}

impl std::error::Error for DecodeError {}

/// Encode one message as a single line, including the trailing `\n`.
pub fn encode_line(msg: &Message) -> String {
    let mut s = serde_json::to_string(msg).expect("protocol messages always serialize");
    s.push('\n');
    s
}

/// Decode one line (with or without the trailing newline).
pub fn decode_line(line: &str) -> Result<Message, DecodeError> {
    if line.len() > MAX_LINE_BYTES {
        return Err(DecodeError::TooLong(line.len()));
    }
    serde_json::from_str(line.trim_end_matches(['\r', '\n'])).map_err(DecodeError::Json)
}

/// Major-version compatibility check for `hello` / `welcome`.
pub fn is_compatible(protocol: &str) -> bool {
    fn major(p: &str) -> Option<&str> {
        p.strip_prefix("picket/")?.split('.').next()
    }
    major(protocol).is_some() && major(protocol) == major(PROTOCOL)
}
