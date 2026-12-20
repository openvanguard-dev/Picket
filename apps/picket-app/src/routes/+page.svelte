<script lang="ts">
  import { onMount } from "svelte";
  import App from "#lib/components/App.svelte";
  import Companion from "#lib/components/Companion.svelte";
  import { createHost, currentView } from "#lib/host.ts";
  import { initSettings, settings } from "#lib/settings.ts";
  import { createTransport } from "#lib/transport.ts";

  // One frontend, two windows: the popover and the companion (by window label).
  const view = currentView();
  const transport = createTransport();
  const host = createHost();

  onMount(() => {
    document.documentElement.dataset.view = view;
    initSettings();
    // The background opacity from Appearance, used by app.css and the bubbles.
    return settings.subscribe((s) => {
      document.documentElement.style.setProperty("--picket-bg-opacity", `${s.opacity}%`);
    });
  });
</script>

{#if view === "companion"}
  <Companion {transport} {host} />
{:else}
  <App {transport} />
{/if}
