<!--
  The popover: header (Pip + required label + pending count + Appearance button),
  the pending queue (oldest first), then sessions. Keyboard: ↑/↓ or j/k move between
  cards, a = allow, d = deny, t = answer in terminal, Enter sends a question's answer.
  Shortcuts pause while the Appearance panel is open.
-->
<script lang="ts">
  import { onMount, tick } from "svelte";
  import { moodCopy } from "../copy";
  import { hasModifier, isEditable } from "../keys";
  import type { Decision, Request } from "../protocol";
  import { createStore } from "../store";
  import type { Transport } from "../transport";
  import Pip from "./Pip.svelte";
  import PermissionCard from "./PermissionCard.svelte";
  import PlanCard from "./PlanCard.svelte";
  import QuestionCard from "./QuestionCard.svelte";
  import SessionsList from "./SessionsList.svelte";
  import StateBadge from "./StateBadge.svelte";
  import Appearance from "./Appearance.svelte";
  import { listen } from "@tauri-apps/api/event";
  import { isTauri } from "@tauri-apps/api/core";

  interface Props {
    transport: Transport;
    /** Retry delay while the daemon is unreachable, in ms. */
    retryMs?: number;
  }
  let { transport, retryMs = 5000 }: Props = $props();

  const store = createStore();
  const mood = store.mood;

  let now = $state(Date.now());
  let picking = $state(false);
  let themeButton: HTMLButtonElement | undefined = $state();

  async function closePicker() {
    picking = false;
    await tick();
    themeButton?.focus();
  }
  let busy: Record<string, boolean> = $state({});
  let failed: Record<string, boolean> = $state({});
  let queueEl: HTMLElement | undefined = $state();
  let lastIndex = -1;

  const hero = $derived(
    ($mood === "no-sessions" || $mood === "offline") &&
      $store.sessions.length === 0 &&
      $store.pending.length === 0,
  );

  onMount(() => {
    let stopAppearance: (() => void) | undefined;
    if (isTauri()) {
      listen("picket://open-appearance", () => (picking = true)).then((un) => (stopAppearance = un));
    }
    const unsubscribe = transport.onMessage((m) => store.dispatch(m));
    let retry: ReturnType<typeof setTimeout> | undefined;
    let alive = true;
    const load = async () => {
      try {
        const snap = await transport.snapshot();
        if (alive) store.dispatch({ type: "snapshot", ...snap });
      } catch {
        if (!alive) return;
        store.setConnected(false);
        retry = setTimeout(load, retryMs);
      }
    };
    load();
    // Live reachability: drop everything when the daemon goes away, reload when it is back.
    const unsubscribeConnection = transport.onConnection?.((connected) => {
      if (!alive) return;
      if (connected) {
        clearTimeout(retry);
        load();
      } else {
        store.setConnected(false);
      }
    });
    const clock = setInterval(() => (now = Date.now()), 1000);
    return () => {
      alive = false;
      unsubscribe();
      unsubscribeConnection?.();
      stopAppearance?.();
      clearTimeout(retry);
      clearInterval(clock);
      store.destroy();
    };
  });

  async function respond(req: Request, decision: Decision) {
    if (busy[req.id]) return;
    busy[req.id] = true;
    failed[req.id] = false;
    try {
      await transport.respond(req.id, decision);
    } catch {
      failed[req.id] = true;
      store.raise("error");
    } finally {
      busy[req.id] = false;
    }
  }

  function cards(): HTMLElement[] {
    return queueEl ? [...queueEl.querySelectorAll<HTMLElement>("[data-card]")] : [];
  }

  function move(delta: number) {
    const list = cards();
    if (!list.length) return;
    const active = document.activeElement;
    const cur = list.findIndex((c) => active instanceof Node && c.contains(active));
    const next = cur < 0 ? (delta > 0 ? 0 : list.length - 1) : Math.min(list.length - 1, Math.max(0, cur + delta));
    list[next].focus();
    list[next].scrollIntoView?.({ block: "nearest" });
  }

  function onkeydown(e: KeyboardEvent) {
    if (picking || hasModifier(e) || isEditable(e.target)) return;
    const arrow = e.key === "ArrowDown" || e.key === "ArrowUp";
    // Arrow keys belong to radio groups and other inputs.
    if (arrow && e.target instanceof HTMLInputElement) return;
    if (e.key === "ArrowDown" || e.key === "j") {
      e.preventDefault();
      move(1);
    } else if (e.key === "ArrowUp" || e.key === "k") {
      e.preventDefault();
      move(-1);
    }
  }

  function onfocusin(e: FocusEvent) {
    lastIndex = cards().findIndex((c) => e.target instanceof Node && c.contains(e.target));
  }

  // When the focused card is answered and leaves, put focus on the card that took its place.
  $effect(() => {
    void $store.pending.length;
    tick().then(() => {
      const active = document.activeElement;
      if (lastIndex < 0 || (active && active !== document.body)) return;
      const list = cards();
      if (list.length) list[Math.min(lastIndex, list.length - 1)].focus();
    });
  });
</script>

<svelte:window {onkeydown} />

<div class="app" data-mood={$mood}>
  <header class="top">
    {#if hero}
      <p class="wordmark">Picket</p>
    {:else}
      <Pip mood={$mood} size={48} />
      <div class="status" role="status" aria-live="polite">
        <StateBadge mood={$mood} />
        <p class="copy">{moodCopy($mood, $store)}</p>
      </div>
      {#if $store.pending.length}
        <span class="count" data-testid="pending-count">{$store.pending.length} waiting</span>
      {/if}
    {/if}
    <button
      type="button"
      class="theme-button"
      aria-label="Appearance"
      aria-expanded={picking}
      title="Appearance"
      bind:this={themeButton}
      onclick={() => (picking ? closePicker() : (picking = true))}
    >
      <svg class="ico" viewBox="0 0 16 16" width="16" height="16" aria-hidden="true" focusable="false">
        <path d="M5.5 2.5 3 3.8 1.8 7l2 .9V13.5h8.4V7.9l2-.9L13 3.8l-2.5-1.3a2.5 2.5 0 0 1-5 0Z" />
      </svg>
    </button>
  </header>

  <main class="body">
    {#if picking}
      <Appearance mood={$mood} ondone={closePicker} />
    {:else if hero}
      <div class="empty" role="status" aria-live="polite">
        <Pip mood={$mood} size={160} />
        <StateBadge mood={$mood} />
        <p class="copy">{moodCopy($mood, $store)}</p>
      </div>
    {:else}
      {#if $store.pending.length}
        <section class="queue" aria-label="Waiting for you" bind:this={queueEl} {onfocusin}>
          {#each $store.pending as req (req.id)}
            {#if req.kind === "permission"}
              <PermissionCard request={req} {now} busy={busy[req.id]} failed={failed[req.id]} onrespond={(d) => respond(req, d)} />
            {:else if req.kind === "question"}
              <QuestionCard request={req} {now} busy={busy[req.id]} failed={failed[req.id]} onrespond={(d) => respond(req, d)} />
            {:else}
              <PlanCard request={req} {now} busy={busy[req.id]} failed={failed[req.id]} onrespond={(d) => respond(req, d)} />
            {/if}
          {/each}
        </section>
      {/if}
      {#if $store.sessions.length}
        <SessionsList sessions={$store.sessions} {now} />
      {/if}
    {/if}
  </main>

  {#if $store.pending.length && !picking}
    <footer class="keys caption muted" aria-hidden="true">
      <span><kbd>j</kbd><kbd>k</kbd> move</span>
      <span><kbd>a</kbd> allow</span>
      <span><kbd>d</kbd> deny</span>
      <span><kbd>t</kbd> terminal</span>
      <span><kbd>↵</kbd> send</span>
    </footer>
  {/if}
</div>

<style>
  .app {
    height: 100vh;
    display: flex;
    flex-direction: column;
    /* The page background (app.css) follows the Appearance opacity. */
    background: transparent;
  }
  .top {
    display: flex;
    align-items: center;
    gap: var(--space-3);
    padding: var(--space-3) var(--space-4);
    background: color-mix(in srgb, var(--color-fog-surface) var(--picket-bg-opacity), transparent);
    border-bottom: 1px solid var(--color-fog-border);
  }
  .wordmark {
    margin: 0;
    font-size: var(--type-title-size);
    line-height: var(--type-title-line);
    font-weight: var(--font-weight-bold);
    letter-spacing: var(--type-tracking-tight);
  }
  .status {
    flex: 1;
    min-width: 0;
    display: grid;
    gap: var(--space-1);
  }
  .copy {
    margin: 0;
    font-size: var(--type-label-size);
    line-height: var(--type-label-line);
    color: var(--color-text-secondary);
  }
  .theme-button {
    flex: none;
    margin-left: auto;
    display: inline-grid;
    place-items: center;
    width: 32px;
    height: 32px;
    border-radius: var(--radius-md);
    border: 1px solid transparent;
    background: transparent;
    color: var(--color-text-secondary);
    cursor: pointer;
  }
  .theme-button:hover,
  .theme-button[aria-expanded="true"] {
    background: var(--color-fog-raised);
    color: var(--color-text-primary);
  }
  .theme-button:focus-visible {
    outline: 2px solid var(--color-focus-ring);
    outline-offset: 2px;
  }
  .ico {
    width: 16px;
    height: 16px;
    fill: none;
    stroke: currentColor;
    stroke-width: 1.5;
    stroke-linecap: round;
    stroke-linejoin: round;
  }
  .count {
    flex: none;
    align-self: flex-start;
    padding: 1px var(--space-2);
    border-radius: var(--radius-pill);
    background: var(--color-lantern-soft);
    color: var(--color-lantern-text);
    box-shadow: inset 0 0 0 1px var(--color-lantern-edge);
    font-size: var(--type-caption-size);
    line-height: var(--type-caption-line);
    font-weight: var(--font-weight-semibold);
  }
  .body {
    flex: 1;
    overflow-y: auto;
    padding: var(--space-3) var(--space-4) var(--space-4);
    display: grid;
    align-content: start;
    gap: var(--space-4);
  }
  .queue {
    display: grid;
    gap: var(--space-3);
  }
  .empty {
    display: grid;
    justify-items: center;
    text-align: center;
    gap: var(--space-3);
    padding-top: var(--space-10);
  }
  .empty .copy {
    max-width: 32ch;
    font-size: var(--type-body-size);
    line-height: var(--type-body-line);
  }
  .keys {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-1) var(--space-3);
    padding: var(--space-2) var(--space-4);
    border-top: 1px solid var(--color-fog-border);
    background: color-mix(in srgb, var(--color-fog-surface) var(--picket-bg-opacity), transparent);
  }
  kbd {
    font-family: var(--font-mono);
    font-size: var(--type-caption-size);
    padding: 0 var(--space-1);
    margin-right: 2px;
    border-radius: var(--radius-sm);
    border: 1px solid var(--color-fog-border);
    background: var(--color-fog-raised);
    color: var(--color-text-primary);
  }
</style>
