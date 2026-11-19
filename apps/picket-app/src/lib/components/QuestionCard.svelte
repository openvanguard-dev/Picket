<!--
  A question from the agent: radio buttons (single) or checkboxes (multiSelect), plus
  "Other" with free text. Enter sends the answer once every question has one.
-->
<script lang="ts">
  import { untrack } from "svelte";
  import { answerFor, buildAnswers, emptyPick, type QuestionPick } from "../answers";
  import { budgetText } from "../copy";
  import { hasModifier, isEditable } from "../keys";
  import type { Decision, Request } from "../protocol";
  import CardHead from "./CardHead.svelte";

  interface Props {
    request: Request;
    now: number;
    busy?: boolean;
    failed?: boolean;
    onrespond: (decision: Decision) => void;
  }
  let { request, now, busy = false, failed = false, onrespond }: Props = $props();

  const titleId = $derived(`title-${request.id}`);
  const questions = $derived(request.question?.questions ?? []);
  // Cards are keyed by request id, so the question count never changes for this instance.
  let picks: QuestionPick[] = $state(untrack(() => (request.question?.questions ?? []).map(emptyPick)));
  const answers = $derived(buildAnswers(questions, picks));

  function pickSingle(qi: number, label: string) {
    picks[qi].labels = [label];
    picks[qi].other = false;
  }
  function pickOtherSingle(qi: number) {
    picks[qi].labels = [];
    picks[qi].other = true;
  }
  function toggleMulti(qi: number, label: string, on: boolean) {
    const cur = picks[qi].labels.filter((l) => l !== label);
    picks[qi].labels = on ? [...cur, label] : cur;
  }
  function onOtherText(qi: number) {
    // Typing in "Other" selects it.
    if (picks[qi].otherText.trim() && !picks[qi].other) {
      if (!questions[qi].multiSelect) picks[qi].labels = [];
      picks[qi].other = true;
    }
  }

  function send(e?: SubmitEvent) {
    e?.preventDefault();
    if (busy || !answers) return;
    onrespond({ kind: "answer", answers });
  }
  const defer = () => onrespond({ kind: "defer" });

  function onkeydown(e: KeyboardEvent) {
    if (busy || hasModifier(e)) return;
    const t = e.target as HTMLElement;
    if (e.key === "Enter" && !(t instanceof HTMLButtonElement) && !(t instanceof HTMLTextAreaElement)) {
      // Handled here for the card, radios, checkboxes and the "Other" field alike;
      // preventDefault stops the browser's own implicit submit, so it sends once.
      e.preventDefault();
      send();
      return;
    }
    if (e.key === "t" && !isEditable(e.target)) {
      e.preventDefault();
      defer();
    }
  }
</script>

<!-- Cards are focus targets for j/k navigation and carry the a/d/t shortcuts. -->
<!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
<article
  class="card"
  data-card
  data-kind="question"
  data-request-id={request.id}
  tabindex="0"
  aria-labelledby={titleId}
  {onkeydown}
>
  <CardHead {request} mood="asking" {now} {titleId} />

  <form class="q-form" onsubmit={send}>
    {#each questions as q, qi (qi)}
      {@const name = `q-${request.id}-${qi}`}
      <fieldset>
        <legend>
          {#if q.header}<span class="eyebrow">{q.header}</span>{/if}
          <span class="question">{q.question}</span>
        </legend>
        {#if q.multiSelect}<p class="caption muted">Choose any that apply.</p>{/if}
        <div class="options">
          {#each q.options as opt (opt.label)}
            <label class="option">
              {#if q.multiSelect}
                <input
                  type="checkbox"
                  {name}
                  value={opt.label}
                  checked={picks[qi].labels.includes(opt.label)}
                  onchange={(e) => toggleMulti(qi, opt.label, e.currentTarget.checked)}
                />
              {:else}
                <input
                  type="radio"
                  {name}
                  value={opt.label}
                  checked={!picks[qi].other && picks[qi].labels[0] === opt.label}
                  onchange={() => pickSingle(qi, opt.label)}
                />
              {/if}
              <span class="opt-text">
                <span class="opt-label">{opt.label}</span>
                {#if opt.description}<span class="caption muted">{opt.description}</span>{/if}
              </span>
            </label>
          {/each}
          <div class="option other">
            <label class="other-toggle">
              {#if q.multiSelect}
                <input type="checkbox" {name} value="__other" bind:checked={picks[qi].other} />
              {:else}
                <input
                  type="radio"
                  {name}
                  value="__other"
                  checked={picks[qi].other}
                  onchange={() => pickOtherSingle(qi)}
                />
              {/if}
              <span class="opt-label">Other</span>
            </label>
            <input
              class="other-text"
              type="text"
              autocomplete="off"
              aria-label="Other answer for: {q.question}"
              placeholder="Type your own answer"
              bind:value={picks[qi].otherText}
              oninput={() => onOtherText(qi)}
            />
          </div>
        </div>
        {#if answerFor(q, picks[qi]) === null && picks[qi].other}
          <p class="caption muted">Type your answer for "Other".</p>
        {/if}
      </fieldset>
    {/each}

    <div class="actions">
      <button type="submit" class="btn btn-primary" disabled={busy || !answers}>Send answer</button>
      <button type="button" class="btn btn-quiet" disabled={busy} onclick={defer}>Answer in terminal</button>
    </div>
  </form>

  {#if failed}
    <p class="caption error" role="alert">Picket couldn't send that. Answer in your terminal instead.</p>
  {/if}
  <p class="caption muted">
    If you don't answer in {budgetText(request.timeoutMs)}, the question goes back to your terminal.
  </p>
</article>

<style>
  .q-form {
    display: grid;
    gap: var(--space-3);
  }
  fieldset {
    border: 0;
    margin: 0;
    padding: 0;
    display: grid;
    gap: var(--space-2);
    min-width: 0;
  }
  legend {
    padding: 0;
    display: grid;
    gap: var(--space-1);
    margin-bottom: var(--space-2);
  }
  .question {
    font-size: var(--type-body-size);
    line-height: var(--type-body-line);
    font-weight: var(--font-weight-medium);
  }
  .options {
    display: grid;
    gap: var(--space-1);
  }
  .option,
  .other-toggle {
    display: flex;
    gap: var(--space-2);
    align-items: flex-start;
    cursor: pointer;
  }
  .option {
    padding: var(--space-1) var(--space-2);
    border-radius: var(--radius-md);
    border: 1px solid var(--color-fog-border);
    background: var(--color-fog-raised);
    min-height: 32px;
  }
  .option:has(input:checked) {
    border-color: var(--color-focus-ring);
    background: var(--color-dawn-soft);
  }
  .option input[type="radio"],
  .option input[type="checkbox"] {
    margin: 2px 0 0;
    width: 16px;
    height: 16px;
    flex: none;
    accent-color: var(--color-dawn-fill);
  }
  .opt-text {
    display: grid;
  }
  .opt-label {
    font-size: var(--type-body-size);
    line-height: var(--type-body-line);
  }
  .other {
    display: grid;
    gap: var(--space-1);
  }
  .other-text {
    font: inherit;
    font-size: var(--type-body-size);
    line-height: var(--type-body-line);
    color: var(--color-text-primary);
    background: var(--color-fog-surface);
    border: 1px solid var(--color-fog-border-strong);
    border-radius: var(--radius-md);
    padding: var(--space-1) var(--space-2);
    min-height: 28px;
  }
  .other-text::placeholder {
    color: var(--color-text-secondary);
  }
</style>
