<!--
  Character theme picker. A theme changes only Pip's outfit and fur, never what a state
  means, so the preview shows Pip in the current state for each theme.
-->
<script lang="ts">
  import type { Mood } from "../protocol";
  import { SKINS, skin } from "../skins";
  import Pip from "./Pip.svelte";

  interface Props {
    /** The state Pip is in right now, so each preview shows something familiar. */
    mood: Mood;
    ondone: () => void;
  }
  let { mood, ondone }: Props = $props();

  // Sleeping and offline poses hide most of a costume; preview the watching pose instead.
  const preview: Mood = $derived(mood === "no-sessions" || mood === "offline" ? "idle" : mood);

  function onkeydown(e: KeyboardEvent) {
    if (e.key === "Escape") {
      e.preventDefault();
      ondone();
    }
  }
</script>

<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<section class="picker" aria-labelledby="picker-title" {onkeydown}>
  <fieldset>
    <legend id="picker-title">Character theme</legend>
    <p class="hint caption muted">Changes Pip's outfit only. States, colours and labels stay the same.</p>
    <div class="options">
      {#each SKINS as s (s.id)}
        <label class="option" class:selected={$skin === s.id}>
          <input type="radio" name="pip-skin" value={s.id} bind:group={$skin} />
          <Pip mood={preview} size={56} skin={s.id} still />
          <span class="text">
            <span class="name">{s.name}</span>
            <span class="blurb caption muted">{s.blurb}</span>
          </span>
        </label>
      {/each}
    </div>
  </fieldset>
  <button type="button" class="done" onclick={ondone}>Done</button>
</section>

<style>
  .picker {
    display: grid;
    gap: var(--space-3);
    padding: var(--space-4);
  }
  fieldset {
    margin: 0;
    padding: 0;
    border: 0;
    display: grid;
    gap: var(--space-2);
    min-width: 0;
  }
  legend {
    padding: 0;
    font-size: var(--type-title-size);
    line-height: var(--type-title-line);
    font-weight: var(--font-weight-semibold);
  }
  .hint {
    margin: 0;
  }
  .options {
    display: grid;
    gap: var(--space-2);
  }
  .option {
    position: relative;
    display: flex;
    align-items: center;
    gap: var(--space-3);
    padding: var(--space-2) var(--space-3);
    border-radius: var(--radius-lg);
    border: 1px solid var(--color-fog-border);
    background: var(--color-fog-surface);
    cursor: pointer;
    transition: border-color var(--motion-duration-fast) var(--motion-ease-standard);
  }
  .option:hover {
    border-color: var(--color-fog-border-strong);
  }
  .option.selected {
    border-color: var(--color-focus-ring);
    box-shadow: 0 0 0 1px var(--color-focus-ring);
  }
  .option:has(input:focus-visible) {
    outline: 2px solid var(--color-focus-ring);
    outline-offset: 2px;
  }
  /* The whole card is the control; the native dot is visually hidden but still focusable. */
  input {
    position: absolute;
    opacity: 0;
    width: 1px;
    height: 1px;
    margin: 0;
  }
  .text {
    display: grid;
    gap: 2px;
    min-width: 0;
  }
  .name {
    font-weight: var(--font-weight-semibold);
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
