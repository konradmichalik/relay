<script lang="ts">
  // Settings (⌘,, concept §6.9) as an in-window modal sheet: a native <dialog> traps focus and
  // closes on ⎋. Only sections with working entries are listed.
  import { t, type MessageKey } from '../i18n';
  import type { SettingsSection, SettingsStore } from '../state/settings.svelte';
  import type { TrustStore } from '../state/trust.svelte';
  import type { TerminalStore } from '../state/terminal.svelte';
  import type { SpecStore } from '../state/spec.svelte';
  import SettingsAbout from './SettingsAbout.svelte';
  import SettingsAppearance from './SettingsAppearance.svelte';
  import SettingsGeneral from './SettingsGeneral.svelte';
  import SettingsNetwork from './SettingsNetwork.svelte';
  import SettingsPrivacy from './SettingsPrivacy.svelte';
  import SettingsTerminal from './SettingsTerminal.svelte';
  import SettingsWorkspace from './SettingsWorkspace.svelte';

  let {
    settings,
    trust,
    terminal,
    workspaceName,
    specs = null,
    askServer = null,
  }: {
    settings: SettingsStore;
    trust: TrustStore;
    terminal: TerminalStore;
    workspaceName: string | null;
    /** API specs of the workspace (Settings › Workspace › API specs). */
    specs?: SpecStore | null;
    /** "Ask the server" with the active file and environment. */
    askServer?: (() => Promise<void>) | null;
  } = $props();

  // Concept §6.9 order; Terminal (M4-03) goes between Appearance and Privacy.
  const SECTIONS: [SettingsSection, MessageKey][] = [
    ['general', 'settings.general'],
    ['workspace', 'settings.workspace'],
    ['network', 'settings.network'],
    ['appearance', 'settings.appearance'],
    ['terminal', 'settings.terminal'],
    ['privacy', 'settings.privacy'],
    ['about', 'settings.about'],
  ];

  let dialog: HTMLDialogElement | undefined = $state();

  $effect(() => {
    if (!dialog) {
      return;
    }
    // jsdom has no showModal; the open attribute keeps the sheet testable there.
    if (settings.open && !dialog.open) {
      if (typeof dialog.showModal === 'function') {
        dialog.showModal();
      } else {
        dialog.setAttribute('open', '');
      }
    } else if (!settings.open && dialog.open) {
      dialog.close?.();
      dialog.removeAttribute('open');
    }
  });
</script>

<dialog bind:this={dialog} class="sheet" aria-labelledby="settings-title" onclose={() => settings.close()}>
  <header>
    <h2 id="settings-title">{t('settings.title')}</h2>
    <button type="button" class="close" aria-label={t('settings.close')} onclick={() => settings.close()}>
      <svg width="10" height="10" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.5" stroke-linecap="round" aria-hidden="true"><path d="M6 6l12 12M18 6 6 18" /></svg>
    </button>
  </header>
  <div class="body">
    <nav aria-label={t('settings.sections')}>
      {#each SECTIONS as [id, label] (id)}
        <button type="button" aria-current={settings.section === id ? 'page' : undefined} onclick={() => (settings.section = id)}>{t(label)}</button>
      {/each}
    </nav>
    <section class="pane" aria-labelledby="settings-section-title">
      <h3 id="settings-section-title">{t(SECTIONS.find(([id]) => id === settings.section)?.[1] ?? 'settings.general')}</h3>
      {#if settings.section === 'general'}
        <SettingsGeneral {settings} />
      {:else if settings.section === 'workspace'}
        <SettingsWorkspace {settings} {trust} {workspaceName} {specs} {askServer} />
      {:else if settings.section === 'network'}
        <SettingsNetwork network={settings.network} />
      {:else if settings.section === 'appearance'}
        <SettingsAppearance {settings} />
      {:else if settings.section === 'terminal'}
        <SettingsTerminal {terminal} />
      {:else if settings.section === 'privacy'}
        <SettingsPrivacy {settings} {workspaceName} />
      {:else}
        <SettingsAbout {settings} />
      {/if}
    </section>
  </div>
</dialog>

<style>
  .sheet {
    width: min(620px, calc(100vw - 32px));
    max-height: calc(100vh - 64px);
    padding: 0;
    border: 1px solid var(--line);
    border-radius: var(--radius-l);
    background: var(--content);
    color: var(--text);
    box-shadow: 0 12px 32px rgb(20 23 28 / 22%);
  }

  .sheet::backdrop {
    background: rgb(20 23 28 / 25%);
  }

  header {
    display: flex;
    align-items: center;
    height: var(--bar-height);
    padding: 0 8px 0 16px;
    border-bottom: 1px solid var(--line);
    background: var(--bar);
  }

  h2 {
    flex: 1;
    margin: 0;
    color: var(--ink);
    font-size: var(--text-l);
    font-weight: 600;
  }

  .close {
    display: flex;
    align-items: center;
    justify-content: center;
    width: var(--control-height);
    height: var(--control-height);
    border: 0;
    border-radius: var(--radius-m);
    background: transparent;
    color: var(--muted);
  }

  .body {
    display: flex;
    min-height: 280px;
  }

  nav {
    display: flex;
    flex: 0 0 160px;
    flex-direction: column;
    gap: 2px;
    padding: 12px 8px;
    border-right: 1px solid var(--line);
    background: var(--bar);
  }

  nav button {
    height: var(--control-height);
    padding: 0 10px;
    border: 0;
    border-radius: var(--radius-m);
    background: transparent;
    color: var(--text);
    font-size: var(--text-m);
    text-align: left;
  }

  nav button[aria-current='page'] {
    background: var(--selection);
    color: var(--ink);
    font-weight: 600;
  }

  .pane {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 16px;
    min-width: 0;
    padding: 16px 20px 20px;
    overflow: auto;
  }

  h3 {
    margin: 0;
    color: var(--ink);
    font-size: var(--text-l);
    font-weight: 600;
  }

  @media (max-width: 520px) {
    .body {
      flex-direction: column;
    }

    nav {
      flex: 0 0 auto;
      flex-direction: row;
      border-right: 0;
      border-bottom: 1px solid var(--line);
    }
  }

  /* Forced colours drop backgrounds and shadows; a system-colour line keeps the state visible. */
  @media (forced-colors: active) {
    nav button[aria-current='page'] {
      outline: 2px solid Highlight;
      outline-offset: -2px;
    }
  }
</style>
