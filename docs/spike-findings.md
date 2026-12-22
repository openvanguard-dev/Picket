# Hook spike findings: Claude Code 2.1.328

Date: 2026-11-19. Method: a scratch project with project-level `.claude/settings.json` hooks that log every payload, driven headless (`claude -p`) and interactively (inside `tmux`). Model: Haiku 5.5. The user's global settings were not modified. Payloads are saved in `tests/fixtures/claude/2.1.328/`, with paths scrubbed.

## Confirmed behaviour
| # | Question | Result | Evidence |
|---|---|---|---|
| 1 | Can a `PermissionRequest` hook **allow** a tool? | **Yes.** Output `{"hookSpecificOutput":{"hookEventName":"PermissionRequest","decision":{"behavior":"allow"}}}`. Claude shows "Allowed by PermissionRequest hook". | `perm.txt` created; `expected-output/permission-allow.json` |
| 2 | Can it **deny** with a message? | **Yes.** `behavior: "deny"` plus `message`. Claude receives the message as the tool result. | `deny.txt` not created; Claude reported "Denied from Picket spike" |
| 3 | Can a `PreToolUse` hook **answer AskUserQuestion**? | **Yes, in interactive sessions.** Return `permissionDecision: "allow"` and `updatedInput` = original `questions` plus an `answers` map (question text → label). Claude shows "Answered Claude's questions: → blue". | `color.txt` = `blue`; `expected-output/askuserquestion-answer.json` |
| 4 | Is AskUserQuestion available in headless `claude -p`? | **No.** Claude reports the tool is unavailable. | Run 2 |
| 5 | Does the terminal dialog wait for the `PermissionRequest` hook? | **No. They run in parallel.** The dialog shows at once while the hook is pending. If the hook later returns a decision, the dialog closes by itself. | Run 7: dialog at 6s, auto-approved at 13s |
| 6 | If the user answers in the terminal, is the pending hook killed? | **Only for No/Esc.** On **Yes** the hook keeps running and its late output is ignored. On **No** or **Esc** Claude Code kills it (confirmed in docs/e2e-results.md, tests 4a/4b). | Run 8: hook PID alive after a terminal Yes; post-sleep marker written |
| 7 | Hook timeout | Per-hook `timeout` (seconds) is respected. Run 6 used a 5s limit; the terminal dialog stayed usable. | Run 6 |
| 9 | Does a slow AskUserQuestion `PreToolUse` hook block the terminal? | **Yes.** While the hook waits, the terminal only shows "running PreToolUse hook"; the question appears after the hook returns. | Run 9b: 20s hook, no dialog until it finished |
| 10 | Which hooks fire when the user answers **No** in the terminal? | **None** (no PostToolUse, PostToolUseFailure, PermissionDenied or Stop). The turn is interrupted. **But the transcript** (`transcript_path`) immediately gets a `tool_result` with the matching `tool_use_id` and `is_error: true` ("The user doesn't want to proceed…"). | Run 10 |
| 8 | When does `PermissionRequest` fire? | Only when a real permission prompt would appear. Not in `auto` mode, and not for tools already allowed (for example `Bash(*)` in user settings). | Runs 1–4 |

## Payload facts (2.1.328)
- Common fields: `session_id`, `transcript_path`, `cwd`, `prompt_id`, `permission_mode`, `effort`, `hook_event_name`.
- `PermissionRequest`: `tool_name` and `tool_input`. There is **no `tool_use_id`**.
- `PreToolUse` and `PostToolUse` carry `tool_use_id`. `PostToolUse` also carries `tool_response`; for AskUserQuestion that includes the `answers`.
- `Stop` carries `last_assistant_message`, `stop_hook_active`, `background_tasks` and `session_crons`.
- `Notification` did **not** fire in these runs (tmux had no focus events). It is not yet verified; a manual capture is pending.

## Design consequences for Picket
1. **"Answer anywhere" is native for permissions.** Picket needs no fallback delay: the terminal prompt is always live, and Picket's answer just closes it.
2. **Detecting "answered in the terminal" (F8) cannot rely on the hook exiting, and parallel tool calls rule out "any newer event".** Rules (see `spec/protocol.md` §5):
   - a permission resolves on its own tool call's `PostToolUse` (`tool_use_id`) or on a transcript `tool_result` with that id; this catches both a terminal Yes and No;
   - only turn-level events (`UserPromptSubmit`, `Stop`, `SessionEnd`) clear everything.
2b. **Questions block the terminal.** Use a short timeout (120s), and defer immediately when no UI is connected.
3. **Matching a permission to its tool call:** `PermissionRequest` has no `tool_use_id`, so match by `session_id` plus `tool_name` plus `tool_input`, taking the most recent `PreToolUse` with the same tool and input.
4. **AskUserQuestion** answering works only in interactive sessions. Real-agent automated tests must drive `claude` through `tmux` (`picket-e2e` real mode), not `claude -p`.
5. **Users in `auto` mode, or with broad allow rules, will rarely see permission requests.** The README should explain this, and `picket doctor` should report the active permission mode.
6. **Hook timeout for blocking events:** set `timeout` to about 600s in the installer. Because the dialog is live anyway, a long hook timeout has no UX cost.

## Addendum: subagents and token usage (2.1.353, 2026-12-20)
Captured with `claude -p` and hooks that dump stdin; fixtures in `tests/fixtures/claude/2.1.353/`.
- `SubagentStart` carries `agent_id` and `agent_type`. `SubagentStop` adds `agent_transcript_path`, `last_assistant_message` and `background_tasks`.
- Tool hooks fired inside a subagent (`PreToolUse`, `PostToolUse`) carry the subagent's `agent_id` and `agent_type`. The subagent's own `SubagentHandback` `PostToolUse` arrives **after** `SubagentStop`.
- A background subagent (`run_in_background: true`) is still running when the parent's `Stop` fires. That `Stop` lists it in `background_tasks` (`{id, type: "subagent", status: "running", agent_type}`); its `SubagentStop` comes later, followed by another `Stop` with an empty list.
- Token usage is not in any hook payload. Each assistant line in the transcript has `message.usage` (`input_tokens`, `output_tokens`, `cache_read_input_tokens`, `cache_creation_input_tokens`, `output_tokens_details.thinking_tokens`, the last part of `output_tokens`). One response is written as several lines that share `message.id` and repeat the same usage, so count it once per id.
- Subagents write their own transcripts at `<session transcript without .jsonl>/subagents/agent-<id>.jsonl` (plus an `agent-<id>.meta.json`). Even a trivial subagent's transcript is several hundred KB, so read it incrementally.
- The parent's `Agent` `PostToolUse` has `totalTokens` and `usage`, but they describe the subagent's last request only, not a running total. Don't use them for totals.
- The final assistant line can land after `Stop` fires; a re-read about 2 s later catches it.
- `usage.iterations` lists each model call of a response (`type: "message"`, or `"advisor_message"` with its `model`). The top-level numbers equal the sum of the `message` iterations only (checked on about 6,100 recorded responses), so advisor tokens are only in `iterations`. Picket sums every iteration. Iterations carry no thinking breakdown.

