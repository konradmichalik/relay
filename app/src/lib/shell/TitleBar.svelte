<script lang="ts">
  import { dispatch } from '../commands';
  import { t } from '../i18n';
  import type { Environment } from '../ipc/contract';
  import { environmentTone } from '../state/environment';
  import EnvironmentSwitcher from './EnvironmentSwitcher.svelte';

  let {
    workspaceName,
    environments,
    environment,
    environmentRequest,
    onSelectEnvironment,
  }: {
    workspaceName: string | null;
    environments: Environment[];
    environment: Environment | null;
    environmentRequest: number;
    onSelectEnvironment: (name: string | null) => void;
  } = $props();

  const workspace = $derived(workspaceName ?? t('titlebar.workspace.none'));
  const tone = $derived(environmentTone(environment));
</script>

<!-- The overlay title bar has no native drag area; Tauri moves the window from marked elements. -->
<header class="titlebar" data-tone={tone} aria-label={t('titlebar.label')} data-tauri-drag-region>
  <button
    type="button"
    class="icon-button"
    aria-label={t('titlebar.toggleSidebar')}
    onclick={() => dispatch('view.toggleSidebar')}
  >
    <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
      <rect x="3" y="5" width="18" height="14" rx="2" />
      <path d="M9 5v14" />
    </svg>
  </button>

  <!-- The app icon (src-tauri/icons) redrawn: it is the only place the mark appears in the window. -->
  <svg class="logo" width="20" height="20" viewBox="0 0 512 512" aria-hidden="true">
    <rect x="50" y="50" width="412" height="412" rx="96" fill="#14171c" />
    <path d="M150 256h190m-70-80 80 80-80 80" fill="none" stroke="#3d5fe8" stroke-width="40" stroke-linecap="round" stroke-linejoin="round" />
    <circle cx="150" cy="256" r="28" fill="#eceef1" />
  </svg>

  <button
    type="button"
    class="workspace"
    aria-label={t('titlebar.workspace', { name: workspace })}
    onclick={() => dispatch('file.openFolder')}
  >
    {workspace}
    <svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="var(--muted)" stroke-width="2" stroke-linecap="round" aria-hidden="true">
      <path d="m6 9 6 6 6-6" />
    </svg>
  </button>

  <!-- Looks like a search field but only opens the palette, where the typing happens. -->
  <button
    type="button"
    class="jump"
    aria-label={t('titlebar.jumpTo')}
    aria-haspopup="dialog"
    aria-keyshortcuts="Meta+K"
    onclick={() => dispatch('view.jumpTo')}
  >
    <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" aria-hidden="true">
      <circle cx="11" cy="11" r="7" />
      <path d="m20 20-3.5-3.5" />
    </svg>
    <span class="placeholder">{t('titlebar.jumpTo.placeholder')}</span>
    <kbd>⌘K</kbd>
  </button>

  <EnvironmentSwitcher {environments} selected={environment} openRequest={environmentRequest} onSelect={onSelectEnvironment} />
</header>

<style>
  .titlebar {
    --env-color: var(--line);

    display: flex;
    align-items: center;
    gap: 12px;
    height: var(--titlebar-height);
    /* Room for the traffic lights placed by `trafficLightPosition`. */
    padding: 0 12px 0 84px;
    background: var(--bar);
    border-bottom: 1px solid var(--line);
    /* The 2 px environment line (concept §6.3) always shows the active environment colour. */
    box-shadow: inset 0 var(--env-line) 0 var(--env-color);
  }

  .titlebar[data-tone='neutral'] {
    --env-color: var(--env-neutral);
  }

  .titlebar[data-tone='warn'] {
    --env-color: var(--warn);
  }

  .titlebar[data-tone='risk'] {
    --env-color: var(--risk);
  }

  @media (prefers-reduced-motion: no-preference) {
    .titlebar {
      transition: box-shadow var(--duration-base) var(--ease);
    }
  }

  .icon-button,
  .workspace {
    display: flex;
    align-items: center;
    height: var(--control-height);
    border: 0;
    border-radius: var(--radius-m);
    background: transparent;
  }

  .icon-button {
    justify-content: center;
    width: var(--control-height);
    color: var(--text);
  }

  /* Closer to the workspace name than to the toggle: the flex gap is 12 px, the mark pulls 4 px back. */
  .logo {
    flex: 0 0 auto;
    margin-right: -4px;
  }

  .workspace {
    flex: 0 1 auto;
    gap: 6px;
    min-width: 0;
    padding: 0 8px;
    overflow: hidden;
    color: var(--ink);
    font-weight: 600;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .jump {
    flex: 1 1 240px;
    max-width: 420px;
    margin: 0 auto;
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
    height: var(--control-height);
    padding: 0 10px;
    border: 1px solid var(--line);
    border-radius: var(--radius-m);
    background: var(--content);
    color: var(--muted);
    font: inherit;
    text-align: left;
  }

  .placeholder {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .jump kbd {
    font-size: var(--text-s);
    color: var(--text);
  }
</style>
