# Phase 1 contracts between workstreams

These interfaces are fixed for Phase 1, so parallel workstreams can build against each other. Change one only by telling the lead. Wire types live in `crates/picket-protocol` and are frozen (see `spec/protocol.md`).

## Ground rules for every workstream
- Edit only the paths you own. **Never edit `Cargo.toml`, `Cargo.lock`, `package.json` or `pnpm-lock.yaml`.** All dependencies are already added. If one is missing, report it instead of adding it.
- Use the Rust toolchain at `/opt/homebrew/opt/rustup/bin` (`export PATH=/opt/homebrew/opt/rustup/bin:$PATH`).
- Never touch the user's real config (`~/.claude`, `~/.codex`, `~/.picket`). Tests use temp dirs and `PICKET_HOME` or `--socket`.
- Code style: idiomatic Rust 2024, `cargo fmt`, no `clippy` warnings, and concise doc comments. Tests sit next to the code (`#[cfg(test)]`) or in `tests/`.
- Report back: what you built, the tests and their results, and any deviation from this contract.

## Environment and paths
- `PICKET_HOME`: defaults to `~/.picket`. Holds `picket.sock` and `logs/`.
- `PICKET_SOCKET`: overrides the socket path. CLI flag `--socket PATH` overrides both.
- `PICKET_LOG=debug|info`: JSON logs to stderr from the daemon, and to stderr of the hook only when set.

## CLI (binary `picket`, crate `crates/picket`)
```
picket daemon [--socket PATH]                     # runs in foreground until SIGTERM/SIGINT
picket hook <agent> <AgentEventName> [--socket PATH]
    # stdin: agent hook JSON. stdout: agent decision JSON only for allow/deny/answer. ALWAYS exit 0.
picket ctl [--socket PATH] list [--json]
picket ctl [--socket PATH] watch                  # one JSON protocol message per line until EOF
picket ctl [--socket PATH] answer <requestId> (--allow | --deny [--message M] | --choice LABEL [--choice LABEL…] | --text TEXT | --defer)
    # --choice/--text apply to every question in the request (v0.1: one question per request is the common case);
    # for multiple questions use --answer "QUESTION=LABEL" (repeatable). Exit 0 on ack, 1 on error (message on stderr).
picket install <agent> [--settings PATH] [--dry-run] [--yes]
picket uninstall <agent> [--settings PATH] [--dry-run] [--yes]
picket doctor [--socket PATH]
```
`ctl` connects with role `ctl`. `ctl watch` sends `subscribe` and prints every message, including the initial `snapshot`.

**Important:** for rule 2 (defer when no UI is present), a `ctl watch` connection does **not** count as a UI. A ctl client that wants to receive blocking requests connects with role `ui`, so `ctl watch --as-ui` uses role `ui`. Tests use `--as-ui`.

## IPC crate API (`crates/picket-ipc`, owned by workstream E)
```rust
pub fn default_socket_path() -> std::path::PathBuf;   // PICKET_SOCKET, else $PICKET_HOME/picket.sock, else ~/.picket/picket.sock
pub struct Listener;
impl Listener {
    /// Creates the parent dir (0700), removes a stale socket file, binds, sets the socket to 0600.
    pub fn bind(path: &std::path::Path) -> std::io::Result<Listener>;
    pub async fn accept(&self) -> std::io::Result<Connection>;
}
pub struct Connection;
impl Connection {
    pub async fn connect(path: &std::path::Path) -> std::io::Result<Connection>;
    pub async fn send(&mut self, msg: &picket_protocol::Message) -> std::io::Result<()>;
    /// Ok(None) on clean EOF. Invalid lines produce io::ErrorKind::InvalidData.
    pub async fn recv(&mut self) -> std::io::Result<Option<picket_protocol::Message>>;
    pub fn into_split(self) -> (ConnectionReader, ConnectionWriter);   // same send/recv on halves
}
```
The Unix socket is built on tokio. Windows named pipes are a stub that returns `Unsupported` in v0.1.

## Adapter crate API (`crates/picket-adapters`, owned by workstream C/D)
```rust
pub struct HookContext {
    pub new_id: String,              // UUID v4 for the event/request id (caller generates)
    pub now: String,                 // RFC 3339 UTC timestamp
    pub terminal: Option<picket_protocol::Terminal>,
}
pub enum HookOutcome {
    Event(picket_protocol::Event),
    Request(picket_protocol::Request),
    Ignore,                          // unknown/irrelevant hook event
}
#[derive(Debug, thiserror::Error)]
pub enum AdapterError { /* BadPayload(String), … */ }
pub trait Adapter: Send + Sync {
    fn agent(&self) -> &'static str;
    fn parse(&self, event_name: &str, payload: &serde_json::Value, ctx: &HookContext) -> Result<HookOutcome, AdapterError>;
    /// Agent-specific stdout for a decision; None means print nothing (defer).
    fn render_decision(&self, request: &picket_protocol::Request, decision: &picket_protocol::Decision) -> Option<String>;
}
pub fn adapter_for(agent: &str) -> Option<Box<dyn Adapter>>;   // "claude", "codex"

pub mod claude {
    /// True when the transcript contains a tool_result for `tool_use_id` (terminal Yes or No).
    pub fn transcript_has_result(transcript_path: &std::path::Path, tool_use_id: &str) -> std::io::Result<bool>;
}
```
The mapping rules are in `spec/protocol.md` §7, and the verified outputs are in `tests/fixtures/claude/2.1.328/expected-output/`. `Request.data.transcript_path` and `Event.data.transcript_path`/`tool_use_id` must be filled for Claude.

## Installer API (`crates/picket/src/install/`, owned by workstream F)
`crates/picket/src/main.rs` (workstream E) declares `mod install;` and calls:
```rust
pub fn run(action: install::Action, agent: &str, settings: Option<std::path::PathBuf>, dry_run: bool, yes: bool) -> anyhow::Result<()>;
pub enum Action { Install, Uninstall }
pub fn doctor_report() -> String;    // used by `picket doctor`, which adds daemon reachability
```
Workstream E creates **only** `crates/picket/src/install/mod.rs` as a one-line placeholder: `// owned by workstream F`, plus whatever stub items let `main.rs` compile. F replaces that file wholesale and may add files under `install/`.

Rules for the Claude install:
- Hook entries are tagged by their command, which contains `picket hook claude`.
- Blocking events get the per-kind timeouts from `spec/protocol.md` §5: PermissionRequest 610 s, and a **single** PreToolUse entry with matcher `*` at 130 s. It covers AskUserQuestion; the hook returns at once for other tools. (Changed during Phase 1: two PreToolUse entries both matching AskUserQuestion would fire the hook twice.)
- Non-blocking events (Stop, Notification, SessionStart, SessionEnd, UserPromptSubmit, PostToolUse) get about 10 s.
- Write a backup `settings.json.picket-backup-<timestamp>`.
- Show a diff and confirm unless `--yes`. `--dry-run` writes nothing.
- An install followed by an uninstall leaves the file semantically equal to the original.

## UI app (`apps/picket-app`, owned by workstream H)
- The Svelte and TS UI talks to the Rust side through Tauri commands and events with these names:
  - command `snapshot() -> Snapshot`;
  - command `respond(requestId, decision)`;
  - event `picket://message` with payload = protocol `Message` JSON.
- The Rust side holds a `DaemonClient` trait. Workstream H implements a mock behind it. Real IPC wiring happens in Phase 2 (lead).
- Colours and type come **only** from `design/tokens.css`. Pip comes from `design/pip/pip.svg`, set via `data-mood`. Follow `spec/ui-guidelines.md`.
