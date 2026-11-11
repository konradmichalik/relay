<script lang="ts">
  // At most three actions per state, the main one in cobalt (States board).
  import type { Action } from './shown';

  let { actions }: { actions: Action[] } = $props();
</script>

{#if actions.length > 0}
  <div class="actions">
    {#each actions.slice(0, 3) as action (action.label)}
      <button type="button" class:primary={action.primary} onclick={action.run}>{action.label}</button>
    {/each}
  </div>
{/if}

<style>
  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }

  button {
    height: 24px;
    padding: 0 10px;
    border: 1px solid var(--line);
    border-radius: var(--radius-m);
    background: var(--content);
    color: var(--ink);
    font-size: var(--text-m);
    font-weight: 500;
    white-space: nowrap;
  }

  button.primary {
    border-color: transparent;
    background: var(--action);
    color: var(--on-action);
    font-weight: 600;
  }
</style>
