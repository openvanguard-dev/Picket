<!--
  Pip, inlined from design/pip/pip.svg (single source, imported raw). The UI only sets
  data-mood (state) and data-skin (character theme) on the root <svg>; the embedded style
  picks the layers. Pip is decorative: the state label always sits next to it
  (spec/ui-guidelines.md §4).
-->
<script lang="ts">
  import pipSource from "../../../../../design/pip/pip.svg?raw";
  import type { Mood } from "../protocol";
  import { skin as currentSkin } from "../settings";
  import type { Skin } from "../skins";

  interface Props {
    mood: Mood;
    size?: number;
    /** Hold the static pose: only the most urgent Pip on screen may loop. */
    still?: boolean;
    /** Character theme; defaults to the one the user picked. */
    skin?: Skin;
  }
  let { mood, size = 48, still = false, skin }: Props = $props();
  const themed = $derived(skin ?? $currentSkin);

  const body = pipSource
    .replace(/<title>[\s\S]*?<\/title>\s*/, "")
    .replace(/<!--[\s\S]*?-->\s*/g, "");

  const markup = $derived(
    body.replace(
      /<svg\b[^>]*>/,
      `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 160 160" width="${size}" height="${size}" class="pip" data-skin="${themed}" data-mood="${mood}" aria-hidden="true" focusable="false">`,
    ),
  );
</script>

<span class="pip-wrap" class:still style:width="{size}px" style:height="{size}px">{@html markup}</span>

<style>
  .pip-wrap {
    display: inline-block;
    flex: none;
    line-height: 0;
  }
  .still :global(svg.pip *) {
    animation: none !important;
  }
</style>
