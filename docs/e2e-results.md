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
- **Socket path length:** macOS limits Unix socket paths to about 104 bytes. A long `PICKET_HOME` makes the daemon and hooks fail (the hooks fail open). The default `~/.picket/picket.sock` is fine. Fixed: `picket-ipc` now reports a readable error naming the limit and the fix, and the README mentions it.

## Live run with the tray app (2026-11-19)
Real `picket-app` (`pnpm tauri dev`) + real daemon (started by the app) + Claude Code 2.1.328 in the scratch project; a person clicked the popover.

| # | Scenario | Result |
|---|---|---|
| L1 | App starts the daemon when none runs | ✅ `picket daemon` started, socket 0600 |
| L2 | Notification for a waiting permission | ✅ macOS notification shown (after the user allowed notifications) |
| L3 | Popover card → **Allow** | ✅ `decision="allow"`; Claude: "Allowed by PermissionRequest hook"; file written |
| L4 | Question card → answer within 30 s | ✅ answered after 27 s; Claude: "Which colour should Pip wear? → Navy" |

Bugs found and fixed during the run:
- **Popover opened on the wrong display.** With a 2× built-in display and a 1× external one, the positioner placed the popover using the wrong display's scale. The fix: `tray::popover_origin` places it in points on the clicked display (unit-tested with mixed scales).
- **`~/.picket` was created 755 by the app's launcher.** It is now created 0700 (tested).
- **No daemon autostart.** The tray app now starts `picket daemon` (fixed earlier in this phase).
- **Test-harness note:** text typed into a Claude session while its permission dialog is still showing answers the dialog. That made one run look like "no card arrived". Always clear the dialog first.

Debugging aid: run the app with `PICKET_APP_DEBUG=1` to trace tray clicks, focus changes, popover placement and forwarded messages on stderr.
