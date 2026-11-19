<!-- Shared top of a request card: still 48 px Pip, state label, title, terminal and age. -->
<script lang="ts">
  import { requestTitle, shortAge, terminalName, agentProduct } from "../copy";
  import type { Mood, Request } from "../protocol";
  import Pip from "./Pip.svelte";
  import StateBadge from "./StateBadge.svelte";

  interface Props {
    request: Request;
    mood: Mood;
    now: number;
    titleId: string;
  }
  let { request, mood, now, titleId }: Props = $props();
  const term = $derived(terminalName(request.session));
</script>

<div class="head">
  <Pip {mood} size={48} still />
  <div class="text">
    <StateBadge {mood} />
    <h3 class="title" id={titleId}>{requestTitle(request)}</h3>
    <p class="meta">
      <span>{agentProduct(request.session.agent)}</span>
      {#if request.session.branch}<span class="mono">{request.session.branch}</span>{/if}
      {#if term}<span>Terminal: {term}</span>{/if}
      <span>Waiting {shortAge(request.ts, now)}</span>
    </p>
  </div>
</div>

<style>
  .head {
    display: flex;
    gap: var(--space-3);
    align-items: flex-start;
  }
  .text {
    display: grid;
    gap: var(--space-1);
    min-width: 0;
  }
  .title {
    margin: 0;
    font-size: var(--type-body-size);
    line-height: var(--type-body-line);
    font-weight: var(--font-weight-semibold);
    letter-spacing: var(--type-tracking-tight);
  }
  .meta {
    margin: 0;
    display: flex;
    flex-wrap: wrap;
    gap: 0 var(--space-3);
    font-size: var(--type-caption-size);
    line-height: var(--type-caption-line);
    color: var(--color-text-secondary);
  }
  .mono {
    font-family: var(--font-mono);
  }
</style>
