<!-- A plan to review. The markdown is shown as-is, preformatted. -->
<script lang="ts">
  import { agentName, budgetText } from "../copy";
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

  let rejecting = $state(false);
  const titleId = $derived(`title-${request.id}`);

  const approve = () => onrespond({ kind: "allow" });
  const reject = (message: string | undefined) =>
    onrespond(message ? { kind: "deny", message } : { kind: "deny" });
  const defer = () => onrespond({ kind: "defer" });

  function onkeydown(e: KeyboardEvent) {
    if (busy) return;
    const k = cardShortcut(e);
    if (!k) return;
    e.preventDefault();
    if (k === "allow") approve();
    else if (k === "deny") rejecting = true;
    else defer();
  }
</script>

<!-- Cards are focus targets for j/k navigation and carry the a/d/t shortcuts. -->
<!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
<article
  class="card"
  data-card
  data-kind="plan"
  data-request-id={request.id}
  tabindex="0"
  aria-labelledby={titleId}
  {onkeydown}
>
  <CardHead {request} mood="plan-review" {now} {titleId} />
  <p class="caption muted">Take a look before it starts.</p>
  <!-- svelte-ignore a11y_no_noninteractive_tabindex (scrollable region must be keyboard-reachable) -->
  <pre class="cmd plan" tabindex="0" aria-label="Plan">{request.plan?.markdown ?? ""}</pre>

  {#if rejecting}
    <DenyForm
      agent={agentName(request.session.agent)}
      verb="Reject"
      {busy}
      onsubmit={reject}
      oncancel={() => (rejecting = false)}
    />
  {:else}
    <div class="actions">
      <button type="button" class="btn btn-allow" disabled={busy} onclick={approve}>Approve</button>
      <button type="button" class="btn btn-deny" disabled={busy} onclick={() => (rejecting = true)}>Reject</button>
      <button type="button" class="btn btn-quiet" disabled={busy} onclick={defer}>Answer in terminal</button>
    </div>
  {/if}

  {#if failed}
    <p class="caption error" role="alert">Picket couldn't send that. Answer in your terminal instead.</p>
  {/if}
  <p class="caption muted">
    If you don't answer in {budgetText(request.timeoutMs)}, the plan goes back to your terminal.
  </p>
</article>
