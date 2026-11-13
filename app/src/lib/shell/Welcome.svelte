<script lang="ts">
  // First launch (Layouts board): no account, no tour. Open a folder, drop one or pick a recent one,
  // or install the command line tool (concept §6.7, §14).
  import { onMount } from 'svelte';
  import { t } from '../i18n';
  import type { TerminalStore } from '../state/terminal.svelte';
  import type { RecentFolder } from '../state/workspace.svelte';
  import AppMark from './AppMark.svelte';

  let {
    recent,
    terminal,
    onOpen,
    onOpenRecent,
    onOpenExample,
    dropEnabled = false,
    dropActive = false,
  }: {
    recent: RecentFolder[];
    terminal: TerminalStore;
    onOpen: () => void;
    onOpenRecent: (root: string) => void;
    onOpenExample: () => void;
    /** Only Tauri reports dropped paths; without them the zone is not shown. */
    dropEnabled?: boolean;
    /** Something is dragged over the window. */
    dropActive?: boolean;
  } = $props();

  onMount(() => {
    void terminal.load();
  });
</script>

<section class="welcome" aria-labelledby="welcome-title">
  <div class="watermark" aria-hidden="true"><AppMark size={360} glyph /></div>
  <div class="start">
    <div class="brand">
      <AppMark size={40} />
      <div class="intro">
        <h1 id="welcome-title">{t('welcome.title')}</h1>
        <span>{t('welcome.hint')}</span>
      </div>
    </div>
    <button type="button" class="primary" onclick={onOpen}>{t('welcome.open')} <kbd>⌘O</kbd></button>
    <button type="button" class="secondary" onclick={onOpenExample}>{t('welcome.example')}</button>
    {#if dropEnabled}
      <!-- Pointer-only shortcut; the button above is the keyboard path. -->
      <p class="drop" class:active={dropActive}>{dropActive ? t('welcome.drop.active') : t('welcome.drop')}</p>
    {/if}
  </div>
  <div class="side">
    {#if recent.length > 0}
      <h2>{t('welcome.recent')}</h2>
      <ul>
        {#each recent as folder (folder.root)}
          <li>
            <button type="button" onclick={() => onOpenRecent(folder.root)}>
              <span class="name">{folder.name}</span><span class="path">{folder.root}</span>
            </button>
          </li>
        {/each}
      </ul>
    {/if}
    <h2>{t('welcome.terminal')}</h2>
    <div class="cli"><code class="selectable">relay .</code><span>{t('welcome.terminal.hint')}</span></div>
    {#if terminal.offersInstall}
      <button type="button" class="install" disabled={terminal.busy} aria-describedby="welcome-install-hint" onclick={() => void terminal.install()}>
        {t('cli.install')}
      </button>
      <p id="welcome-install-hint" class="hint">{t('cli.install.hint', { path: terminal.status?.linkPath ?? '' })}</p>
    {/if}
    <p class="result" class:error={terminal.message?.tone === 'error'} role="status">{terminal.message?.text ?? ''}</p>
  </div>
</section>

<style>
  .welcome {
    position: relative;
    overflow: hidden;
    flex: 1;
    display: flex;
    flex-wrap: wrap;
    align-content: center;
    justify-content: center;
    gap: 0;
    padding: 24px;
    background: var(--content);
  }

  /* The dot and arrow of the logo, large and faint in the corner of the white surface. */
  .watermark {
    position: absolute;
    right: -40px;
    bottom: -64px;
    opacity: 0.06;
    pointer-events: none;
  }

  .start,
  .side {
    position: relative;
    display: flex;
    flex-direction: column;
    gap: 12px;
    width: 380px;
    max-width: 100%;
    padding: 28px;
  }

  .start {
    border-radius: var(--radius-l);
    background: var(--bar);
  }

  .brand {
    display: flex;
    align-items: center;
    gap: 12px;
  }

  .intro {
    display: flex;
    flex-direction: column;
    color: var(--muted);
    font-size: var(--text-m);
  }

  h1 {
    margin: 0;
    color: var(--ink);
    font-size: var(--text-l);
    font-weight: 600;
  }

  h2 {
    margin: 0;
    color: var(--muted);
    font-size: var(--text-s);
    font-weight: 600;
  }

  .primary {
    height: var(--control-height);
    border: 0;
    border-radius: var(--radius-m);
    background: var(--action);
    color: var(--on-action);
    font-size: var(--text-m);
    font-weight: 600;
  }

  .secondary {
    height: var(--control-height);
    border: 1px solid var(--line);
    border-radius: var(--radius-m);
    background: var(--content);
    color: var(--ink);
    font-size: var(--text-m);
  }

  .primary kbd {
    margin-left: 6px;
    font-family: inherit;
  }

  .drop {
    display: flex;
    align-items: center;
    justify-content: center;
    height: 72px;
    margin: 0;
    border: 1.5px dashed var(--muted);
    border-radius: var(--radius-l);
    color: var(--muted);
    font-size: var(--text-m);
  }

  .drop.active {
    border-style: solid;
    border-color: var(--action);
    background: var(--content);
    color: var(--ink);
  }

  ul {
    margin: 0;
    padding: 0;
    list-style: none;
  }

  li button {
    display: flex;
    align-items: center;
    gap: 8px;
    width: 100%;
    height: var(--control-height);
    padding: 0 8px;
    border: 0;
    border-radius: var(--radius-m);
    background: transparent;
    color: var(--ink);
    font-size: var(--text-m);
    text-align: left;
  }

  li button:hover {
    background: var(--selection);
  }

  .name {
    flex: 0 1 auto;
    min-width: 0;
    max-width: 60%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .path {
    flex: 1 1 0;
    min-width: 0;
    overflow: hidden;
    text-align: right;
    color: var(--muted);
    font-family: var(--font-code);
    font-size: var(--text-s);
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .cli {
    display: flex;
    align-items: center;
    gap: 8px;
    height: 32px;
    padding: 0 8px 0 10px;
    border: 1px solid var(--line);
    border-radius: var(--radius-m);
    background: var(--raised);
    color: var(--ink);
  }

  .cli span {
    margin-left: auto;
    color: var(--muted);
    font-size: var(--text-s);
  }

  .install {
    align-self: flex-start;
    height: var(--control-height);
    padding: 0 12px;
    border: 1px solid var(--line);
    border-radius: var(--radius-m);
    background: var(--raised);
    color: var(--ink);
    font-size: var(--text-m);
  }

  .install:disabled {
    opacity: 0.6;
  }

  .hint,
  .result {
    margin: 0;
    font-size: var(--text-s);
  }

  .hint {
    color: var(--muted);
  }

  .result {
    color: var(--ok-text);
  }

  .result.error {
    color: var(--risk-text);
  }
</style>
