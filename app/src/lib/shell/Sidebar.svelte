<script lang="ts">
  import { dispatch } from '../commands';
  import { t } from '../i18n';
  import type { AppState } from '../state/app.svelte';
  import FileTree from './FileTree.svelte';
  import EnvSpecGroup from './EnvSpecGroup.svelte';
  import SpecCoverage from './SpecCoverage.svelte';
  import Icon from '../icons/Icon.svelte';

  let { app, onPicked }: { app: AppState; /** Called after a file or request was picked (closes the narrow overlay). */ onPicked?: () => void } = $props();

  const workspace = $derived(app.workspace.workspace);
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
</script>

<nav class="sidebar" aria-label={t('sidebar.label')}>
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
      />
    {/if}
  </div>
  {#if workspace}
    <EnvSpecGroup
      envFiles={workspace.envFiles}
      environment={app.workspace.environmentName}
      specs={app.specs.overview?.specs ?? []}
      coverage={app.specs.coverage}
      onOpenVariables={() => dispatch('view.variables')}
      onOpenSpecs={() => void app.settings.show('workspace')}
    />
    <SpecCoverage coverage={app.specs.coverage} onCreate={(endpoint) => void app.createRequest(endpoint)} />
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

  .open {
    height: var(--control-height);
    padding: 0 10px;
    border: 1px solid var(--line);
    border-radius: var(--radius-m);
    background: var(--content);
    color: var(--ink);
  }
</style>
