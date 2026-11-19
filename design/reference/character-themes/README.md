# Pip character themes (reference)

Design reference for letting users choose a costume for Pip. These files are the owner's design work, copied from two design artifacts on 2026-11-19. The themed artwork now ships in the app: `design/pip/pip.svg` carries every costume layer, and the tray app's **Character theme** picker (header button) sets `data-skin`. The canvas files below remain the design source.

## The themes
Every theme supports all 11 states (`spec/ui-guidelines.md`). A theme changes only Pip's outfit and fur. Status colours, labels and icons never change with the theme, so a state's meaning never depends on the costume.

| `data-skin` | Name | What changes |
|---|---|---|
| `nightwatch` (default) | Night Watch | No costume, just the lantern when a session needs you |
| `scout` | Scout | Ranger hat, neckerchief and satchel; naps with the hat over its eyes |
| `nightowl` | Night Owl | Knit beanie and striped scarf; sleeps under the scarf |
| `tinkerer` | Tinkerer | Goggles up, tool belt, wrench at the hip, a smudge on the cheek |
| `frost` | Frost | Palette only: silver coat and slate mask through the `--pip-*` fur tokens |
| `vanguard` | Vanguard | Crested helm, breastplate, red cloak, lantern shield and spear; sleeps under the cloak |

A missing or unknown skin falls back to Night Watch.

## How it works
- Pip stays one inline SVG. The state sets `data-mood` (unchanged), and the theme adds `data-skin`:
  ```html
  <svg class="pip" data-skin="vanguard" data-mood="needs-permission">…</svg>
  ```
- Costume layers carry `data-skin-show="<skins>"` and are hidden unless the skin matches. Layers sit in this order:
  - behind the body (cloak, spear);
  - on the body (armour, belts, satchel, shield);
  - at the neck (scarf, neckerchief);
  - on the head (hats and helm, drawn under the brows so every expression still reads);
  - an extra for the asleep (`no-sessions`) pose.
- **Rules:**
  - State props win: the Vanguard spear steps aside for the lantern, bubbles, sparkles and stop paw, and the shield steps aside for the scroll, hourglass and cable.
  - Vanguard hides Pip's ears under the helm.
  - On dark surfaces, the accent tokens shift the same way as in Night Watch dark mode.
- Costume colours are fixed `k-*` and `ks-*` classes in `pip-themes.css`, not theme tokens.

## Files
| File | What it is |
|---|---|
| `gallery-character-themes.html` | The full Night Watch gallery with the character-theme picker (open in a browser). It inlines the themed Pip SVG, so it is the most complete source of the costume artwork. |
| `pip-themes.css` | The themed Pip stylesheet: state layers, theme layers, costume colours, motion. A copy of `canvas/pip-themes.css`. |
| `canvas/canvas.json` | Index of the design canvas "Pip Character Variants". |
| `canvas/Main.dc.html` | Artboard: the variant lineup. |
| `canvas/Vanguard.dc.html` | Artboard: Vanguard character sheet. |
| `canvas/Themes.dc.html` | Artboard: every theme × every state, with how theme support works. |
| `canvas/PipFigure.dc.html` | Component: Pip for one theme × state. |

The `canvas/*.dc.html` files are Design-canvas components. They expect the canvas runtime (`./support.js`), so they render inside the design tool, not as standalone pages. Read them as source.

Sources (private to the owner):
- Gallery with themes: https://claude.ai/artifact/H8w6q8VKdabXMJew8uGhAR
- Variants canvas: https://claude.ai/artifact/7LP1wM2VNtCKofHf5k6qm2

## In the app
- [x] Themed layers and styles merged into `design/pip/pip.svg`; `design/pip/states/` and `design/gallery.html` regenerated.
- [x] Tray app: **Character theme** button in the popover header opens a radio-group picker with a live Pip preview per theme. The choice is stored locally (`picket.skin`) and applies to every Pip (`apps/picket-app/src/lib/skins.ts`).
- [x] Tests: theme storage, picker behaviour, every Pip following the theme, labels unchanged, and every theme present in `pip.svg`.
- [x] Rendered from `design/pip/pip.svg` at 120 px: `docs/screenshots/character-themes.png`.
- [ ] Visual check of every theme × state at 32–48 px inside the real popover.
- [ ] Licence for the costume artwork (see `spec/ui-guidelines.md`, licensing).
