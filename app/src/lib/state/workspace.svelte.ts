// The open workspace: file list, environments, recent folders, the selected environment per
// workspace, last-run glyphs and the outlines the sidebar shows for files that are not open.
import { t } from '../i18n';
import type { Environment, FileOutline, HttpFile, Ipc, RecentFolder, RequestResult, Workspace } from '../ipc/contract';
import { reconcileEnvironment } from './environment';
import { clearFiles, fileGlyph, recordResult, type LastRun, type RunResults } from './glyphs';
import { requestId } from './history';
import { resultChip, type ResultChip } from './resultChip';
import { isRecord, readJson, writeJson } from './storage';
import type { Toasts } from './toasts.svelte';

export type { RecentFolder };

const RECENT_KEY = 'relay.recent';
const RECENT_MAX = 8;
const envKey = (root: string): string => `relay.environment.${root}`;

const isRecentList = (value: unknown): value is RecentFolder[] =>
  Array.isArray(value) && value.every((v) => isRecord(v) && typeof v.root === 'string' && typeof v.name === 'string');
const isNullableString = (value: unknown): value is string | null => value === null || typeof value === 'string';

export function addRecent(list: readonly RecentFolder[], folder: RecentFolder): RecentFolder[] {
  return [folder, ...list.filter((f) => f.root !== folder.root)].slice(0, RECENT_MAX);
}

export class WorkspaceStore {
  workspace = $state<Workspace | null>(null);
  recent = $state<RecentFolder[]>(readJson(RECENT_KEY, [], isRecentList));
  environmentName = $state<string | null>(null);
  results = $state.raw<RunResults>(new Map());
  /** The latest result of every request by request id, for the block headers. */
  chips = $state.raw<ReadonlyMap<string, ResultChip>>(new Map());
  /** Outlines of files expanded in the sidebar, by absolute path. */
  outlines = $state<Record<string, FileOutline>>({});
  loading = $state(false);

  environment: Environment | null = $derived(
    this.workspace?.environments.find((env) => env.name === this.environmentName) ?? null,
  );

  private readonly ipc: Ipc;
  private readonly toasts: Toasts;

  constructor(ipc: Ipc, toasts: Toasts) {
    this.ipc = ipc;
    this.toasts = toasts;
  }

  async pickAndOpen(): Promise<boolean> {
    const root = await this.ipc.pickFolder();
    return root === null ? false : this.open(root);
  }

  async open(root: string): Promise<boolean> {
    this.loading = true;
    try {
      const workspace = await this.ipc.openWorkspace(root);
      this.workspace = workspace;
      this.outlines = {};
      this.results = new Map();
      this.chips = new Map();
      const stored = readJson<string | null>(envKey(workspace.root), null, isNullableString);
      this.environmentName = reconcileEnvironment(stored, workspace.environments);
      this.setRecent(addRecent(this.recent, { root: workspace.root, name: workspace.name }));
      return true;
    } catch (error) {
      this.toasts.show({ tone: 'warn', title: t('workspace.openFailed'), message: String(error), actions: [] });
      return false;
    } finally {
      this.loading = false;
    }
  }

  /** File › Open Recent › Clear Menu. */
  clearRecent(): void {
    this.setRecent([]);
  }

  /** Mirrors the list into File › Open Recent; a menu that lags behind is no reason to fail. */
  async syncRecentMenu(): Promise<void> {
    try {
      await this.ipc.setRecentFolders(this.recent);
    } catch {
      // The welcome screen still lists the folders.
    }
  }

  private setRecent(recent: RecentFolder[]): void {
    this.recent = recent;
    writeJson(RECENT_KEY, recent);
    void this.syncRecentMenu();
  }

  /** Re-reads the file list and environments after files were created, removed or renamed. */
  async refresh(): Promise<void> {
    const current = this.workspace;
    if (!current) {
      return;
    }
    const workspace = await this.ipc.openWorkspace(current.root);
    this.workspace = workspace;
    const kept = reconcileEnvironment(this.environmentName, workspace.environments);
    if (kept !== this.environmentName) {
      this.toasts.show({
        tone: 'info',
        title: t('environment.removed', { name: this.environmentName ?? '' }),
        actions: [],
      });
      this.selectEnvironment(kept);
    }
  }

  selectEnvironment(name: string | null): void {
    this.environmentName = name;
    if (this.workspace) {
      writeJson(envKey(this.workspace.root), name);
    }
  }

  fileByPath(path: string): HttpFile | undefined {
    return this.workspace?.files.find((file) => file.path === path);
  }

  fileByRelative(relative: string): HttpFile | undefined {
    return this.workspace?.files.find((file) => file.relative === relative);
  }

  glyph(file: HttpFile): LastRun {
    return fileGlyph(this.results, file.relative, file.lastRun);
  }

  recordResult(result: RequestResult): void {
    this.results = recordResult(this.results, result);
    this.chips = new Map(this.chips).set(result.id, resultChip(result));
  }

  chipFor(relative: string, key: string): ResultChip | null {
    return this.chips.get(requestId(relative, key)) ?? null;
  }

  startFileRun(relatives: readonly string[]): void {
    this.results = clearFiles(this.results, relatives);
  }

  setOutline(path: string, outline: FileOutline): void {
    this.outlines = { ...this.outlines, [path]: outline };
  }

  /** Loads the outline of a file that is not open, for expanding it in the sidebar. */
  async loadOutline(path: string): Promise<void> {
    if (this.outlines[path]) {
      return;
    }
    const opened = await this.ipc.readFile(path);
    this.setOutline(path, await this.ipc.outline(path, opened.text));
  }

  forgetOutline(path: string): void {
    const rest = Object.fromEntries(Object.entries(this.outlines).filter(([key]) => key !== path));
    this.outlines = rest;
  }
}
