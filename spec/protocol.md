# Picket Protocol v0.1

Status: **frozen for v0.1 implementation** (2026-11-19). Changes need a version bump and a note in this file.

Changes:
- 2026-12-20, additive, before any release so still `picket/0.1`: event kinds `subagent-started` and `subagent-finished`; `event.data` fields `agentId`, `agentType`, `runningAgents` and `agentTranscriptPath`; and the optional `activity` on sessions (running subagents and token usage, read-only). New fields are optional, and the daemon does not send the new kinds as `event-added`, so older UIs keep working.

Picket connects coding agents (Claude Code, Codex, …) to UIs through a local daemon. Agents talk to the daemon through short-lived **hook clients** (`picket hook <agent> <event>`). UIs and scripts are long-lived **subscriber clients** (the tray app, `picket ctl`).

## 1. Transport
- **macOS/Linux:** Unix domain socket at `$PICKET_HOME/picket.sock`. `PICKET_HOME` defaults to `~/.picket`. The directory has mode `0700` and the socket `0600`. **Windows (later):** the named pipe `\\.\pipe\picket-<username>`.
- No TCP listener, ever.
- Framing is **newline-delimited JSON**: one UTF-8 JSON object per line, at most 1 MiB per line. Unknown fields must be ignored, and unknown `type` values must be answered with `error` and otherwise ignored.
- Every connection starts with `hello` from the client and `welcome` from the daemon. If `protocol` major versions differ, the daemon replies `error` (`code: "version-mismatch"`) and closes.

## 2. Common objects
```jsonc
// Agent ids: "claude" | "codex" | "gemini" | "cursor" | "copilot" | "opencode" | other lowercase string
Session = {
  "agent": "claude",
  "id": "db953c6b-…",              // agent's session id
  "cwd": "/path/to/project",
  "project": "api-service",         // basename of cwd (daemon fills if absent)
  "branch": "main",                 // optional, git branch
  "terminal": {                     // optional, best effort
    "app": "iTerm.app",             // TERM_PROGRAM / __CFBundleIdentifier
    "tty": "/dev/ttys004",
    "pid": 4242                     // agent process id (parent of hook)
  }
}
Ts = "2026-11-19T10:15:30.123Z"     // RFC 3339 UTC
```

**Session states** (daemon-owned): `working` · `needs-permission` · `asking` · `plan-review` · `done` · `idle` · `ended`.

**UI moods** (the standard Pip expressions; see `spec/ui-guidelines.md`): `idle` · `working` · `needs-permission` · `asking` · `plan-review` · `done` · `denied` · `timeout` · `error` · `offline` · `no-sessions`.
- A UI derives its global mood from: no daemon → `offline`; no live sessions → `no-sessions`; otherwise the highest-priority session state (`needs-permission` > `asking` > `plan-review` > `working` > `done` > `idle`).
- `denied`, `timeout` and `error` are transient moods shown briefly after the matching resolution.

## 3. Messages: client → daemon
| type | Sent by | Fields |
|---|---|---|
| `hello` | all | `protocol: "picket/0.1"`, `role: "hook" \| "ui" \| "ctl"`, `client: {name, version}` |
| `event` | hook | `id`, `ts`, `session: Session`, `kind` (below), `title?`, `detail?`, `data?: {tool?, toolUseId?, toolInput?, message?, notificationType?, transcriptPath?, agentId?, agentType?, runningAgents?, agentTranscriptPath?}` |
| `request` | hook | `id` (requestId, UUID v4), `ts`, `session`, `kind: "permission" \| "question" \| "plan"`, `timeoutMs`, and one of `permission`, `question` or `plan` (below) |
| `subscribe` | ui, ctl | none. The daemon answers with `snapshot`, then streams updates. |
| `response` | ui, ctl | `requestId`, `decision: Decision` |
| `list` | ctl | none. The daemon answers with `snapshot` once. |

`event.kind`: `session-start` · `session-end` · `prompt-submitted` · `tool-started` · `tool-finished` · `turn-done` · `notification` · `subagent-started` · `subagent-finished`.

Subagent fields of `event.data` (all optional):
- `agentId`, `agentType`: the subagent the event belongs to. Set on `subagent-started` and `subagent-finished`, and on tool events that run inside a subagent.
- `runningAgents`: on `turn-done`, the ids of subagents still running in the background. Absent means unknown.
- `agentTranscriptPath`: on `subagent-finished`, the subagent's own transcript.

```jsonc
permission = { "tool": "Bash", "input": { … raw tool input … }, "summary": "Run: python3 -c …" }
question   = { "questions": [ { "question": "Which color?", "header": "Color", "multiSelect": false,
                                "options": [ { "label": "red", "description": "…" } ] } ] }
plan       = { "markdown": "…" }

Decision =
  { "kind": "allow", "updatedInput"?: {…} }
| { "kind": "deny", "message"?: "Denied from Picket" }
| { "kind": "answer", "answers": { "<question text>": "<label or free text; multi-select joined with \", \">" } }
| { "kind": "defer" }       // "answer in terminal": hook prints nothing
```

## 4. Messages: daemon → client
| type | Sent to | Fields |
|---|---|---|
| `welcome` | all | `protocol`, `daemon: {version}` |
| `decision` | the hook that sent the request | `requestId`, `decision` |
| `cancel` | the hook that sent the request | `requestId`, `reason: "resolved-elsewhere" \| "timeout" \| "session-ended" \| "daemon-shutdown"` |
| `snapshot` | ui, ctl | `sessions: [Session & {state, lastEventAt, activity?}]`, `pending: [request]` |
| `session-updated` | subscribers | `session: Session & {state, lastEventAt, activity?}` |
| `request-added` | subscribers | `request` |
| `request-resolved` | subscribers | `requestId`, `resolution: "allowed" \| "denied" \| "answered" \| "deferred" \| "cancelled"`, `reason?` |
| `event-added` | subscribers | the `event` (used for notifications such as `turn-done`). Not sent for `subagent-started` or `subagent-finished`: those only change the session's `activity`. |
| `ack` | sender of `response` | `requestId` |
| `error` | any | `code`, `message`, `requestId?` |

`error.code`: `version-mismatch` · `bad-message` · `unknown-request` · `already-resolved` · `internal`.

**Session activity** (read-only insight; Picket never acts on it):
```jsonc
activity = {
  "subagentsRunning": 2,          // subagents of this session running now
  "tokens": {                     // optional: absent when the agent's usage can't be read
    "input": 8,                   // uncached input tokens
    "output": 577,                // output tokens, thinking included
    "cacheRead": 96737,           // input tokens read from the prompt cache
    "cacheWrite": 81277,          // input tokens written to the prompt cache
    "thinking": 289               // the part of `output` spent on thinking
  }
}
```
- `activity` is absent while there is nothing to show. Token kinds are reported separately; a UI must not add them into one total.
- The daemon keeps the set of running subagents per session: it adds an id on `subagent-started`, or on a tool event that carries an `agentId` it has not seen finish, and it removes the id on `subagent-finished`. On `turn-done` with `runningAgents`, it keeps only the listed ids, so background subagents still count after the turn ends.
- Tokens come from the agent's transcript, read by the daemon on hook events (debounced) and summed across the session's transcript and its subagents' transcripts. Only agents with a readable transcript format report tokens; today that is Claude.

## 5. Rules
1. **Fail open.** The hook prints nothing and exits 0 when the daemon is unreachable, on `cancel`, on `defer`, on timeout, or on any error. The agent's own terminal prompt is always the fallback. A hook never blocks longer than its request's `timeoutMs`.
2. **Per-kind blocking budget.** Some agent hooks block the terminal while they wait; Claude's AskUserQuestion is one (spike finding 9).
   - `permission` (non-blocking for the terminal): default `timeoutMs` 600 000; installed hook timeout 610 s.
   - `question` and `plan` (they block the terminal): hook default `timeoutMs` 120 000 and installed hook timeout 130 s. The daemon caps the wait with `--question-wait` (default **30 s**; `0` = defer at once, so the user answers in the terminal) and rewrites `timeoutMs` before broadcasting, so UIs show the real countdown. The UI's "Answer in terminal" (`defer`) releases the terminal at once.
   - **If no `ui` subscriber is connected when a blocking request arrives, the daemon immediately answers `decision: {kind: "defer"}`**, so the terminal is never held hostage while nobody is watching.
3. **Never auto-allow.** Only an explicit `response` from a UI or ctl client produces `allow`, `deny` or `answer`.
4. **One resolution.** The first `response` wins. Later responses get `error: already-resolved`.
5. **Resolved elsewhere (narrow rules).** Agents do not kill a pending hook when the user answers in the terminal, and a terminal **No** fires no hook at all (spike findings 6 and 10). Parallel tool calls make "any newer event" unsafe. So:
   - a) **Exact match:** a `permission` request resolves as `cancelled`/`resolved-elsewhere` when the agent reports that exact tool call finished, either by a `tool-finished` event with the matching `toolUseId` or by the adapter's **resolution watcher** (below). The daemon gets `toolUseId` by pairing the request with the latest `tool-started` event of the same session, tool and input.
   - b) **Turn-level:** `prompt-submitted`, `turn-done` and `session-end` resolve **all** pending requests of that session.
   - c) No other event resolves a request.
6. **Resolution watcher (adapter capability).** An adapter may provide a watcher that detects terminal answers directly. Claude: the session transcript at `transcript_path` (JSONL) gets a `tool_result` entry with the pending `tool_use_id` (`is_error: true` for a rejection) as soon as the user answers in the terminal. The daemon tails the transcript while a request is pending and applies rule 5a. Without a watcher, a terminal "No" is only detected at the next turn-level event, a documented limitation.
7. **Hook disconnect.** If a hook's connection closes before resolution, the request resolves as `cancelled`.
8. **Concurrency.** Any number of hooks and sessions may be pending. Responses are routed only by `requestId`.
9. **Privacy.** Payloads stay on the machine. The daemon keeps state in memory only, plus an optional debug log under `$PICKET_HOME/logs`, off by default. Reading transcripts for token usage keeps only the counts.

## 6. Hook CLI contract
`picket hook <agent> <AgentEventName>` reads the agent's hook JSON on stdin and **always exits 0**. It writes the agent-specific decision JSON to stdout only for `allow`, `deny` or `answer`.

## 7. Claude Code mapping (verified on 2.1.328, see docs/spike-findings.md)
| Claude hook | Picket message | Output on decision |
|---|---|---|
| `SessionStart` / `SessionEnd` | `event` session-start / session-end | none |
| `UserPromptSubmit` | `event` prompt-submitted | none |
| `PreToolUse` (any tool except AskUserQuestion) | `event` tool-started (`toolUseId`, `toolInput`) | none |
| `PreToolUse` with `tool_name == "AskUserQuestion"` | `request` question | allow → `{"hookSpecificOutput":{"hookEventName":"PreToolUse","permissionDecision":"allow","updatedInput":{"questions":…,"answers":…}}}` |
| `PermissionRequest` | `request` permission (or `plan` when `tool_name == "ExitPlanMode"`, unverified) | allow → `{"hookSpecificOutput":{"hookEventName":"PermissionRequest","decision":{"behavior":"allow"}}}`; deny → `…"decision":{"behavior":"deny","message":"…"}` |
| `PostToolUse` | `event` tool-finished | none |
| `Notification` | `event` notification (`notificationType`) | none (unverified payload) |
| `Stop` | `event` turn-done (`message` = `last_assistant_message`; `runningAgents` = ids in `background_tasks` with `type: "subagent"` and `status: "running"`, verified on 2.1.353) | none |
| `SubagentStart` / `SubagentStop` | `event` subagent-started / subagent-finished (`agentId`, `agentType`; `agentTranscriptPath` from `agent_transcript_path`), verified on 2.1.353 | none |

Note: Claude's `PreToolUse` for AskUserQuestion is sent as a `request` but must not count as a newer event for rule 4.

Tool hooks fired inside a subagent carry `agent_id` and `agent_type` (2.1.353); the adapter copies them to `agentId` and `agentType`. Token usage comes from `message.usage` on assistant lines of the transcript at `transcript_path` and of `<transcript without .jsonl>/subagents/agent-*.jsonl`. One response is written as several lines that share `message.id`, so usage is counted once per `message.id`. When `usage.iterations` is present (server-side sub-calls such as an advisor model), the top-level numbers cover only the agent's own iterations, so the daemon sums every iteration instead.

## 8. Capability matrix
| Agent | Status events | Permission answer | Question answer | Plan answer | Subagents · tokens | Verified |
|---|---|---|---|---|---|---|
| claude | yes | yes | yes (interactive only) | unverified | yes · yes | 2.1.328 (subagents and tokens: 2.1.353) |
| codex | yes (hooks) | yes per docs (`PermissionRequest`) | n/a | n/a | no · no (transcript is not a stable interface) | not yet |
| gemini, cursor, copilot, opencode | later | view-only | view-only | view-only | — | — |
