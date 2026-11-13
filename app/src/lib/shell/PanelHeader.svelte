<script lang="ts">
  // The title bar the screens of the response column share (runner, variables, API spec): back to
  // the response, the title, then what the screen adds, such as the environment.
  import type { Snippet } from 'svelte';
  import { tooltip } from '../ui/tooltip';

  let {
    backText,
    backLabel,
    heading,
    headingHint = undefined,
    onBack,
    children,
  }: {
    /** The visible text of the back button. */
    backText: string;
    /** The full name of the back button, for assistive tech and the tooltip. */
    backLabel: string;
    heading: string;
    headingHint?: string;
    onBack: () => void;
    children?: Snippet;
  } = $props();
</script>

<div class="header">
  <button type="button" class="back" aria-label={backLabel} use:tooltip={backLabel} onclick={onBack}>
    <span aria-hidden="true">‹</span>
    {backText}
  </button>
  {#if headingHint}
    <h2 class="label" use:tooltip={headingHint}>{heading}</h2>
  {:else}
    <h2 class="label">{heading}</h2>
  {/if}
  {@render children?.()}
</div>

<style>
  .header {
    flex: 0 0 var(--bar-height);
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
    padding: 0 12px 0 8px;
    border-bottom: 1px solid var(--line);
    background: var(--raised);
  }

  .back {
    flex: 0 0 auto;
    display: flex;
    align-items: center;
    gap: 4px;
    height: 24px;
    padding: 0 6px;
    border: 0;
    border-radius: var(--radius-s);
    background: transparent;
    color: var(--ink);
    font-size: var(--text-m);
  }

  .back span {
    font-size: var(--text-l);
  }

  .label {
    flex: 0 1 auto;
    min-width: 0;
    margin: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--ink);
    font-size: var(--text-l);
    font-weight: 600;
  }
</style>
