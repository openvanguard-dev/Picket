<!--
  Appearance: style (Classic or Companion), character, its outfit (meerkat) or colour
  theme (anime), background, and the Companion options. These change how Pip looks and
  where Pip lives, never what a state means.
-->
<script lang="ts">
  import type { Mood } from "../protocol";
  import {
    MAX_OPACITY,
    MIN_OPACITY,
    settings,
    updateSettings,
    type Animation,
    type Corner,
    type PipSize,
    type Style,
    type Talk,
    type UsageDisplay,
  } from "../settings";
  import { CHARACTERS, THEMES, isAnime } from "../characters";
  import { SKINS } from "../skins";
  import Pip from "./Pip.svelte";

  interface Props {
    /** The state Pip is in right now, so previews show something familiar. */
    mood: Mood;
    ondone: () => void;
  }
  let { mood, ondone }: Props = $props();

  // Sleeping and offline poses hide most of a costume; preview the watching pose instead.
  const preview: Mood = $derived(mood === "no-sessions" || mood === "offline" ? "idle" : mood);

  const STYLES: { id: Style; name: string; blurb: string; mood: Mood }[] = [
    { id: "classic", name: "Classic", blurb: "Calm popover in the menu bar.", mood: "idle" },
    { id: "companion", name: "Companion", blurb: "Pip on your desktop, with speech bubbles.", mood: "needs-permission" },
  ];
  const ANIMATIONS: { id: Animation; name: string; hint: string }[] = [
    { id: "lively", name: "Lively", hint: "Hops, cheers and a little confetti." },
    { id: "calm", name: "Calm", hint: "Gentle blinks and breathing only." },
    { id: "still", name: "Still", hint: "No animation. Pip changes pose when the state changes." },
  ];
  const TALKS: { id: Talk; name: string; hint: string }[] = [
    { id: "quiet", name: "Only when needed", hint: "Bubbles only when an agent needs you." },
    { id: "chatty", name: "Chatty", hint: "Also celebrates finished tasks." },
  ];
  const USAGES: { id: UsageDisplay; name: string; hint: string }[] = [
    { id: "both", name: "Both", hint: "Running subagents and output tokens on Pip. Poke Pip for every token kind." },
    { id: "tokens", name: "Tokens", hint: "Output tokens on Pip. Poke Pip for every token kind." },
    { id: "agents", name: "Subagents", hint: "How many subagents are running." },
    { id: "off", name: "Off", hint: "Picket still counts, but shows nothing." },
  ];
  const SIZES: { id: PipSize; name: string }[] = [
    { id: "s", name: "S" },
    { id: "m", name: "M" },
    { id: "l", name: "L" },
  ];
  const CORNERS: { id: Corner; name: string }[] = [
    { id: "top-left", name: "Top left" },
    { id: "top-right", name: "Top right" },
    { id: "bottom-left", name: "Bottom left" },
    { id: "bottom-right", name: "Bottom right" },
  ];

  const animationHint = $derived(ANIMATIONS.find((a) => a.id === $settings.animation)?.hint ?? "");
  const usageHint = $derived(USAGES.find((u) => u.id === $settings.usage)?.hint ?? "");
  const talkHint = $derived(TALKS.find((t) => t.id === $settings.talk)?.hint ?? "");
  const opacityLabel = $derived($settings.opacity >= MAX_OPACITY ? "Solid" : `${$settings.opacity}%`);

  function onkeydown(e: KeyboardEvent) {
    if (e.key === "Escape") {
      e.preventDefault();
      ondone();
    }
  }
</script>

<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<section class="appearance" aria-labelledby="appearance-title" {onkeydown}>
  <h2 id="appearance-title" class="title">Appearance</h2>

  <fieldset>
    <legend>Style</legend>
    <div class="styles">
      {#each STYLES as s (s.id)}
        <label class="card" class:selected={$settings.style === s.id}>
          <input
            type="radio"
            name="style"
            value={s.id}
            checked={$settings.style === s.id}
            onchange={() => updateSettings({ style: s.id })}
          />
          <span class="stage" data-style={s.id}><Pip mood={s.mood} size={64} still /></span>
          <span class="name">{s.name}</span>
          <span class="caption muted">{s.blurb}</span>
        </label>
      {/each}
    </div>
  </fieldset>

  <fieldset>
    <legend>Character</legend>
    <div class="skins">
      {#each CHARACTERS as c (c.id)}
        <label class="card skin" class:selected={$settings.character === c.id} title={c.blurb}>
          <input
            type="radio"
            name="character"
            value={c.id}
            checked={$settings.character === c.id}
            onchange={() => updateSettings({ character: c.id })}
          />
          <Pip mood={preview} size={56} character={c.id} still />
          <span class="name small">{c.name}</span>
        </label>
      {/each}
    </div>
  </fieldset>

  {#if isAnime($settings.character)}
    <fieldset>
      <legend>Theme <span class="aside caption muted">Colours only</span></legend>
      <div class="skins">
        {#each THEMES as t (t.id)}
          <label class="card skin" class:selected={$settings.theme === t.id} title={t.blurb}>
            <input
              type="radio"
              name="theme"
              value={t.id}
              checked={$settings.theme === t.id}
              onchange={() => updateSettings({ theme: t.id })}
            />
            <Pip mood={preview} size={56} theme={t.id} still />
            <span class="name small">{t.name}</span>
          </label>
        {/each}
      </div>
    </fieldset>
  {:else}
    <fieldset>
      <legend>Outfit <span class="aside caption muted">Meerkat only</span></legend>
      <div class="skins">
        {#each SKINS as k (k.id)}
          <label class="card skin" class:selected={$settings.skin === k.id} title={k.blurb}>
            <input
              type="radio"
              name="skin"
              value={k.id}
              checked={$settings.skin === k.id}
              onchange={() => updateSettings({ skin: k.id })}
            />
            <Pip mood={preview} size={56} skin={k.id} still />
            <span class="name small">{k.name}</span>
          </label>
        {/each}
      </div>
    </fieldset>
  {/if}

  <fieldset>
    <legend>Background <span class="aside caption muted">Popover and bubbles</span></legend>
    <div class="preview" aria-hidden="true">
      <span class="pv-window"></span>
      <span class="pv-sun"></span>
      <span class="pv-bubble" style:--pv-alpha={`${$settings.opacity}%`}>Psst! Claude needs your OK.</span>
    </div>
    <div class="row">
      <label for="bg-opacity" class="label">Opacity</label>
      <span class="value">{opacityLabel}</span>
    </div>
    <input
      id="bg-opacity"
      type="range"
      min={MIN_OPACITY}
      max={MAX_OPACITY}
      step="5"
      value={$settings.opacity}
      aria-valuetext={opacityLabel}
      oninput={(e) => updateSettings({ opacity: Number(e.currentTarget.value) })}
    />
    <div class="row caption muted"><span>See-through</span><span>Solid</span></div>
    <label class="switch-row">
      <span class="text">
        <span class="label">Frosted glass</span>
        <span class="caption muted">Blurs what's behind the popover so text stays easy to read.</span>
      </span>
      <input
        type="checkbox"
        role="switch"
        checked={$settings.frosted}
        onchange={(e) => updateSettings({ frosted: e.currentTarget.checked })}
      />
    </label>
  </fieldset>

  {#if $settings.style === "companion"}
    <fieldset class="panel">
      <legend>Companion</legend>

      <div class="group" role="radiogroup" aria-label="Animation">
        <span class="label">Animation</span>
        <div class="seg">
          {#each ANIMATIONS as a (a.id)}
            <label class:on={$settings.animation === a.id}>
              <input
                type="radio"
                name="animation"
                checked={$settings.animation === a.id}
                onchange={() => updateSettings({ animation: a.id })}
              />{a.name}
            </label>
          {/each}
        </div>
        <span class="caption muted">{animationHint}</span>
      </div>

      <div class="group" role="radiogroup" aria-label="Pip talks">
        <span class="label">Pip talks</span>
        <div class="seg">
          {#each TALKS as t (t.id)}
            <label class:on={$settings.talk === t.id}>
              <input type="radio" name="talk" checked={$settings.talk === t.id} onchange={() => updateSettings({ talk: t.id })} />{t.name}
            </label>
          {/each}
        </div>
        <span class="caption muted">{talkHint}</span>
      </div>

      <div class="split">
        <div class="group" role="radiogroup" aria-label="Size">
          <span class="label">Size</span>
          <div class="seg">
            {#each SIZES as z (z.id)}
              <label class:on={$settings.size === z.id}>
                <input type="radio" name="size" checked={$settings.size === z.id} onchange={() => updateSettings({ size: z.id })} />{z.name}
              </label>
            {/each}
          </div>
        </div>
        <div class="group" role="radiogroup" aria-label="Home corner">
          <span class="label">Home corner</span>
          <div class="corners">
            {#each CORNERS as c (c.id)}
              <label class:on={$settings.corner === c.id} data-corner={c.id} title={c.name}>
                <input
                  type="radio"
                  name="corner"
                  aria-label={c.name}
                  checked={$settings.corner === c.id}
                  onchange={() => updateSettings({ corner: c.id })}
                /><span class="dot"></span>
              </label>
            {/each}
          </div>
        </div>
      </div>
      <p class="caption muted">Drag Pip anywhere and he snaps to the nearest corner. Double-click him for the full popover; right-click for more.</p>
    </fieldset>
  {/if}

  <fieldset>
    <legend>Usage <span class="aside caption muted">Read-only</span></legend>
    <div class="group" role="radiogroup" aria-label="Show usage">
      <span class="label">Show</span>
      <div class="seg">
        {#each USAGES as u (u.id)}
          <label class:on={$settings.usage === u.id}>
            <input type="radio" name="usage" checked={$settings.usage === u.id} onchange={() => updateSettings({ usage: u.id })} />{u.name}
          </label>
        {/each}
      </div>
      <span class="caption muted">{usageHint} Tokens are shown for agents that report them.</span>
    </div>
  </fieldset>

  <fieldset>
    <legend>Privacy and sound</legend>
    <label class="switch-row">
      <span class="text">
        <span class="label">Hide from screen sharing</span>
        <span class="caption muted">Keeps Picket out of shared screens and screenshots.</span>
      </span>
      <input
        type="checkbox"
        role="switch"
        checked={$settings.hideFromCapture}
        onchange={(e) => updateSettings({ hideFromCapture: e.currentTarget.checked })}
      />
    </label>
    <label class="switch-row">
      <span class="text">
        <span class="label">Sounds</span>
        <span class="caption muted">A soft chirp when an agent needs you.</span>
      </span>
      <input
        type="checkbox"
        role="switch"
        checked={$settings.sounds}
        onchange={(e) => updateSettings({ sounds: e.currentTarget.checked })}
      />
    </label>
  </fieldset>

  <p class="caption muted">If Reduce Motion is on in macOS, Pip holds still. With Reduce Transparency on, backgrounds stay solid.</p>
  <button type="button" class="done" onclick={ondone}>Done</button>
</section>

<style>
  .appearance {
    display: grid;
    gap: var(--space-5);
    padding: var(--space-4);
  }
  .title {
    margin: 0;
    font-size: var(--type-title-size);
    line-height: var(--type-title-line);
    font-weight: var(--font-weight-semibold);
  }
  fieldset {
    margin: 0;
    padding: 0;
    border: 0;
    min-width: 0;
    display: grid;
    gap: var(--space-2);
  }
  legend {
    padding: 0;
    margin-bottom: var(--space-2);
    width: 100%;
    display: flex;
    justify-content: space-between;
    align-items: baseline;
    font-size: var(--type-caption-size);
    line-height: var(--type-caption-line);
    font-weight: var(--font-weight-semibold);
    letter-spacing: var(--type-tracking-caps);
    text-transform: uppercase;
    color: var(--color-text-secondary);
  }
  .aside {
    text-transform: none;
    letter-spacing: 0;
    font-weight: var(--font-weight-regular);
  }
  .panel {
    padding: var(--space-3);
    border-radius: var(--radius-lg);
    background: var(--color-fog-surface);
    border: 1px solid var(--color-fog-border);
    gap: var(--space-4);
  }
  .panel legend {
    float: left;
    margin: 0;
  }
  input[type="radio"],
  .card input {
    position: absolute;
    opacity: 0;
    width: 1px;
    height: 1px;
    margin: 0;
  }
  .styles {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: var(--space-2);
  }
  .skins {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: var(--space-2);
  }
  .card {
    position: relative;
    display: grid;
    gap: var(--space-1);
    justify-items: start;
    padding: var(--space-2);
    border-radius: var(--radius-lg);
    border: 1px solid var(--color-fog-border);
    background: var(--color-fog-surface);
    cursor: pointer;
  }
  .card.skin {
    justify-items: center;
  }
  .card.selected,
  .seg label.on,
  .corners label.on {
    border-color: var(--color-focus-ring);
    box-shadow: 0 0 0 1px var(--color-focus-ring);
  }
  .card:has(input:focus-visible),
  .seg label:has(input:focus-visible),
  .corners label:has(input:focus-visible),
  .switch-row:has(input:focus-visible) {
    outline: 2px solid var(--color-focus-ring);
    outline-offset: 2px;
  }
  .stage {
    width: 100%;
    display: grid;
    place-items: center;
    padding: var(--space-1) 0;
    border-radius: var(--radius-md);
    background: var(--color-fog-raised);
  }
  .stage[data-style="companion"] {
    background: var(--color-lantern-soft);
  }
  .name {
    font-weight: var(--font-weight-semibold);
  }
  .small {
    font-size: var(--type-caption-size);
    line-height: var(--type-caption-line);
  }
  .preview {
    position: relative;
    height: 112px;
    border-radius: var(--radius-lg);
    overflow: hidden;
    background: #557392;
  }
  .pv-window {
    position: absolute;
    left: 14px;
    top: 14px;
    width: 120px;
    height: 70px;
    border-radius: 6px;
    background: #0f1b2d;
  }
  .pv-sun {
    position: absolute;
    right: 18px;
    top: 18px;
    width: 96px;
    height: 76px;
    border-radius: 999px;
    background: #f2a93b;
  }
  .pv-bubble {
    position: absolute;
    left: 76px;
    top: 34px;
    padding: var(--space-2) var(--space-3);
    border-radius: 16px;
    border: 2px solid var(--color-ink-800);
    background: color-mix(in srgb, var(--color-fog-surface) var(--pv-alpha), transparent);
    color: var(--color-text-primary);
    font-family: var(--font-fun);
    font-weight: 800;
  }
  .row {
    display: flex;
    justify-content: space-between;
    align-items: baseline;
  }
  .label {
    font-weight: var(--font-weight-semibold);
  }
  .value {
    font-variant-numeric: tabular-nums;
    font-weight: var(--font-weight-semibold);
  }
  input[type="range"] {
    width: 100%;
    accent-color: var(--color-focus-ring);
  }
  .switch-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-3);
    cursor: pointer;
    border-radius: var(--radius-md);
  }
  .switch-row .text {
    display: grid;
    gap: 2px;
  }
  input[type="checkbox"][role="switch"] {
    appearance: none;
    flex: none;
    width: 40px;
    height: 24px;
    border-radius: var(--radius-pill);
    background: var(--color-fog-border-strong);
    position: relative;
    cursor: pointer;
    transition: background var(--motion-duration-fast) var(--motion-ease-standard);
  }
  input[type="checkbox"][role="switch"]::after {
    content: "";
    position: absolute;
    top: 3px;
    left: 3px;
    width: 18px;
    height: 18px;
    border-radius: var(--radius-pill);
    background: #ffffff;
    transition: transform var(--motion-duration-fast) var(--motion-ease-standard);
  }
  input[type="checkbox"][role="switch"]:checked {
    background: var(--color-signal-green-fill);
  }
  input[type="checkbox"][role="switch"]:checked::after {
    transform: translateX(16px);
  }
  .group {
    display: grid;
    gap: var(--space-1);
  }
  .seg {
    display: flex;
    gap: var(--space-1);
    padding: var(--space-1);
    border-radius: var(--radius-pill);
    background: var(--color-fog-raised);
  }
  .seg label {
    position: relative;
    flex: 1;
    text-align: center;
    padding: var(--space-1) var(--space-2);
    border-radius: var(--radius-pill);
    border: 1px solid transparent;
    color: var(--color-text-secondary);
    font-weight: var(--font-weight-semibold);
    cursor: pointer;
  }
  .seg label.on {
    background: var(--color-fog-surface);
    color: var(--color-text-primary);
  }
  .split {
    display: flex;
    gap: var(--space-4);
    align-items: start;
  }
  .split > .group:first-child {
    flex: 1;
  }
  .corners {
    display: grid;
    grid-template-columns: repeat(2, 36px);
    gap: var(--space-1);
    padding: var(--space-1);
    border-radius: var(--radius-md);
    background: var(--color-fog-raised);
  }
  .corners label {
    position: relative;
    height: 26px;
    display: flex;
    padding: 4px;
    border-radius: 6px;
    border: 1px solid transparent;
    cursor: pointer;
  }
  .corners label[data-corner$="right"] {
    justify-content: flex-end;
  }
  .corners label[data-corner^="bottom"] {
    align-items: flex-end;
  }
  .corners label.on {
    background: var(--color-fog-surface);
  }
  .dot {
    width: 8px;
    height: 8px;
    border-radius: var(--radius-pill);
    background: var(--color-fog-border-strong);
  }
  .corners label.on .dot {
    background: var(--color-focus-ring);
  }
  .done {
    justify-self: end;
    min-height: 32px;
    padding: var(--space-2) var(--space-4);
    border-radius: var(--radius-md);
    border: 1px solid var(--color-fog-border-strong);
    background: var(--color-fog-surface);
    color: var(--color-text-primary);
    font-weight: var(--font-weight-semibold);
    cursor: pointer;
  }
</style>
