<!-- The required state label plus its icon, in the state's colour role. -->
<script lang="ts">
  import { MOOD_INFO } from "../moods";
  import type { Mood } from "../protocol";
  import Icon from "./Icon.svelte";

  let { mood }: { mood: Mood } = $props();
  const info = $derived(MOOD_INFO[mood]);
</script>

<span class="badge" data-tone={info.tone} data-state-label={mood}><Icon {mood} /><span>{info.label}</span></span>

<style>
  .badge {
    display: inline-flex;
    align-items: center;
    gap: var(--space-1);
    width: fit-content;
    padding: 1px var(--space-2) 1px var(--space-1);
    border-radius: var(--radius-pill);
    font-size: var(--type-label-size);
    line-height: var(--type-label-line);
    font-weight: var(--font-weight-semibold);
    white-space: nowrap;
  }
  [data-tone="fog"] {
    background: var(--color-fog-raised);
    color: var(--color-text-secondary);
  }
  [data-tone="dawn"] {
    background: var(--color-dawn-soft);
    color: var(--color-dawn-text);
  }
  [data-tone="lantern"] {
    background: var(--color-lantern-soft);
    color: var(--color-lantern-text);
    box-shadow: inset 0 0 0 1px var(--color-lantern-edge);
  }
  [data-tone="green"] {
    background: var(--color-signal-green-soft);
    color: var(--color-signal-green-text);
  }
  [data-tone="red"] {
    background: var(--color-signal-red-soft);
    color: var(--color-signal-red-text);
  }
</style>
