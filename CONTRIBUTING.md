# Contributing to Picket

Thanks for helping. Picket is Apache-2.0 licensed. By contributing you agree your work is released under that licence.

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
Real-agent end-to-end tests drive an actual `claude` binary. They are opt-in and never run in CI:
```sh
PICKET_E2E_REAL=1 cargo test -p picket-e2e
```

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

## Agent adapters
New adapter behaviour must be backed by recorded payloads under `tests/fixtures/<agent>/<version>/`, with personal paths scrubbed. Note which agent version you verified against.

## Commits and pull requests
- Small, focused commits. Subject in the imperative mood, at most about 72 characters (for example `Add Codex PermissionRequest mapping`), then a blank line and a body explaining why.
- Run `cargo fmt` and keep clippy clean. Add tests next to the code (`#[cfg(test)]`) or under `tests/`.
- Don't add dependencies casually; say why in the PR.
