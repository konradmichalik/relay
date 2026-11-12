// Composes the stores of one window and wires workspace events and menu commands to them.
import { dispatch, registerCommand, type CommandId } from '../commands';
import { t } from '../i18n';
import type { Ipc, VariableInfo, WorkspaceEvent } from '../ipc/contract';
import type { PaletteItem } from '../palette/items';
import { focusWindow } from '../platform';
import { errorMessage } from './errors';
import { LayoutStore } from './layout.svelte';
import { PaletteStore } from './palette.svelte';
import { checkNewFileName, openTarget } from './paths';
import { RunStore } from './runs.svelte';
import { SettingsStore } from './settings.svelte';
import { TabsStore } from './tabs.svelte';
import { TerminalStore } from './terminal.svelte';
import { Toasts } from './toasts.svelte';
import { TrustStore } from './trust.svelte';
import { WorkspaceStore } from './workspace.svelte';

/** `null` when the file was created and opened, otherwise the message to show next to the form. */
export type CreateOutcome = string | null;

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
  /** 1-based cursor position reported by the editor of `path`, for the status bar. */
  cursor = $state<{ path: string; line: number; column: number } | null>(null);
  /** Bumped to open the environment list (⌘E); the switcher watches it. */
  environmentRequest = $state(0);
  /** Bumped to open the "all tabs" menu (⌘⇧A). */
  allTabsRequest = $state(0);
  private readonly ipc: Ipc;

  constructor(ipc: Ipc) {
    this.ipc = ipc;
    this.workspace = new WorkspaceStore(ipc, this.toasts);
    this.tabs = new TabsStore(ipc, this.toasts, this.workspace);
    this.trust = new TrustStore(ipc, this.toasts);
    this.runs = new RunStore(ipc, this.tabs, this.workspace, this.toasts, (kind) => this.trust.offer(kind));
    this.settings = new SettingsStore(ipc, this.workspace);
    this.palette = new PaletteStore(ipc, this.workspace, this.tabs);
    this.terminal = new TerminalStore(ipc);
  }

  async openFolder(root?: string): Promise<void> {
    const opened = root === undefined ? await this.workspace.pickAndOpen() : await this.workspace.open(root);
    if (opened) {
      this.tabs.reset();
      this.runs.dismissConfirmation();
      this.layout.load(this.workspace.workspace?.root ?? null);
      this.cursor = null;
      await this.trust.open();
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
        await this.copyReference(item.label);
        return;
    }
  }

  /** The reference, not the value: a private value would leave the masked view through the clipboard. */
  private async copyReference(name: string): Promise<void> {
    const reference = `{{${name}}}`;
    try {
      await navigator.clipboard.writeText(reference);
      this.toasts.show({ tone: 'info', title: t('palette.copied', { reference }), actions: [] });
    } catch (error) {
      this.toasts.show({ tone: 'warn', title: t('palette.copyFailed'), message: errorMessage(error), actions: [] });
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
      case 'created':
      case 'envChanged':
      case 'rescan':
        break;
    }
    await this.workspace.refresh();
  }

  /** Subscribes to the watcher; returns the unsubscribe function. */
  async listen(): Promise<() => void> {
    const stops = await Promise.all([
      this.ipc.onWorkspaceEvent((event) => void this.handleWorkspaceEvent(event)),
      this.ipc.onOpenRequest((path) => void this.handleOpenRequest(path)),
    ]);
    return () => stops.forEach((stop) => stop());
  }

  /** Handlers for the native menu ids; returns a function that removes them all. */
  registerCommands(): () => void {
    const handlers: [CommandId, () => void][] = [
      ['file.openFolder', () => void this.openFolder()],
      ['file.closeTab', () => this.tabs.close()],
      ['file.reopenClosedTab', () => void this.tabs.reopen()],
      ['view.toggleSidebar', () => this.layout.toggleSidebar()],
      ['view.toggleResponse', () => this.layout.toggleResponse()],
      ['run.send', () => void this.runs.send()],
      ['run.testFile', () => void this.runs.testFile()],
      ['run.switchEnvironment', () => this.environmentRequest++],
      ['app.settings', () => void this.settings.show()],
      ['view.jumpTo', () => this.palette.show()],
    ];
    const removers = handlers.map(([id, handler]) => registerCommand(id, handler));
    return () => removers.forEach((remove) => remove());
  }
}
