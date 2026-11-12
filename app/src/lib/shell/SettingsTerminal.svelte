<script lang="ts">
  // Settings › Terminal (concept §6.9): the command line tool's install status with install,
  // reinstall and uninstall, what `relay .` and `relay://` links do, shell completions and the
  // local ijhttp. The ijhttp check starts a JVM, so it runs only when this section opens.
  import { onMount } from 'svelte';
  import { t, type MessageKey } from '../i18n';
  import type { CliState } from '../ipc/contract';
  import type { TerminalStore } from '../state/terminal.svelte';

  let { terminal }: { terminal: TerminalStore } = $props();

  const STATES: Record<CliState, MessageKey> = {
    installed: 'cli.state.installed',
    stale: 'cli.state.stale',
    homebrew: 'cli.state.homebrew',
    other: 'cli.state.other',
    notInstalled: 'cli.state.notInstalled',
  };

  const status = $derived(terminal.status);
  const canInstall = $derived(status !== null && status.bundled && terminal.offersInstall);

  onMount(() => {
    void terminal.load();
    void terminal.loadIjhttp();
  });
</script>

<section class="group" aria-labelledby="cli-heading">
  <h4 id="cli-heading">{t('cli.heading')}</h4>
  {#if status}
    <p class="status">
      <span class="square" class:ok={status.state === 'installed' || status.state === 'homebrew'} aria-hidden="true"></span>
      <span>{t(STATES[status.state])}</span>
    </p>
    {#if status.path}
      <code class="path selectable">{status.path}</code>
    {/if}
    {#if status.state === 'homebrew'}
      <p class="hint">{t('cli.homebrew.hint')}</p>
    {:else if !status.bundled}
      <p class="hint">{t('cli.notBundled')}</p>
    {:else if status.state === 'other' && !canInstall}
      <p class="hint">{t('cli.other.hint')}</p>
    {/if}
    <div class="row">
      {#if status.state === 'installed' && status.bundled}
        <button type="button" disabled={terminal.busy} onclick={() => void terminal.install()}>{t('cli.reinstall')}</button>
        <button type="button" disabled={terminal.busy} onclick={() => void terminal.uninstall()}>{t('cli.uninstall')}</button>
      {:else if status.state === 'installed'}
        <button type="button" disabled={terminal.busy} onclick={() => void terminal.uninstall()}>{t('cli.uninstall')}</button>
      {:else if canInstall}
        <button type="button" disabled={terminal.busy} aria-describedby="cli-install-hint" onclick={() => void terminal.install()}>
          {status.state === 'stale' ? t('cli.reinstall') : t('cli.install')}
        </button>
      {/if}
    </div>
    {#if canInstall}
      <p id="cli-install-hint" class="hint">{t('cli.install.hint', { path: status.linkPath })}</p>
    {/if}
  {:else}
    <p class="hint">{t('cli.checking')}</p>
  {/if}
  <p class="result" class:error={terminal.message?.tone === 'error'} role="status">{terminal.message?.text ?? ''}</p>
</section>

<section class="group" aria-labelledby="open-heading">
  <h4 id="open-heading">{t('cli.open.heading')}</h4>
  <dl>
    <dt><code class="selectable">relay .</code></dt>
    <dd>{t('cli.open.folder')}</dd>
    <dt><code class="selectable">relay api/auth.http</code></dt>
    <dd>{t('cli.open.file')}</dd>
    <dt><code class="selectable">relay://open?path=…</code></dt>
    <dd>{t('cli.open.links')}</dd>
  </dl>
</section>

<section class="group" aria-labelledby="completions-heading">
  <h4 id="completions-heading">{t('cli.completions.heading')}</h4>
  <p class="hint">{t('cli.completions.hint')}</p>
  <code class="block selectable">relay completions zsh &gt; ~/.zfunc/_relay</code>
</section>

<section class="group" aria-labelledby="ijhttp-heading">
  <h4 id="ijhttp-heading">{t('cli.ijhttp.heading')}</h4>
  <div role="status">
    {#if terminal.ijhttp === undefined}
      <p class="hint">{t('cli.ijhttp.checking')}</p>
    {:else if terminal.ijhttp === null}
      <p class="hint">{t('cli.ijhttp.none')}</p>
    {:else}
      <p class="status">{t('cli.ijhttp.found', { version: terminal.ijhttp.version ?? t('cli.ijhttp.unknownVersion') })}</p>
      <code class="path selectable">{terminal.ijhttp.path}</code>
    {/if}
  </div>
  <p class="hint">{t('cli.ijhttp.hint')}</p>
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

  .hint,
  .result,
  .status,
  dd {
    margin: 0;
    font-size: var(--text-m);
  }

  .hint,
  dd {
    color: var(--muted);
  }

  .hint {
    font-size: var(--text-s);
  }

  .status {
    display: flex;
    align-items: center;
    gap: 6px;
    color: var(--text);
  }

  .square {
    flex: 0 0 auto;
    width: 8px;
    height: 8px;
    border-radius: 2px;
    background: var(--muted);
  }

  .square.ok {
    background: var(--ok);
  }

  .result {
    color: var(--ok-text);
  }

  .result.error {
    color: var(--risk-text);
  }

  code {
    font-family: var(--font-code);
    font-size: var(--text-s);
  }

  .path {
    overflow-wrap: anywhere;
    color: var(--text);
  }

  .block {
    padding: 6px 8px;
    border: 1px solid var(--line);
    border-radius: var(--radius-m);
    background: var(--raised);
    color: var(--ink);
    overflow-wrap: anywhere;
  }

  .row {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }

  .row:empty {
    display: none;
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

  button:disabled {
    opacity: 0.6;
  }

  dl {
    display: grid;
    grid-template-columns: max-content 1fr;
    gap: 4px 12px;
    margin: 0;
  }

  dt {
    color: var(--ink);
  }
</style>
