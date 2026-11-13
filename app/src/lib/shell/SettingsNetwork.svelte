<script lang="ts">
  // Settings › Network (concept §6.9): only what the engine honours. HTTP/2, cookie settings,
  // trusted hosts, the streaming threshold and the macOS system proxy come with engine support.
  import { onMount } from 'svelte';
  import { t, type MessageKey } from '../i18n';
  import type { ProxyMode } from '../ipc/contract';
  import type { NetworkField, NetworkStore } from '../state/network.svelte';

  let { network }: { network: NetworkStore } = $props();

  const MODES: [ProxyMode, MessageKey][] = [
    ['environment', 'settings.network.proxy.environment'],
    ['none', 'settings.network.proxy.none'],
    ['manual', 'settings.network.proxy.manual'],
  ];

  onMount(() => {
    void network.load();
  });

  const invalid = (field: NetworkField): boolean => network.error?.field === field;
  // The hint always describes the input; the error joins it when it concerns this field.
  const described = (field: NetworkField, hint: string | null): string | undefined =>
    [invalid(field) ? 'network-error' : null, hint].filter(Boolean).join(' ') || undefined;

  // Save stays focusable after saving (aria-disabled), so a press without changes does nothing.
  async function save(event: SubmitEvent): Promise<void> {
    event.preventDefault();
    if (network.saving || !network.changed) return;
    await network.save();
  }
</script>

<p class="note">{t('settings.network.note')}</p>
<form class="form" onsubmit={save} oninput={() => network.edited()} novalidate>
  <div class="field">
    <label for="network-connect">{t('settings.network.connectTimeout')} <span class="unit">({t('settings.network.unit.seconds')})</span></label>
    <input
      id="network-connect"
      class="number"
      type="number"
      min="0.001"
      max="86400"
      step="any"
      bind:value={network.connectSeconds}
      aria-invalid={invalid('connectTimeout')}
      aria-describedby={described('connectTimeout', 'network-connect-hint')}
    />
    <p id="network-connect-hint" class="hint">{t('settings.network.connectTimeout.hint')}</p>
  </div>

  <div class="field">
    <label for="network-read">{t('settings.network.readTimeout')} <span class="unit">({t('settings.network.unit.seconds')})</span></label>
    <input
      id="network-read"
      class="number"
      type="number"
      min="0.001"
      max="86400"
      step="any"
      bind:value={network.readSeconds}
      aria-invalid={invalid('readTimeout')}
      aria-describedby={described('readTimeout', 'network-read-hint')}
    />
    <p id="network-read-hint" class="hint">{t('settings.network.readTimeout.hint')}</p>
  </div>

  <div class="field">
    <label for="network-redirects">{t('settings.network.maxRedirects')}</label>
    <input
      id="network-redirects"
      class="number"
      type="number"
      min="0"
      max="100"
      step="1"
      bind:value={network.maxRedirects}
      aria-invalid={invalid('maxRedirects')}
      aria-describedby={described('maxRedirects', 'network-redirects-hint')}
    />
    <p id="network-redirects-hint" class="hint">{t('settings.network.maxRedirects.hint')}</p>
  </div>

  <fieldset class="field" aria-describedby="network-proxy-hint">
    <legend>{t('settings.network.proxy')}</legend>
    <div class="choices">
      {#each MODES as [mode, label] (mode)}
        <label class="choice">
          <input type="radio" name="network-proxy" value={mode} bind:group={network.proxy} />
          {t(label)}
        </label>
      {/each}
    </div>
    <p id="network-proxy-hint" class="hint">{t('settings.network.proxy.hint')}</p>
  </fieldset>

  {#if network.proxy === 'manual'}
    <div class="field">
      <label for="network-proxy-url">{t('settings.network.proxyUrl')}</label>
      <input
        id="network-proxy-url"
        class="text"
        type="text"
        spellcheck="false"
        autocomplete="off"
        placeholder="http://proxy.example:3128"
        bind:value={network.proxyUrl}
        aria-invalid={invalid('proxyUrl')}
        aria-describedby={described('proxyUrl', 'network-proxy-url-hint')}
      />
      <p id="network-proxy-url-hint" class="hint">{t('settings.network.proxyUrl.hint')}</p>
    </div>
    <div class="field">
      <label for="network-no-proxy">{t('settings.network.noProxy')}</label>
      <input
        id="network-no-proxy"
        class="text"
        type="text"
        spellcheck="false"
        autocomplete="off"
        placeholder="localhost, .ddev.site"
        bind:value={network.noProxy}
        aria-describedby="network-no-proxy-hint"
      />
      <p id="network-no-proxy-hint" class="hint">{t('settings.network.noProxy.hint')}</p>
    </div>
  {/if}

  <div class="actions">
    <button type="submit" aria-disabled={network.saving || !network.changed}>{t('settings.network.save')}</button>
    {#if network.error}
      <p id="network-error" class="error" role="alert">{network.error.message}</p>
    {:else if network.justSaved}
      <p class="saved" role="status">{t('settings.network.saved')}</p>
    {/if}
  </div>
</form>

<style>
  .note,
  .hint {
    margin: 0;
    color: var(--muted);
    font-size: var(--text-s);
  }

  .form {
    display: flex;
    flex-direction: column;
    gap: 14px;
  }

  .field {
    display: flex;
    flex-direction: column;
    gap: 4px;
    min-width: 0;
    margin: 0;
    padding: 0;
    border: 0;
  }

  label:not(.choice),
  legend {
    margin: 0;
    padding: 0;
    color: var(--ink);
    font-size: var(--text-m);
    font-weight: 600;
  }

  .unit {
    color: var(--muted);
    font-weight: 400;
  }

  input.number,
  input.text {
    height: var(--control-height);
    padding: 0 8px;
    border: 1px solid var(--line);
    border-radius: var(--radius-m);
    background: var(--content);
    color: var(--ink);
    font-family: var(--font-code);
    font-size: var(--text-m);
  }

  input.number {
    width: 12ch;
  }

  input.text {
    min-width: 0;
  }

  input[aria-invalid='true'] {
    border-color: var(--risk);
  }

  .choices {
    display: flex;
    flex-wrap: wrap;
    gap: 6px 16px;
  }

  .choice {
    display: flex;
    align-items: center;
    gap: 6px;
    color: var(--text);
    font-size: var(--text-m);
  }

  input[type='radio'] {
    margin: 0;
    accent-color: var(--action);
  }

  .actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 10px;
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

  button[aria-disabled='true'] {
    opacity: 0.6;
  }

  .error,
  .saved {
    margin: 0;
    font-size: var(--text-m);
  }

  .error {
    color: var(--risk-text);
  }

  .saved {
    color: var(--ok-text);
  }
</style>
