<script lang="ts">
  // Inline production confirmation (States board). Keys are handled in App.svelte through
  // `guardKeyAction`, so they work wherever focus is; the buttons are for the pointer.
  import { onMount } from 'svelte';
  import { t } from '../i18n';
  import type { Confirmation } from '../state/runs.svelte';
  import { fileName } from '../state/files';

  let { confirmation, onConfirm, onCancel }: { confirmation: Confirmation; onConfirm: () => void; onCancel: () => void } = $props();

  let region: HTMLElement;

  // Focus moves to the bar (not to its Send button), so a habitual ↵ cannot activate the button.
  // Confirming or cancelling removes the bar; focus goes back to where the send started.
  onMount(() => {
    const returnTo = document.activeElement instanceof HTMLElement ? document.activeElement : null;
    region.focus();
    return () => {
      const lost = document.activeElement === null || document.activeElement === document.body || region.contains(document.activeElement);
      if (lost && returnTo?.isConnected) {
        returnTo.focus();
      }
    };
  });

  const title = $derived(
    confirmation.kind === 'send'
      ? t('guard.send.title', { method: confirmation.method, environment: confirmation.environment })
      : t('guard.run.title', { name: confirmation.paths.map(fileName).join(', '), environment: confirmation.environment }),
  );
  const detail = $derived(
    confirmation.kind === 'send' ? `${confirmation.method} ${confirmation.url}` : confirmation.methods.join(', '),
  );
</script>

<div bind:this={region} class="guard rl-in" tabindex="-1" role="alertdialog" aria-labelledby="guard-title" aria-describedby="guard-hint">
  <div class="status">
    <svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
      <path d="M12 3 2 20h20z" />
      <path d="M12 10v4M12 17h.01" />
    </svg>
    {confirmation.environment}
  </div>
  <div class="body">
    <span id="guard-title" class="title">{title}</span>
    {#if detail}
      <code class="detail selectable">{detail}</code>
    {/if}
    <span id="guard-hint">{t('guard.hint')}</span>
    <div class="actions">
      <button type="button" class="primary" onclick={onConfirm}>{t('guard.confirm')} <kbd>⇧⌘↵</kbd></button>
      <button type="button" class="secondary" onclick={onCancel}>{t('guard.cancel')} <kbd>⎋</kbd></button>
    </div>
  </div>
</div>

<style>
  .guard {
    flex: 0 0 auto;
    display: flex;
    flex-direction: column;
    border-bottom: 1px solid var(--line);
    background: var(--content);
  }

  .guard:focus-visible {
    outline-offset: -2px;
  }

  .status {
    display: flex;
    align-items: center;
    gap: 6px;
    height: 32px;
    padding: 0 12px;
    border-bottom: 1px solid var(--line);
    background: color-mix(in srgb, var(--risk) 6%, var(--content));
    color: var(--risk-text);
    font-weight: 600;
    font-size: var(--text-m);
  }

  .body {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 12px;
    color: var(--text);
    font-size: var(--text-m);
  }

  .title {
    color: var(--ink);
    font-size: var(--text-l);
    font-weight: 600;
  }

  .detail {
    padding: 8px 10px;
    border-radius: var(--radius-m);
    background: var(--raised);
    font-size: var(--text-s);
    line-height: 18px;
    white-space: pre-wrap;
    word-break: break-all;
  }

  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }

  .actions button {
    height: 24px;
    padding: 0 10px;
    border-radius: var(--radius-m);
    font-size: var(--text-m);
    white-space: nowrap;
  }

  .actions kbd {
    font-family: inherit;
  }

  .primary {
    border: 0;
    background: var(--action);
    color: var(--on-action);
    font-weight: 600;
  }

  .secondary {
    border: 1px solid var(--line);
    background: var(--content);
    color: var(--ink);
    font-weight: 500;
  }
</style>
