<script lang="ts">
  // First launch (Layouts board): no account, no tour. Open a folder, drop one or pick a recent one.
  import { t } from '../i18n';
  import type { RecentFolder } from '../state/workspace.svelte';

  let {
    recent,
    onOpen,
    onOpenRecent,
    onOpenExample,
    dropEnabled = false,
    dropActive = false,
  }: {
    recent: RecentFolder[];
    onOpen: () => void;
    onOpenRecent: (root: string) => void;
    onOpenExample: () => void;
    /** Only Tauri reports dropped paths; without them the zone is not shown. */
    dropEnabled?: boolean;
    /** Something is dragged over the window. */
    dropActive?: boolean;
  } = $props();
</script>

<section class="welcome" aria-labelledby="welcome-title">
  <div class="start">
    <div class="brand">
      <span class="logo" aria-hidden="true">r/</span>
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
              {folder.name}<span class="path">{folder.root}</span>
            </button>
          </li>
        {/each}
      </ul>
    {/if}
    <h2>{t('welcome.terminal')}</h2>
    <div class="cli"><code class="selectable">relay .</code><span>{t('welcome.terminal.hint')}</span></div>
  </div>
</section>

<style>
  .welcome {
    flex: 1;
    display: flex;
    flex-wrap: wrap;
    align-content: center;
    justify-content: center;
    gap: 0;
    padding: 24px;
    background: var(--content);
  }

  .start,
  .side {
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

  .logo {
    display: flex;
    align-items: center;
    justify-content: center;
    width: 40px;
    height: 40px;
    border-radius: 10px;
    background: var(--ink);
    color: var(--content);
    font-family: var(--font-code);
    font-size: 16px;
    font-weight: 600;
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
    background: var(--line);
  }

  .path {
    margin-left: auto;
    overflow: hidden;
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
</style>
