<script lang="ts">
  // Single source of design tokens: imported straight from the repo's design/ folder.
  import "../../../../design/tokens.css";
  import "$lib/styles/app.css";

  let { children } = $props();
</script>

{@render children()}
