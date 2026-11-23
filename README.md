# Picket

Picket lets you answer coding-agent prompts without hunting for the right terminal. It is a small local daemon plus a menu-bar app. When an agent such as Claude Code asks for a permission, asks a question or finishes a turn, Picket shows it in one queue across all your sessions. You can allow, deny or answer from there, and the answer goes back into the running session.

> **Status: v0.1 is in development.** Nothing is released yet; build from source. Interfaces may change until the v0.1 tag.

| Classic popover | Companion Pip |
|---|---|
| <img src="docs/screenshots/popover.png" alt="The Picket popover with a question card and a permission card" width="300"> | <img src="docs/screenshots/companion-permission.png" alt="Pip on the desktop asking to run npm test" width="300"> |

## Quick start (macOS)
```sh
git clone https://github.com/openvanguard-dev/Picket.git && cd Picket
cargo install --path crates/picket --locked          # the picket command
(cd apps/picket-app && pnpm install && pnpm tauri build --bundles app)
cp -R target/release/bundle/macos/Picket.app /Applications/
open /Applications/Picket.app                        # meerkat appears in the menu bar
picket install claude                                # connect Claude Code (shows a diff first)
```
Then restart your Claude Code sessions. The [user guide](docs/user-guide.md) walks through every step: prerequisites, turning on Companion Pip, connecting terminals that are already running, and troubleshooting.

## Documentation
| | |
|---|---|
| [User guide](docs/user-guide.md) | Install, set up Pip, connect Claude Code, answer prompts, settings, troubleshooting |
| [Protocol guide](docs/protocol-guide.md) | How the pieces talk; build your own UI, script or agent adapter |
| [Protocol spec](spec/protocol.md) | The normative wire format and rules, with [JSON Schemas](spec/schemas/) |
| [Contributing](CONTRIBUTING.md) | Dev setup, checks, app workflow, PR checklist |
| [Security](SECURITY.md) | How to report a vulnerability, and what Picket promises |
| [Release checklist](docs/release-checklist.md) | What's left before a public release |

## Highlights
- **Local only.** The daemon listens on a Unix socket owned by you (`~/.picket/picket.sock`, mode `0600`). It has no TCP listener, no cloud service and no telemetry. Prompt payloads never leave your machine.
- **Never auto-allows.** Only an explicit answer from you produces allow, deny or answer. If the daemon or the app is not running, or a request times out, the agent's own terminal prompt appears as usual.
- **Many sessions at once.** One queue for several terminals and agents.
- **Two styles.** A calm menu-bar popover, or Companion Pip on your desktop with speech bubbles, in six character themes.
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

Good to know:
- **Starting the daemon:** the tray app starts `picket daemon` when none is running, and the daemon keeps running after the app quits. Without the app, start it yourself with `picket daemon`. If no daemon is running, hooks do nothing and your terminal prompts work as usual.
- **Your terminal still works:** permission prompts stay live in the terminal while Picket shows them, so answer wherever is closer. Claude Code can show a multiple-choice question in only one place at a time, so Picket shows it first for up to 30 seconds (`picket daemon --question-wait <seconds>`; `0` means always the terminal). **Answer in terminal** on the card hands it over at once.
- **Auto mode:** if Claude Code runs in `auto` permission mode, or your settings pre-approve tools (for example `Bash(*)`), you'll rarely see permission cards. `picket doctor` tells you.
- **Socket path length:** macOS allows at most 103 bytes for the socket path. The default `~/.picket/picket.sock` is fine; keep any custom `PICKET_HOME` short.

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
| `docs/` | [Design plan](docs/design-plan.md), [prior art](docs/prior-art.md), [spike findings](docs/spike-findings.md), [e2e results](docs/e2e-results.md) |
| `design/` | Design tokens, the Pip mascot, and [character theme designs](design/reference/character-themes/) (reference) |

## Building from source
See [CONTRIBUTING.md](CONTRIBUTING.md) for setup, tests and the protocol-change policy.

## License
The code is [Apache-2.0](LICENSE). Pip, the icons and the Picket and OpenVanguard names and logos are reserved; see [design/LICENSE.md](design/LICENSE.md).
