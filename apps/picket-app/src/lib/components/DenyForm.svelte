<!-- Optional note sent with a deny / reject. Escape cancels. -->
<script lang="ts">
  import { onMount } from "svelte";

  interface Props {
    /** Agent name for the prompt ("Tell Claude why"). */
    agent: string;
    /** Submit button verb: "Deny" or "Reject". */
    verb: string;
    busy?: boolean;
    onsubmit: (message: string | undefined) => void;
    oncancel: () => void;
  }
  let { agent, verb, busy = false, onsubmit, oncancel }: Props = $props();

  let message = $state("");
  let input: HTMLInputElement | undefined = $state();
  const id = `deny-${Math.random().toString(36).slice(2, 9)}`;

  onMount(() => input?.focus());

  function submit(e: SubmitEvent) {
    e.preventDefault();
    const m = message.trim();
    onsubmit(m ? m : undefined);
  }

  function onkeydown(e: KeyboardEvent) {
    if (e.key === "Escape") {
      e.preventDefault();
      e.stopPropagation();
      oncancel();
    }
  }
</script>

<form class="deny" onsubmit={submit}>
  <label for={id}>Tell {agent} why (optional)</label>
  <input
    {id}
    bind:this={input}
    bind:value={message}
    type="text"
    autocomplete="off"
    placeholder="Use the staging database instead"
    {onkeydown}
  />
  <div class="actions">
    <button type="submit" class="btn btn-deny" disabled={busy}>{verb}</button>
    <button type="button" class="btn btn-quiet" onclick={oncancel} disabled={busy}>Cancel</button>
  </div>
</form>

<style>
  .deny {
    display: grid;
    gap: var(--space-2);
  }
  label {
    font-size: var(--type-label-size);
    line-height: var(--type-label-line);
    font-weight: var(--font-weight-medium);
  }
  input {
    font: inherit;
    font-size: var(--type-body-size);
    line-height: var(--type-body-line);
    color: var(--color-text-primary);
    background: var(--color-fog-surface);
    border: 1px solid var(--color-fog-border-strong);
    border-radius: var(--radius-md);
    padding: var(--space-1) var(--space-2);
    min-height: 32px;
  }
  input::placeholder {
    color: var(--color-text-secondary);
  }
</style>
