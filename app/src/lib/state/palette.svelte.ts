// The command palette (⌘K, concept §6.8): open state and the data it needs beyond what the
// sidebar already holds, namely outlines of files never expanded and the environment's variables.
import type { Ipc, VariableInfo } from '../ipc/contract';
import type { TabsStore } from './tabs.svelte';
import type { WorkspaceStore } from './workspace.svelte';

export class PaletteStore {
  open = $state(false);
  variables = $state.raw<VariableInfo[]>([]);

  #seq = 0;
  private readonly ipc: Ipc;
  private readonly workspace: WorkspaceStore;
  private readonly tabs: TabsStore;

  constructor(ipc: Ipc, workspace: WorkspaceStore, tabs: TabsStore) {
    this.ipc = ipc;
    this.workspace = workspace;
    this.tabs = tabs;
  }

  show(): void {
    if (this.open) {
      return;
    }
    this.open = true;
    void this.load();
  }

  close(): void {
    this.open = false;
  }

  /** Outlines are cached per file, so only the first opening reads every file. */
  async load(): Promise<void> {
    await Promise.all([this.#loadOutlines(), this.#loadVariables()]);
  }

  async #loadOutlines(): Promise<void> {
    const files = this.workspace.workspace?.files ?? [];
    const missing = files.filter((file) => !this.tabs.get(file.path)?.outline && !this.workspace.outlines[file.path]);
    // An unreadable file simply has no requests to offer; the sidebar reports it when expanded.
    await Promise.all(missing.map((file) => this.workspace.loadOutline(file.path).catch(() => undefined)));
  }

  async #loadVariables(): Promise<void> {
    const seq = ++this.#seq;
    let variables: VariableInfo[] = [];
    if (this.workspace.workspace) {
      try {
        // Env files are looked up from the active file's folder, as a Send from it would.
        variables = await this.ipc.listVariables({ path: this.tabs.activePath, environment: this.workspace.environmentName });
      } catch {
        // A broken env file shows up when sending; the palette just has no variables then.
        variables = [];
      }
    }
    if (seq === this.#seq) {
      this.variables = variables;
    }
  }
}
