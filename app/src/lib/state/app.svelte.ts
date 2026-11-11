// Composes the stores of one window and wires workspace events and menu commands to them.
import { registerCommand, type CommandId } from '../commands';
import type { Ipc, WorkspaceEvent } from '../ipc/contract';
import { LayoutStore } from './layout.svelte';
import { RunStore } from './runs.svelte';
import { TabsStore } from './tabs.svelte';
import { Toasts } from './toasts.svelte';
import { WorkspaceStore } from './workspace.svelte';

export class AppState {
  readonly toasts = new Toasts();
  readonly layout = new LayoutStore();
  readonly workspace: WorkspaceStore;
  readonly tabs: TabsStore;
  readonly runs: RunStore;
  /** Bumped to open the environment list (⌘E); the switcher watches it. */
  environmentRequest = $state(0);
  /** Bumped to open the "all tabs" menu (⌘⇧A). */
  allTabsRequest = $state(0);
  private readonly ipc: Ipc;

  constructor(ipc: Ipc) {
    this.ipc = ipc;
    this.workspace = new WorkspaceStore(ipc, this.toasts);
    this.tabs = new TabsStore(ipc, this.toasts, this.workspace);
    this.runs = new RunStore(ipc, this.tabs, this.workspace, this.toasts);
  }

  async openFolder(root?: string): Promise<void> {
    const opened = root === undefined ? await this.workspace.pickAndOpen() : await this.workspace.open(root);
    if (opened) {
      this.tabs.reset();
      this.runs.dismissConfirmation();
      this.layout.load(this.workspace.workspace?.root ?? null);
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
  listen(): Promise<() => void> {
    return this.ipc.onWorkspaceEvent((event) => void this.handleWorkspaceEvent(event));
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
    ];
    const removers = handlers.map(([id, handler]) => registerCommand(id, handler));
    return () => removers.forEach((remove) => remove());
  }
}
