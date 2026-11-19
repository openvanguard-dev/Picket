<script lang="ts">
  import { ICON_PATHS } from "../moods";
  import type { Mood } from "../protocol";

  let { mood }: { mood: Mood } = $props();
</script>

<svg class="ico" viewBox="0 0 16 16" width="16" height="16" aria-hidden="true" focusable="false"
  >{@html ICON_PATHS[mood]}</svg
>

<style>
  .ico {
    width: 16px;
    height: 16px;
    flex: none;
    fill: none;
    stroke: currentColor;
    stroke-width: 1.5;
    stroke-linecap: round;
    stroke-linejoin: round;
  }
  .ico :global(.dot) {
    fill: currentColor;
    stroke: none;
  }
</style>
