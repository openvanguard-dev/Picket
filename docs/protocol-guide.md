# Picket protocol guide

This guide explains the Picket protocol for people who want to build on it: a new UI (a Linux tray, a terminal dashboard, a Stream Deck plugin…), a script that answers requests, or an adapter for another coding agent. The normative rules are in [`spec/protocol.md`](../spec/protocol.md), and the JSON Schemas are in [`spec/schemas/`](../spec/schemas/). Where this guide and the spec disagree, the spec wins.

## The big picture
```mermaid
flowchart LR
  subgraph Terminals
    A1[Claude Code] -- hook --> H1[picket hook claude …]
    A2[Claude Code] -- hook --> H2[picket hook claude …]
    A3[Codex] -- hook --> H3[picket hook codex …]
  end
  H1 & H2 & H3 <--> D[(picket daemon)]
  D <--> UI1[Picket app: popover + Companion Pip]
  D <--> UI2[your UI]
  D <--> CTL[picket ctl / scripts]
```
- **Hook clients** are short-lived. The agent runs `picket hook <agent> <event>` for each hook event. It reads the agent's hook JSON on stdin and sends an `event` (fire and forget) or a `request` (waits for an answer) to the daemon. It then prints the agent-specific answer on stdout, and always exits 0.
- **The daemon** keeps sessions and pending requests in memory, routes answers by `requestId`, and applies the rules (timeouts, first answer wins, resolved elsewhere).
- **UI and ctl clients** are long-lived. They subscribe, show what's pending and send `response`s.

**Transport:** a Unix domain socket at `$PICKET_HOME/picket.sock` (default `~/.picket/picket.sock`). The directory is mode `0700` and the socket `0600`, so only your user can connect. There's no TCP listener.

**Framing:** newline-delimited JSON, one message per line, at most 1 MiB per line. Message `type`s and enum values are kebab-case; field names are camelCase. Ignore fields you don't know.

## Try it from a shell
Every connection starts with `hello` and gets a `welcome` back. A `ctl` client can then ask for a snapshot:
```sh
printf '%s\n%s\n' \
  '{"type":"hello","protocol":"picket/0.1","role":"ctl","client":{"name":"me","version":"0"}}' \
  '{"type":"list"}' \
| nc -U -w 2 ~/.picket/picket.sock
```
```json
{"type":"welcome","protocol":"picket/0.1","daemon":{"version":"0.1.0"}}
{"type":"snapshot","sessions":[{"agent":"claude","id":"98dd5bd5-…","cwd":"/Users/you/code/api-service","project":"api-service","terminal":{"app":"iTerm.app","tty":"/dev/ttys003","pid":17579},"state":"working","lastEventAt":"2026-11-19T12:51:03.502Z"}],"pending":[]}
```
The `picket ctl` command wraps this:
```sh
picket ctl list                    # sessions and pending requests
picket ctl watch --as-ui           # stream every message as JSON lines (counts as a UI)
picket ctl answer <requestId> --allow
picket ctl answer <requestId> --deny --message "Not on main"
picket ctl answer <requestId> --choice blue      # question
picket ctl answer <requestId> --defer            # hand back to the terminal
```

## Roles
| Role | Who | May send |
|---|---|---|
| `hook` | `picket hook` | `event`, `request` |
| `ui` | the Picket app, your UI | `subscribe`, `list`, `response` |
| `ctl` | scripts, `picket ctl` | `subscribe`, `list`, `response` |

`ui` and `ctl` differ in one way. A **blocking request** (a question or plan, which holds the agent's terminal) is deferred straight back to the terminal when **no `ui` client is subscribed**, so the terminal isn't held while nobody is watching. Connect as `ui` only if a person is actually looking at your UI.

## A permission, end to end
```mermaid
sequenceDiagram
  participant C as Claude Code
  participant H as picket hook
  participant D as daemon
  participant U as UI (role ui)
  C->>H: PermissionRequest JSON (stdin)
  H->>D: hello (role hook)
  D-->>H: welcome
  H->>D: request {id, kind: permission, session, permission:{tool, input, summary}, timeoutMs}
  D-->>U: request-added
  Note over C: Terminal prompt is live too
  U->>D: response {requestId, decision:{kind:"allow"}}
  D-->>U: ack
  D-->>H: decision {kind:"allow"}
  D-->>U: request-resolved {resolution:"allowed"}
  H-->>C: {"hookSpecificOutput":{"hookEventName":"PermissionRequest","decision":{"behavior":"allow"}}}
```
If the user answers in the **terminal** instead, the daemon sees it in one of two ways:
- the agent reports the tool call finishing (`tool-finished` with the same `toolUseId`);
- the hook connection closes, because Claude Code kills the hook on **No** or **Esc**.

The daemon then sends `cancel {reason:"resolved-elsewhere"}` to the hook and `request-resolved {resolution:"cancelled"}` to UIs. Your UI just removes the card.

## Building a UI client
1. **Connect** to the socket, send `hello` with `role: "ui"`, and wait for `welcome`. If the `protocol` major version differs, you'll get `error {code:"version-mismatch"}`.
2. **Send `subscribe`.** You get a `snapshot` (sessions and pending requests), then a stream of:
   - `session-updated`: a session's `state` changed (`working`, `needs-permission`, `asking`, `plan-review`, `done`, `idle`, `ended`). Remove sessions that become `ended`.
   - `request-added` / `request-resolved`: add or remove a card.
   - `event-added`: things to notify about, such as `turn-done`.
3. **Answer** with `response {requestId, decision}`. The decision is one of:
   - `{"kind":"allow"}`
   - `{"kind":"deny","message":"optional reason"}`
   - `{"kind":"answer","answers":{"<question text>":"<label or free text>"}}`. Join multi-select labels with `", "`.
   - `{"kind":"defer"}`, which hands the request back to the terminal.

   You get `ack`, or `error` with `already-resolved` (someone answered first) or `unknown-request`.
4. **Show the exact command.** Show `permission.input` as it is (for Bash, `input.command`), never only the summary. The user is approving that exact text.
5. **Mind the countdown.** `timeoutMs` counts from the request's `ts`. The daemon caps it for blocking kinds (default 30 s, `picket daemon --question-wait`).
6. **Reconnect** with backoff when the socket closes, and show an offline state meanwhile. Resync from the next `snapshot`.
7. **Follow the UI standard** in [`spec/ui-guidelines.md`](../spec/ui-guidelines.md): one label per state, Pip moods, accessibility rules. Pip's artwork is `design/pip/pip.svg` (set `data-mood`, plus `data-skin` for character themes).

The Picket app's own client is a good reference: `apps/picket-app/src-tauri/src/ipc_client.rs` (Rust). In TypeScript, the message types are in `apps/picket-app/src/lib/protocol.ts` and the state reducer is in `apps/picket-app/src/lib/store.ts`.

## Writing an agent adapter
An adapter teaches `picket hook` one agent's hook format. Adapters live in `crates/picket-adapters`, one module per agent, behind this trait:
```rust
pub trait Adapter: Send + Sync {
    fn agent(&self) -> &'static str;
    /// Agent hook JSON → a protocol Event, a Request, or Ignore.
    fn parse(&self, event_name: &str, payload: &Value, ctx: &HookContext) -> Result<HookOutcome, AdapterError>;
    /// A decision → exactly what the agent expects on stdout; None prints nothing (fail open).
    fn render_decision(&self, request: &Request, decision: &Decision) -> Option<String>;
}
```
Steps:
1. **Record real payloads.** Run the agent with a logging hook and save scrubbed payloads under `tests/fixtures/<agent>/<version>/`, plus the exact outputs the agent accepts under `expected-output/`. [`docs/spike-findings.md`](spike-findings.md) shows how this was done for Claude Code.
2. **Map events** to `session-start`, `session-end`, `prompt-submitted`, `tool-started`, `tool-finished`, `turn-done` and `notification`. Map the moments that can wait for an answer to `request`s of kind `permission`, `question` or `plan`. Fill `toolUseId` and `transcriptPath` when the agent provides them; the daemon uses them to detect answers given in the terminal.
3. **Render decisions** exactly as the agent documents them. Anything you aren't sure about returns `None` (fail open).
4. **Register it** in `adapter_for()` and add its hook entries to the installer (`crates/picket/src/install/hooks.rs`), with timeouts matching the request kinds.
5. **Update the capability matrix** in `spec/protocol.md` §8, saying what is verified and on which agent version.
6. **Test** with table-driven fixture tests and an acceptance test (`crates/picket/tests/acceptance.rs`) that runs the real binary.

## Rules worth remembering
- **Never auto-allow.** Only an explicit `response` produces `allow`, `deny` or `answer`.
- **Fail open.** A hook prints nothing and exits 0 on any problem, so the agent's own prompt appears.
- **First answer wins.** Later answers get `already-resolved`.
- **Local only.** No network, no telemetry. Payloads stay in memory.

## Changing the protocol
See [CONTRIBUTING.md → Changing the protocol](../CONTRIBUTING.md#changing-the-protocol). In short: open an issue, update the spec and the version, update the types, then regenerate the schemas with `cargo run -p picket-protocol --bin gen-schemas`.
