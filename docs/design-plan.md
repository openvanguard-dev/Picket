# Plan: Picket, an open protocol and tray app for coding-agent prompts (openvanguard-dev/Picket)


## Context
Coding agents running in terminals (Claude Code first, Codex next) need the user's attention for permission prompts, questions and task completion. Users often run **several terminals and agents at once**. Picket is an open-source, local-only utility, published under openvanguard.dev.
- **What the user gets:** notifications, live status for every session, and the ability to approve, deny or answer prompts from a desktop tray app. Answers go back into the running session through the agents' blocking hooks.
- **What makes it different from prior art** (Coucou, Notch Island, Vibe Notch, Happy):
  - an open, versioned protocol with per-agent adapters and conformance tests that any UI can adopt;
  - strictly local, with no cloud and no telemetry;
  - a plain menu-bar/tray UI instead of a notch, with a keyboard-driven queue across sessions.

**Repo:** `git@github.com:openvanguard-dev/Picket.git`, cloned to `/Users/rakesh.c/WD/Rakesh/Picket`. It currently holds only a README.

**Decisions:**
- Rust core plus a Tauri v2 UI.
- A separate daemon.
- Apache-2.0 licence.
- **macOS first for v0.1**, with Windows and Linux designed in from the start.

**Toolchains:** neither Rust nor Go is installed. Install `rustup` (stable) and the Tauri v2 prerequisites, after the user agrees.

## Architecture
```
Terminal 1: Claude ─┐                       ┌─ Tauri tray app (macOS menu bar; Win/Linux tray later)
Terminal 2: Claude ─┼─ hooks → `picket hook` ─┤
Terminal 3: Codex  ─┘   (one short process per  └─ any third-party client
                        hook call)  ⇅ local IPC ⇅
                               `picket daemon` (sessions, queue, timeouts)
IPC: Unix socket ~/.picket/picket.sock (0600) on macOS/Linux; named pipe on Windows (later)
```
**Rust workspace crates:**
- `picket-protocol`: protocol types (serde), JSON Schema generation, and the framing for newline-delimited JSON.
- `picket-ipc`: a cross-platform local socket abstraction (Unix socket or named pipe) using the `interprocess` crate.
- `picket-adapters`:
  - `claude`: Stop, Notification, PermissionRequest, PreToolUse(AskUserQuestion), and plan approval if available.
  - `codex`: hooks.json events, including a blocking PermissionRequest.
  - Each adapter maps the agent's hook JSON to and from protocol messages.
- `picket` (bin):
  - `hook <agent> <event>`: reads hook JSON on stdin, calls the daemon, prints the decision. Prints nothing on timeout or error, so the terminal prompt appears.
  - `daemon`.
  - `install|uninstall <agent>`: back up the config, show a diff, confirm, and touch only Picket-tagged entries.
  - `doctor`.
  - A launchd agent for autostart.
- `apps/picket-app`: Tauri v2 app with a tray/menu-bar popover (web UI: Svelte or React plus TypeScript), native notifications and global shortcuts. It is a daemon client that uses `picket-ipc` from the Rust side.

**Multi-terminal and multi-agent support:**
- Each blocking hook process holds its own connection, and responses are routed by `requestId`. There is no limit on concurrent sessions.
- Session identity is `{agent, sessionId}`, enriched with `cwd`, git branch, terminal app (`TERM_PROGRAM`, `__CFBundleIdentifier`), TTY and parent PID.
- The UI shows a global pending queue grouped by session, a badge count, keyboard navigation, and "Jump to terminal" (macOS: activate the terminal app or window).
- **Stays in sync:** if the user answers in the terminal or the session ends, the hook process exits, the daemon sees the connection close and removes the card. Session-end events mark the session finished.

**Protocol v0.1 (`spec/`):**
- Messages: `hello`, `event` (status | done), `request` (permission | question | plan), `response`, `cancel`.
- Common fields: `requestId`, `agent`, `session`, `ts`.
- Includes JSON Schemas, a per-agent capability matrix (which events can block) and the fail-open rule.

## Repo layout
```
Cargo.toml (workspace)
crates/picket-protocol, crates/picket-ipc, crates/picket-adapters, crates/picket (bin)
apps/picket-app/          # Tauri v2 (src-tauri + web UI)
spec/                     # protocol.md, schemas/, capability-matrix.md, ui-guidelines.md
design/                   # tokens.json → tokens.css, pip/ (character SVG, menu-bar glyphs), gallery.html
crates/picket-e2e/        # agent simulator + acceptance tests F1–F11
tests/fixtures/<agent>/<version>/  # recorded hook payloads (conformance)
docs/                     # design, prior-art comparison, security model
LICENSE (Apache-2.0), README.md, CONTRIBUTING.md, .github/workflows/ci.yml (macOS now; Windows later)
```

## Execution plan: who does what

Parallel subagents need a **frozen contract** first. Phase 0 is done by me in order; Phase 1 fans out to subagents, each in its own git worktree and owning one directory; Phase 2 is integration by me.

### Phase 0: lead, sequential (needs user OK for installs)
1. **Toolchains:** install `rustup` (stable) and the Tauri v2 prerequisites. Subagents never install toolchains.
2. **Scaffold:** Cargo workspace, crate stubs, the `apps/picket-app` Tauri shell, `design/` and `spec/` folders, LICENSE (Apache-2.0) and the CI skeleton. After this, no subagent edits the root `Cargo.toml` or `package.json`.
3. **Hook spike:** in a scratch project using project-level `.claude/settings.json` (never the user's `~/.claude/settings.json`), log real payloads for Stop, Notification, PermissionRequest and PreToolUse(AskUserQuestion), with 2 terminals running. Confirm that `answers` are accepted, the hook timeout limits, and which events fire in headless `claude -p`. Repeat for Codex. Save the payloads to `tests/fixtures/`.
4. **Freeze protocol v0.1:** `spec/protocol.md`, the JSON Schemas, and the **state enum** (idle, working, needs-permission, asking, plan-review, done, denied, timeout, error, offline, no-sessions). Every workstream builds against this.

### Phase 1: subagents in parallel (worktree isolation)
| # | Workstream | Owns | Depends on | Done when |
|---|---|---|---|---|
| A | Protocol crate + JSON Schema generation | `crates/picket-protocol` | Phase 0.4 | Round-trip tests pass; schemas match `spec/` |
| B | Local IPC (Unix socket now, named-pipe stub) | `crates/picket-ipc` | A's types | F9 (0600 socket, no TCP) |
| C | Claude adapter | `crates/picket-adapters/src/claude` | A, fixtures | Fixture conformance; F2–F4 output shape |
| D | Codex adapter | `crates/picket-adapters/src/codex` | A, fixtures | F11 |
| E | Daemon + `picket hook` / `picket ctl` | `crates/picket` (except `install/`) | A, B | F1, F5–F8 |
| F | Installer + launchd + `doctor` | `crates/picket/src/install` | A | F10 on a temp settings file |
| G | E2E simulator + acceptance suite | `crates/picket-e2e` | A, contract only | F1–F11 written and runnable against E |
| H | Tauri tray app UI | `apps/picket-app` | A's schemas, I's tokens | Vitest component tests pass against a mock stream |
| I | **Theme + character** | `design/`, `spec/ui-guidelines.md` | state enum only, so it can start during the spike | Tokens built; every state has an SVG expression; gallery page renders |
| J | CI | `.github/workflows` | scaffold | Green on macOS: fmt, clippy, tests, e2e, UI tests |

Waves: **I and J** start during Phase 0. **A** first, then **B, C, D, F, G and H** in parallel, then **E** once B is in. Each subagent gets a brief naming its owned path, the frozen spec and its done-when tests, and reports back before I merge.

### Phase 2: lead, integration
Merge the worktrees one at a time, run `cargo test` plus F1–F11 plus the UI tests, then do the manual 3-terminal run (2 Claude, 1 Codex) and fix the gaps. Then sign and notarize, write the README, and publish v0.1 on openvanguard.dev.

### Later
Windows (named pipe, tray, installer paths), Linux, weak-agent answering (Gemini, Cursor, Copilot), and policy rules.

## Picket standard theme and character (workstream I)

**Theme: "Night Watch".** A calm, focused palette for a tool that sits quietly until it needs you.
- **Tokens as the single source:** `design/tokens.json`, built into CSS variables (and Swift and Windows later). They cover colour, type, spacing, radius, elevation and motion, in light and dark.
- **Colour roles:** `ink` (deep navy base), `lantern` (amber accent: "needs you"), `signal-green` (done or allowed), `signal-red` (denied or error), `fog` (neutral surfaces), `dawn` (info). All text pairs must meet WCAG AA contrast.
- **Type:** Inter for the UI, JetBrains Mono for tool input and commands. **Motion:** short, gentle easing, with a full `prefers-reduced-motion` variant (no bounce or wiggle).

**Character: "Pip", the meerkat sentry.** Meerkat colonies post a sentry that stands upright, watches and calls out when something needs attention. That is exactly what Picket does. Pip is friendly, alert and never nagging.
- **Expressions map 1:1 to protocol states.** This mapping is part of the standard (`spec/ui-guidelines.md`), so any Picket-compatible UI can reuse it:

| State | Pip | Accessory or motion |
|---|---|---|
| idle / watching | Relaxed, eyes open, upright | Slow blink |
| working | Focused, eyes tracking | Small head turn |
| needs-permission | Alert: ears up, wide eyes | Lantern raised, gentle pulse |
| asking (question) | Curious, head tilt, one brow up | "?" bubble |
| plan-review | Reading glasses, thoughtful | Scroll |
| done | Happy, eyes closed in a smile | Small cheer or sparkle |
| denied | Firm and calm, paw raised "stop" | None |
| timeout | Sheepish, half-lidded | Hourglass |
| error / offline | Worried, ears down | Unplugged-cable icon |
| no-sessions | Sleeping, curled up | "z z" |

- **Built as a layered SVG:** body, eyes, brows, mouth, ears and accessory layers switched by a `data-mood` attribute. The UI only sets a state. Each mood gets a snapshot test.
- **Two renditions:**
  1. Full colour, for the popover, notifications, onboarding and the app icon.
  2. A **monochrome macOS menu-bar template glyph** (black plus alpha only, 16/18/22 pt @1x/@2x). Its states are idle, attention badge and sleeping, since coloured faces render badly in the menu bar.
- **Accessibility:** the face is never the only signal. Every state also shows a text label and an icon.
- **Deliverables:**
  - `design/tokens.json` and the generated `tokens.css`;
  - `design/pip/pip.svg` (layered) and an export per state;
  - `design/pip/menubar/*.png` template icons;
  - `design/gallery.html`, a preview of all states in light and dark;
  - `spec/ui-guidelines.md` (state → expression → copy, plus motion rules).
- **Review:** I'll publish the gallery as a private preview page for your feedback before the UI uses it.

**Open question (not blocking):** licence for the Pip artwork and the Picket logo. They could be Apache-2.0 like the code, or a reserved brand (Coucou reserves its artwork and name). Recommendation: reserve the name and logo, and release Pip under CC BY 4.0 so other Picket-compatible UIs can use it.

## Safety
- Never auto-allow. Fail open to the terminal on timeout, when the daemon is down, or on error.
- Owner-only socket, no network listener, no telemetry.
- The full tool input is shown before Allow.
- Agent config edits only after a backup, a diff and user confirmation.

## Built for end-to-end validation (code that supports testing)
- **Isolation:** `PICKET_HOME` env var and a `--socket` flag, so tests run a private daemon in a temp directory and never touch the user's setup. `--timeout` is configurable.
- **Scriptable client `picket ctl`:** `list`, `watch` (JSON stream), `answer <id> --allow|--deny|--choice "<label>"`, `cancel`. Tests use it as a stand-in for the UI, and power users can use it from the shell.
- **Agent simulator (`crates/picket-e2e`):** replays recorded hook payloads by spawning real `picket hook <agent> <event>` processes with fixture stdin, exactly as the agent would. It captures stdout, the exit code and timing.
- **Structured logs:** `PICKET_LOG=debug` emits JSON logs from the daemon and hook, so failing tests show the full trail.

## Functional acceptance tests (automated, `cargo test -p picket-e2e`)
| # | Outcome to prove | How |
|---|---|---|
| F1 | Task-complete event shows in the queue and triggers a notification event | Simulator sends Stop → `ctl watch` sees a `done` event |
| F2 | Permission **allow** reaches the agent in the correct format | Hook blocks → `ctl answer --allow` → hook stdout matches the Claude PermissionRequest allow schema, exit 0 |
| F3 | Permission **deny**, with a message | Same flow, deny schema |
| F4 | AskUserQuestion answer (single and multi-select, "Other") | PreToolUse output has `updatedInput.answers` with the chosen labels |
| F5 | **Multi-terminal:** 10 parallel blocking requests from 3 sessions and 2 agents, answered out of order | Each hook gets its own answer; no cross-talk |
| F6 | Fail-open: daemon down | Hook exits fast (<100 ms) with empty output |
| F7 | Fail-open: timeout | Hook returns empty output after the timeout; request removed from the queue |
| F8 | Answered in terminal | Kill the hook process → daemon emits `cancel` → card removed |
| F9 | Security | Socket permissions are 0600; no TCP listener open |
| F10 | Installer | `install`/`uninstall` on a temp `settings.json`: backup created, only Picket entries added or removed, round-trip is byte-identical |
| F11 | Codex adapter | F2/F3 equivalents with Codex fixtures |

- **Real-agent tests (opt-in, `PICKET_E2E_REAL=1`, run locally):**
  - Run actual `claude` (and later `codex exec`) in a temp project with the hooks installed pointing at the test daemon. A scripted `ctl` responder answers.
  - Approve "create file X" → the file exists. Deny → the file does not exist.
  - AskUserQuestion answer → the agent's output reflects the choice.
  - Two concurrent agent processes are both handled.
  - The spike in Milestone 0 confirms which hook events fire in headless mode. Anything that only fires interactively goes in the manual checklist.
- **UI tests:**
  - Web UI component tests (Vitest + Testing Library) against a mock daemon stream: queue rendering, grouping by session, answer actions, keyboard navigation.
  - Tauri WebDriver isn't supported on macOS, so the tray-to-daemon integration is covered by a Rust test of the app's daemon client, plus a short manual checklist.
- **CI:** GitHub Actions on macOS runs fmt, clippy, unit tests, conformance tests, e2e tests F1–F11 and UI component tests on every PR. Real-agent tests are manual or nightly with secrets.
- **Definition of done for each milestone:** all of its F-tests pass, plus a recorded manual run with 3 live terminals.

## Verification
- `cargo test`: protocol round-trips, adapter conformance against fixtures, and concurrency (N parallel blocking requests routed correctly).
- Manual end-to-end test on macOS with **3 terminals** (2 Claude, 1 Codex):
  - simultaneous prompts all appear, grouped correctly;
  - approve, deny and answer each one, and each reaches the right session;
  - answer one in the terminal and its card disappears;
  - get a native notification when a task finishes;
  - with the daemon stopped, the terminals behave normally;
  - a timed-out request falls back to the terminal prompt.
