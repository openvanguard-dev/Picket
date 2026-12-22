<!-- Live sessions grouped by agent, newest activity first. Row Pips stay still. -->
<script lang="ts">
  import { breakdown } from "../activity";
  import { agentProduct, ago, projectName, terminalName } from "../copy";
  import { sessionMood } from "../moods";
  import type { SessionView } from "../protocol";
  import { settings } from "../settings";
  import Pip from "./Pip.svelte";
  import StateBadge from "./StateBadge.svelte";

  let { sessions, now }: { sessions: SessionView[]; now: number } = $props();

  const groups = $derived.by(() => {
    const map = new Map<string, SessionView[]>();
    for (const s of sessions) {
      const list = map.get(s.agent) ?? [];
      list.push(s);
      map.set(s.agent, list);
    }
    return [...map.entries()].map(([agent, list]) => ({
      agent,
      list: [...list].sort((a, b) => Date.parse(b.lastEventAt) - Date.parse(a.lastEventAt)),
    }));
  });
</script>

<section class="sessions" aria-labelledby="sessions-h">
  <h2 id="sessions-h" class="eyebrow">Sessions</h2>
  {#each groups as g (g.agent)}
    <div class="group" role="group" aria-label={agentProduct(g.agent)}>
      <h3 class="group-h">{agentProduct(g.agent)}</h3>
      <ul>
        {#each g.list as s (s.agent + s.id)}
          {@const term = terminalName(s)}
          {@const usage = breakdown(s, $settings.usage)}
          <li class="row" data-session-id={s.id}>
            <Pip mood={sessionMood(s.state)} size={32} still />
            <div class="grow">
              <span class="project">{projectName(s)}</span>
              <span class="caption muted">{[s.branch, term, ago(s.lastEventAt, now)].filter(Boolean).join(" · ")}</span>
              {#if usage.length}<span class="caption muted usage" data-testid="session-usage">{usage.join(" · ")}</span>{/if}
            </div>
            <StateBadge mood={sessionMood(s.state)} />
          </li>
        {/each}
      </ul>
    </div>
  {/each}
</section>

<style>
  .sessions {
    display: grid;
    gap: var(--space-2);
  }
  .group {
    display: grid;
    gap: var(--space-1);
  }
  .group-h {
    margin: 0;
    font-size: var(--type-label-size);
    line-height: var(--type-label-line);
    font-weight: var(--font-weight-semibold);
    color: var(--color-text-secondary);
  }
  ul {
    list-style: none;
    margin: 0;
    padding: 0;
    background: var(--color-fog-surface);
    border: 1px solid var(--color-fog-border);
    border-radius: var(--radius-lg);
    box-shadow: var(--elevation-1);
  }
  .row {
    display: flex;
    align-items: center;
    gap: var(--space-3);
    padding: var(--space-2) var(--space-3);
  }
  .row + .row {
    border-top: 1px solid var(--color-fog-border);
  }
  .grow {
    flex: 1;
    min-width: 0;
    display: grid;
  }
  .project {
    font-weight: var(--font-weight-semibold);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .usage {
    font-variant-numeric: tabular-nums;
  }
  .grow .caption {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
</style>
