<script lang="ts">
  import { onMount, tick, untrack } from 'svelte';
  import { dispatch } from './lib/commands';
  import EditorPane from './lib/form/EditorPane.svelte';
  import ViewToggle from './lib/form/ViewToggle.svelte';
  import { t } from './lib/i18n';
  import { inTauri, ipc } from './lib/ipc';
  import { isDirty } from './lib/state/tabs.svelte';
  import type { ResultChip } from './lib/state/resultChip';
  import type { BodySource } from './lib/ipc/contract';
  import Palette from './lib/palette/Palette.svelte';
  import ResponsePanel from './lib/response/ResponsePanel.svelte';
  import LastRunButton from './lib/runner/LastRunButton.svelte';
  import RunnerPanel from './lib/runner/RunnerPanel.svelte';
  import { listenForDrops, setWindowTheme } from './lib/platform';
  import EmptyFolder from './lib/shell/EmptyFolder.svelte';
  import EmptyState from './lib/shell/EmptyState.svelte';
  import ProductionConfirm from './lib/shell/ProductionConfirm.svelte';
  import Settings from './lib/shell/Settings.svelte';
  import Sidebar from './lib/shell/Sidebar.svelte';
  import Splitter from './lib/shell/Splitter.svelte';
  import StatusBar from './lib/shell/StatusBar.svelte';
  import Tabs from './lib/shell/Tabs.svelte';
  import TitleBar from './lib/shell/TitleBar.svelte';
  import FilePeek from './lib/shell/FilePeek.svelte';
  import ImportSheet from './lib/shell/ImportSheet.svelte';
  import Toasts from './lib/shell/Toasts.svelte';
  import TrustBanner from './lib/shell/TrustBanner.svelte';
  import SpecPanel from './lib/spec/SpecPanel.svelte';
  import VariablesPanel from './lib/variables/VariablesPanel.svelte';
  import Welcome from './lib/shell/Welcome.svelte';
  import { AppState } from './lib/state/app.svelte';
  import { insertSchemaCheck } from './lib/state/schemaCheck';
  import { errorMessage } from './lib/state/errors';
  import { applyFont, applyTextSize, applyTheme } from './lib/state/appearance';
  import { guardKeyAction } from './lib/state/guard';
  import { shortcutFor } from './lib/state/keys';
  import { CARD_GAP, clampResponse, RESPONSE_MIN, SIDEBAR_MAX, SIDEBAR_MIN, SPLIT_MAX, SPLIT_MIN } from './lib/state/layout';
  import { runOutcome } from './lib/state/runner';
  import { tabForDigit } from './lib/state/tabs';
  import type { OperationRef } from './lib/ipc/contract';
  import { matchedOperation } from './lib/state/spec.svelte';
  import type { EditorSpec, LastRunLink, SpecView } from './lib/views';

  const app = new AppState(ipc);
  const nativeMenu = inTauri();
  const KEY_STEP = 16;
  // Pointer to response width: the response card's right margin plus half the gap, see `--card-gap`.
  const CARD_GAP_OFFSET = CARD_GAP * 1.5;

  const layout = app.layout;
  const runner = app.runs.runner;
  const workspace = $derived(app.workspace.workspace);
  const active = $derived(app.tabs.active);
  const showSidebar = $derived(!layout.narrow && layout.prefs.sidebarVisible);
  // The first launch screen gets the whole width; there is nothing to respond to yet.
  const showResponse = $derived(layout.prefs.responseVisible && workspace !== null);
  // The latest result of each request of the active file, for the headers of its blocks.
  const resultChips = $derived.by(() => {
    const chips = new Map<number, ResultChip>();
    const tab = app.tabs.active;
    const file = tab ? app.workspace.fileByPath(tab.path) : null;
    if (!tab?.outline || !file) return chips;
    for (const request of tab.outline.requests) {
      const chip = app.workspace.chipFor(file.relative, request.key);
      if (chip) chips.set(request.index, chip);
    }
    return chips;
  });
  // The stored width may not fit a smaller window; the editor keeps its minimum.
  const responseWidth = $derived(
    clampResponse(layout.prefs.responseWidth, layout.windowWidth, showSidebar ? layout.prefs.sidebarWidth : 0),
  );
  // Only the editor of the active file moves the cursor; another file's last report is stale.
  const cursor = $derived(app.cursor && app.cursor.path === active?.path ? app.cursor : null);
  const reveal = $derived(app.tabs.reveal && app.tabs.reveal.path === active?.path ? app.tabs.reveal : null);
  const lastRun: LastRunLink | null = $derived(
    runner.run ? { label: runner.run.label, outcome: runOutcome(runner.run), onOpen: () => runner.show() } : null,
  );
  const specs = app.specs;

  // Block headers follow the text and the environment; the store debounces like the outline.
  $effect(() => {
    if (active?.loaded && workspace) {
      specs.rematch(active.path, active.text, app.workspace.environmentName);
    }
  });

  const editorSpec: EditorSpec | null = $derived.by(() => {
    if (!active || specs.endpoints.length === 0) return null;
    const path = active.path;
    return {
      matches: specs.matches[path] ?? [],
      endpoints: specs.endpoints,
      docs: (operation: OperationRef) => specs.loadDocs(operation),
      onShowDocs: (index: number) => showDocs(path, index),
      onChoose: (index: number, operation: OperationRef | null) => void chooseOperation(path, index, operation),
    };
  });

  // The Docs tab follows the request under the cursor; the body hover follows the shown response.
  const activeMatch = $derived(active ? specs.matchFor(active.path, active.activeRequest) : null);
  const responseMatch = $derived.by(() => {
    if (!active || active.response.kind !== 'done') return activeMatch;
    const result = active.response.result;
    return specs.matchByKey(active.path, result.id.slice(result.file.length + 1)) ?? activeMatch;
  });
  $effect(() => {
    for (const operation of [matchedOperation(activeMatch), matchedOperation(responseMatch)]) {
      if (operation) void specs.loadDocs(operation);
    }
  });
  const specView: SpecView | null = $derived.by(() => {
    if (!active || !activeMatch) return null;
    const path = active.path;
    const index = activeMatch.index;
    return {
      match: activeMatch,
      docs: specs.docsOf(matchedOperation(activeMatch)),
      bodyDocs: specs.docsOf(matchedOperation(responseMatch)),
      docsRequest: specs.docsRequest,
      onChoose: (operation: OperationRef | null) => void chooseOperation(path, index, operation),
    };
  });

  /** The header label of a matched request: its docs in the response column. */
  function showDocs(path: string, index: number): void {
    void app.runs.activeRequestChanged(path, index);
    if (!layout.prefs.responseVisible) layout.toggleResponse();
    if (runner.open) runner.close();
    app.variables.close();
    specs.closeScreen();
    specs.showDocs();
  }

  async function chooseOperation(path: string, index: number, operation: OperationRef | null): Promise<void> {
    const key = specs.matchFor(path, index)?.key;
    if (key === undefined) return;
    try {
      await specs.choose(path, key, operation);
    } catch (error) {
      app.toasts.show({ tone: 'warn', title: t('spec.choose.failed'), message: errorMessage(error), actions: [] });
    }
  }

  async function askServer(): Promise<void> {
    const tab = app.tabs.active;
    await specs.askServer(tab?.path ?? null, tab?.loaded ? tab.text : null, app.workspace.environmentName);
  }

  let columns: HTMLDivElement | undefined = $state();
  let responsePane: HTMLElement | undefined = $state();

  // A run opens the runner in the response column, so a hidden column comes back (D9).
  $effect(() => {
    if (runner.open && untrack(() => !layout.prefs.responseVisible)) {
      layout.toggleResponse();
    }
  });
  // Opening a folder removes the start window together with the button that had focus; the file
  // list takes it over, so keyboard users do not restart at the top of the window.
  let focusedRoot: string | null = null;
  $effect(() => {
    const root = workspace?.root ?? null;
    if (root === focusedRoot) {
      return;
    }
    focusedRoot = root;
    if (root !== null) {
      void tick().then(() => {
        if (document.activeElement === null || document.activeElement === document.body) {
          document.querySelector<HTMLElement>('nav.sidebar .tree button')?.focus();
        }
      });
    }
  });

  let dropEnabled = $state(false);
  let dropActive = $state(false);

  applyTextSize(app.settings.textSize);
  applyFont(app.settings.font);
  applyTheme(app.settings.theme);

  onMount(() => {
    const unregister = app.registerCommands();
    const unlisten = app.listen();
    void unlisten.then(() => app.start());
    if (app.settings.theme !== 'system') {
      void setWindowTheme(app.settings.theme);
    }
    const stopDrops = listenForDrops((event) => {
      dropActive = event.type === 'enter';
      if (event.type === 'drop' && event.paths.length > 0) {
        void app.handleOpenRequest(event.paths[0]);
      }
    }).then((stop) => {
      dropEnabled = stop !== null;
      return stop;
    });
    return () => {
      unregister();
      void unlisten.then((stop) => stop());
      void stopDrops.then((stop) => stop?.());
    };
  });

  /** Capture phase: while the production guard is shown it sees ↵ before the editor or a button. */
  function onKeyCapture(event: KeyboardEvent): void {
    // The palette is modal on top of the guard: its ↵ and ⎋ belong to the palette.
    if (!app.runs.confirmation || app.palette.open) {
      return;
    }
    const action = guardKeyAction(event);
    if (action === 'pass') {
      return;
    }
    event.preventDefault();
    event.stopPropagation();
    if (action === 'confirm') {
      app.runs.confirm();
    } else if (action === 'cancel') {
      app.runs.dismissConfirmation();
    }
  }

  /** Bubble phase: keys the editor or a control already handled arrive with `defaultPrevented`. */
  function onKey(event: KeyboardEvent): void {
    // The settings, import and palette sheets are modal: ⎋ closes them, and no shortcut acts
    // behind them.
    if (event.defaultPrevented || app.settings.open || app.importOpen || app.peeked !== null || app.palette.open) {
      return;
    }
    if (event.key === 'Escape' && layout.narrow && layout.overlayOpen) {
      layout.overlayOpen = false;
      return;
    }
    if (event.key === 'Escape' && app.variables.open) {
      closeVariables();
      return;
    }
    if (event.key === 'Escape' && app.specs.screen) {
      closeSpecScreen();
      return;
    }
    if (event.key === 'Escape' && runner.open) {
      closeRunner();
      return;
    }
    // The production confirmation took ⎋ in the capture phase already, so it has priority.
    if (event.key === 'Escape' && active?.response.kind === 'sending') {
      void app.runs.cancel();
      return;
    }
    const shortcut = shortcutFor(event, nativeMenu);
    if (!shortcut) {
      return;
    }
    event.preventDefault();
    if (shortcut.kind === 'command') {
      dispatch(shortcut.id);
    } else {
      const index = tabForDigit(app.tabs.tabs.length, shortcut.digit);
      if (index !== null) {
        app.tabs.activate(app.tabs.tabs[index].path);
      }
    }
  }

  /** "‹ Response" and ⎋: focus moves to the "Last run" entry that reopens the runner. */
  function closeRunner(): void {
    runner.close();
    void tick().then(() => responsePane?.querySelector<HTMLElement>('.last-run')?.focus());
  }

  // The response column shows one thing at a time: a run that starts takes it from the variables.
  $effect(() => {
    if (!runner.open) return;
    untrack(() => {
      app.variables.close();
      app.specs.closeScreen();
    });
  });

  /** The back button goes away with the screen, so focus returns to the editor. */
  function closeVariables(): void {
    app.variables.close();
    void tick().then(() => document.querySelector<HTMLElement>('.editor .cm-content')?.focus());
  }

  function closeSpecScreen(): void {
    app.specs.closeScreen();
    void tick().then(() => document.querySelector<HTMLElement>('.editor .cm-content')?.focus());
  }

  function dragSplit(clientY: number): void {
    const rect = columns?.getBoundingClientRect();
    if (rect && rect.height > 0) {
      layout.setSplit((clientY - rect.top) / rect.height);
    }
  }

  async function saveBody(source: BodySource, suggestedName: string): Promise<void> {
    try {
      const saved = await ipc.saveBody(source, suggestedName);
      if (saved !== null) app.toasts.show({ tone: 'info', title: t('response.save.done'), message: saved, actions: [] });
    } catch (error) {
      app.toasts.show({ tone: 'warn', title: t('response.save.failed'), message: errorMessage(error), actions: [] });
    }
  }

  function historyBodyUrl(entryId: string): string {
    const key = active?.history?.key ?? '';
    return ipc.bodyUrl({ historyKey: key, entryId });
  }
</script>

<svelte:window bind:innerWidth={layout.windowWidth} onkeydowncapture={onKeyCapture} onkeydown={onKey} />

<div class="window">
  {#if workspace}
    <h1 class="visually-hidden">{t('app.heading', { name: workspace.name })}</h1>
  {/if}
  {#if showSidebar}
    <div class="sidebar-column" style:width={`${layout.prefs.sidebarWidth}px`}>
      <Sidebar {app} />
    </div>
    <Splitter
      orientation="vertical"
      label={t('layout.resizeSidebar')}
      value={layout.prefs.sidebarWidth}
      min={SIDEBAR_MIN}
      max={SIDEBAR_MAX}
      onDrag={(x) => layout.setSidebarWidth(x)}
      onStep={(d) => layout.setSidebarWidth(layout.prefs.sidebarWidth + d * KEY_STEP)}
    />
  {/if}

  <div class="main">
    <TitleBar
      sidebarHidden={!showSidebar}
      environments={workspace?.environments ?? []}
      environment={app.workspace.environment}
      environmentRequest={app.environmentRequest}
      onSelectEnvironment={(name) => app.workspace.selectEnvironment(name)}
    />

    <div class="banners">
      {#if workspace && app.trust.visible && app.trust.needs}
        <TrustBanner
          needs={app.trust.needs}
          offered={app.trust.offered}
          busy={app.trust.busy}
          onTrust={() => void app.trust.trust()}
          onNotNow={() => app.trust.notNow()}
        />
      {/if}
    </div>

    <div class="columns" class:narrow={layout.narrow} class:alone={!showResponse} bind:this={columns}>
      {#if layout.narrow && layout.overlayOpen}
        <div class="overlay-backdrop" aria-hidden="true" onpointerdown={() => (layout.overlayOpen = false)}></div>
        <div class="sidebar-overlay">
          <Sidebar {app} overlay onPicked={() => (layout.overlayOpen = false)} />
        </div>
      {/if}

      <main class="pane editor" aria-label={t('editor.label')} style:flex-grow={layout.narrow && showResponse ? layout.prefs.split : 1}>
        {#if !workspace}
          <Welcome
            recent={app.workspace.recent}
            terminal={app.terminal}
            onOpen={() => void app.openFolder()}
            onOpenRecent={(root) => void app.openFolder(root)}
            onOpenExample={() => void app.openExample()}
            {dropEnabled}
            {dropActive}
          />
        {:else}
          <Tabs
            tabs={app.tabs.tabs}
            activePath={app.tabs.activePath}
            allTabsRequest={app.allTabsRequest}
            testing={runner.testing}
            onActivate={(path) => app.tabs.activate(path)}
            onClose={(path) => app.tabs.close(path)}
            onCloseOthers={(path) => app.tabs.closeOthers(path)}
            onCloseToTheRight={(path) => app.tabs.closeToTheRight(path)}
            onCopyPath={(path) => void app.copyText(path)}
          >
            {#snippet trailing()}
              {#if active?.loaded}
                <ViewToggle view={active.view} readOnly={active.readOnly} onView={(view) => app.tabs.update(active.path, { view })} />
              {/if}
            {/snippet}
          </Tabs>
          {#if workspace.files.length === 0}
            <EmptyFolder
              onCreate={(name) => app.createFile(name)}
              onCurl={(command, name) => app.createFromCurl(command, name)}
              onOpenExample={() => void app.openExample()}
            />
          {:else if active?.loaded}
            {#key active.path}
              <EditorPane
                view={active.view}
                onView={(view) => app.tabs.update(active.path, { view })}
                activeRequest={active.activeRequest}
                loadForm={(text, index) => ipc.requestForm(active.path, text, index)}
                editRequest={(text, index, edit) => ipc.editRequest({ path: active.path, text, index, edit }).then((result) => result.text)}
                path={active.path}
                text={active.text}
                outline={active.outline}
                readOnly={active.readOnly}
                onChange={(text) => app.tabs.edit(active.path, text)}
                onSend={(index) => void app.runs.send(index)}
                onActiveRequest={(index) => void app.runs.activeRequestChanged(active.path, index)}
                {reveal}
                onCursor={(line, column) => (app.cursor = { path: active.path, line, column })}
                explainVariable={(offset, text) => app.explainVariable(active.path, offset, text)}
                showFile={(reference) => void app.showReferencedFile(active.path, reference)}
                convertPaste={(text) => app.convertPaste(text)}
                spec={editorSpec}
              results={resultChips}
                insert={app.insertRequest && app.insertRequest.path === active.path ? app.insertRequest : null}
              />
            {/key}
          {:else if !active}
            <EmptyState title={t('editor.empty.title')} hint={t('editor.empty.hint')} />
          {/if}
        {/if}
      </main>

      {#if showResponse}
        <Splitter
          gap
          orientation={layout.narrow ? 'horizontal' : 'vertical'}
          label={t('layout.resizeResponse')}
          value={layout.narrow ? layout.prefs.split * 100 : layout.prefs.responseWidth}
          min={layout.narrow ? SPLIT_MIN * 100 : RESPONSE_MIN}
          max={layout.narrow ? SPLIT_MAX * 100 : layout.windowWidth}
          onDrag={(x, y) => (layout.narrow ? dragSplit(y) : layout.setResponseWidth(layout.windowWidth - x - CARD_GAP_OFFSET))}
          onStep={(d) =>
            layout.narrow ? layout.setSplit(layout.prefs.split + d * 0.05) : layout.setResponseWidth(layout.prefs.responseWidth - d * KEY_STEP)}
        />
        <section
          class="pane response"
          aria-label={t('response.label')}
          style:width={layout.narrow ? null : `${responseWidth}px`}
          style:flex-grow={layout.narrow ? 1 - layout.prefs.split : 0}
          bind:this={responsePane}
        >
          {#if app.runs.confirmation}
            <ProductionConfirm
              confirmation={app.runs.confirmation}
              onConfirm={() => app.runs.confirm()}
              onCancel={() => app.runs.dismissConfirmation()}
            />
          {/if}
          {#if app.variables.open}
            <VariablesPanel {app} onBack={closeVariables} />
          {:else if app.specs.screen}
            <SpecPanel {app} onBack={closeSpecScreen} />
          {:else if runner.open && runner.run}
            <RunnerPanel
              run={runner.run}
              bail={runner.bail}
              onBail={(bail) => (runner.bail = bail)}
              failuresOnly={runner.failuresOnly}
              onFailuresOnly={(failuresOnly) => (runner.failuresOnly = failuresOnly)}
              requestFor={(planned) => runner.requestFor(planned)}
              onBack={closeRunner}
              onCancel={() => void runner.cancel()}
              onRerunFailed={() => void runner.rerunFailed()}
              onRunAgain={() => void runner.runAgain()}
              onExportJunit={() => void runner.exportJunit()}
              onOpenRow={(planned) =>
                void runner.openRow(planned).then((opened) => opened && app.runs.activeRequestChanged(opened.path, opened.index))}
              copy={(text) => navigator.clipboard.writeText(text)}
            />
          {:else if active}
            <ResponsePanel
              state={active.response}
              history={active.history}
              position={active.position}
              onNavigate={(position) => app.tabs.update(active.path, { position })}
              onCancel={() => void app.runs.cancel()}
              {historyBodyUrl}
              onSaveBody={(source, name) => void saveBody(source, name)}
              onShowFile={(file, line) => void app.showErrorLocation(active.path, file, line)}
              missing={{
                environment: app.workspace.environmentName,
                onUseOnce: (values) => void app.runs.sendOnce(active.path, values),
                onSave: (values) => app.runs.savePrivate(active.path, values),
              }}
              {lastRun}
              onInsertSchemaCheck={() => void insertSchemaCheck(ipc, app.tabs, app.toasts, active.path, (index) => app.specs.matchFor(active.path, index))}
              spec={specView}
              diffHistory={(key, currentId, baseId) => ipc.diffHistory(key, currentId, baseId)}
            />
          {:else if !app.runs.confirmation}
            <div class="pane-bar">
              {#if lastRun}
                <LastRunButton link={lastRun} />
              {/if}
            </div>
            <EmptyState title={t('response.empty.title')} hint={t('response.empty.hint')} />
          {/if}
        </section>
      {/if}
    </div>

    <StatusBar
      unprotected={workspace?.unprotectedPrivateEnvFiles ?? []}
      workspaceRoot={workspace?.root ?? null}
      save={active?.loaded ? (isDirty(active) ? 'unsaved' : 'saved') : null}
      environment={app.workspace.environment}
      {cursor}
      dialect={active?.outline?.dialect ?? null}
      invalidSpecs={workspace ? specs.invalid : []}
      onSpecs={() => void app.settings.show('workspace')}
    />
  </div>
  <Toasts toasts={app.toasts} />
  <Settings settings={app.settings} trust={app.trust} terminal={app.terminal} workspaceName={workspace?.name ?? null} {specs} {askServer} />
  <Palette {app} />
  <FilePeek file={app.peeked} onClose={() => (app.peeked = null)} />
  <ImportSheet
    open={app.importOpen}
    onClose={() => (app.importOpen = false)}
    onImport={async (command, name) => {
      const outcome = await app.createFromCurl(command, name);
      if (outcome === null) app.importOpen = false;
      return outcome;
    }}
  />
</div>

<style>
  /* The sidebar reaches from the top to the bottom of the window; the toolbar, the cards and the
     status bar sit in the column next to it ("Signal" boards). */
  .window {
    display: flex;
    height: 100vh;
  }

  .main {
    flex: 1 1 0;
    display: grid;
    grid-template-rows: var(--titlebar-height) auto minmax(0, 1fr) var(--statusbar-height);
    /* Without it the column grows to the toolbar's content width and pushes the switcher off-screen. */
    grid-template-columns: minmax(0, 1fr);
    min-width: 0;
  }

  .columns {
    position: relative;
    display: flex;
    min-height: 0;
    min-width: 0;
  }

  .columns.narrow {
    flex-direction: column;
  }

  .sidebar-column {
    flex: 0 0 auto;
    min-height: 0;
  }

  .pane {
    display: flex;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
    overflow: hidden;
    background: var(--content);
    border: 1px solid var(--line);
    border-radius: var(--radius-card);
    box-shadow: var(--shadow-card);
  }

  .editor {
    flex: 1 1 0;
    /* The minimum is for the content: the card's border sits inside the box (2 px). */
    min-width: calc(var(--editor-min) + 2px);
    margin: var(--card-gap) 0 var(--card-gap) var(--card-gap);
  }

  .response {
    flex: 0 0 auto;
    min-width: var(--response-min);
    margin: var(--card-gap) var(--card-gap) var(--card-gap) 0;
  }

  /* Without the response card nothing else supplies the gap at the window edge. */
  .alone .editor {
    margin-right: var(--card-gap);
  }

  .narrow .editor,
  .narrow .response {
    flex-basis: 0;
    min-width: 0;
    width: auto;
  }

  .narrow .editor {
    margin: var(--card-gap) var(--card-gap) 0;
  }

  .narrow .response {
    margin: 0 var(--card-gap) var(--card-gap);
  }

  .narrow.alone .editor {
    margin-bottom: var(--card-gap);
  }

  .narrow .editor {
    min-height: 160px;
  }

  .narrow .response {
    min-height: 120px;
  }

  .pane-bar {
    flex: 0 0 var(--bar-height);
    display: flex;
    align-items: center;
    justify-content: flex-end;
    padding: 0 8px;
    background: var(--bar);
    border-bottom: 1px solid var(--line);
  }

  /* Out of the grid flow as well: an absolutely positioned child takes no row. */
  .visually-hidden {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
    white-space: nowrap;
  }

  .overlay-backdrop {
    position: absolute;
    inset: 0;
    z-index: 10;
    background: rgb(20 23 28 / 20%);
  }

  .sidebar-overlay {
    position: absolute;
    top: 0;
    bottom: 0;
    left: 0;
    z-index: 11;
    width: min(var(--sidebar-width), 85vw);
    box-shadow: 0 8px 24px rgb(20 23 28 / 16%);
  }
</style>
