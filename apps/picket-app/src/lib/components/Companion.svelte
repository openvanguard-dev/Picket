<!--
  Companion Pip: lives in a small transparent window in a screen corner. Shows the
  oldest waiting request in a speech bubble, cheers when a turn finishes, and reacts to
  pokes. Answers go through the same `respond` as the popover; the terminal prompt stays
  live, and the first answer wins.
-->
<script lang="ts">
  import { onMount, tick } from "svelte";
  import { badge, breakdown, totals } from "../activity";
  import { agentName, budgetText, projectName, terminalName } from "../copy";
  import { MOOD_INFO, sessionMood } from "../moods";
  import type { Decision, Mood, Request } from "../protocol";
  import { PIP_POINTS, settings } from "../settings";
  import { createStore } from "../store";
  import type { Transport } from "../transport";
  import Pip from "./Pip.svelte";
  import StateBadge from "./StateBadge.svelte";

  /** Window and audio actions; Tauri commands in the app, stubs in tests. */
  export interface CompanionHost {
    resize(width: number, height: number): void;
    showPopover(): void;
    openMenu(): void;
    startDragging(): void;
    chirp(): void;
  }

  interface Props {
    transport: Transport;
    host: CompanionHost;
    /** Retry delay while the daemon is unreachable, in ms. */
    retryMs?: number;
  }
  let { transport, host, retryMs = 5000 }: Props = $props();

  const store = createStore();
  const mood = store.mood;

  /** A short-lived bubble or pose that isn't a waiting request. */
  type Flash = { kind: "done" | "denied" | "timeout" | "poke"; text: string; mood: Mood } | null;
  let flash = $state<Flash>(null);
  let flashTimer: ReturnType<typeof setTimeout> | undefined;
  let hop = $state(false);
  let busy = $state(false);
  let failed = $state(false);
  let now = $state(Date.now());
  let root: HTMLElement | undefined = $state();

  const current: Request | undefined = $derived($store.pending[0]);
  /** The bubble's badge describes the request it shows, not the overall state. */
  const REQUEST_MOOD: Record<Request["kind"], Mood> = {
    permission: "needs-permission",
    question: "asking",
    plan: "plan-review",
  };
  const waitingMore = $derived(Math.max(0, $store.pending.length - 1));
  const pipSize = $derived(PIP_POINTS[$settings.size]);
  const top = $derived($settings.corner.startsWith("top"));
  const left = $derived($settings.corner.endsWith("left"));
  const pipMood: Mood = $derived(current ? REQUEST_MOOD[current.kind] : (flash?.mood ?? $mood));
  const still = $derived($settings.animation === "still");
  /** Read-only insight on Pip: running subagents and output tokens across sessions. */
  const usage = $derived(badge(totals($store.sessions), $settings.usage));

  function show(next: NonNullable<Flash>, ms: number) {
    clearTimeout(flashTimer);
    flash = next;
    flashTimer = setTimeout(() => (flash = null), ms);
  }

  function verb(req: Request): string {
    const tool = req.permission?.tool ?? "";
    if (tool === "Bash" || tool === "shell" || tool === "exec_command") return "run a command";
    if (["Write", "Edit", "MultiEdit", "NotebookEdit", "apply_patch"].includes(tool)) return "edit a file";
    if (tool === "WebFetch" || tool === "WebSearch") return "use the web";
    return `use ${tool || "a tool"}`;
  }

  const SHELL_TOOLS = ["Bash", "shell", "exec_command"];

  /**
   * The exact command when the bubble can show everything being approved: a shell tool
   * whose input is the command (plus harmless display fields). Anything else, such as a
   * file edit or an MCP call, has input the bubble can't show in full, so it opens in
   * the popover instead of offering one-click approval.
   */
  function shellCommand(req: Request): string | undefined {
    const perm = req.permission;
    if (!perm || !SHELL_TOOLS.includes(perm.tool)) return undefined;
    const input = perm.input as Record<string, unknown> | null;
    if (!input || typeof input.command !== "string") return undefined;
    const harmless = ["command", "description", "timeout", "run_in_background"];
    return Object.keys(input).every((k) => harmless.includes(k)) ? input.command : undefined;
  }

  /** A short pointer to what's affected, for requests that open in the popover. */
  function target(req: Request): string {
    const input = req.permission?.input as Record<string, unknown> | undefined;
    if (typeof input?.file_path === "string") return input.file_path;
    return req.permission?.summary ?? "";
  }

  /** Questions Pip can answer in a bubble: one question, single choice. */
  const simpleQuestion = $derived(
    current?.kind === "question" &&
      current.question?.questions.length === 1 &&
      !current.question.questions[0].multiSelect,
  );

  function secondsLeft(req: Request): number {
    return Math.max(0, Math.ceil((Date.parse(req.ts) + req.timeoutMs - now) / 1000));
  }

  async function respond(decision: Decision) {
    if (!current || busy) return;
    busy = true;
    failed = false;
    try {
      await transport.respond(current.id, decision);
    } catch {
      failed = true;
      store.raise("error");
    } finally {
      busy = false;
    }
  }

  function answer(label: string) {
    const q = current?.question?.questions[0];
    if (q) respond({ kind: "answer", answers: { [q.question]: label } });
  }

  // Click vs drag: a press that moves more than a few points drags the window.
  let press: { x: number; y: number } | null = null;
  let dragged = false;
  function onpointerdown(e: PointerEvent) {
    if (e.button !== 0) return;
    press = { x: e.screenX, y: e.screenY };
    dragged = false;
  }
  function onpointermove(e: PointerEvent) {
    if (!press || dragged) return;
    if (Math.hypot(e.screenX - press.x, e.screenY - press.y) > 4) {
      dragged = true;
      press = null;
      host.startDragging();
    }
  }
  function onpointerup() {
    press = null;
  }
  function poke() {
    if (dragged) return;
    hop = false;
    requestAnimationFrame(() => (hop = true));
    if (current) return;
    const n = $store.sessions.length;
    show(
      {
        kind: "poke",
        mood: "idle",
        text: n === 0 ? "Hi! Nothing to watch yet." : `Hi! I'm watching ${n} session${n === 1 ? "" : "s"}.`,
      },
      5000,
    );
  }
  function oncontextmenu(e: MouseEvent) {
    e.preventDefault();
    host.openMenu();
  }

  onMount(() => {
    const unsubscribe = transport.onMessage((m) => {
      store.dispatch(m);
      if (m.type === "request-added" && $settings.sounds) host.chirp();
      if (m.type === "event-added" && m.event.kind === "turn-done") {
        const where = projectName(m.event.session);
        const who = agentName(m.event.session.agent);
        const chatty = $settings.talk === "chatty";
        show({ kind: "done", mood: "done", text: chatty ? `Ta-da! ${who} finished in ${where}.` : "" }, chatty ? 6000 : 3000);
      }
      if (m.type === "request-resolved") {
        if (m.resolution === "denied") show({ kind: "denied", mood: "denied", text: "Got it. I told the agent not to do that." }, 3000);
        else if (m.reason === "timeout")
          show({ kind: "timeout", mood: "timeout", text: "No rush! I passed it back to your terminal." }, 4000);
      }
    });
    const unsubscribeConnection = transport.onConnection?.((connected) => {
      if (connected) load();
      else store.setConnected(false);
    });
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
    const clock = setInterval(() => (now = Date.now()), 1000);

    // Keep the window tight around what is shown: it catches clicks everywhere.
    const report = () => {
      if (!root) return;
      const r = root.getBoundingClientRect();
      host.resize(Math.ceil(r.width), Math.ceil(r.height));
    };
    const observer = typeof ResizeObserver === "undefined" ? undefined : new ResizeObserver(report);
    tick().then(() => {
      report();
      if (root) observer?.observe(root);
    });

    return () => {
      alive = false;
      unsubscribe();
      unsubscribeConnection?.();
      clearTimeout(retry);
      clearTimeout(flashTimer);
      clearInterval(clock);
      observer?.disconnect();
      store.destroy();
    };
  });
</script>

<div
  class="companion"
  class:top
  class:left
  data-motion={$settings.animation}
  style:--bubble-alpha={`${$settings.opacity}%`}
  bind:this={root}
>
  {#if current}
    <section class="bubble" aria-live="polite" aria-label="Waiting for you">
      <div class="head">
        <StateBadge mood={REQUEST_MOOD[current.kind]} />
        <span class="where caption">{projectName(current.session)}{terminalName(current.session) ? ` · ${terminalName(current.session)}` : ""}</span>
      </div>
      {#if current.kind === "permission"}
        <p class="say">Psst! {agentName(current.session.agent)} wants to {verb(current)}.</p>
        {@const command = shellCommand(current)}
        {#if command !== undefined}
          <pre class="cmd">$ {command}</pre>
          <div class="actions">
            <button type="button" class="btn yes" disabled={busy} onclick={() => respond({ kind: "allow" })}>Let it run</button>
            <button type="button" class="btn no" disabled={busy} onclick={() => respond({ kind: "deny" })}>Not this time</button>
            <button type="button" class="link" disabled={busy} onclick={() => respond({ kind: "defer" })}>Answer in terminal</button>
          </div>
        {:else}
          {#if target(current)}<pre class="cmd">{target(current)}</pre>{/if}
          <div class="actions">
            <button type="button" class="btn yes" onclick={() => host.showPopover()}>Review it</button>
            <button type="button" class="btn no" disabled={busy} onclick={() => respond({ kind: "deny" })}>Not this time</button>
            <button type="button" class="link" disabled={busy} onclick={() => respond({ kind: "defer" })}>Answer in terminal</button>
          </div>
        {/if}
        <p class="caption muted">Your terminal is asking too. Nothing runs without you.</p>
      {:else if current.kind === "question" && simpleQuestion}
        {@const q = current.question!.questions[0]}
        <p class="say">{agentName(current.session.agent)} asks:</p>
        <p class="q">{q.question}</p>
        <div class="options">
          {#each q.options as o (o.label)}
            <button type="button" class="btn option" disabled={busy} title={o.description ?? ""} onclick={() => answer(o.label)}>{o.label}</button>
          {/each}
        </div>
        <p class="caption muted">
          Back to your terminal in {secondsLeft(current)}s ·
          <button type="button" class="link inline" disabled={busy} onclick={() => respond({ kind: "defer" })}>Answer in terminal</button>
        </p>
      {:else}
        <p class="say">
          {current.kind === "plan"
            ? `${agentName(current.session.agent)} has a plan ready.`
            : `${agentName(current.session.agent)} has a question with a few parts.`}
        </p>
        <div class="actions">
          <button type="button" class="btn yes" onclick={() => host.showPopover()}>Open it</button>
          <button type="button" class="link" disabled={busy} onclick={() => respond({ kind: "defer" })}>Answer in terminal</button>
        </div>
        <p class="caption muted">{budgetText(current.timeoutMs)}</p>
      {/if}
      {#if failed}<p class="caption error" role="alert">Picket couldn't send that. Try again, or answer in the terminal.</p>{/if}
    </section>
  {:else if flash && flash.text}
    <section class="bubble small" aria-live="polite">
      {#if flash.kind !== "poke"}<StateBadge mood={flash.mood} />{/if}
      <p class="say">{flash.text}</p>
      {#if flash.kind === "poke" && $store.sessions.length}
        <ul class="sessions">
          {#each $store.sessions.slice(0, 4) as s (s.agent + s.id)}
            {@const parts = breakdown(s, $settings.usage)}
            <li>
              <span class="row">
                <span>{projectName(s)} · {agentName(s.agent)}</span>
                <span class="pill" data-mood={sessionMood(s.state)}>{MOOD_INFO[sessionMood(s.state)].label}</span>
              </span>
              {#if parts.length}<span class="usage-line muted">{parts.join(" · ")}</span>{/if}
            </li>
          {/each}
        </ul>
      {/if}
      {#if flash.kind === "done" || flash.kind === "poke"}
        <button type="button" class="link" onclick={() => host.showPopover()}>Open the popover</button>
      {/if}
    </section>
  {/if}

  <!-- Pip: click to poke, drag to move, double-click for the popover, right-click for the menu. -->
  <button
    type="button"
    class="pip"
    class:hop
    aria-label={`Pip: ${MOOD_INFO[pipMood].label}${usage ? `, ${usage.label}` : ""}. Click for a status round-up, double-click to open Picket.`}
    onpointerdown={onpointerdown}
    onpointermove={onpointermove}
    onpointerup={onpointerup}
    onclick={poke}
    ondblclick={() => host.showPopover()}
    {oncontextmenu}
    onanimationend={() => (hop = false)}
  >
    {#if flash?.kind === "done" && !still}
      <span class="confetti" aria-hidden="true">
        <i></i><i></i><i></i><i></i><i></i><i></i>
      </span>
    {/if}
    <Pip mood={pipMood} size={pipSize} {still} />
    {#if waitingMore}<span class="more">+{waitingMore} waiting</span>{/if}
    {#if usage}<span class="usage" title={usage.label}>{usage.text}</span>{/if}
  </button>
</div>

<style>
  .companion {
    display: inline-flex;
    flex-direction: column;
    align-items: flex-end;
    gap: var(--space-2);
    padding: var(--space-2);
    max-width: 380px;
  }
  .companion.left {
    align-items: flex-start;
  }
  .companion.top {
    flex-direction: column-reverse;
  }
  .bubble {
    position: relative;
    width: 340px;
    display: grid;
    gap: var(--space-2);
    padding: var(--space-3) var(--space-4);
    border-radius: 22px;
    border: 3px solid var(--color-ink-800);
    background: color-mix(in srgb, var(--color-fog-surface) var(--bubble-alpha), transparent);
    color: var(--color-text-primary);
    box-shadow: 0 6px 0 rgba(15, 27, 45, 0.22);
    transform-origin: bottom right;
  }
  .bubble.small {
    width: 280px;
  }
  .left .bubble {
    transform-origin: bottom left;
  }
  @media (prefers-reduced-transparency: reduce) {
    .bubble {
      background: var(--color-fog-surface);
    }
  }
  .head {
    display: flex;
    align-items: center;
    gap: var(--space-2);
  }
  .where {
    margin-left: auto;
    color: var(--color-text-secondary);
  }
  .say {
    margin: 0;
    font-family: var(--font-fun);
    font-size: 19px;
    line-height: 24px;
    font-weight: 900;
    letter-spacing: -0.01em;
  }
  .q {
    margin: 0;
  }
  .cmd {
    margin: 0;
    max-height: 96px;
    overflow: auto;
    font-family: var(--font-mono);
    font-size: var(--type-mono-size);
    line-height: var(--type-mono-line);
    background: var(--color-fog-code);
    color: var(--color-text-code);
    border: 1.5px solid var(--color-fog-border);
    border-radius: 12px;
    padding: var(--space-2) var(--space-3);
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    user-select: text;
  }
  .actions,
  .options {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-2);
  }
  .btn {
    min-height: 40px;
    padding: 0 var(--space-4);
    border-radius: var(--radius-pill);
    font-family: var(--font-fun);
    font-size: 15px;
    font-weight: 900;
    cursor: pointer;
    transition: transform var(--motion-duration-instant) var(--motion-ease-standard);
  }
  .btn:active:not(:disabled) {
    transform: translateY(2px);
  }
  .btn:disabled {
    opacity: 0.6;
    cursor: default;
  }
  .yes {
    border: 2px solid #135a33;
    background: var(--color-signal-green-fill);
    color: var(--color-signal-green-on);
    box-shadow: 0 3px 0 #135a33;
  }
  .no {
    border: 2px solid var(--color-signal-red-text);
    background: var(--color-fog-surface);
    color: var(--color-signal-red-text);
    box-shadow: 0 3px 0 var(--color-signal-red-soft);
  }
  .option {
    border: 2px solid var(--color-ink-800);
    background: var(--color-fog-surface);
    color: var(--color-text-primary);
  }
  .link {
    border: 0;
    padding: 0;
    background: transparent;
    color: var(--color-dawn-text);
    font-weight: var(--font-weight-semibold);
    text-decoration: underline;
    text-underline-offset: 3px;
    cursor: pointer;
  }
  .link.inline {
    font: inherit;
  }
  .error {
    color: var(--color-signal-red-text);
  }
  .sessions {
    margin: 0;
    padding: 0;
    list-style: none;
    display: grid;
    gap: var(--space-1);
    font-size: var(--type-caption-size);
    line-height: var(--type-caption-line);
  }
  .sessions li {
    display: grid;
  }
  .sessions .row {
    display: flex;
    justify-content: space-between;
    gap: var(--space-2);
  }
  .usage-line {
    font-variant-numeric: tabular-nums;
    color: var(--color-text-secondary);
  }
  .pill {
    padding: 0 var(--space-2);
    border-radius: var(--radius-pill);
    background: var(--color-fog-raised);
    color: var(--color-text-secondary);
    font-weight: var(--font-weight-semibold);
  }
  .pip {
    position: relative;
    /* A column, so the usage badge sits below Pip in normal flow and the window's
       measured size (ResizeObserver on the root) includes it. */
    display: inline-flex;
    flex-direction: column;
    align-items: center;
    padding: 0;
    border: 0;
    background: transparent;
    cursor: grab;
    line-height: 0;
  }
  .pip:active {
    cursor: grabbing;
  }
  .more {
    position: absolute;
    top: 0;
    right: 0;
    padding: 2px var(--space-2);
    border-radius: var(--radius-pill);
    background: var(--color-ink-800);
    color: #ffffff;
    font-family: var(--font-fun);
    font-size: 12px;
    line-height: 16px;
    font-weight: 900;
    white-space: nowrap;
  }
  .usage {
    margin-top: var(--space-1);
    padding: 2px var(--space-2);
    border-radius: var(--radius-pill);
    border: 1.5px solid var(--color-ink-800);
    background: var(--color-fog-surface);
    color: var(--color-text-primary);
    font-family: var(--font-fun);
    font-size: 12px;
    line-height: 16px;
    font-weight: 900;
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }
  .confetti {
    position: absolute;
    inset: 0;
    pointer-events: none;
  }
  .confetti i {
    position: absolute;
    left: 50%;
    top: 30%;
    width: 8px;
    height: 8px;
    border-radius: 2px;
    background: var(--color-lantern-fill);
    opacity: 0;
  }
  .confetti i:nth-child(2n) {
    background: var(--color-dawn-fill);
  }
  .confetti i:nth-child(3n) {
    background: var(--color-signal-green-fill);
  }

  /* Motion: Lively pops and hops; Calm only fades; Still and Reduce Motion do nothing. */
  @media (prefers-reduced-motion: no-preference) {
    [data-motion="lively"] .bubble {
      animation: pop-in 320ms cubic-bezier(0.34, 1.56, 0.64, 1);
    }
    [data-motion="calm"] .bubble {
      animation: fade-in var(--motion-duration-slow) var(--motion-ease-enter);
    }
    [data-motion="lively"] .pip.hop {
      animation: hop 420ms cubic-bezier(0.34, 1.56, 0.64, 1);
    }
    [data-motion="lively"] .confetti i {
      animation: burst 1100ms ease-out forwards;
    }
    [data-motion="lively"] .confetti i:nth-child(1) { --dx: -48px; --dy: -60px; }
    [data-motion="lively"] .confetti i:nth-child(2) { --dx: 40px; --dy: -70px; animation-delay: 60ms; }
    [data-motion="lively"] .confetti i:nth-child(3) { --dx: -70px; --dy: -20px; animation-delay: 120ms; }
    [data-motion="lively"] .confetti i:nth-child(4) { --dx: 64px; --dy: -30px; animation-delay: 40ms; }
    [data-motion="lively"] .confetti i:nth-child(5) { --dx: -20px; --dy: -84px; animation-delay: 160ms; }
    [data-motion="lively"] .confetti i:nth-child(6) { --dx: 18px; --dy: -90px; animation-delay: 100ms; }
  }
  @keyframes pop-in {
    from { opacity: 0; transform: scale(0.6) translateY(12px); }
    to { opacity: 1; transform: none; }
  }
  @keyframes fade-in {
    from { opacity: 0; }
    to { opacity: 1; }
  }
  @keyframes hop {
    0%, 100% { transform: translateY(0); }
    40% { transform: translateY(-14px) rotate(-3deg); }
    70% { transform: translateY(0) scaleY(0.94); }
  }
  @keyframes burst {
    0% { opacity: 1; transform: translate(0, 0) rotate(0); }
    100% { opacity: 0; transform: translate(var(--dx), var(--dy)) rotate(220deg); }
  }
</style>
