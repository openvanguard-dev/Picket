# Picket tray app

Menu-bar app (Tauri v2 + Svelte 5 + TypeScript) for answering coding-agent prompts.
UI standard: `spec/ui-guidelines.md`. Wire types: `src/lib/protocol.ts` mirrors `crates/picket-protocol`.

## Run and check

```sh
pnpm install --offline
pnpm dev                       # browser preview on :1420 with scripted mock data
pnpm exec vitest run           # unit and component tests (jsdom)
pnpm exec svelte-check --tsconfig ./tsconfig.json
pnpm build                     # static site in build/ (needed before cargo check)
cargo clippy -p picket-app -- -D warnings
```

## Layout

- `src/lib/store.ts`: pure reducer over protocol messages plus the global mood.
- `src/lib/transport.ts`: `TauriTransport` (commands `snapshot` / `respond`, event `picket://message`) and `MockTransport` (demo data from `src/lib/demo.ts`, used outside Tauri and in tests).
- `src/lib/components/`: popover (`App.svelte`), request cards, sessions list, Pip.
- `src-tauri/src/daemon.rs`: `DaemonClient` trait and `MockDaemonClient`. The real picket-ipc client is a Phase 2 TODO.
- `src-tauri/src/tray.rs`: tray glyph, tooltip and popover toggle. `notify.rs`: native notifications.

## Design sources

`design/tokens.css` and `design/pip/pip.svg` are imported straight from the repo's `design/` folder (no copies); `vite.config.js` allows that folder in `server.fs.allow`.

Tray PNGs in `src-tauri/icons/tray/` are rendered from `design/pip/menubar/*.svg` with macOS `sips` (ImageIO keeps the alpha channel):

```sh
for n in idle attention sleeping; do
  sips -s format png -Z 22 ../../design/pip/menubar/$n.svg --out src-tauri/icons/tray/$n.png
  sips -s format png -Z 44 ../../design/pip/menubar/$n.svg --out src-tauri/icons/tray/$n@2x.png
done
```
