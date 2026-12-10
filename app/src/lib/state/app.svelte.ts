// Composes the stores of one window and wires workspace events and menu commands to them.
import { dispatch, registerCommand, setCommandGate, type CommandId } from '../commands';
import { t } from '../i18n';
import type { EnvFile, ExternalLink, Ipc, SpecEndpoint, VariableInfo, WorkspaceEvent } from '../ipc/contract';
import { baseOf, blankRequestText, requestText } from '../spec/requestText';
import type { PaletteItem } from '../palette/items';
import { focusWindow } from '../platform';
import { openResponseSearch } from '../response/search';
import { nextPosition, previousPosition } from '../response/shown';
import { errorMessage } from './errors';
import { rememberReloadRoot, startFolder, takeReloadRoot } from './launch';
import { LayoutStore } from './layout.svelte';
import { PaletteStore } from './palette.svelte';
import { checkNewFileName, openTarget } from './paths';
import { RunStore } from './runs.svelte';
import { SettingsStore } from './settings.svelte';
import { SpecStore } from './spec.svelte';
import { isDirty, TabsStore } from './tabs.svelte';
import { TerminalStore } from './terminal.svelte';
import { Toasts } from './toasts.svelte';
import { TrustStore } from './trust.svelte';
import { VariablesStore } from './variables.svelte';
import { WorkspaceStore } from './workspace.svelte';

/** `null` when the file was created and opened, otherwise the message to show next to the form. */
export type CreateOutcome = string | null;

/** A referenced handler or body file as the peek shows it. */
export interface PeekedFile {
  /** Relative to the open folder when inside it. */
  name: string;
  text: string;
  truncated: boolean;
  /** 1-based line to show, when a script error named one. */
  line: number | null;
}

export class AppState {
  readonly toasts = new Toasts();
  readonly layout = new LayoutStore();
  readonly workspace: WorkspaceStore;
  readonly tabs: TabsStore;
  readonly runs: RunStore;
  readonly trust: TrustStore;
  readonly settings: SettingsStore;
  readonly palette: PaletteStore;
  readonly terminal: TerminalStore;
  readonly specs: SpecStore;
  readonly variables: VariablesStore;
  /** "Create request" from the palette: text the editor of `path` appends; a new `seq` appends again. */
  insertRequest = $state<{ path: string; text: string; seq: number } | null>(null);
  /** 1-based cursor position reported by the editor of `path`, for the status bar. */
  cursor = $state<{ path: string; line: number; column: number } | null>(null);
  /** Bumped to open the environment list (⌘E); the switcher watches it. */
  environmentRequest = $state(0);
  /** Bumped to open the "all tabs" menu (⌘⇧A). */
  allTabsRequest = $state(0);
  /** The Import sheet (⌘⇧I, sidebar button). */
  importOpen = $state(false);
  /** The referenced file on show; `null` closes the peek. */
  peeked = $state<PeekedFile | null>(null);
  private readonly ipc: Ipc;
  private readonly reloadWindow: () => void;

  constructor(ipc: Ipc, reloadWindow: () => void = () => globalThis.location?.reload()) {
    this.ipc = ipc;
    this.reloadWindow = reloadWindow;
    this.workspace = new WorkspaceStore(ipc, this.toasts);
    this.tabs = new TabsStore(ipc, this.toasts, this.workspace);
    this.trust = new TrustStore(ipc, this.toasts);
    this.runs = new RunStore(ipc, this.tabs, this.workspace, this.toasts, (kind) => this.trust.offer(kind));
    this.settings = new SettingsStore(ipc, this.workspace, {
      reload: () => this.reload(),
      hasUnsaved: () => this.hasUnsavedTabs(),
      historyCleared: () => this.forgetHistory(),
    });
    this.specs = new SpecStore(ipc);
    this.palette = new PaletteStore(ipc, this.workspace, this.tabs, this.specs);
    this.terminal = new TerminalStore(ipc);
    this.variables = new VariablesStore(ipc, this.tabs, this.workspace, this.toasts);
  }

  /**
   * Window start, after `listen`: the menu's language and recent folders, then the folder a
   * language reload or Settings › General › On launch asks for. A `relay open` path taken while
   * subscribing is already opening and wins.
   */
  async start(): Promise<void> {
    void this.settings.syncLanguage();
    void this.workspace.syncRecentMenu();
    void this.announceUpdate();
    const root = startFolder(takeReloadRoot(), this.settings.launch, this.workspace.recent);
    if (root !== null && this.workspace.workspace === null && !this.workspace.loading) {
      await this.openFolder(root);
    }
  }

  /** Opt-in update check (Settings › General): a newer release is a notice that never blocks. */
  private async announceUpdate(): Promise<void> {
    const version = await this.settings.checkUpdatesAtLaunch();
    if (version !== null) {
      this.toasts.show({
        tone: 'info',
        title: t('updates.available', { version }),
        actions: [{ label: t('updates.open'), primary: true, run: () => void this.openLink({ release: version }) }],
      });
    }
  }

  /** A language change reloads the window; the open folder comes back, the tabs do not. */
  private reload(): void {
    rememberReloadRoot(this.workspace.workspace?.root ?? null);
    this.reloadWindow();
  }

  /** Settings › Privacy cleared the stored responses; open tabs show only their live response. */
  private forgetHistory(): void {
    for (const tab of this.tabs.tabs) {
      if (tab.history) {
        this.tabs.update(tab.path, { history: { ...tab.history, entries: [] }, position: null });
      }
    }
  }

  /** View › Older / Newer Response, the menu twins of `[` and `]` in the response panel. */
  stepHistory(direction: -1 | 1): void {
    const tab = this.tabs.active;
    if (!tab?.history) {
      return;
    }
    const total = tab.history.entries.length;
    const hasLive = tab.response.kind === 'done';
    const target = direction < 0 ? previousPosition(tab.position, total, hasLive) : nextPosition(tab.position, total, hasLive);
    if (target !== undefined) {
      this.tabs.update(tab.path, { position: target });
    }
  }

  /** Run › Cancel (⌘.): the running file run first, otherwise the send of the active tab. */
  cancel(): void {
    const runner = this.runs.runner;
    void (runner.testing ? runner.cancel() : this.runs.cancel());
  }

  showImport(): void {
    if (this.workspace.workspace) {
      this.importOpen = true;
    } else {
      this.toasts.show({ tone: 'info', title: t('import.noWorkspace'), actions: [] });
    }
  }

  /**
   * Opens `root`, or the folder picked in the dialog. Another folder closes every tab, so tabs
   * with unsaved edits ask first, like closing one of them does.
   */
  async openFolder(root?: string): Promise<void> {
    if (!this.tabs.tabs.some(isDirty)) {
      return this.openFolderNow(root);
    }
    this.toasts.show({
      tone: 'warn',
      title: t('workspace.unsaved.title'),
      message: t('workspace.unsaved.message'),
      actions: [
        {
          label: t('workspace.unsaved.save'),
          primary: true,
          run: async () => {
            for (const tab of this.tabs.tabs.filter(isDirty)) {
              await this.tabs.save(tab.path);
            }
            // A save conflict keeps its tab dirty with its own toast; the folder stays open.
            if (!this.tabs.tabs.some(isDirty)) {
              await this.openFolderNow(root);
            }
          },
        },
        { label: t('workspace.unsaved.discard'), run: () => void this.openFolderNow(root) },
      ],
    });
  }

  private async openFolderNow(root?: string): Promise<void> {
    const opened = root === undefined ? await this.workspace.pickAndOpen() : await this.workspace.open(root);
    if (opened) {
      this.tabs.reset();
      this.runs.dismissConfirmation();
      this.layout.load(this.workspace.workspace?.root ?? null);
      this.cursor = null;
      void this.specs.open();
      await this.trust.open();
    }
  }

  /** Help menu: a link that cannot open says so, since the menu has no place for the error. */
  async openLink(link: ExternalLink): Promise<void> {
    await this.settings.openLink(link);
    if (this.settings.linkError !== null) {
      this.toasts.show({ tone: 'warn', title: t('settings.about.linkFailed'), message: this.settings.linkError, actions: [] });
    }
  }

  /** Empty folder and welcome action: opens the bundled example like any other folder. */
  async openExample(): Promise<void> {
    try {
      await this.openFolder(await this.ipc.exampleWorkspace());
    } catch (error) {
      this.toasts.show({ tone: 'warn', title: t('example.failed'), message: errorMessage(error), actions: [] });
    }
  }

  /** `relay open <path>`: a folder opens as workspace, a file opens with its folder. Nothing is sent. */
  async handleOpenRequest(path: string): Promise<void> {
    const target = openTarget(path, this.workspace.workspace?.root ?? null);
    if (target.root !== null) {
      await this.openFolder(target.root);
    }
    if (target.file !== null && this.workspace.fileByPath(target.file)) {
      await this.tabs.open(target.file, false);
    }
    await focusWindow();
  }

  /** Empty folder action: creates `name` (`.http` added), writes `text` into it and opens it. */
  async createFile(name: string, text = ''): Promise<CreateOutcome> {
    const checked = checkNewFileName(name);
    if (!checked.ok) {
      return t(checked.error);
    }
    try {
      const file = await this.ipc.createFile(checked.relative);
      if (text !== '') {
        const opened = await this.ipc.readFile(file.path);
        await this.ipc.saveFile(file.path, text, opened.hash);
      }
      await this.workspace.refresh();
      await this.tabs.open(file.path, false);
      return null;
    } catch (error) {
      return errorMessage(error);
    }
  }

  /** Empty folder action "Paste cURL": a new file holding the converted request. */
  async createFromCurl(command: string, name: string): Promise<CreateOutcome> {
    if (command.trim() === '') {
      return t('create.curl.empty');
    }
    const converted = await this.ipc.importCurl(command);
    return converted.ok ? this.createFile(name, converted.text) : converted.message;
  }

  /** Editor paste: converted text, or `null` to paste as is after a notice. */
  async convertPaste(text: string): Promise<string | null> {
    try {
      const converted = await this.ipc.importCurl(text);
      if (converted.ok) {
        return converted.text;
      }
      this.toasts.show({ tone: 'info', title: t('curl.failed'), message: converted.message, actions: [] });
    } catch (error) {
      this.toasts.show({ tone: 'info', title: t('curl.failed'), message: errorMessage(error), actions: [] });
    }
    return null;
  }

  /**
   * Shows the file `reference` names in the `.http` file `path` (hover or ⌘I on a handler or
   * body path), read-only. A file that cannot be read says why in a toast.
   */
  async showReferencedFile(path: string, reference: string, line: number | null = null): Promise<void> {
    try {
      const file = await this.ipc.referencedFile(path, reference);
      const root = this.workspace.workspace?.root;
      const name = root && file.path.startsWith(`${root}/`) ? file.path.slice(root.length + 1) : file.path;
      this.peeked = { name, text: file.text, truncated: file.truncated, line };
    } catch (error) {
      this.toasts.show({ tone: 'warn', title: t('editor.file.failed'), message: errorMessage(error), actions: [] });
    }
  }

  /** The handler file a script error names, relative to the workspace, at the line it failed. */
  showErrorLocation(path: string, file: string, line: number | null): Promise<void> {
    const root = this.workspace.workspace?.root;
    return this.showReferencedFile(path, root ? `${root}/${file}` : file, line);
  }

  explainVariable(path: string, offset: number, text: string): Promise<VariableInfo | null> {
    return this.ipc.explainVariable({ path, text, offset, environment: this.workspace.environmentName });
  }

  /** Runs what the palette offers: a request opens like a sidebar click, a command is dispatched. */
  async choosePaletteItem(item: PaletteItem): Promise<void> {
    this.palette.close();
    switch (item.kind) {
      case 'request':
        await this.tabs.openRequest(item.path, item.index, true);
        await this.runs.activeRequestChanged(item.path, item.index);
        return;
      case 'command':
        dispatch(item.command);
        return;
      case 'variable':
        // The reference, not the value: a private value would leave the masked view through the clipboard.
        await this.copyText(`{{${item.label}}}`);
        return;
      case 'endpoint': {
        const [request] = item.requests;
        if (request) {
          await this.tabs.openRequest(request.path, request.index, true);
          await this.runs.activeRequestChanged(request.path, request.index);
        } else {
          await this.createRequest(item.endpoint);
        }
        return;
      }
    }
  }

  /**
   * Palette ⌥↵ on an endpoint (concept §7.4): appends ordinary `.http` text for it to the active
   * file, with the base URL the file already uses.
   */
  async createRequest(endpoint: SpecEndpoint): Promise<void> {
    this.palette.close();
    const tab = this.tabs.active;
    if (!tab?.loaded || tab.readOnly) {
      this.toasts.show({ tone: 'info', title: t('spec.create.noFile'), actions: [] });
      return;
    }
    const docs = await this.specs.loadDocs(endpoint);
    if (!docs) {
      this.toasts.show({ tone: 'warn', title: t('spec.create.gone'), actions: [] });
      return;
    }
    this.insertRequest = { path: tab.path, text: requestText(docs, baseOf(tab.text)), seq: (this.insertRequest?.seq ?? 0) + 1 };
  }

  /**
   * "Send" in the context menu of a request in the sidebar: opens it and sends it, unless another
   * file became the active one while it was opening, so that file's request is never sent.
   */
  async sendRequestAt(path: string, index: number): Promise<void> {
    await this.tabs.openRequest(path, index, false);
    await this.runs.activeRequestChanged(path, index);
    if (this.tabs.activePath !== path) return;
    await this.runs.send(index);
  }

  /** "New request" (⌘N): a blank request at the end of the open file, on the base URL the file uses. */
  newRequest(): void {
    const tab = this.tabs.active;
    if (!tab?.loaded || tab.readOnly) {
      this.toasts.show({ tone: 'info', title: t('request.new.noFile'), actions: [] });
      return;
    }
    this.insertRequest = { path: tab.path, text: blankRequestText(baseOf(tab.text)), seq: (this.insertRequest?.seq ?? 0) + 1 };
  }

  /** Puts `text` on the clipboard and says what was copied, or that it could not be. */
  async copyText(text: string): Promise<void> {
    try {
      await navigator.clipboard.writeText(text);
      this.toasts.show({ tone: 'info', title: t('copy.done', { text }), actions: [] });
    } catch (error) {
      this.toasts.show({ tone: 'warn', title: t('copy.failed'), message: errorMessage(error), actions: [] });
    }
  }

  /** Created, removed and renamed files and env changes refresh the list; changes check buffers. */
  async handleWorkspaceEvent(event: WorkspaceEvent): Promise<void> {
    switch (event.type) {
      case 'changed':
        this.workspace.forgetOutline(event.path);
        await this.tabs.externalChange(event.path);
        return;
      case 'renamed':
        this.tabs.renamed(event.from, event.to);
        this.workspace.forgetOutline(event.from);
        break;
      case 'removed':
        this.workspace.forgetOutline(event.path);
        break;
      case 'envChanged':
        // Env values change resolved URLs, so the block headers are matched again.
        void this.specs.reload();
        void this.variables.reload();
        break;
      case 'created':
        break;
      case 'rescan':
        // Also sent when the watcher is ready: what changed before that was not seen.
        await Promise.all(this.tabs.tabs.map((tab) => this.tabs.externalChange(tab.path)));
        break;
    }
    await this.workspace.refresh();
  }

  /** Subscribes to the watcher; returns the unsubscribe function. */
  async listen(): Promise<() => void> {
    const stops = await Promise.all([
      this.ipc.onWorkspaceEvent((event) => void this.handleWorkspaceEvent(event)),
      this.ipc.onOpenRequest((path) => void this.handleOpenRequest(path)),
      this.ipc.onSpecEvent(() => void this.specs.reload()),
      this.ipc.onQuitRequest(() => void this.handleQuitRequest()),
    ]);
    // The native side decides about ⌘Q and the window's close button without waiting for this view,
    // so it has to know whether anything is unsaved.
    const stopReporting = $effect.root(() => {
      $effect(() => {
        void this.ipc.setUnsaved(this.hasUnsavedTabs());
      });
    });
    return () => {
      stopReporting();
      stops.forEach((stop) => stop());
    };
  }

  private hasUnsavedTabs(): boolean {
    return this.tabs.tabs.some(isDirty);
  }

  #quitToast: number | null = null;

  /** Quit or window close held back by the native side: ask before dropping unsaved edits. */
  private async handleQuitRequest(): Promise<void> {
    if (!this.hasUnsavedTabs()) {
      await this.ipc.quitApp();
      return;
    }
    // Pressing ⌘Q again must not stack a second question.
    if (this.toasts.items.some((toast) => toast.id === this.#quitToast)) {
      return;
    }
    // A modal sheet makes everything behind it, the toasts included, unreachable.
    this.palette.close();
    this.settings.close();
    this.importOpen = false;
    this.#quitToast = this.toasts.show({
      tone: 'warn',
      title: t('quit.unsaved.title'),
      actions: [
        { label: t('quit.unsaved.save'), primary: true, run: () => void this.saveAllAndQuit() },
        { label: t('quit.unsaved.discard'), run: () => void this.ipc.quitApp() },
      ],
    });
  }

  /** A save conflict keeps its tab dirty with its own toast; a failed save is named, and the app stays open. */
  private async saveAllAndQuit(): Promise<void> {
    try {
      for (const tab of this.tabs.tabs.filter(isDirty)) {
        await this.tabs.save(tab.path);
      }
    } catch (error) {
      this.toasts.show({ tone: 'warn', title: t('quit.saveFailed'), message: errorMessage(error), actions: [] });
      return;
    }
    if (!this.hasUnsavedTabs()) {
      await this.ipc.quitApp();
    }
  }

  /** Handlers for the native menu ids; returns a function that removes them all. */
  /** ⌘⇧E: the variables screen takes the response column, so the runner steps aside (D9). */
  toggleVariables(): void {
    if (this.variables.open) this.variables.close();
    else this.showVariables();
  }

  /** The same screen from an env file in the sidebar, which shows it and never switches it off. */
  showVariables(file: EnvFile | null = null): void {
    this.variables.show(file);
    if (!this.variables.open) return;
    this.specs.closeScreen();
    this.runs.runner.close();
    if (!this.layout.prefs.responseVisible) this.layout.toggleResponse();
  }

  /** A spec from the sidebar: the spec itself in the response column, not its settings. */
  showSpec(specId: string): void {
    this.specs.showScreen(specId);
    this.variables.close();
    this.runs.runner.close();
    if (!this.layout.prefs.responseVisible) this.layout.toggleResponse();
  }

  registerCommands(): () => void {
    const runner = this.runs.runner;
    // view.jumpTo belongs to the command palette (M4-02), which registers it itself.
    const handlers: [CommandId, () => void][] = [
      ['app.about', () => void this.settings.show('about')],
      ['app.settings', () => void this.settings.show()],
      ['file.openFolder', () => void this.openFolder()],
      ['file.clearRecent', () => this.workspace.clearRecent()],
      ['file.import', () => this.showImport()],
      ['file.newRequest', () => this.newRequest()],
      ['file.save', () => void this.tabs.save()],
      ['file.closeTab', () => this.tabs.close()],
      ['file.reopenClosedTab', () => void this.tabs.reopen()],
      ['edit.findInResponse', () => void openResponseSearch()],
      ['view.toggleSidebar', () => this.layout.toggleSidebar()],
      ['view.toggleResponse', () => this.layout.toggleResponse()],
      ['view.allTabs', () => this.allTabsRequest++],
      ['view.variables', () => this.toggleVariables()],
      ['view.historyPrevious', () => this.stepHistory(-1)],
      ['view.historyNext', () => this.stepHistory(1)],
      ['run.send', () => void this.runs.send()],
      ['run.testFile', () => void this.runs.testFile()],
      ['run.cancel', () => this.cancel()],
      ['run.runAgain', () => void runner.runAgain()],
      ['run.rerunFailed', () => void runner.rerunFailed()],
      ['run.exportJunit', () => void runner.exportJunit()],
      ['run.showLastRun', () => runner.show()],
      ['run.backToResponse', () => runner.close()],
      ['run.switchEnvironment', () => this.environmentRequest++],
      ['view.jumpTo', () => this.palette.show()],
      ['help.docs', () => void this.openLink('docs')],
      ['help.changelog', () => void this.openLink('changelog')],
      ['help.issues', () => void this.openLink('issues')],
    ];
    const removers = handlers.map(([id, handler]) => registerCommand(id, handler));
    const ungate = setCommandGate((id) => this.allowsCommand(id));
    return () => {
      ungate();
      removers.forEach((remove) => remove());
    };
  }

  /**
   * The settings, import and palette sheets are modal: only their own command and the help links
   * act while one is open, so ⌘W cannot close a tab behind the settings sheet.
   */
  allowsCommand(id: CommandId): boolean {
    if (id.startsWith('help.')) {
      return true;
    }
    if (this.palette.open) {
      return id === 'view.jumpTo';
    }
    if (this.importOpen) {
      return id === 'file.import';
    }
    if (this.settings.open) {
      return id === 'app.settings' || id === 'app.about';
    }
    return true;
  }
}
