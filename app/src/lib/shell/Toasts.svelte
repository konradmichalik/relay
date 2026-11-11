<script lang="ts">
  import { t } from '../i18n';
  import type { Toasts } from '../state/toasts.svelte';

  let { toasts }: { toasts: Toasts } = $props();
</script>

<!-- Announced politely; decision toasts stay until answered, notices close by themselves. -->
<div class="toasts" role="status" aria-live="polite">
  {#each toasts.items as toast (toast.id)}
    <div class="toast rl-in" data-tone={toast.tone}>
      <div class="head">
        <span class="square" aria-hidden="true"></span>
        <span class="title">{toast.title}</span>
        <button type="button" class="dismiss" aria-label={t('toast.dismiss')} onclick={() => toasts.dismiss(toast.id)}>
          <svg width="10" height="10" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.5" stroke-linecap="round" aria-hidden="true"><path d="M6 6l12 12M18 6 6 18" /></svg>
        </button>
      </div>
      {#if toast.message}
        <p>{toast.message}</p>
      {/if}
      {#if toast.actions.length > 0}
        <div class="actions">
          {#each toast.actions as action (action.label)}
            <button type="button" class:primary={action.primary} onclick={() => toasts.act(toast.id, action)}>{action.label}</button>
          {/each}
        </div>
      {/if}
    </div>
  {/each}
</div>

<style>
  .toasts {
    position: fixed;
    right: 16px;
    bottom: calc(var(--statusbar-height) + 12px);
    z-index: 40;
    display: flex;
    flex-direction: column;
    gap: 8px;
    width: min(360px, calc(100vw - 32px));
  }

  .toast {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 10px 12px;
    border: 1px solid var(--line);
    border-radius: var(--radius-l);
    background: var(--content);
    box-shadow: 0 8px 24px rgb(20 23 28 / 16%);
    font-size: var(--text-m);
  }

  .head {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .square {
    flex: 0 0 auto;
    width: 8px;
    height: 8px;
    border-radius: 2px;
    background: var(--env-neutral);
  }

  [data-tone='warn'] .square {
    background: var(--warn);
  }

  .title {
    flex: 1;
    color: var(--ink);
    font-weight: 600;
  }

  [data-tone='warn'] .title {
    color: var(--warn-text);
  }

  .dismiss {
    display: flex;
    align-items: center;
    justify-content: center;
    width: 20px;
    height: 20px;
    padding: 0;
    border: 0;
    border-radius: var(--radius-s);
    background: transparent;
    color: var(--muted);
  }

  p {
    margin: 0;
    color: var(--text);
    line-height: 18px;
  }

  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }

  .actions button {
    height: 24px;
    padding: 0 10px;
    border: 1px solid var(--line);
    border-radius: var(--radius-m);
    background: var(--content);
    color: var(--ink);
    font-weight: 500;
  }

  .actions button.primary {
    border: 0;
    background: var(--action);
    color: var(--on-action);
    font-weight: 600;
  }
</style>
