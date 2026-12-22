// TypeScript mirror of `crates/picket-protocol` (Picket Protocol v0.1, see spec/protocol.md).
// Wire format: fields in camelCase, `type` and enum values in kebab-case.

export const PROTOCOL = "picket/0.1";

export type Role = "hook" | "ui" | "ctl";

export interface ClientInfo {
  name: string;
  version: string;
}

export interface DaemonInfo {
  version: string;
}

export interface Terminal {
  app?: string;
  tty?: string;
  pid?: number;
}

/** An agent session, keyed by `(agent, id)`. */
export interface Session {
  agent: string;
  id: string;
  cwd: string;
  project?: string;
  branch?: string;
  terminal?: Terminal;
}

export type SessionState =
  | "working"
  | "needs-permission"
  | "asking"
  | "plan-review"
  | "done"
  | "idle"
  | "ended";

/** Standard UI moods (Pip expressions). See spec/ui-guidelines.md. */
export type Mood =
  | "idle"
  | "working"
  | "needs-permission"
  | "asking"
  | "plan-review"
  | "done"
  | "denied"
  | "timeout"
  | "error"
  | "offline"
  | "no-sessions";

export const MOODS: readonly Mood[] = [
  "idle",
  "working",
  "needs-permission",
  "asking",
  "plan-review",
  "done",
  "denied",
  "timeout",
  "error",
  "offline",
  "no-sessions",
];

export interface SessionView extends Session {
  state: SessionState;
  lastEventAt: string;
  /** Read-only insight: running subagents and token usage, when known. */
  activity?: Activity;
}

/** Token counts of a session and its subagents, each kind separately. */
export interface TokenUsage {
  /** Uncached input tokens. */
  input: number;
  /** Output tokens, thinking included. */
  output: number;
  cacheRead: number;
  cacheWrite: number;
  /** The part of `output` spent on thinking. */
  thinking: number;
}

export interface Activity {
  subagentsRunning: number;
  /** Absent when the agent's usage can't be read. */
  tokens?: TokenUsage;
}

export type EventKind =
  | "session-start"
  | "session-end"
  | "prompt-submitted"
  | "tool-started"
  | "tool-finished"
  | "turn-done"
  | "notification"
  | "subagent-started"
  | "subagent-finished";

export interface EventData {
  tool?: string;
  toolUseId?: string;
  toolInput?: unknown;
  message?: string;
  notificationType?: string;
  transcriptPath?: string;
  agentId?: string;
  agentType?: string;
  runningAgents?: string[];
  agentTranscriptPath?: string;
}

export interface Event {
  id: string;
  ts: string;
  session: Session;
  kind: EventKind;
  title?: string;
  detail?: string;
  data?: EventData;
}

export type RequestKind = "permission" | "question" | "plan";

export interface Permission {
  tool: string;
  input: unknown;
  summary: string;
}

export interface QuestionOption {
  label: string;
  description?: string;
}

export interface Question {
  question: string;
  header?: string;
  multiSelect?: boolean;
  options: QuestionOption[];
}

export interface QuestionSet {
  questions: Question[];
}

export interface Plan {
  markdown: string;
}

export interface Request {
  id: string;
  ts: string;
  session: Session;
  kind: RequestKind;
  timeoutMs: number;
  permission?: Permission;
  question?: QuestionSet;
  plan?: Plan;
  data?: EventData;
}

/** A UI's answer to a request. */
export type Decision =
  | { kind: "allow"; updatedInput?: unknown }
  | { kind: "deny"; message?: string }
  /** Question text → chosen label or free text (multi-select joined with ", "). */
  | { kind: "answer"; answers: Record<string, string> }
  /** "Answer in terminal": the hook prints nothing. */
  | { kind: "defer" };

export type CancelReason =
  | "resolved-elsewhere"
  | "timeout"
  | "session-ended"
  | "daemon-shutdown";

export type Resolution = "allowed" | "denied" | "answered" | "deferred" | "cancelled";

export type ErrorCode =
  | "version-mismatch"
  | "bad-message"
  | "unknown-request"
  | "already-resolved"
  | "internal";

export interface Snapshot {
  sessions: SessionView[];
  pending: Request[];
}

/** Every message on the wire, tagged by `type`. */
export type Message =
  // client → daemon
  | { type: "hello"; protocol: string; role: Role; client: ClientInfo }
  | ({ type: "event" } & Event)
  | ({ type: "request" } & Request)
  | { type: "subscribe" }
  | { type: "response"; requestId: string; decision: Decision }
  | { type: "list" }
  // daemon → client
  | { type: "welcome"; protocol: string; daemon: DaemonInfo }
  | { type: "decision"; requestId: string; decision: Decision }
  | { type: "cancel"; requestId: string; reason: CancelReason }
  | ({ type: "snapshot" } & Snapshot)
  | { type: "session-updated"; session: SessionView }
  | { type: "request-added"; request: Request }
  | {
      type: "request-resolved";
      requestId: string;
      resolution: Resolution;
      reason?: CancelReason;
    }
  | { type: "event-added"; event: Event }
  | { type: "ack"; requestId: string }
  | { type: "error"; code: ErrorCode; message: string; requestId?: string };
