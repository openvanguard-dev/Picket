<!--
  A permission request: the exact tool input, untruncated, in mono (scrollable).
  Allow is never pre-focused; Deny asks for an optional note first.
-->
<script lang="ts">
  import { agentName } from "../copy";
  import { cardShortcut } from "../keys";
  import type { Decision, Request } from "../protocol";
  import CardHead from "./CardHead.svelte";
  import DenyForm from "./DenyForm.svelte";

  interface Props {
    request: Request;
    now: number;
    busy?: boolean;
    failed?: boolean;
    onrespond: (decision: Decision) => void;
  }
  let { request, now, busy = false, failed = false, onrespond }: Props = $props();

  let denying = $state(false);
  const titleId = $derived(`title-${request.id}`);
  const perm = $derived(request.permission);
  const input = $derived((perm?.input ?? {}) as Record<string, unknown>);
  const command = $derived(typeof input.command === "string" ? input.command : undefined);
  const description = $derived(typeof input.description === "string" ? input.description : undefined);
  const json = $derived(JSON.stringify(perm?.input ?? null, null, 2));

  const allow = () => onrespond({ kind: "allow" });
  const deny = (message: string | undefined) =>
    onrespond(message ? { kind: "deny", message } : { kind: "deny" });
  const defer = () => onrespond({ kind: "defer" });

  function onkeydown(e: KeyboardEvent) {
    if (busy) return;
    const k = cardShortcut(e);
    if (!k) return;
    e.preventDefault();
    if (k === "allow") allow();
    else if (k === "deny") denying = true;
    else defer();
  }
</script>

<!-- Cards are focus targets for j/k navigation and carry the a/d/t shortcuts. -->
<!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
<article
  class="card"
  data-card
  data-kind="permission"
  data-request-id={request.id}
  tabindex="0"
  aria-labelledby={titleId}
  {onkeydown}
>
  <CardHead {request} mood="needs-permission" {now} {titleId} />

  {#if perm}
    <p class="caption muted">{perm.tool}{description ? `: ${description}` : ""}</p>
    {#if command !== undefined}
      <!-- svelte-ignore a11y_no_noninteractive_tabindex (scrollable region must be keyboard-reachable) -->
      <pre class="cmd" tabindex="0" aria-label="Command"><span class="prompt" aria-hidden="true">$ </span>{command}</pre>
      {#if Object.keys(input).length > (description ? 2 : 1)}
        <details class="more">
          <summary>Show full input</summary>
          <!-- svelte-ignore a11y_no_noninteractive_tabindex (scrollable region must be keyboard-reachable) -->
          <pre class="cmd" tabindex="0" aria-label="Full tool input">{json}</pre>
        </details>
      {/if}
    {:else}
      <!-- svelte-ignore a11y_no_noninteractive_tabindex (scrollable region must be keyboard-reachable) -->
      <pre class="cmd" tabindex="0" aria-label="Tool input">{json}</pre>
    {/if}
  {/if}

  {#if denying}
    <DenyForm
      agent={agentName(request.session.agent)}
      verb="Deny"
      {busy}
      onsubmit={deny}
      oncancel={() => (denying = false)}
    />
  {:else}
    <div class="actions">
      <button type="button" class="btn btn-allow" disabled={busy} onclick={allow}>Allow</button>
      <button type="button" class="btn btn-deny" disabled={busy} onclick={() => (denying = true)}>Deny</button>
      <button type="button" class="btn btn-quiet" disabled={busy} onclick={defer}>Answer in terminal</button>
    </div>
  {/if}

  {#if failed}
    <p class="caption error" role="alert">Picket couldn't send that. Answer in your terminal instead.</p>
  {/if}
  <p class="caption muted">Your terminal is asking too. Nothing runs without you.</p>
</article>
