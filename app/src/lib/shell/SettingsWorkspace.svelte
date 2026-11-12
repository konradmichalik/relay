<script lang="ts">
  // Settings › Workspace: production pattern and trust of the open folder (concept §6.9). Ignored
  // folders, history size and per-environment overrides come with their backend support.
  import { t } from '../i18n';
  import type { SettingsStore } from '../state/settings.svelte';
  import type { SpecStore } from '../state/spec.svelte';
  import type { TrustStore } from '../state/trust.svelte';
  import SettingsSpecs from './SettingsSpecs.svelte';

  let {
    settings,
    trust,
    workspaceName,
    specs = null,
    askServer = null,
  }: {
    settings: SettingsStore;
    trust: TrustStore;
    workspaceName: string | null;
    specs?: SpecStore | null;
    askServer?: (() => Promise<void>) | null;
  } = $props();

  let justSaved = $state(false);
  const trusted = $derived(trust.needs?.trusted ?? false);

  async function save(event: SubmitEvent): Promise<void> {
    event.preventDefault();
    justSaved = await settings.savePattern();
  }

  function edited(): void {
    justSaved = false;
    settings.error = null;
  }
</script>

{#if workspaceName === null}
  <p class="note">{t('settings.workspace.none')}</p>
{:else}
  <p class="note">{t('settings.workspace.for', { name: workspaceName })}</p>
  <form class="group" onsubmit={save}>
    <label for="production-pattern">{t('settings.pattern.label')}</label>
    <div class="row">
      <input
        id="production-pattern"
        class="selectable"
        type="text"
        spellcheck="false"
        autocomplete="off"
        bind:value={settings.pattern}
        oninput={edited}
        aria-invalid={settings.error !== null}
        aria-describedby={settings.error ? 'pattern-error pattern-hint' : 'pattern-hint'}
      />
      <button type="submit" disabled={settings.saving || settings.pattern === settings.saved}>{t('settings.pattern.save')}</button>
    </div>
    {#if settings.error}
      <p id="pattern-error" class="error" role="alert">{settings.error}</p>
    {:else if justSaved}
      <p class="saved" role="status">{t('settings.pattern.saved')}</p>
    {/if}
    <p id="pattern-hint" class="hint">{t('settings.pattern.hint')}</p>
  </form>

  <section class="group" aria-labelledby="trust-heading">
    <h4 id="trust-heading">{t('settings.trust.label')}</h4>
    <div class="row">
      <p class="status">
        <span class="square" class:trusted aria-hidden="true"></span>
        {trusted ? t('settings.trust.trusted') : t('settings.trust.untrusted')}
      </p>
      {#if trusted}
        <button type="button" disabled={trust.busy} onclick={() => void trust.revoke()}>{t('settings.trust.revoke')}</button>
      {:else if trust.needs}
        <button type="button" disabled={trust.busy} onclick={() => void trust.trust()}>{t('trust.trust')}</button>
      {/if}
    </div>
  </section>

  {#if specs}
    <SettingsSpecs {specs} {askServer} />
  {/if}
{/if}

<style>
  .note,
  .hint {
    margin: 0;
    color: var(--muted);
    font-size: var(--text-s);
  }

  .group {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  label,
  h4 {
    margin: 0;
    color: var(--ink);
    font-size: var(--text-m);
    font-weight: 600;
  }

  .row {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  input {
    flex: 1;
    min-width: 0;
    height: var(--control-height);
    padding: 0 8px;
    border: 1px solid var(--line);
    border-radius: var(--radius-m);
    background: var(--content);
    color: var(--ink);
    font-family: var(--font-code);
    font-size: var(--text-m);
  }

  input[aria-invalid='true'] {
    border-color: var(--risk);
  }

  button {
    flex: 0 0 auto;
    height: var(--control-height);
    padding: 0 10px;
    border: 1px solid var(--line);
    border-radius: var(--radius-m);
    background: var(--content);
    color: var(--ink);
    font-size: var(--text-m);
  }

  button:disabled {
    opacity: 0.6;
  }

  .error,
  .saved,
  .status {
    margin: 0;
    font-size: var(--text-m);
  }

  .error {
    color: var(--risk-text);
  }

  .saved {
    color: var(--ok-text);
  }

  .status {
    display: flex;
    flex: 1;
    align-items: center;
    gap: 6px;
    color: var(--text);
  }

  .square {
    flex: 0 0 auto;
    width: 8px;
    height: 8px;
    border-radius: 2px;
    background: var(--warn);
  }

  .square.trusted {
    background: var(--ok);
  }
</style>
