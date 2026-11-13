// The variables screen (concept §6.8 "provenance view"): every name the active file can see in
// the selected environment, shown in place of the response panel like the runner. Revealed
// values live only here, one per explicit request, and are dropped on every reload and on close.
import { t } from '../i18n';
import type { EnvFile, Ipc, VariableEntry, VariableOverviewQuery } from '../ipc/contract';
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
  /** The env file the screen was opened from; where the lookup starts when no file is open. */
  #anchor: string | null = null;
  /** The search the env file click filled in; one the user typed is never touched. */
  #fileQuery: string | null = null;
  /** The active file when the screen was opened from an env file; another one ends that. */
  #activePath: string | null = null;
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

  /**
   * Opens the screen, or keeps it open. With an env file the lookup starts next to it and the list
   * is narrowed to the names that file defines (the search matches the defining file).
   */
  show(file: EnvFile | null = null): void {
    if (this.workspace.workspace === null) {
      this.open = false;
      return;
    }
    this.#anchor = file?.path ?? null;
    if (file) {
      this.query = file.relative;
      this.#fileQuery = file.relative;
      this.#activePath = this.tabs.active?.path ?? null;
      this.filter = 'all';
    }
    const wasOpen = this.open;
    this.open = true;
    if (wasOpen) void this.reload();
  }

  toggle(): void {
    if (this.open) this.close();
    else this.show();
  }

  close(): void {
    this.open = false;
    this.revealed = {};
    this.#dropFileQuery();
  }

  /** Ends the narrowing to one env file, once another file is active or the screen closes. */
  #dropFileQuery(): void {
    if (this.#fileQuery !== null && this.query === this.#fileQuery) this.query = '';
    this.#fileQuery = null;
    this.#anchor = null;
  }

  #query(): VariableOverviewQuery {
    const tab = this.tabs.active;
    const loaded = tab?.loaded ? tab : null;
    const environment = this.workspace.environmentName;
    // An env file that was clicked is looked up as it is, with none of the open file's text.
    if (this.#anchor !== null) return { path: this.#anchor, text: null, environment };
    // Otherwise env files are looked up next to the open file, or next to the first one, because
    // the root often holds none (they sit in a test folder).
    const path = loaded?.path ?? this.workspace.workspace?.envFiles[0]?.path ?? null;
    return { path, text: loaded?.text ?? null, environment };
  }

  /** Reads the overview again; revealed values are forgotten, since the value may have changed. */
  async reload(): Promise<void> {
    if (!this.open) return;
    // Another file became the active one: the click on an env file no longer applies.
    const active = this.tabs.active?.path ?? null;
    if (active !== this.#activePath) {
      this.#activePath = active;
      this.#dropFileQuery();
    }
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
