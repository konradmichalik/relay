<script lang="ts">
  // Settings › Privacy (concept §6.9): what relay never sends, and clearing the response history of
  // the open folder. Masking options and keychain storage are not part of this build.
  import { tick } from 'svelte';
  import { t } from '../i18n';
  import type { SettingsStore } from '../state/settings.svelte';

  let { settings, workspaceName }: { settings: SettingsStore; workspaceName: string | null } = $props();

  let confirming = $state(false);
  let busy = $state(false);
  let cleared = $state(false);
  let clearButton: HTMLButtonElement | undefined = $state();
  let confirmButton: HTMLButtonElement | undefined = $state();

  async function ask(): Promise<void> {
    confirming = true;
    cleared = false;
    await tick();
    confirmButton?.focus();
  }

  async function cancel(): Promise<void> {
    confirming = false;
    await tick();
    clearButton?.focus();
  }

  async function clear(): Promise<void> {
    busy = true;
    cleared = await settings.clearHistory();
    busy = false;
    await cancel();
  }
</script>

<section class="group" aria-labelledby="privacy-network">
  <h4 id="privacy-network">{t('settings.privacy.network.title')}</h4>
  <p class="text">{t('settings.privacy.network')}</p>
</section>

<section class="group" aria-labelledby="privacy-history">
  <h4 id="privacy-history">{t('settings.privacy.history.title')}</h4>
  <p class="text">{t('settings.privacy.history')}</p>
  {#if workspaceName === null}
    <p class="note">{t('settings.privacy.none')}</p>
  {:else if confirming}
    <div class="confirm" role="group" aria-labelledby="privacy-confirm">
      <p id="privacy-confirm" class="text">{t('settings.privacy.clear.confirm', { name: workspaceName })}</p>
      <div class="row">
        <button type="button" class="danger" disabled={busy} bind:this={confirmButton} onclick={() => void clear()}>
          {t('settings.privacy.clear.do')}
        </button>
        <button type="button" disabled={busy} onclick={() => void cancel()}>{t('settings.cancel')}</button>
      </div>
    </div>
  {:else}
    <div class="row">
      <button type="button" bind:this={clearButton} onclick={() => void ask()}>
        {t('settings.privacy.clear', { name: workspaceName })}
      </button>
    </div>
  {/if}
  {#if settings.historyError}
    <p class="error" role="alert">{settings.historyError}</p>
  {:else if cleared}
    <p class="saved" role="status">{t('settings.privacy.cleared')}</p>
  {/if}
</section>

<style>
  .group {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  h4 {
    margin: 0;
    color: var(--ink);
    font-size: var(--text-m);
    font-weight: 600;
  }

  .text,
  .note,
  .error,
  .saved {
    margin: 0;
    font-size: var(--text-m);
  }

  .text {
    color: var(--text);
  }

  .note {
    color: var(--muted);
  }

  .error {
    color: var(--risk-text);
  }

  .saved {
    color: var(--ok-text);
  }

  .confirm {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 8px 10px;
    border: 1px solid var(--line);
    border-radius: var(--radius-m);
    background: var(--raised);
  }

  .row {
    display: flex;
    gap: 8px;
  }

  button {
    height: var(--control-height);
    padding: 0 10px;
    border: 1px solid var(--line);
    border-radius: var(--radius-m);
    background: var(--content);
    color: var(--ink);
    font-size: var(--text-m);
  }

  button.danger {
    border-color: var(--risk-text);
    color: var(--risk-text);
    font-weight: 600;
  }

  button:disabled {
    opacity: 0.6;
  }
</style>
