<script lang="ts">
  // Explanation and actions under the status row (States board).
  import type { Snippet } from 'svelte';
  import Actions from './Actions.svelte';
  import type { Action } from './shown';

  let { actions = [], detail, children }: { actions?: Action[]; detail?: string | null; children: Snippet } = $props();
</script>

<div class="note rl-in">
  {#if detail}
    <pre class="detail selectable">{detail}</pre>
  {/if}
  <p>{@render children()}</p>
  <Actions {actions} />
</div>

<style>
  .note {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 12px 16px;
    border-bottom: 1px solid var(--line);
    font-size: var(--text-m);
    color: var(--text);
  }

  p {
    margin: 0;
    line-height: 18px;
  }

  .detail {
    margin: 0;
    padding: 8px 10px;
    border-radius: var(--radius-m);
    background: var(--raised);
    font-family: var(--font-code);
    font-size: var(--text-s);
    line-height: 18px;
    color: var(--text);
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }

  p :global(code) {
    font-size: var(--text-m);
    color: var(--ink);
  }
</style>
