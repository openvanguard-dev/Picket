# Picket user guide

Picket lets you answer your coding agents from your desktop instead of hunting for the right terminal. When Claude Code asks for permission, asks a question or finishes a task, Picket shows it in one place across all your sessions. You answer there, and the answer goes straight back into the running session.

Picket has two looks:
- **Classic:** a calm popover under a meerkat icon in your menu bar.
- **Companion:** Pip the meerkat lives in a corner of your desktop and pops up with a speech bubble when an agent needs you.

| Classic popover | Companion Pip |
|---|---|
| ![The Picket popover with a question card and a permission card](screenshots/popover.png) | ![Pip on the desktop with a speech bubble asking to run npm test](screenshots/companion-permission.png) |

> **Status:** Picket v0.1 is in development and works on macOS with Claude Code (verified on Claude Code 2.1.328; subagents and token usage on 2.1.353). There is no download yet, so you build it from source (about 10 minutes). Codex support is planned.

Contents:
1. [What you need](#1-what-you-need)
2. [Install Picket](#2-install-picket)
3. [Set up Pip on your desktop](#3-set-up-pip-on-your-desktop)
4. [Connect your Claude Code terminals](#4-connect-your-claude-code-terminals)
5. [Answer prompts](#5-answer-prompts)
6. [Settings](#6-settings)
7. [Troubleshooting](#7-troubleshooting)
8. [Uninstall](#8-uninstall)
9. [Privacy](#9-privacy)

## 1. What you need
- A Mac running macOS 13 or later. Picket is tested on macOS 15.
- [Claude Code](https://code.claude.com/docs) installed and working in your terminal.
- These build tools (one-time setup):
  ```sh
  xcode-select --install            # Apple's command-line tools, if you don't have them
  brew install rustup node pnpm     # Rust installer, Node.js 24+, pnpm
  rustup default stable
  export PATH="/opt/homebrew/opt/rustup/bin:$HOME/.cargo/bin:$PATH"
  ```
  To make that `PATH` line permanent, add it to `~/.zshrc`.

## 2. Install Picket
Picket has two parts: the `picket` command (it talks to Claude Code) and the **Picket app** (the menu-bar icon and Pip).

```sh
git clone https://github.com/openvanguard-dev/Picket.git
cd Picket

# 1. The picket command, installed to ~/.cargo/bin
cargo install --path crates/picket --locked
picket --version                     # picket 0.1.0

# 2. The Picket app
cd apps/picket-app
pnpm install
pnpm tauri build --bundles app
cp -R ../../target/release/bundle/macos/Picket.app /Applications/
```

The app isn't signed yet. Because you built it yourself, macOS opens it normally. If you copy it to another Mac, that Mac may refuse to open it; right-click it and choose **Open** once.

## 3. Set up Pip on your desktop
1. **Open Picket** from Applications. A **meerkat icon** appears in your menu bar. There's no Dock icon; Picket lives in the menu bar.
   - Picket starts its background helper (`picket daemon`) for you. It keeps running after you quit the app, so your agents stay connected.
   - When macOS asks, **allow notifications**.
   - If you can't see the icon, your menu bar may be full. Hold **⌘** and drag other icons aside, or quit a few menu-bar apps.
2. **Click the meerkat icon** to open the popover. With nothing connected yet, Pip is asleep and says **No sessions**.
3. **Click the shirt icon** at the top right of the popover to open **Appearance**.
4. Under **Style**, choose **Companion**. Pip appears in the **bottom-right corner** of your main display.
5. Pick a **character**, then its **outfit** (the meerkat) or **theme** (the anime characters), and click **Done**.

![The Appearance panel with Style, Character, Background, Companion and Privacy settings](screenshots/appearance.png)

You can move Pip any time: drag him toward another corner and he snaps into place. To go back to the menu bar only, choose **Classic**, or right-click Pip and choose **Switch to Classic**.

## 4. Connect your Claude Code terminals
Picket connects to Claude Code through Claude's **hooks**: small commands Claude runs at moments like "about to ask permission" or "turn finished". Picket installs them for you.

1. **Install the hooks** (once per Mac):
   ```sh
   picket install claude
   ```
   - Picket shows exactly what it will add to `~/.claude/settings.json` and asks **Apply? [y/N]**.
   - It saves a backup first (`settings.json.picket-backup-<time>`) and only adds its own entries. Your other settings and hooks are left as they are.
   - Add `--dry-run` to preview without writing anything.
2. **Start or restart your Claude sessions.**
   - New `claude` sessions use Picket straight away.
   - Claude Code reads hooks when a session starts, so **restart sessions that were already running**: exit with `/exit` and run `claude` again, or resume with `claude --continue`.
   - If a running session warns that hooks changed, you can review and accept them with `/hooks` instead of restarting.
3. **Check the connection.** In the popover, each running session appears under **Sessions**, grouped by agent, with its project folder and terminal app. From a terminal:
   ```sh
   picket ctl list      # sessions and waiting requests
   picket doctor        # checks hooks, settings and the helper
   ```
   A healthy `picket doctor` looks like this:
   ```
   picket binary: /Users/you/.cargo/bin/picket
   claude settings: /Users/you/.claude/settings.json
   claude hooks: installed (10 entries)
   socket: /Users/you/.picket/picket.sock
   socket mode: 600 (ok)
   daemon: reachable (2 sessions, 0 pending)
   ```

Picket works with any number of terminals at once (iTerm2, Terminal, Warp, VS Code, tmux…). Every session shows up separately, and each answer goes back to the right one.

### Is it connected? A quick checklist
Picket only sees a session when all three of these are true. If a running agent doesn't appear, check them in order:
1. **The hooks are installed.** `picket doctor` says `claude hooks: installed (10 entries)`. If it says *not installed* or *partially installed*, run `picket install claude`.
2. **The helper is running.** `picket doctor` says `daemon: reachable`. If not, open the Picket app (it starts the helper) or run `picket daemon`.
3. **The session has loaded the hooks.** Recent Claude Code versions pick up new hooks in open sessions (some ask you to accept them with `/hooks`); older sessions may not report until restarted (`/exit`, then `claude --continue`). A session counts its tokens from its start either way.

### What the hooks do
`picket install claude` adds one entry per Claude Code hook. Each runs `picket hook claude <event>`, which passes the event to the helper and, for prompts, waits for your answer. If the helper isn't running, the hook exits at once and Claude behaves as if Picket weren't there.

| Claude hook | What Picket uses it for | Timeout |
|---|---|---|
| `SessionStart`, `SessionEnd` | Adds and removes the session in the list | 10 s |
| `UserPromptSubmit` | Marks the session as working; clears answered prompts | 10 s |
| `Stop` | "Task finished", plus which background subagents are still running | 10 s |
| `Notification` | Agent notifications | 10 s |
| `PreToolUse` (`*`) | Tool activity, and Claude's multiple-choice questions | 130 s |
| `PostToolUse` (`*`) | Clears a permission card once the tool ran (answered in the terminal) | 10 s |
| `PermissionRequest` (`*`) | Permission cards | 610 s |
| `SubagentStart`, `SubagentStop` | Counts running subagents for the usage badge | 10 s |

The long timeouts are upper bounds for prompts waiting on you; other events return in milliseconds. Token usage needs no hook of its own: the helper reads the counts from Claude Code's session transcripts when a hook fires.

### Updating Picket
After pulling a newer version, update both parts, then refresh the hooks:
```sh
cargo install --path crates/picket --locked       # the picket command
(cd apps/picket-app && pnpm install && pnpm tauri build --bundles app)
cp -R target/release/bundle/macos/Picket.app /Applications/
pkill -f "picket daemon"                          # the app starts the new helper
picket install claude                             # adds hooks new versions need; asks first
```
Re-running `picket install claude` is safe: it only adds what is missing and never duplicates entries. Restart your Claude sessions afterwards. If `picket doctor` lists hooks as *missing* (for example `SubagentStart` after upgrading to a version with the usage badge), this is the fix.

> **Do you use auto mode?** If Claude Code runs in `auto` permission mode, or your settings pre-approve tools (for example `Bash(*)`), Claude rarely asks for permission, so you'll mostly see questions and "task finished" updates. `picket doctor` warns you about this. It's your choice; Picket never changes those settings.

## 5. Answer prompts

### In the popover (Classic and Companion)
Each request is a card, oldest first:
- **Needs your OK:** an agent wants to run a command or edit a file. The card shows the exact command. Choose **Allow**, **Deny** (optionally say why) or **Answer in terminal**.
- **Has a question:** pick an option, or type your own under **Other**, then **Send answer**.
- **Plan ready:** read the plan, then **Approve** or **Reject**.

Keyboard shortcuts while the popover is open:

| Key | Action |
|---|---|
| `j` / `k` or ↓ / ↑ | Move between cards |
| `a` | Allow |
| `d` | Deny |
| `t` | Answer in terminal |
| Enter | Send a question's answer |

![The popover in dark mode](screenshots/popover-dark.png)

### With Companion Pip
When an agent needs you, Pip raises his lantern and a speech bubble appears:

| Permission | Question | Click Pip |
|---|---|---|
| ![Pip asking to run a command](screenshots/companion-permission.png) | ![Pip asking which database to use, with option buttons](screenshots/companion-question.png) | ![Pip giving a status round-up of three sessions](screenshots/companion-poke.png) |

- For a shell command, **Let it run**, **Not this time** or **Answer in terminal** answers it. For anything else, like a file edit or an MCP tool, Pip can't show the whole input in a bubble, so you get **Review it**, which opens the full request in the popover.
- Tap an option to answer a simple question. Questions with several parts or multiple choices open in the popover.
- **+1 waiting** on Pip means more requests are queued; they show one at a time.
- **Click** Pip for a round-up of your sessions. **Double-click** opens the popover. **Right-click** gives **Hide Pip for 1 hour**, **Switch to Classic** and **Appearance…**.
- When a task finishes, Pip cheers. With **Pip talks: Chatty**, he also says which project finished.
- **Usage badge.** Under Pip, a small label such as **2 agents · 18.4k out** shows how many subagents are running and how many output tokens your sessions have used, added up over all live sessions. Click Pip to see each session broken down: input, output (with thinking), cache read and cache write, always listed separately. The popover's session list shows the same breakdown. It is for information only: Picket never limits or stops anything based on these numbers, and it shows no cost. Token counts appear for agents that report them (Claude Code today). For other agents you see subagents only. If you connected Claude Code before this feature existed, run `picket install claude` again to add the subagent hooks; `picket doctor` tells you if they are missing.

### Your terminal still works
- **Permission prompts** stay live in the terminal too. Answer wherever is closer; the first answer wins, and the other side clears itself.
- **Questions** are different. Claude Code can show a question in only one place at a time, so Picket holds it for **up to 30 seconds**, then hands it back to your terminal. **Answer in terminal** hands it back at once. If no Picket window is open, questions go straight to the terminal.
- If Picket isn't running at all, Claude Code behaves exactly as if Picket weren't installed.

## 6. Settings
Open **Appearance** with the shirt icon in the popover, or right-click Pip. Changes apply at once to every Picket window.

| Setting | Options | What it does |
|---|---|---|
| Style | Classic, Companion | Menu bar only, or also Pip on your desktop |
| Character | Meerkat, Pip ♀, Pip ♂, Vanguard ♂, Vanguard ♀, Action ♂, Action ♀ | Who Pip is, everywhere. Labels and status colours never change. |
| Outfit | Night Watch, Scout, Night Owl, Tinkerer, Frost, Vanguard | The meerkat's outfit. Shown when the character is the meerkat. |
| Theme | Night Watch, Frost, Ranger | The anime characters' colours. Shown when the character is an anime character. |
| Opacity | 60–100% | How see-through the popover and speech bubbles are. Text and buttons stay solid. |
| Frosted glass | On/off | Blurs what's behind the popover. Speech bubbles use the opacity only. |
| Animation | Lively, Calm, Still | Hops and confetti, gentle breathing only, or no motion |
| Pip talks | Only when needed, Chatty | Chatty also announces finished tasks |
| Size | S, M, L | Pip's size on the desktop |
| Home corner | Four corners | Where Pip lives. Dragging him also sets this. |
| Hide from screen sharing | On (default), off | Keeps Picket's windows out of screen sharing and screenshots |
| Sounds | Off (default), on | A soft chirp when an agent needs you |
| Usage | Both (default), Tokens, Subagents, Off | What Pip's usage badge and the session breakdowns show (below) |

macOS settings win: with **Reduce Motion** on, Pip holds still; with **Reduce Transparency** on, backgrounds stay solid. See all six themes in [character-themes.png](screenshots/character-themes.png).

### Usage: subagents and tokens
Usage is read-only. Picket counts, and shows you what it counted; it never limits, pauses or stops an agent, and it doesn't show a cost.

| Choice | Pip's badge | Session breakdown (poke Pip, or the popover's Sessions list) |
|---|---|---|
| Both | `2 agents · 18.4k out` | Subagents, then every token kind |
| Tokens | `18.4k out` | Every token kind |
| Subagents | `2 agents` | Subagents only |
| Off | Hidden | Hidden |

- **agents** is the number of subagents running now, across all live sessions. Background subagents still count after their parent's turn ends, until they finish.
- **out** is output tokens, added up over all live sessions. The badge hides when there is nothing to show.
- The breakdown lists each kind separately and never adds them together: **in** (uncached input), **out** (output; the part spent thinking is in brackets), **cache read** and **cache write**. Calls Claude Code makes to other models for a response, such as an advisor, are included.
- Counts cover each session and all its subagents, from the moment the session started (even if Picket started later). A session leaves the totals when it ends.
- Tokens appear for agents whose usage Picket can read: Claude Code today. Codex sessions show nothing yet.

### The settings file
Settings are saved in `~/.picket/app-settings.json` (readable only by you). You normally don't need to touch it, but you can edit it while Picket is quit. Missing or unknown values fall back to the default, one field at a time.

| Key | Values (default first) |
|---|---|
| `style` | `classic`, `companion` |
| `character` | `meerkat`, `pip-f`, `pip-m`, `vanguard-m`, `vanguard-f`, `action-m`, `action-f` |
| `skin` | `nightwatch`, `scout`, `nightowl`, `tinkerer`, `frost`, `vanguard` |
| `theme` | `nightwatch`, `frost`, `ranger` |
| `animation` | `lively`, `calm`, `still` |
| `talk` | `quiet`, `chatty` |
| `size` | `m`, `s`, `l` |
| `corner` | `bottom-right`, `bottom-left`, `top-right`, `top-left` |
| `opacity` | `85` (60–100) |
| `frosted` | `true`, `false` |
| `hideFromCapture` | `true`, `false` |
| `sounds` | `false`, `true` |
| `usage` | `both`, `tokens`, `agents`, `off` |

### Helper and command-line options
| Option | What it does |
|---|---|
| `picket daemon --question-wait <seconds>` | How long Picket holds a Claude question before handing it back to the terminal. Default `30`; `0` always uses the terminal. |
| `PICKET_HOME` | Where Picket keeps its socket, settings and logs. Default `~/.picket`. Keep it short: macOS limits the socket path to 103 bytes. |
| `PICKET_SOCKET` | Use this socket path instead of `$PICKET_HOME/picket.sock`. Every `--socket <path>` flag does the same for one command. |
| `PICKET_BIN` | The `picket` binary the app starts as its helper. Default: the one bundled in the app, then `picket` on your `PATH`, then `~/.cargo/bin/picket`. |
| `PICKET_LOG=debug` | JSON logs from the helper and hooks to stderr. |
| `PICKET_APP_DEBUG=1` | Debug logs from the app. |

If you set `PICKET_HOME` or `PICKET_SOCKET`, set it the same way for the app, the helper and your Claude sessions, or the hooks will talk to a different helper than the one the app shows.

## 7. Troubleshooting

| Problem | What to do |
|---|---|
| No meerkat in the menu bar | Your menu bar may be full or hidden behind the notch. Hold ⌘ and drag icons aside, or quit other menu-bar apps. Check Picket is running in Activity Monitor. |
| The popover says **Picket is offline** | The background helper isn't running. Quit and reopen Picket, or run `picket daemon` in a terminal. `picket doctor` shows what's wrong. |
| Sessions don't appear, or agents are running but Picket shows nothing | Go through the checklist in section 4: hooks installed, helper reachable, session has loaded the hooks. If a session opened before `picket install claude` still doesn't appear, restart it. |
| No usage badge, or subagents never counted | Check **Usage** isn't **Off**. If `picket doctor` lists `SubagentStart` or `SubagentStop` as missing, run `picket install claude` and restart the sessions. Tokens only show for Claude Code. |
| The app shows different sessions from `picket ctl list` | They are talking to different helpers. Check `PICKET_HOME` and `PICKET_SOCKET` are the same everywhere (section 6). |
| Sessions appear but no permission cards | You're probably in auto mode or have broad allow rules (see the note in section 4). |
| Questions block my terminal for a while | That's the up-to-30-second hand-over (section 5). Click **Answer in terminal**, or start the helper with `picket daemon --question-wait 0` to always answer questions in the terminal. |
| Pip doesn't appear in Companion | Make sure **Style** is **Companion**. If you chose **Hide Pip for 1 hour**, he comes back after that hour, or switch Style to Classic and back to Companion. |
| No notifications | System Settings → Notifications → Picket → Allow notifications. In Companion mode, Pip's bubble replaces the notification while he's on screen. |
| "Socket path … is too long" | Your custom `PICKET_HOME` is too long for macOS. Use the default `~/.picket` or a shorter path. |

Debug log: start the app from a terminal with `PICKET_APP_DEBUG=1 /Applications/Picket.app/Contents/MacOS/picket-app`, or the helper with `PICKET_LOG=debug picket daemon`.

## 8. Uninstall
```sh
picket uninstall claude           # removes only Picket's hooks from ~/.claude/settings.json
pkill -f "picket daemon"          # stop the background helper
rm -rf /Applications/Picket.app ~/.picket
cargo uninstall picket
```
Quit Picket from its menu first, or with `pkill -f picket-app`.

## 9. Privacy
Everything stays on your Mac.
- Picket talks to Claude Code through a private socket (`~/.picket/picket.sock`) that only your user can open.
- There's no network listener, no cloud service and no telemetry.
- Prompts and commands are kept in memory, and only while they're waiting.
- For the usage badge, the daemon reads Claude Code's session transcripts on your Mac and keeps only the token counts.
- Settings live in `~/.picket/app-settings.json`, readable only by you.
- Picket never approves anything on its own: only your click does.
