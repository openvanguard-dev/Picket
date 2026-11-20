# Contributing to Picket

Thanks for helping. Picket is Apache-2.0 licensed. By contributing you agree your work is released under that licence.

Start here:
- [User guide](docs/user-guide.md): what Picket does and how people use it.
- [Protocol guide](docs/protocol-guide.md): how the pieces talk, building a UI or an agent adapter.
- [Protocol spec](spec/protocol.md) and [UI guidelines](spec/ui-guidelines.md): the binding rules.
- [Design plan](docs/design-plan.md), [spike findings](docs/spike-findings.md), [e2e results](docs/e2e-results.md): why things are the way they are.

## Principles
These are not negotiable, and reviews check them:
- **Never auto-allow.** Only an explicit `response` from a UI or `ctl` client may produce `allow`, `deny` or `answer`. No default, timeout, rule or error path may approve anything.
- **Fail open.** `picket hook` always exits 0 and prints nothing when the daemon is unreachable, on cancel, defer, timeout or any error, so the agent's own terminal prompt appears.
- **Local only.** No TCP listener, no network calls, no telemetry. State lives in memory; the debug log under `$PICKET_HOME/logs` is off by default.
- **Never touch a real user config in tests.** Tests use temp dirs with `PICKET_HOME` or `--socket`, never `~/.claude`, `~/.codex` or `~/.picket`.

## Development setup (macOS)
1. Rust stable via rustup. With Homebrew:
   ```sh
   brew install rustup
   rustup default stable
   export PATH="/opt/homebrew/opt/rustup/bin:$PATH"   # Homebrew's rustup is keg-only
   ```
2. Node.js 24 and pnpm (the lockfile is managed with pnpm 12).
3. The [Tauri v2 prerequisites](https://v2.tauri.app/start/prerequisites/) (Xcode Command Line Tools on macOS).

## Workspace layout
| Path | Contents |
|---|---|
| `crates/picket-protocol` | Wire types (`Message`, `Request`, `Decision`, …), framing, and the `gen-schemas` binary |
| `crates/picket-ipc` | Unix socket transport (Windows named pipe later) |
| `crates/picket-adapters` | Agent hook JSON ⇄ protocol mapping |
| `crates/picket` | The `picket` binary |
| `crates/picket-e2e` | Agent simulator and acceptance tests |
| `apps/picket-app` | Tauri v2 + SvelteKit tray app (crate `picket-app`) |
| `spec/` | Protocol spec, generated JSON Schemas, UI guidelines |
| `tests/fixtures/` | Recorded agent hook payloads, by agent and version |
| `design/` | Design tokens and Pip; UI colours and type come only from `design/tokens.css` |

## Running checks
These match CI (`.github/workflows/ci.yml`):
```sh
cargo fmt --all --check
cargo clippy --workspace --exclude picket-app --all-targets -- -D warnings
cargo test --workspace --exclude picket-app

cd apps/picket-app
pnpm install --frozen-lockfile
pnpm exec vitest run
pnpm build
cargo check -p picket-app
```
`crates/picket/tests/acceptance.rs` runs the real `picket` binary against recorded Claude Code payloads (acceptance tests F1–F9). Tests against a live agent are manual for now: [docs/e2e-results.md](docs/e2e-results.md) records the scenarios and how they were driven (Claude Code inside `tmux`, `picket ctl` as the UI). `crates/picket-e2e` is reserved for automating them.

## Changing the protocol
`spec/protocol.md` and `crates/picket-protocol` are frozen per version. To change the wire format:
1. Discuss it in an issue first.
2. Update `spec/protocol.md`, including the version and a note on what changed. Bump `PROTOCOL` in `crates/picket-protocol/src/lib.rs` (a major bump for breaking changes; peers with a different major are rejected with `version-mismatch`).
3. Update the Rust types and `crates/picket-protocol/tests/wire.rs`.
4. Regenerate the schemas and commit them:
   ```sh
   cargo run -p picket-protocol --bin gen-schemas
   ```
   `tests/schemas.rs` fails when `spec/schemas/` is out of date or when a message `type` in the spec has no schema.

## Working on the app
```sh
cd apps/picket-app
pnpm tauri dev                     # the real app, talking to your daemon (starts one if needed)
PICKET_DEMO=1 pnpm tauri dev       # the real app with scripted demo data, no daemon
pnpm dev                           # the UI in a browser at http://localhost:1420 with demo data
                                   # add ?view=companion for Companion Pip
```
- `PICKET_BIN=/path/to/picket` tells the app which `picket` to start as the daemon (useful with `target/debug/picket`).
- `PICKET_APP_DEBUG=1` traces tray clicks, focus changes, popover placement and forwarded messages on stderr. `PICKET_LOG=debug` does the same for `picket` itself.
- Use a scratch project for live testing. Point the installer at it with `picket install claude --settings <scratch>/.claude/settings.json` so your own `~/.claude` stays untouched.
- One frontend serves two windows: the popover (`App.svelte`) and the companion (`Companion.svelte`), chosen by window label in `src/routes/+page.svelte`. Appearance settings live on the Rust side (`src-tauri/src/settings.rs`) and reach both windows through the `picket://settings` event.
- Colours, type and motion come only from `design/tokens.css`; Pip comes only from `design/pip/pip.svg`. Follow [spec/ui-guidelines.md](spec/ui-guidelines.md): every state has a text label, Pip is never the only signal, and Reduce Motion and Reduce Transparency always win.

### Screenshots in the docs
They are generated from the browser demo, so anyone can refresh them after a UI change:
```sh
cd apps/picket-app
pnpm dev &                                  # Vite on :1420
node scripts/screenshots.mjs                # writes docs/screenshots/*.png (needs Google Chrome)
```

### Design files
- `design/tokens.json` → `node design/build-tokens.mjs` → `design/tokens.css`
- `design/pip/pip.svg` (all moods and character themes) → `node design/pip/export-states.mjs` and `node design/build-gallery.mjs`
- `design/reference/` holds the original design artifacts (character themes, variants canvas) for reference.

## Agent adapters
New adapter behaviour must be backed by recorded payloads under `tests/fixtures/<agent>/<version>/`, with personal paths scrubbed. Note which agent version you verified against.

## Releases
Maintainers cut releases by pushing a `vX.Y.Z` tag; see [docs/release-checklist.md](docs/release-checklist.md). `./scripts/build-macos-release.sh` builds the same universal `.dmg` and CLI tarball locally (into `dist/`), unsigned unless you set the `APPLE_*` variables it lists. Release builds bundle the `picket` CLI inside the app through `apps/picket-app/src-tauri/tauri.release.conf.json`.

## Pull request checklist
- [ ] The checks above pass (they match CI).
- [ ] New behaviour has tests next to the code or under `tests/`; UI changes have Vitest tests.
- [ ] The principles at the top still hold (never auto-allow, fail open, local only).
- [ ] Docs updated: the user guide for anything users see, the protocol spec and guide for wire changes, and screenshots if the UI changed.
- [ ] No personal paths, tokens or real prompts in fixtures or screenshots.

## Commits and pull requests
- Small, focused commits. Subject in the imperative mood, at most about 72 characters (for example `Add Codex PermissionRequest mapping`), then a blank line and a body explaining why.
- Run `cargo fmt` and keep clippy clean. Add tests next to the code (`#[cfg(test)]`) or under `tests/`.
- Don't add dependencies casually; say why in the PR.
