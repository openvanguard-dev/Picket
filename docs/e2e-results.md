# Real-agent end-to-end results

Date: 2026-11-19. Stack: `picket` (debug build at merge `f543abb`) + Claude Code 2.1.328 (Haiku 5.5), interactive sessions in `tmux`. `picket ctl watch --as-ui` stood in for the tray UI and `picket ctl answer` for its buttons. Hooks were written by `picket install claude --settings <scratch>/.claude/settings.json`, with project `permissions.ask: ["Bash(python3:*)"]` so prompts appear. No user config was touched.

| # | Scenario | Expected | Result |
|---|---|---|---|
| 1 | Claude asks to run a Bash command, Picket allows | Card appears while the terminal dialog is also live; command runs | ✅ file written; terminal dialog closed itself |
| 2 | Picket denies with a message | Command not run; Claude sees the message | ✅ no file; Claude reported "Blocked from Picket e2e" |
| 3 | AskUserQuestion answered from Picket | Claude receives the choice | ✅ "Which fruit? → mango" |
| 4a | User presses **Esc** in the terminal | Card removed | ✅ hook killed by Claude Code → `cancelled` (disconnect rule) |
| 4b | User picks **No** in the terminal | Card removed | ✅ hook killed by Claude Code → `cancelled` (disconnect rule) |
| 4c | User picks **Yes** in the terminal | Card removed, waiting hook released | ✅ `cancelled / resolved-elsewhere` via the matching PostToolUse; hook exited |
| 5 | Turn finished | UI receives `turn-done` | ✅ 4 turn-done events for 4 turns |
| 6 | Two terminals pending at once, answered in reverse order | Each session gets its own answer | ✅ `t1.txt` = from-terminal-1, `t2.txt` = from-terminal-2 |

## Findings from this run
- **Correction to spike finding 6:** Claude Code keeps a pending `PermissionRequest` hook alive only when the user answers **Yes** in the terminal. **No** and **Esc** kill it, and Picket's disconnect rule clears the card. Yes is cleared by exact `toolUseId` matching. The transcript watcher remains a safety net.
- **Socket path length:** macOS limits Unix socket paths to about 104 bytes. A long `PICKET_HOME` makes the daemon and hooks fail (the hooks fail open). The default `~/.picket/picket.sock` is fine. TODO: `picket daemon` and `picket doctor` should explain this clearly, and the README should mention it.
