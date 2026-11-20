# Release checklist

What has to be true before Picket is announced publicly, and before each release after that.

## Before the first public release (v0.1.0)

### Needs the maintainers (accounts, money or decisions)
- [ ] **Apple Developer Program** membership (USD 99 a year) for a *Developer ID Application* certificate.
- [ ] **Sign and notarize** `Picket.app` and the `picket` binary. Without this, macOS shows "can't be opened" on downloaded copies. Add the certificate and an App Store Connect API key as GitHub secrets for the release workflow.
- [ ] **Artwork licence:** decide whether Pip is CC BY 4.0 and whether the Picket name and logo are reserved (see `docs/design-plan.md`). Add a `design/LICENSE` that says so.
- [ ] **GitHub repository settings:** turn on private vulnerability reporting (used by `SECURITY.md`), Dependabot alerts and secret scanning; protect `main` (require CI, no force pushes).
- [ ] **Homebrew tap** (`openvanguard-dev/homebrew-tap`) with a formula for `picket` and a cask for `Picket.app`, so people don't need Rust and Node.

### Engineering
- [ ] **Install hooks from the app** (a "Connect Claude Code" button that runs the bundled `picket install claude` flow), so nobody needs a terminal.
- [ ] **Autostart:** an optional login item (launchd agent) for the app and daemon.
- [ ] **Bundle the fonts** (Inter, JetBrains Mono) so the UI looks the same offline. The CSP already blocks remote fonts.
- [ ] **Manual checks still open** on a clean macOS 14 and 15 machine: Pip click never steals terminal focus; *Hide from screen sharing* really hides the windows; the chirp plays; a downloaded, signed build opens without warnings.
- [ ] **Codex adapter:** verify against a real Codex CLI, or label it experimental in the README.
- [ ] **Docs:** replace "build from source" in the user guide with the download and Homebrew steps; add a CHANGELOG.

### Done
- [x] Security review (November 2026): exact-input approval in Pip's bubble, same-user peer checks on the socket, strict CSP, unused opener plugin removed, private temp file in the installer.
- [x] `SECURITY.md`, Dependabot, and a dependency audit job in CI.
- [x] Release workflow (`.github/workflows/release.yml`, using `scripts/build-macos-release.sh`): on a `v*` tag it builds a universal (Apple Silicon + Intel) `.dmg` and a `picket` tarball with `SHA256SUMS`, and drafts a GitHub release. It signs and notarizes once the `APPLE_*` secrets are added (listed at the top of the workflow); until then the build is unsigned and the release notes say so.
- [x] The `picket` CLI ships inside the app (`Picket.app/Contents/MacOS/picket`), and the app prefers it, so app and daemon versions always match.
- [x] Apache-2.0 licence, CONTRIBUTING, user guide, protocol guide.

## Every release
1. CI is green on `main`, including the dependency audit.
2. Bump the version in `Cargo.toml` (workspace), `apps/picket-app/package.json` and `tauri.conf.json`. If the protocol changed, follow CONTRIBUTING → Changing the protocol.
3. Update CHANGELOG.
4. Run the real-agent tests locally (`PICKET_E2E_REAL=1`) and the 3-terminal manual run from `docs/e2e-results.md`.
5. Tag `vX.Y.Z` and push the tag. The release workflow drafts a GitHub release. Download the `.dmg` on a clean Mac and check `spctl -a -vv /Applications/Picket.app` says *accepted, source=Notarized Developer ID*, then publish the draft.
   To try the build locally first: `./scripts/build-macos-release.sh` (files land in `dist/`).
6. Update the Homebrew formula and cask.
