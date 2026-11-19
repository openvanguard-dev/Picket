# Prior art: desktop and remote UIs for coding-agent sessions

Research date: 2026-11-19. Star counts and status come from project READMEs at that time; activity marked "from memory" was not re-verified.

## Summary
- **Coucou** ([louis-cfm/coucou](https://github.com/louis-cfm/coucou), MIT, ~7.3k stars, v0.6.0 released 2026-11-12) already ships most of the feature set:
  - Uses agent hooks to send events over a Unix socket, and attaches to sessions that are already running.
  - Answers Claude permissions, AskUserQuestion and plan approval, and Codex permissions.
  - Supports about 10 agents: native Swift on macOS, Tauri on Windows and Linux, plus mobile apps.
  - Phone sync goes through iCloud and a Cloudflare Worker.
- Most well-known tools (Happy, opcode, Vibe Kanban, Claude Squad, Crystal, Conductor) **launch the agent themselves**, so they cannot attach to a terminal session the user already started.
- Anthropic **Remote Control** attaches to a running session from web or mobile through Anthropic's cloud. It works with Claude only and has open reliability reports ([example](https://claudeissues.com/issue/61177-remotecontrol-permission-approval-from-mobile-app-hangs-session-indefinitely)).

## Comparison
| Project | License | Connects via | Attach to existing session | Answer from UI | Multi-agent | Platform |
|---|---|---|---|---|---|---|
| [Coucou](https://github.com/louis-cfm/coucou) | MIT | hooks → Unix socket / named pipe | Yes | Claude: permission, question, plan. Codex: permission | ~10 agents | macOS notch, Windows/Linux (Tauri), mobile |
| [Notch Island](https://github.com/MANISH007700/notch-island) | MIT | Swift hook binary → socket; converts to Claude format | Yes | Claude: permission + question. Codex: permission | 6 (others view-only) | macOS; local-only |
| [Vibe Notch](https://github.com/farouqaldori/vibe-notch) | Apache-2.0 | hooks → Unix socket | Yes | Approve/deny | Claude | macOS notch; Mixpanel analytics |
| [nudged](https://github.com/donePM/nudged) | MIT | hooks + statusline | Yes | Permission + question | Claude | macOS tray (Go/Wails) |
| [needs-you](https://github.com/auto-mo/needs-you) | MIT | PermissionRequest hook ↔ answer files, 5-min timeout | Yes | Permission, question, plan | Claude | macOS |
| [Hook Me Up](https://github.com/robertodf99/hook-me-up) | MIT | hooks → socket; falls back to terminal | Yes | Permission, question, plan via notifications | Claude | macOS |
| [Happy](https://github.com/slopus/happy) | MIT | launches agent (`happy claude`); encrypted cloud relay | No | — | Claude, Codex, others | Mobile, web, desktop |
| [Omnara](https://github.com/omnara-ai/omnara) | Apache-2.0 | its own agent loop + daemon | No | Its own agent only | Own agent | Web, Slack, Discord |
| [AgentAPI](https://github.com/coder/agentapi) | MIT | reads and types into the terminal emulator (deprecated) | Only sessions it started | Indirect | 11 | HTTP API |
| [opcode](https://github.com/winfunc/opcode) | AGPL-3.0 | GUI over the CLI | Resume only | — | Claude | Desktop (Tauri) |
| [Claude Code UI](https://github.com/siteboon/claudecodeui) | AGPL-3.0 | reads `~/.claude`, built-in terminal | History only | Tool on/off toggles | Claude, Cursor, Codex | Web/PWA |
| [Vibe Kanban](https://github.com/BloopAI/vibe-kanban) | Apache-2.0 | launches agents in workspaces (sunsetting) | No | Diff review | 10+ | Local web |
| [Claude Squad](https://github.com/smtg-ai/claude-squad) | AGPL-3.0 | tmux + worktrees | No | Auto-yes only | 4 | Terminal UI |
| Remote Control (Anthropic) | Proprietary | Anthropic cloud | Yes | Yes, plus chat | Claude | Web, mobile |

Notify-only tools also exist (Hawky, claudecodenotify, CCNotify and others).

## Agent hook capabilities
- **Claude Code:** Stop, Notification, PermissionRequest (blocking, returns allow/deny), and PreToolUse on AskUserQuestion (returns `updatedInput.answers`). Docs: https://code.claude.com/docs/en/hooks
- **Codex CLI:** hooks are stable since v0.124 and include a blocking PermissionRequest, configured in `~/.codex/hooks.json` or `config.toml`. New hooks must be trusted via `/hooks`. Docs: https://developers.openai.com/codex/hooks.md
- **Gemini CLI, Cursor, Copilot CLI:** no hook that can safely block for an answer (per Notch Island), so they are view-only today.

## Gaps Picket targets
1. **An open, versioned protocol** with per-agent adapters and conformance tests, reusable by any UI. Every project currently invents its own format.
2. **Strictly local and auditable:** no cloud relay, no analytics.
3. **Answering on "weak" agents** (Gemini, Cursor, Copilot), which is unsolved everywhere.
4. **A plain menu-bar/tray UI** (no notch needed) with a keyboard-driven queue across many terminals.
5. **Reliability details:** fail-open timeouts, and removing the card when the user answers in the terminal first.
