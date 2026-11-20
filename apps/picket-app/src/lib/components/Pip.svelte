<!--
  Pip, inlined from design/pip/pip.svg (the meerkat) or design/pip/pip-anime.svg (the
  anime characters), both single sources imported raw. The UI only sets data-mood (state)
  plus data-skin (meerkat outfit) or data-character and data-theme (anime) on the root
  <svg>; the embedded style picks the layers. Pip is decorative: the state label always
  sits next to it (spec/ui-guidelines.md §4).
-->
<script lang="ts">
  import meerkatSource from "../../../../../design/pip/pip.svg?raw";
  import animeSource from "../../../../../design/pip/pip-anime.svg?raw";
  import { isAnime, type Character, type Theme } from "../characters";
  import type { Mood } from "../protocol";
  import { character as currentCharacter, skin as currentSkin, theme as currentTheme } from "../settings";
  import type { Skin } from "../skins";

  interface Props {
    mood: Mood;
    size?: number;
    /** Hold the static pose: only the most urgent Pip on screen may loop. */
    still?: boolean;
    /** Meerkat or anime character; defaults to the one the user picked. */
    character?: Character;
    /** Meerkat outfit; defaults to the one the user picked. */
    skin?: Skin;
    /** Anime colour theme; defaults to the one the user picked. */
    theme?: Theme;
  }
  let { mood, size = 48, still = false, character, skin, theme }: Props = $props();
  const who = $derived(character ?? $currentCharacter);
  const outfit = $derived(skin ?? $currentSkin);
  const colours = $derived(theme ?? $currentTheme);

  const clean = (source: string) =>
    source.replace(/<title>[\s\S]*?<\/title>\s*/, "").replace(/<!--[\s\S]*?-->\s*/g, "");
  const meerkat = clean(meerkatSource);
  const anime = clean(animeSource);

  const root = (cls: string, attrs: string) =>
    `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 160 160" width="${size}" height="${size}" class="${cls}" ${attrs} data-mood="${mood}" aria-hidden="true" focusable="false">`;

  const markup = $derived(
    isAnime(who)
      ? anime.replace(/<svg\b[^>]*>/, root("pipa", `data-character="${who}" data-theme="${colours}"`))
      : meerkat.replace(/<svg\b[^>]*>/, root("pip", `data-skin="${outfit}"`)),
  );
</script>

<span class="pip-wrap" class:still style:width="{size}px" style:height="{size}px">{@html markup}</span>

<style>
  .pip-wrap {
    display: inline-block;
    flex: none;
    line-height: 0;
  }
  .still :global(:is(svg.pip, svg.pipa) *) {
    animation: none !important;
  }
</style>
