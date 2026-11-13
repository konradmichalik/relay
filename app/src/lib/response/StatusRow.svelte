<script lang="ts">
  // The status row every state reuses (concept §6.7): signal and short text left, measurements right.
  // Not a live region: ResponsePanel announces outcomes, so the ticking elapsed time stays silent.
  import type { Snippet } from 'svelte';
  import type { Tone } from './status';

  let {
    tone,
    label,
    busy = false,
    words = false,
    extra,
    children,
  }: {
    /** `null` shows no square, e.g. while sending. */
    tone: Tone | null;
    label: string;
    /** Spinner and sweep line while a request runs. */
    busy?: boolean;
    /** The label is a sentence, not a status code, so it uses the UI font (States board). */
    words?: boolean;
    /** Text right after the label, such as "Handler aborted". */
    extra?: Snippet;
    /** Measurements on the right. */
    children?: Snippet;
  } = $props();

  // A status code leads the row as a tile ("Signal", docs/implementation.md §13): the number is the
  // result, the fill only reinforces it, and the reason phrase stays plain text beside it.
  const status = $derived(tone && !busy && !words ? /^(\d{3})(?: (.+))?$/.exec(label) : null);
</script>

<div class="row">
  {#if busy}
    <svg class="spinner rl-spin" width="12" height="12" viewBox="0 0 24 24" aria-hidden="true">
      <circle cx="12" cy="12" r="9" fill="none" stroke="currentColor" stroke-width="3" stroke-dasharray="40 20" />
    </svg>
  {:else if tone && !status}
    <span class="square {tone}" aria-hidden="true"></span>
  {/if}
  {#if status}
    <span class="figure {tone}">{status[1]}</span>
    {#if status[2]}
      <span class="reason">{status[2]}</span>
    {/if}
  {:else}
    <span class="label {tone ?? ''}" class:busy class:words>{label}</span>
  {/if}
  {@render extra?.()}
  <span class="measures">{@render children?.()}</span>
  {#if busy}
    <span class="sweep-track" aria-hidden="true"><span class="sweep rl-sweep"></span></span>
  {/if}
</div>

<style>
  .row {
    position: relative;
    flex: 0 0 var(--bar-height);
    display: flex;
    align-items: center;
    gap: 16px;
    padding: 0 16px;
    border-bottom: 1px solid var(--line);
    font-family: var(--font-code);
    font-size: var(--text-m);
    color: var(--text);
    white-space: nowrap;
    overflow: hidden;
  }

  .square {
    flex: 0 0 auto;
    width: 8px;
    height: 8px;
    margin-right: -10px;
    border-radius: 2px;
    background: var(--muted);
  }

  .square.ok {
    background: var(--ok);
  }

  .square.warn {
    background: var(--warn);
  }

  .square.risk {
    background: var(--risk);
  }

  /* Large bold text, so the signal fills carry white at 3:1 (tokens.test.ts); neutral inverts ink. */
  .figure {
    flex: 0 0 auto;
    margin-right: -8px;
    padding: 2px 8px;
    border-radius: var(--radius-s);
    background: var(--ink);
    color: var(--content);
    font-size: var(--text-figure);
    font-weight: 700;
    line-height: 1.1;
  }

  .figure.ok {
    background: var(--ok);
    color: var(--on-action);
  }

  .figure.warn {
    background: var(--warn);
    color: var(--on-action);
  }

  .figure.risk {
    background: var(--risk);
    color: var(--on-action);
  }

  .reason {
    font-family: var(--font-ui);
    color: var(--text);
  }

  .label {
    font-weight: 600;
    color: var(--ink);
  }

  .label.ok {
    color: var(--ok-text);
  }

  .label.warn {
    color: var(--warn-text);
  }

  .label.risk {
    color: var(--risk-text);
  }

  .label.words {
    font-family: var(--font-ui);
  }

  .label.busy {
    margin-left: -8px;
    font-family: var(--font-ui);
    font-weight: 400;
    color: var(--text);
  }

  .spinner {
    flex: 0 0 auto;
    color: var(--muted);
  }

  .measures {
    display: flex;
    align-items: center;
    gap: 16px;
    margin-left: auto;
    color: var(--muted);
  }

  .sweep-track {
    position: absolute;
    left: 0;
    right: 0;
    bottom: -1px;
    height: 2px;
    overflow: hidden;
  }

  /* Without motion the line stays as a static segment; the spinner glyph and the phase label say the rest. */
  .sweep {
    position: absolute;
    top: 0;
    left: 0;
    width: 35%;
    height: 2px;
    background: var(--signal-line);
  }

  @media (forced-colors: active) {
    .figure {
      border: 1px solid CanvasText;
      background: Canvas;
      color: CanvasText;
    }

    .sweep {
      background: Highlight;
    }
  }
</style>
