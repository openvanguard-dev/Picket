# Picket UI guidelines: "Night Watch" theme and Pip

Status: draft 0.1. This is the Picket UI standard. Any Picket-compatible UI (the Picket tray app, an editor panel, a web dashboard, a third-party client) can adopt it so that the same state looks, reads and behaves the same everywhere.

Picket sits quietly until it needs you. The tone is calm, focused and friendly. It never nags.

Source files:

| File | What it is |
|---|---|
| `design/tokens.json` | Single source of design tokens (colour, type, spacing, radius, elevation, motion) in light and dark. |
| `design/tokens.css` | Generated CSS custom properties. Regenerate with `node design/build-tokens.mjs`. Do not edit by hand. |
| `design/pip/pip.svg` | Pip, one layered SVG. Set `data-mood` on the root `<svg>`. |
| `design/pip/states/<state>.svg` | Static per-state exports. Regenerate with `node design/pip/export-states.mjs`. |
| `design/pip/menubar/*.svg` | Monochrome macOS menu-bar template glyphs. |
| `design/gallery.html` | Preview of every state, the palette, type and glyphs. |

## 1. States

The state ids are frozen. Use exactly these strings in code, in `data-mood` and in any protocol message:

`idle`, `working`, `needs-permission`, `asking`, `plan-review`, `done`, `denied`, `timeout`, `error`, `offline`, `no-sessions`.

Three of them need the user: `needs-permission`, `asking` and `plan-review`. Only these use the lantern (amber) accent, and only these may raise an attention notification. Every other state is informational. One exception: a finished turn (`done`) raises a quiet notification ("Claude finished in api-service") when the popover is not open, because telling the user that a task completed is a core job of Picket.

### 1.1 State table

Each row is required. A compatible UI must show the text label and the icon with every state. The face alone is never the signal (see section 4).

| State | Pip mood (`data-mood`) | Required text label | Icon | Colour role | Copy example |
|---|---|---|---|---|---|
| `idle` | Relaxed, upright, eyes open. Slow blink. | Watching | eye | `fog` / `text.secondary` | "Claude is idle in api-service. Nothing needs you." |
| `working` | Focused, eyes to the side, small head turn, "..." bubble. | Working | three dots | `dawn` | "Claude is working in api-service." |
| `needs-permission` | Alert: ears up, wide eyes, lantern raised, glow pulses gently. | Needs your OK | lantern | `lantern` | "Claude wants to run a command in api-service." |
| `asking` | Curious: head tilt, one brow up, "?" bubble. | Has a question | question mark in circle | `lantern` | "Codex has a question about web-app: Which database should I use?" |
| `plan-review` | Reading glasses, holding a scroll, eyes reading. | Plan ready for review | scroll | `lantern` | "Claude has a plan for api-service. Take a look before it starts." |
| `done` | Happy, eyes closed in a smile, paws up, sparkles. | Done | check | `signal-green` | "Claude finished in api-service." |
| `denied` | Firm and calm, level brows, paw raised "stop". | Denied | raised hand | `signal-red` | "You said no. Claude won't run that command." |
| `timeout` | Sheepish, half-lidded eyes, small tilt, hourglass. | Timed out | hourglass | `fog` / `text.secondary` | "No answer after 30 seconds, so the question went back to your terminal." (use the request's actual wait) |
| `error` | Worried, ears down, worried brows, sweat drop. | Something went wrong | warning triangle | `signal-red` | "Picket couldn't read this session. Your terminal still works as usual." |
| `offline` | Worried, ears down, unplugged cable. | Picket is offline | unplugged cable | `fog` / `text.secondary` | "Picket's background service isn't running. Questions go to your terminal until it's back." |
| `no-sessions` | Curled up asleep, "z z", slow breathing. | No sessions | moon | `fog` / `text.secondary` | "No coding agents are running. Start one in your terminal and Pip will keep watch." |

Icons are simple 16 px line icons drawn in `currentColor` (the gallery has a reference set). Any icon family works as long as each state keeps a distinct, recognisable icon.

### 1.2 Copy rules

- Write from the user's side, in plain words. Name the agent and the project: "Claude wants to run a command in api-service", not "PreToolUse hook received for Bash".
- Say what will happen, especially on the safe path. Picket never auto-allows. When Picket is unsure, offline or out of time, the question goes back to the terminal. Say so ("went back to your terminal").
- No alarm words ("CRITICAL", "BLOCKED", "!!!"). No guilt ("You missed..."). No exclamation marks except in `done`, and use them rarely even there.
- Show the exact command, file path or tool input in the mono font, untruncated or with a visible "show all". Never paraphrase the thing being approved.
- Offer Allow only next to the complete input. A compact surface (a notification, a speech bubble) that can't show all of it offers Deny, Answer in terminal and a way to open the full request, but never Allow.
- Buttons are verbs: "Allow", "Deny", "Allow once", "Open plan", "Answer". Deny is never styled as the primary action, and Allow is never pre-focused for a command that writes, deletes or uses the network.
- Labels are sentence case and short. They are the required label in section 1.1. Copy examples are suggestions.

## 2. Pip

Pip is a meerkat sentry. Meerkat colonies post an upright sentry who watches and calls out when something needs attention. That is Picket's job. Pip is friendly and alert, and never nags.

### 2.1 Using the layered SVG

- Inline `design/pip/pip.svg` (not as `<img>`, because the mood switch needs CSS) and set `data-mood="<state>"` on the root `<svg class="pip">`. The UI sets nothing else. A missing `data-mood` renders `idle`.
- Every varying layer carries `data-show="<moods>"`. The embedded style hides all of them and shows the ones that match the mood. To add a variant, add an element with a `data-show` list. No new CSS is needed.
- All selectors are scoped to `svg.pip`, so inlining many copies in one page is safe. The art uses no ids, gradients, masks or clip paths. When inlining many copies, you may keep one copy of the `<style>` block and strip it from the rest.
- Fills come from CSS custom properties with hex fallbacks: `--pip-fur`, `--pip-fur-shade`, `--pip-belly`, `--pip-mask`, `--pip-line`, `--pip-eye`, `--pip-eye-glint`, `--pip-nose`, `--pip-blush`, `--pip-lantern`, `--pip-lantern-glow`, `--pip-metal`, `--pip-paper`, `--pip-accent-info`, `--pip-accent-ok`, `--pip-accent-stop`, `--pip-accent-muted`. The values come from `tokens.json` (group `pip`). Do not recolour Pip's fur per state. State colour belongs to the label, not the character.
- Where CSS is not available (an `<img>`, a notification image, a README), use `design/pip/states/<state>.svg`. These are the same art with the mood preset.
- Static pose first: every pose (tilt, raised lantern, ears) is a static transform, and animation only adds motion on top. A frozen frame, a snapshot test or reduced motion always shows the right expression.

### 2.2 Sizes

| Size | Use |
|---|---|
| 160 px | Onboarding, empty states, the large header in the popover. |
| 48 px | Session rows and permission cards. |
| 32 px | Smallest full-colour use. Each state stays distinct by silhouette and accessory (lantern, bubble, scroll, sparkles, raised paw, hourglass, sweat drop, cable, curled body). |
| Below 32 px | Do not use the full-colour art. Use the menu-bar glyphs or the state icon. |

## 3. Motion

Motion is short and gentle. It eases in and out, with no bounce, no wiggle, no shake and no flashing.

| Token | Value | Use |
|---|---|---|
| `--motion-duration-instant` | 80 ms | Press feedback |
| `--motion-duration-fast` | 140 ms | Hover, focus, small fades |
| `--motion-duration-base` | 220 ms | Card enter and leave, state change crossfade |
| `--motion-duration-slow` | 360 ms | Popover open, larger layout changes |
| `--motion-duration-pulse` | 2400 ms | Lantern glow pulse (one cycle) |
| `--motion-duration-ambient` | 4800 ms | Breathing, slow drift |
| `--motion-ease-standard` | `cubic-bezier(0.2, 0, 0, 1)` | Default |
| `--motion-ease-enter` / `--motion-ease-exit` | `cubic-bezier(0, 0, 0.2, 1)` / `cubic-bezier(0.4, 0, 1, 1)` | Entering / leaving |
| `--motion-ease-ambient` | `cubic-bezier(0.45, 0, 0.55, 1)` | Looping idle motion |

Rules:

1. Only one thing loops at a time on screen: the Pip for the most urgent state. Other Pips in a list stay still.
2. Only `needs-permission` pulses. The pulse is a soft glow on the lantern (opacity and scale, 2.4 s). Never pulse a whole card, a button or the menu-bar glyph.
3. Ambient Pip motion per state: idle slow blink, working small head turn and dots, needs-permission lantern glow, asking bubble float, plan-review eyes reading, done sparkle twinkle, timeout hourglass sway, error sweat drop, no-sessions breathing and "z" drift. `denied` and `offline` are still.
4. State changes crossfade over `--motion-duration-base`. Do not animate the character between moods.
5. Motion never carries meaning on its own. A frozen frame must say the same thing.

### 3.1 Reduced motion

When `prefers-reduced-motion: reduce` is set:

- `tokens.css` sets every duration token to 0 to 1 ms, so transitions built on the tokens become instant.
- `pip.svg` only declares animations inside `@media (prefers-reduced-motion: no-preference)`, so Pip holds its static pose (which is complete, see 2.1).
- No pulse, no blink, no float, no breathing. Use an instant swap instead of a crossfade.
- A Picket-compatible UI should also offer an in-app "Reduce motion" setting that matches this behaviour.

## 4. Accessibility

- **The face is never the only signal.** Every state shows its required text label and its icon next to Pip, and the label sits in the accessible name (for example `aria-label="Pip: Needs your OK"` or adjacent visible text, with Pip marked `aria-hidden="true"`).
- Colour is never the only signal either. Lantern, green and red always come with a label or an icon.
- All text pairs meet WCAG 2.2 AA (4.5:1 for body text, 3:1 for large text and non-text UI). See section 5.
- The amber `lantern.fill` is a decorative fill in the light theme (2.0:1 on white). When an amber shape must be seen as a boundary (a badge, a selected outline), give it a `lantern.edge` outline (4.49:1). Text on an amber fill uses `lantern.on` (ink). Amber words on a surface use `lantern.text`.
- Focus is always visible: a 2 px `--color-focus-ring` outline with a 2 px offset.
- Notifications respect the OS "Do Not Disturb". Picket raises at most one notification per waiting request and never repeats it.
- Hit targets are at least 28 x 28 px in the popover (macOS density) and 44 x 44 px on touch screens.

## 5. Colour and contrast

Colour roles (CSS variable `--color-<role>-<key>`):

| Role | Meaning | Keys |
|---|---|---|
| `ink` | Deep navy base | `900`, `800`, `700` |
| `fog` | Neutral surfaces with a slight navy bias | `page`, `surface`, `raised`, `code`, `border`, `border-strong` |
| `text` | Text on fog | `primary`, `secondary`, `code`, `inverse` |
| `lantern` | Amber: "needs you" | `fill`, `soft`, `edge`, `text`, `on` |
| `signal-green` | Done or allowed | `fill`, `soft`, `text`, `on` |
| `signal-red` | Denied or error | `fill`, `soft`, `text`, `on` |
| `dawn` | Info, working, links | `fill`, `soft`, `text`, `on` |
| `focus` | Focus ring | `ring` |

Use `fill` for shapes and buttons, `soft` for tinted backgrounds, `text` for coloured words on a surface or on `soft`, and `on` for text placed on `fill`.

Contrast ratios (WCAG 2.x relative luminance), computed from `tokens.json`:

| Foreground | Background | Use | Light | Dark | Min |
|---|---|---|---|---|---|
| `text.primary` | `fog.page` | body | 15.98:1 | 15.79:1 | 4.5:1 |
| `text.primary` | `fog.surface` | body | 17.28:1 | 14.52:1 | 4.5:1 |
| `text.primary` | `fog.raised` | body | 14.98:1 | 12.81:1 | 4.5:1 |
| `text.secondary` | `fog.page` | body | 7.06:1 | 8.75:1 | 4.5:1 |
| `text.secondary` | `fog.surface` | body | 7.64:1 | 8.04:1 | 4.5:1 |
| `text.secondary` | `fog.raised` | body | 6.62:1 | 7.10:1 | 4.5:1 |
| `text.code` | `fog.code` | mono command | 13.89:1 | 13.85:1 | 4.5:1 |
| `lantern.text` | `fog.surface` | body | 6.62:1 | 10.70:1 | 4.5:1 |
| `lantern.text` | `lantern.soft` | body | 5.93:1 | 9.48:1 | 4.5:1 |
| `lantern.on` | `lantern.fill` | button label | 9.06:1 | 9.99:1 | 4.5:1 |
| `signal-green.text` | `fog.surface` | body | 6.73:1 | 9.36:1 | 4.5:1 |
| `signal-green.text` | `signal-green.soft` | body | 5.84:1 | 8.38:1 | 4.5:1 |
| `signal-green.on` | `signal-green.fill` | Allow button | 5.02:1 | 8.15:1 | 4.5:1 |
| `signal-red.text` | `fog.surface` | body | 6.78:1 | 8.42:1 | 4.5:1 |
| `signal-red.text` | `signal-red.soft` | body | 5.66:1 | 8.01:1 | 4.5:1 |
| `signal-red.on` | `signal-red.fill` | Deny (filled) | 5.43:1 | 6.60:1 | 4.5:1 |
| `dawn.text` | `fog.surface` | body | 6.64:1 | 8.84:1 | 4.5:1 |
| `dawn.text` | `dawn.soft` | body | 5.62:1 | 8.24:1 | 4.5:1 |
| `dawn.on` | `dawn.fill` | button label | 5.14:1 | 8.37:1 | 4.5:1 |
| `lantern.fill` | `fog.surface` | decorative only | 2.00:1 (below 3:1, see section 4) | 9.50:1 | 3:1 |
| `lantern.edge` | `fog.surface` | badge or outline | 4.49:1 | 9.50:1 | 3:1 |
| `signal-green.fill` | `fog.surface` | non-text | 5.02:1 | 7.49:1 | 3:1 |
| `signal-red.fill` | `fog.surface` | non-text | 5.43:1 | 6.07:1 | 3:1 |
| `dawn.fill` | `fog.surface` | non-text | 5.14:1 | 7.69:1 | 3:1 |
| `focus.ring` | `fog.surface` | non-text | 5.14:1 | 8.84:1 | 3:1 |
| `fog.border-strong` | `fog.surface` | input borders | 3.63:1 | 3.40:1 | 3:1 |

`fog.border` (the hairline between cards) is decorative and is not used as the only boundary of a control.

## 6. Type, spacing, shape

- **UI:** Inter (`--font-ui`), falling back to the system UI font. **Commands and tool input:** JetBrains Mono (`--font-mono`), falling back to `ui-monospace`, SF Mono and Menlo. Bundle both fonts in the app. Do not load them from the network at runtime (Picket is local-only).
- **Type scale** (`--type-<step>-size` / `-line`): caption 12/16, label 13/18, mono 13/20, body 14/20, title 16/22, heading 20/28, display 28/34. Weights 400, 500, 600 and 700.
- **Spacing** (`--space-<n>`): 0, 4, 8, 12, 16, 20, 24, 32, 40, 48, 64 px.
- **Radius** (`--radius-<n>`): sm 4, md 8 (buttons, code), lg 12 (cards), xl 16 (popover), pill.
- **Elevation** (`--elevation-0..3`): flat, row, card, popover. The dark theme uses deeper shadows plus a faint light hairline.

## 7. Theming

`tokens.css` puts light values on bare `:root`. Dark values apply under `@media (prefers-color-scheme: dark) { :root:not([data-theme="light"]) }` and under `:root[data-theme="dark"]`, both with `color-scheme: dark`. So by default a UI follows the OS, and `data-theme="light"` or `data-theme="dark"` on `<html>` forces a theme. Set `body { background: var(--color-fog-page); color: var(--color-text-primary); }`.

### Character themes (Pip costumes)
Users can dress Pip in one of six character themes. Set `data-skin` on the root `<svg class="pip">` next to `data-mood`:

| `data-skin` | Name |
|---|---|
| `nightwatch` (default) | Night Watch |
| `scout` | Scout |
| `nightowl` | Night Owl |
| `tinkerer` | Tinkerer |
| `frost` | Frost (palette only) |
| `vanguard` | Vanguard |

Rules:
- A missing or unknown `data-skin` shows Night Watch.
- **A theme changes only Pip's outfit and fur.** State colours, badge labels, icons and copy never change with the theme.
- Every Pip in a UI uses the same theme. Previews in a picker may show other themes.
- Costume props give way to state props: the Vanguard spear steps aside for the lantern, bubble, sparkles and stop paw, and its shield steps aside for the scroll, hourglass and cable.
- The theme is a per-device preference. The tray app stores it locally (`picket.skin`) and never sends it to the daemon.

Artwork and the full design are in `design/reference/character-themes/`.

## 8. Menu-bar glyphs (macOS)

Coloured faces render badly in the menu bar, so the menu bar uses monochrome template glyphs: black plus alpha only, no colour. macOS tints them for light and dark menu bars and for the highlighted state.

| File | When |
|---|---|
| `design/pip/menubar/idle.svg` | Sessions are running and nothing needs the user (`idle`, `working`, `done`, `denied`, `timeout`). |
| `design/pip/menubar/attention.svg` | At least one session is `needs-permission`, `asking` or `plan-review`. A solid dot badge sits top right. |
| `design/pip/menubar/sleeping.svg` | `no-sessions`. Also used, at 50% opacity, for `offline` and `error` (the popover explains). |

Rules:

- Load as an `NSImage` with `isTemplate = true` (Tauri: `icon_as_template(true)`). Never pre-tint.
- Do not animate the menu-bar glyph or flash it. The dot badge is the only attention signal there.
- Pair the glyph with an accessibility title such as "Picket: 1 needs your OK".
- **PNG export happens later, in the app build:** 16, 18 and 22 pt at @1x and @2x from these SVGs, keeping alpha. The SVGs in this folder are the source of truth.

## 9. Licensing (proposed, pending owner decision)

- **Code** (including `build-tokens.mjs` and `export-states.mjs`): Apache-2.0, like the rest of Picket.
- **Pip artwork** (`design/pip/**`) and the **design tokens**: proposed **CC BY 4.0**, so other Picket-compatible UIs can use Pip with attribution ("Pip by the Picket project, CC BY 4.0").
- **The "Picket" name and logo**: proposed **reserved**. Compatible UIs may say "Picket-compatible" but should not present themselves as Picket.

This section is a proposal. It is marked **pending owner decision** and must be confirmed before the first public release.
