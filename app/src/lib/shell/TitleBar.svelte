<script lang="ts">
  // The toolbar of the Signal boards: search in the middle, environment on the right. It sits over
  // the cards; the workspace and the sidebar switch are in the sidebar, which reaches to the top of
  // the window. With the sidebar hidden the switch appears here, with room for the window controls.
  import { dispatch } from '../commands';
  import { t } from '../i18n';
  import Icon from '../icons/Icon.svelte';
  import type { Environment } from '../ipc/contract';
  import { environmentTone } from '../state/environment';
  import { tooltip } from '../ui/tooltip';
  import EnvironmentSwitcher from './EnvironmentSwitcher.svelte';

  let {
    sidebarHidden,
    environments,
    environment,
    environmentRequest,
    onSelectEnvironment,
  }: {
    sidebarHidden: boolean;
    environments: Environment[];
    environment: Environment | null;
    environmentRequest: number;
    onSelectEnvironment: (name: string | null) => void;
  } = $props();

  const tone = $derived(environmentTone(environment));
</script>

<!-- The overlay title bar has no native drag area; Tauri moves the window from marked elements. -->
<header class="titlebar" class:clear-controls={sidebarHidden} data-tone={tone} aria-label={t('titlebar.label')} data-tauri-drag-region>
  {#if sidebarHidden}
    <button type="button" class="icon-button" aria-label={t('titlebar.toggleSidebar')} use:tooltip={t('titlebar.toggleSidebar')} onclick={() => dispatch('view.toggleSidebar')}>
      <Icon name="layout-sidebar" size={16} />
    </button>
  {/if}

  <!-- Looks like a search field but only opens the palette, where the typing happens. -->
  <button
    type="button"
    class="jump"
    aria-label={t('titlebar.jumpTo')}
    aria-haspopup="dialog"
    aria-keyshortcuts="Meta+K"
    onclick={() => dispatch('view.jumpTo')}
  >
    <Icon name="search" size={14} />
    <span class="placeholder">{t('titlebar.jumpTo.placeholder')}</span>
    <kbd>⌘K</kbd>
  </button>

  <EnvironmentSwitcher {environments} selected={environment} openRequest={environmentRequest} onSelect={onSelectEnvironment} />

  <button type="button" class="icon-button" aria-label={t('titlebar.settings')} use:tooltip={t('titlebar.settings')} onclick={() => dispatch('app.settings')}>
    <Icon name="settings" size={16} />
  </button>
</header>

<style>
  .titlebar {
    --env-color: var(--line);

    display: flex;
    align-items: center;
    gap: 12px;
    height: var(--titlebar-height);
    padding: 0 12px;
    background: var(--bar);
    border-bottom: 1px solid var(--line);
    /* The 2 px environment line (concept §6.3) always shows the active environment colour. */
    box-shadow: inset 0 var(--env-line) 0 var(--env-color);
  }

  /* Room for the traffic lights placed by `trafficLightPosition`. */
  .titlebar.clear-controls {
    padding-left: 84px;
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

  .icon-button {
    display: flex;
    align-items: center;
    justify-content: center;
    width: var(--control-height);
    height: var(--control-height);
    border: 0;
    border-radius: var(--radius-m);
    background: transparent;
    color: var(--text);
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
