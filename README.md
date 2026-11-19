# Picket

Picket lets you answer coding-agent prompts without hunting for the right terminal. It is a small local daemon plus a menu-bar app. When an agent such as Claude Code asks for a permission, asks a question or finishes a turn, Picket shows it in one queue across all your sessions. You can allow, deny or answer from there, and the answer goes back into the running session.

> **Status: v0.1 is in development.** Nothing is released yet. Interfaces may change until the v0.1 tag.

## Highlights
- **Local only.** The daemon listens on a Unix socket owned by you (`~/.picket/picket.sock`, mode `0600`). It has no TCP listener, no cloud service and no telemetry. Prompt payloads never leave your machine.
- **Never auto-allows.** Only an explicit answer from you produces allow, deny or answer. If the daemon or the app is not running, or a request times out, the agent's own terminal prompt appears as usual.
- **Many sessions at once.** One queue for several terminals and agents.
- **Open protocol.** Any UI or script can speak the [Picket protocol](spec/protocol.md): newline-delimited JSON with [JSON Schemas](spec/schemas/).

## Platforms and agents
| | Status |
|---|---|
| macOS | First target for v0.1 |
| Windows, Linux | Planned. The design keeps them in mind (named pipe, tray). |
| Claude Code | Hook behaviour verified on 2.1.328 (see [spike findings](docs/spike-findings.md)) |
| Codex | Planned for v0.1, not yet verified |
| Gemini, Cursor, Copilot, OpenCode | Later, view-only at first |

## How it works
```
agent hooks → picket hook <agent> <event> ⇄ picket daemon ⇄ tray app / picket ctl
```
Each agent hook runs a short `picket hook` process. It forwards the event to the daemon and, for blocking prompts, waits for your answer. The tray app and `picket ctl` subscribe to the daemon to show sessions and answer requests.

## Repository layout
| Path | Contents |
|---|---|
| `crates/picket-protocol` | Wire types, framing and JSON Schema generation |
| `crates/picket-ipc` | Local socket transport |
| `crates/picket-adapters` | Per-agent hook mapping (Claude, Codex) |
| `crates/picket` | The `picket` CLI: `daemon`, `hook`, `ctl`, `install`, `doctor` |
| `crates/picket-e2e` | Agent simulator and acceptance tests |
| `apps/picket-app` | Tauri v2 + SvelteKit tray app |
| `spec/` | [Protocol](spec/protocol.md), [JSON Schemas](spec/schemas/), [UI guidelines](spec/ui-guidelines.md) |
| `docs/` | [Design plan](docs/design-plan.md), [prior art](docs/prior-art.md), [spike findings](docs/spike-findings.md) |
| `design/` | Design tokens and the Pip mascot |

## Building from source
See [CONTRIBUTING.md](CONTRIBUTING.md) for setup, tests and the protocol-change policy.

## License
[Apache-2.0](LICENSE)
