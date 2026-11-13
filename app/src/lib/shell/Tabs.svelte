<script lang="ts">
  import { tick, type Snippet } from 'svelte';
  import { dispatch } from '../commands';
  import { t } from '../i18n';
  import { isDirty, type Tab } from '../state/tabs.svelte';
  import { baseName, filterTabs, fittingCount, folderSuffixes, visibleTabIndices } from '../state/tabs';
  import MenuItem from './MenuItem.svelte';
  import TabMenu from './TabMenu.svelte';
  import Icon from '../icons/Icon.svelte';
  import { tooltip } from '../ui/tooltip';

  let {
    tabs,
    activePath,
    allTabsRequest,
    testing,
    onActivate,
    onClose,
    onCloseOthers,
    onCloseToTheRight,
    onCopyPath,
    trailing,
  }: {
    tabs: Tab[];
    activePath: string | null;
    /** Changes when ⌘⇧A asks to open the list of all tabs. */
    allTabsRequest: number;
    testing: boolean;
    onActivate: (path: string) => void;
    onClose: (path: string) => void;
    onCloseOthers: (path: string) => void;
    onCloseToTheRight: (path: string) => void;
    onCopyPath: (path: string) => void;
    /** Controls for the open tab, shown before "Test file" (the Text/Form switch). */
    trailing?: Snippet;
  } = $props();

  let listWidth = $state(0);
  let menu = $state<{ kind: 'context'; path: string; x: number; y: number } | { kind: 'all'; x: number; y: number } | null>(null);
  let query = $state('');
  let overflowButton: HTMLButtonElement | undefined = $state();
  let tablist: HTMLDivElement | undefined = $state();

  const paths = $derived(tabs.map((tab) => tab.path));
  const suffixes = $derived(folderSuffixes(paths));
  const activeIndex = $derived(tabs.findIndex((tab) => tab.path === activePath));
  const visible = $derived(listWidth > 0 ? visibleTabIndices(tabs.length, activeIndex, fittingCount(listWidth)) : tabs.map((_, i) => i));
  const hiddenCount = $derived(tabs.length - visible.length);
  const matches = $derived(filterTabs(paths, query));

  let lastAllRequest = 0;
  $effect(() => {
    if (allTabsRequest !== lastAllRequest) {
      lastAllRequest = allTabsRequest;
      openAll();
    }
  });

  function openAll(): void {
    const rect = overflowButton?.getBoundingClientRect();
    query = '';
    menu = { kind: 'all', x: rect ? rect.left : 120, y: rect ? rect.bottom + 4 : 80 };
  }

  function openContext(event: MouseEvent, path: string): void {
    event.preventDefault();
    const target = event.currentTarget as HTMLElement;
    const rect = target.getBoundingClientRect();
    // A keyboard-opened context menu (⇧F10) has no pointer position; anchor it below the tab.
    const fromKeyboard = event.clientX === 0 && event.clientY === 0;
    menu = { kind: 'context', path, x: fromKeyboard ? rect.left : event.clientX, y: fromKeyboard ? rect.bottom : event.clientY };
  }

  function closeMenu(): void {
    const focusPath = menu?.kind === 'context' ? menu.path : activePath;
    menu = null;
    if (focusPath) {
      focusTab(focusPath);
    }
  }

  /** Reads the path before closing the menu: a `{@const}` from `menu` is gone once it is null. */
  function contextAction(run: (path: string) => void): void {
    if (menu?.kind !== 'context') {
      return;
    }
    const { path } = menu;
    menu = null;
    run(path);
    // The menu took the focus with it; the tab that is active now gets it back.
    void tick().then(() => activePath && focusTab(activePath));
  }

  function focusTab(path: string): void {
    tablist?.querySelector<HTMLElement>(`[data-path="${CSS.escape(path)}"]`)?.focus();
  }

  function pick(path: string): void {
    menu = null;
    onActivate(path);
    void tick().then(() => focusTab(path));
  }

  function onTabKey(event: KeyboardEvent, position: number, path: string): void {
    // WebKit fires no contextmenu event for ⇧F10, so the keys open the menu themselves.
    if (event.key === 'ContextMenu' || (event.shiftKey && event.key === 'F10')) {
      event.preventDefault();
      const rect = (event.currentTarget as HTMLElement).getBoundingClientRect();
      menu = { kind: 'context', path, x: rect.left, y: rect.bottom };
      return;
    }
    const step = event.key === 'ArrowRight' ? 1 : event.key === 'ArrowLeft' ? -1 : 0;
    if (step === 0) {
      return;
    }
    event.preventDefault();
    const target = tabs[visible[(position + step + visible.length) % visible.length]];
    if (target) {
      onActivate(target.path);
      focusTab(target.path);
    }
  }

  function onAuxClick(event: MouseEvent, path: string): void {
    if (event.button === 1) {
      onClose(path);
    }
  }
</script>

<div class="tabbar">
  <div class="tablist" role="tablist" aria-label={t('tabs.label')} bind:this={tablist} bind:clientWidth={listWidth}>
    {#each visible as index, position (tabs[index].path)}
      {@const tab = tabs[index]}
      {@const selected = tab.path === activePath}
      <div class="tab" class:selected class:preview={tab.preview}>
        <button
          data-path={tab.path}
          type="button"
          role="tab"
          class="label"
          aria-selected={selected}
          tabindex={selected ? 0 : -1}
          use:tooltip={tab.path}
          onclick={() => onActivate(tab.path)}
          onkeydown={(event) => onTabKey(event, position, tab.path)}
          oncontextmenu={(event) => openContext(event, tab.path)}
          onauxclick={(event) => onAuxClick(event, tab.path)}
        >
          <span class="ico"><Icon name="file-code" size={13} /></span>
          <span class="name">{baseName(tab.path)}</span>
          {#if suffixes[index]}
            <span class="suffix">{suffixes[index]}</span>
          {/if}
          {#if isDirty(tab)}
            <span class="dot" aria-hidden="true"></span>
            <span class="visually-hidden">{t('tabs.unsaved')}</span>
          {/if}
          {#if tab.preview}
            <span class="visually-hidden">{t('tabs.preview')}</span>
          {/if}
        </button>
        <!-- Pointer only: a tablist may hold only tabs. ⌘W and the tab's context menu (⇧F10) close by keyboard. -->
        <button type="button" class="close" tabindex="-1" aria-hidden="true" aria-label={t('tabs.close', { name: baseName(tab.path) })} onclick={() => onClose(tab.path)}>
          <Icon name="x" size={10} stroke={2.5} />
        </button>
      </div>
    {/each}
  </div>

  {#if hiddenCount > 0}
    <button
      bind:this={overflowButton}
      type="button"
      class="overflow"
      aria-haspopup="menu"
      aria-expanded={menu?.kind === 'all'}
      aria-label={t('tabs.more', { count: String(hiddenCount) })}
      use:tooltip={t('tabs.all')}
      onclick={openAll}
    >
      +{hiddenCount}
      <Icon name="chevron-down" size={10} style="color: var(--muted)" />
    </button>
  {/if}

  {#if tabs.length > 0}
    {#if trailing}
      <div class="trailing">{@render trailing()}</div>
    {/if}
    <button type="button" class="test" use:tooltip={t('tabs.testFile.title')} disabled={testing} onclick={() => dispatch('run.testFile')}>
      <Icon name="list-check" size={12} />
      {testing ? t('tabs.testFile.running') : t('tabs.testFile')}
      <kbd>⌘⇧R</kbd>
    </button>
  {/if}
</div>

{#if menu?.kind === 'context'}
  <TabMenu x={menu.x} y={menu.y} label={t('tabs.contextMenu')} onClose={closeMenu}>
    <MenuItem icon="x" onclick={() => contextAction(onClose)}>{t('tabs.closeTab')}</MenuItem>
    <MenuItem icon="square-x" onclick={() => contextAction(onCloseOthers)}>{t('tabs.closeOthers')}</MenuItem>
    <MenuItem icon="arrow-bar-to-right" onclick={() => contextAction(onCloseToTheRight)}>{t('tabs.closeToTheRight')}</MenuItem>
    <MenuItem icon="copy" onclick={() => contextAction(onCopyPath)}>{t('context.copyPath')}</MenuItem>
  </TabMenu>
{:else if menu?.kind === 'all'}
  <TabMenu x={menu.x} y={menu.y} label={t('tabs.all')} onClose={closeMenu}>
    <input class="search" type="search" bind:value={query} aria-label={t('tabs.search')} placeholder={t('tabs.search')}
      onkeydown={(event) => {
        if (event.key === 'Enter' && matches.length > 0) pick(paths[matches[0]]);
      }} />
    {#each matches as index (paths[index])}
      <button type="button" role="menuitem" class:current={paths[index] === activePath} onclick={() => pick(paths[index])}>
        <span class="menu-name" class:preview={tabs[index].preview}>{baseName(paths[index])}</span>
        {#if suffixes[index]}<span class="suffix">{suffixes[index]}</span>{/if}
        {#if isDirty(tabs[index])}<span class="dot" aria-hidden="true"></span>{/if}
      </button>
    {:else}
      <p class="none">{t('tabs.noMatch')}</p>
    {/each}
  </TabMenu>
{/if}

<style>
  /* Tabs are chips on the card, the selected one tinted ("Signal" boards). */
  .tabbar {
    flex: 0 0 var(--bar-height);
    display: flex;
    align-items: center;
    min-width: 0;
    padding: 0 8px;
    background: var(--content);
    border-bottom: 1px solid var(--line);
  }

  .tablist {
    flex: 1 1 auto;
    min-width: 0;
    display: flex;
    align-items: center;
    gap: 4px;
    overflow: hidden;
  }

  .tab {
    position: relative;
    flex: 0 1 168px;
    min-width: 72px;
    max-width: 168px;
    display: flex;
    align-items: stretch;
    height: var(--control-height);
    border-radius: var(--radius-m);
    color: var(--muted);
  }

  .tab.selected {
    background: color-mix(in srgb, var(--action) 12%, transparent);
    color: var(--ink);
    font-weight: 500;
  }

  .ico {
    display: inline-flex;
    flex: 0 0 auto;
    color: var(--muted);
  }

  .tab.selected .ico {
    color: var(--action);
  }

  .label {
    flex: 1;
    display: flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
    padding: 0 4px 0 12px;
    border: 0;
    background: transparent;
    color: inherit;
    font-weight: inherit;
    white-space: nowrap;
  }

  .label:focus-visible {
    outline-offset: -2px;
  }

  .name {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .suffix {
    flex: 0 0 auto;
    color: var(--muted);
    font-size: var(--text-s);
    font-weight: 400;
  }

  .dot {
    flex: 0 0 auto;
    width: 6px;
    height: 6px;
    border-radius: 999px;
    background: var(--muted);
  }

  .close {
    flex: 0 0 auto;
    align-self: center;
    display: flex;
    align-items: center;
    justify-content: center;
    width: 18px;
    height: 18px;
    margin-right: 6px;
    padding: 0;
    border: 0;
    border-radius: var(--radius-s);
    background: transparent;
    color: var(--muted);
    visibility: hidden;
  }

  /* Hover-only close is a mouse shortcut; ⌘W and the context menu cover the keyboard. */
  .tab:hover .close,
  .tab.selected .close {
    visibility: visible;
  }

  .overflow,
  .test {
    align-self: center;
    display: flex;
    align-items: center;
    gap: 4px;
    height: 24px;
    margin: 0 4px;
    padding: 0 8px;
    border: 0;
    border-radius: var(--radius-s);
    color: var(--ink);
    font-size: var(--text-m);
    white-space: nowrap;
  }

  .trailing {
    align-self: center;
    display: flex;
    margin: 0 4px;
  }

  .trailing:empty {
    display: none;
  }

  .overflow {
    background: var(--selection);
  }

  /* A real button like the others in the app: edge and fill, not bare text. */
  .test {
    gap: 6px;
    border: 1px solid var(--line);
    border-radius: var(--radius-m);
    background: var(--content);
  }

  .test:hover:not(:disabled) {
    background: var(--selection);
  }

  .test:disabled {
    color: var(--muted);
  }

  .test kbd {
    color: var(--muted);
    font-size: var(--text-s);
  }

  .search {
    height: var(--control-height);
    margin-bottom: 4px;
    padding: 0 8px;
    border: 1px solid var(--line);
    border-radius: var(--radius-s);
    background: var(--content);
    color: var(--ink);
  }

  .current {
    font-weight: 600;
  }

  .none {
    margin: 0;
    padding: 4px 8px;
    color: var(--muted);
    font-size: var(--text-m);
  }

  .visually-hidden {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
    white-space: nowrap;
  }

  /* Forced colours drop backgrounds and shadows; a system-colour line keeps the state visible. */
  @media (forced-colors: active) {
    .tab.selected {
      border-bottom: 2px solid Highlight;
    }
  }
</style>
