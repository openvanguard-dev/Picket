<script lang="ts">
  import App from "$lib/components/App.svelte";
  import { createTransport } from "$lib/transport";

  const transport = createTransport();
</script>

<App {transport} />
