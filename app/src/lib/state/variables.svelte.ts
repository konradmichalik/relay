// The variables screen (concept §6.8 "provenance view"): every name the active file can see in
// the selected environment, shown in place of the response panel like the runner. Revealed
// values live only here, one per explicit request, and are dropped on every reload and on close.
import { t } from '../i18n';
import type { Ipc, VariableEntry, VariableOverviewQuery } from '../ipc/contract';
import { errorMessage } from './errors';
import type { TabsStore } from './tabs.svelte';
import type { Toasts } from './toasts.svelte';
import type { VariableFilter } from './variables';
import type { WorkspaceStore } from './workspace.svelte';

export class VariablesStore {
  open = $state(false);
  entries = $state.raw<VariableEntry[]>([]);
  loading = $state(false);
  error = $state<string | null>(null);
  query = $state('');
  filter = $state<VariableFilter>('all');
  /** Unmasked values by name, only those the user asked to reveal. */
  revealed = $state<Record<string, string>>({});
  #seq = 0;

  private readonly ipc: Ipc;
  private readonly tabs: TabsStore;
  private readonly workspace: WorkspaceStore;
  private readonly toasts: Toasts;

  constructor(ipc: Ipc, tabs: TabsStore, workspace: WorkspaceStore, toasts: Toasts) {
    this.ipc = ipc;
    this.tabs = tabs;
    this.workspace = workspace;
    this.toasts = toasts;
  }

  show(): void {
    this.open = this.workspace.workspace !== null;
  }

  toggle(): void {
    if (this.open) this.close();
    else this.show();
  }

  close(): void {
    this.open = false;
    this.revealed = {};
  }

  #query(): VariableOverviewQuery {
    const tab = this.tabs.active;
    const loaded = tab?.loaded ? tab : null;
    return { path: loaded?.path ?? null, text: loaded?.text ?? null, environment: this.workspace.environmentName };
  }

  /** Reads the overview again; revealed values are forgotten, since the value may have changed. */
  async reload(): Promise<void> {
    if (!this.open) return;
    const seq = ++this.#seq;
    this.loading = true;
    this.revealed = {};
    try {
      const entries = await this.ipc.variableOverview(this.#query());
      if (seq !== this.#seq) return;
      this.entries = entries;
      this.error = null;
    } catch (error) {
      if (seq !== this.#seq) return;
      this.entries = [];
      this.error = errorMessage(error);
    } finally {
      if (seq === this.#seq) this.loading = false;
    }
  }

  async reveal(name: string): Promise<void> {
    const seq = this.#seq;
    try {
      const value = await this.ipc.revealVariable({ ...this.#query(), name });
      if (seq !== this.#seq || value === null) return;
      this.revealed = { ...this.revealed, [name]: value };
    } catch (error) {
      // The error names the env file or environment, never the value.
      this.toasts.show({ tone: 'warn', title: t('variables.reveal.failed'), message: errorMessage(error), actions: [] });
    }
  }

  hide(name: string): void {
    const { [name]: _hidden, ...rest } = this.revealed;
    this.revealed = rest;
  }

  async clearGlobals(): Promise<void> {
    try {
      await this.ipc.clearGlobals();
    } catch (error) {
      this.toasts.show({ tone: 'warn', title: t('variables.clearGlobals.failed'), message: errorMessage(error), actions: [] });
      return;
    }
    this.toasts.show({ tone: 'info', title: t('variables.clearGlobals.done'), actions: [] });
    await this.reload();
  }

  /** Writes a missing value into the private env file a send of the active file reads. */
  async save(name: string, value: string): Promise<boolean> {
    const { path } = this.#query();
    const environment = this.workspace.environmentName;
    if (path === null || environment === null) return false;
    try {
      const { file } = await this.ipc.savePrivateVariable({ path, environment, name, value });
      this.toasts.show({ tone: 'info', title: t('missing.saved', { file }), actions: [] });
    } catch (error) {
      this.toasts.show({ tone: 'warn', title: t('missing.save.failed'), message: errorMessage(error), actions: [] });
      return false;
    }
    await this.reload();
    return true;
  }

  async openDefinition(file: string, line: number): Promise<void> {
    const target = this.workspace.workspace?.files.find((candidate) => candidate.relative === file);
    if (target) await this.tabs.openLine(target.path, line);
  }
}
