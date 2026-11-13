<script lang="ts">
  import { dispatch } from '../commands';
  import { t } from '../i18n';
  import type { AppState } from '../state/app.svelte';
  import FileTree from './FileTree.svelte';
  import EnvSpecGroup from './EnvSpecGroup.svelte';
  import SpecCoverage from './SpecCoverage.svelte';
  import Icon from '../icons/Icon.svelte';
  import { shortcutLabel } from '../state/keys';
  import { tooltip } from '../ui/tooltip';
  import AppMark from './AppMark.svelte';

  let {
    app,
    onPicked,
    overlay = false,
  }: {
    app: AppState;
    /** Called after a file or request was picked (closes the narrow overlay). */
    onPicked?: () => void;
    /** The narrow overlay sits under the toolbar: no window controls above it, no switch of its own. */
    overlay?: boolean;
  } = $props();

  const workspace = $derived(app.workspace.workspace);
  // "Sites · 5 files": the folder the workspace sits in tells two projects of the same name apart.
  const meta = $derived.by(() => {
    if (!workspace) return '';
    const folder = workspace.root.split('/').filter(Boolean).slice(-2, -1)[0] ?? '';
    return workspace.files.length === 1 ? t('sidebar.workspaceMetaOne', { folder }) : t('sidebar.workspaceMeta', { folder, count: String(workspace.files.length) });
  });
  const active = $derived(app.tabs.active);

  // Coverage counts the saved files: asked again when the specs, the environment, the file list
  // or a saved buffer change.
  const savedHashes = $derived(app.tabs.tabs.map((tab) => tab.baseHash).join('\n'));
  $effect(() => {
    const environment = app.workspace.environmentName;
    void app.specs.overview;
    void app.workspace.workspace;
    void savedHashes;
    void app.specs.loadCoverage(environment);
  });

  function outlineFor(path: string) {
    return app.tabs.get(path)?.outline ?? app.workspace.outlines[path] ?? null;
  }

  function openFile(path: string, keep: boolean): void {
    void app.tabs.open(path, !keep);
    onPicked?.();
  }

  function openRequest(path: string, index: number, keep: boolean): void {
    void app.tabs.openRequest(path, index, !keep).then(() => app.runs.activeRequestChanged(path, index));
    onPicked?.();
  }

  function sendRequest(path: string, index: number): void {
    void app.sendRequestAt(path, index);
    onPicked?.();
  }
</script>

<nav class="sidebar" aria-label={t('sidebar.label')}>
  {#if !overlay}
    <!-- The window controls sit on the left of this row (Tauri overlay title bar); it also moves the window. -->
    <div class="chrome" data-tauri-drag-region>
      <button type="button" class="icon-button" aria-label={t('titlebar.toggleSidebar')} use:tooltip={t('titlebar.toggleSidebar')} onclick={() => dispatch('view.toggleSidebar')}>
        <Icon name="layout-sidebar" size={16} />
      </button>
    </div>
  {/if}
  <button
    type="button"
    class="workspace"
    aria-label={t('titlebar.workspace', { name: workspace?.name ?? t('titlebar.workspace.none') })}
    onclick={() => dispatch('file.openFolder')}
  >
    <AppMark size={28} />
    <span class="text">
      <span class="name">{workspace?.name ?? t('titlebar.workspace.none')}</span>
      {#if meta}<span class="meta">{meta}</span>{/if}
    </span>
    <Icon name="chevron-down" size={12} />
  </button>
  <div class="header">
    <h2>{t('sidebar.heading')}</h2>
    <button type="button" class="icon-button" aria-label={t('sidebar.import')} onclick={() => dispatch('file.import')}>
      <Icon name="file-import" size={14} />
    </button>
  </div>
  <div class="body">
    {#if !workspace}
      <div class="empty">
        <p>{t('sidebar.empty')}</p>
        <button type="button" class="open" onclick={() => dispatch('file.openFolder')}>{t('sidebar.openFolder')}</button>
      </div>
    {:else if workspace.files.length === 0}
      <div class="empty">
        <p>{t('sidebar.noFiles')}</p>
      </div>
    {:else}
      <FileTree
        files={workspace.files}
        {outlineFor}
        glyphFor={(file) => app.workspace.glyph(file)}
        activePath={app.tabs.activePath}
        activeRequest={active?.activeRequest ?? null}
        onOpenFile={openFile}
        onOpenRequest={openRequest}
        onExpand={(path) => void app.workspace.loadOutline(path)}
        root={workspace.root}
        onTest={(path) => {
          void app.runs.runner.test([path]);
          onPicked?.();
        }}
        onCopy={(text) => void app.copyText(text)}
        onSendRequest={sendRequest}
      />
    {/if}
  </div>
  {#if workspace}
    <EnvSpecGroup
      envFiles={workspace.envFiles}
      environment={app.workspace.environmentName}
      specs={app.specs.overview?.specs ?? []}
      coverage={app.specs.coverage}
      onOpenVariables={(file) => app.showVariables(file)}
      onOpenSpec={(spec) => app.showSpec(spec.id)}
      onOpenSettings={() => void app.settings.show('workspace')}
      onCopy={(text) => void app.copyText(text)}
    />
    <SpecCoverage coverage={app.specs.coverage} onCreate={(endpoint) => void app.createRequest(endpoint)} />
    <button type="button" class="new" onclick={() => app.newRequest()}>
      <Icon name="plus" size={14} />
      <span class="text">{t('sidebar.newRequest')}</span>
      <kbd>{shortcutLabel('file.newRequest')}</kbd>
    </button>
  {/if}
</nav>

<style>
  .sidebar {
    display: flex;
    flex-direction: column;
    height: 100%;
    min-height: 0;
    background: var(--bar);
    border-right: 1px solid var(--line);
  }

  .chrome {
    flex: 0 0 auto;
    display: flex;
    align-items: center;
    justify-content: flex-end;
    height: var(--titlebar-height);
    padding: 0 12px;
  }

  .workspace {
    flex: 0 0 auto;
    display: flex;
    align-items: center;
    gap: 10px;
    margin: 4px 8px 8px;
    padding: 8px 10px;
    border: 1px solid var(--line);
    border-radius: var(--radius-l);
    background: var(--content);
    color: var(--muted);
    text-align: left;
  }

  .workspace .text {
    flex: 1;
    display: flex;
    flex-direction: column;
    min-width: 0;
  }

  .workspace .name {
    overflow: hidden;
    color: var(--ink);
    font-weight: 600;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .workspace .meta {
    overflow: hidden;
    font-size: var(--text-s);
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .header {
    flex: 0 0 auto;
    display: flex;
    align-items: center;
    height: var(--bar-height);
    padding: 0 8px 0 16px;
  }

  h2 {
    flex: 1;
    margin: 0;
    color: var(--muted);
    font-size: var(--text-s);
    font-weight: 600;
  }

  .body {
    flex: 1;
    min-height: 0;
    overflow: auto;
  }

  .icon-button {
    display: flex;
    align-items: center;
    justify-content: center;
    width: var(--row-height);
    height: var(--row-height);
    border: 0;
    border-radius: var(--radius-m);
    background: transparent;
    color: var(--text);
  }

  .empty {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 8px;
    padding: 8px 16px;
    font-size: var(--text-m);
    color: var(--muted);
  }

  p {
    margin: 0;
  }

  /* A dashed slot at the foot of the sidebar, as on the Signal boards. */
  .new {
    flex: 0 0 auto;
    display: flex;
    align-items: center;
    gap: 8px;
    margin: 8px;
    padding: 0 10px;
    height: var(--control-height);
    border: 1px dashed var(--line);
    border-radius: var(--radius-m);
    background: transparent;
    color: var(--text);
    font-size: var(--text-m);
    text-align: left;
  }

  .new:hover {
    background: var(--selection);
  }

  .new .text {
    flex: 1;
  }

  .new kbd {
    color: var(--muted);
    font-family: inherit;
    font-size: var(--text-s);
  }

  .open {
    height: var(--control-height);
    padding: 0 10px;
    border: 1px solid var(--line);
    border-radius: var(--radius-m);
    background: var(--content);
    color: var(--ink);
  }
</style>
