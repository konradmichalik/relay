// Runs of files and folders (concept §6.3 "Run file / folder"): the runner view of the last run,
// whether it replaces the response panel (D9), the sidebar badges and the production guard of runs.
import { t } from '../i18n';
import type { Ipc, PlannedRequest, RequestOutline, RunEvent, RunPaths, StartResult } from '../ipc/contract';
import { errorMessage } from './errors';
import type { Confirmation } from './runs.svelte';
import { PRODUCTION_CONFIRMATION_KIND } from './guard';
import { applyEvent, failedIds, refusedView, startView, type RunStart, type RunView } from './runner';
import type { TabsStore } from './tabs.svelte';
import type { Toasts } from './toasts.svelte';
import type { WorkspaceStore } from './workspace.svelte';

/** How the runner reaches the production guard, which `RunStore` owns. */
export interface RunGuard {
  /** A confirmation is shown; nothing starts behind it. */
  blocked: () => boolean;
  ask: (confirmation: Confirmation) => void;
}

export class RunnerStore {
  /** The last run, kept after the runner is closed so it can be reopened. */
  run = $state.raw<RunView | null>(null);
  /** The runner is shown in place of the response panel. */
  open = $state(false);
  /** "Stop at first failure", passed as `bail` to every run. */
  bail = $state(false);
  /** "Failures only" in the results; kept like `bail` while the window is open. */
  failuresOnly = $state(false);
  testing = $state(false);
  #seq = 0;

  private readonly ipc: Ipc;
  private readonly tabs: TabsStore;
  private readonly workspace: WorkspaceStore;
  private readonly toasts: Toasts;
  private readonly onError: (kind: string) => void;
  private readonly guard: RunGuard;

  constructor(ipc: Ipc, tabs: TabsStore, workspace: WorkspaceStore, toasts: Toasts, onError: (kind: string) => void, guard: RunGuard) {
    this.ipc = ipc;
    this.tabs = tabs;
    this.workspace = workspace;
    this.toasts = toasts;
    this.onError = onError;
    this.guard = guard;
  }

  /** Runs files or folders (absolute paths); ignored while a run or a confirmation is pending. */
  async test(paths: string[], requests?: string[]): Promise<void> {
    if (this.testing || this.guard.blocked() || paths.length === 0) {
      return;
    }
    await this.start(paths, false, requests);
  }

  /** Re-runs only the failed and errored requests of the last run. */
  async rerunFailed(): Promise<void> {
    const ids = this.run ? failedIds(this.run) : [];
    if (this.run && ids.length > 0) {
      await this.test(this.run.paths, ids);
    }
  }

  async runAgain(): Promise<void> {
    if (this.run) {
      await this.test(this.run.paths);
    }
  }

  async cancel(): Promise<void> {
    const runId = this.run?.runId;
    if (this.testing && runId) {
      await this.ipc.cancel(runId);
    }
  }

  show(): void {
    this.open = this.run !== null;
  }

  close(): void {
    this.open = false;
  }

  async exportJunit(): Promise<void> {
    const runId = this.run?.phase === 'finished' ? this.run.runId : null;
    if (!runId) {
      return;
    }
    try {
      const saved = await this.ipc.exportJunit(runId);
      if (saved !== null) {
        this.toasts.show({ tone: 'info', title: t('runner.export.done'), message: saved, actions: [] });
      }
    } catch (error) {
      this.toasts.show({ tone: 'warn', title: t('runner.export.failed'), message: errorMessage(error), actions: [] });
    }
  }

  /** Outline entry of a planned request (method, URL); `null` until the outline of its file is loaded. */
  requestFor(planned: PlannedRequest): RequestOutline | null {
    const path = this.workspace.fileByRelative(planned.file)?.path;
    const outline = path ? (this.tabs.get(path)?.outline ?? this.workspace.outlines[path]) : undefined;
    return outline?.requests.find((request) => request.line === planned.line) ?? null;
  }

  /** Opens the file of a row and moves the cursor to its request, as the sidebar does. */
  async openRow(planned: PlannedRequest): Promise<{ path: string; index: number } | null> {
    const path = this.workspace.fileByRelative(planned.file)?.path;
    if (!path) {
      return null;
    }
    if (!this.tabs.get(path)?.outline) {
      await this.workspace.loadOutline(path);
    }
    const outline = this.tabs.get(path)?.outline ?? this.workspace.outlines[path];
    const request = outline?.requests.find((r) => r.line === planned.line);
    if (!request) {
      await this.tabs.open(path, true);
      return null;
    }
    await this.tabs.openRequest(path, request.index, true);
    return { path, index: request.index };
  }

  async start(paths: string[], confirmed: boolean, requests?: string[]): Promise<void> {
    const seq = ++this.#seq;
    const start: RunStart = { paths, environment: this.workspace.environmentName, requests: requests ?? null, bail: this.bail, startedAt: Date.now() };
    const request: RunPaths = { paths, environment: start.environment, confirmedProduction: confirmed, bail: start.bail, ...(requests ? { requests } : {}) };
    // Events can arrive before `run` resolves; they are kept until the run is known to have started.
    let pending: RunView | null = startView(start);
    const update = (change: (view: RunView) => RunView): void => {
      if (seq !== this.#seq) return;
      if (pending) pending = change(pending);
      else if (this.run) this.run = change(this.run);
    };
    if (!requests) {
      this.workspace.startFileRun(this.#relativesUnder(paths));
    }
    this.testing = true;
    let started: StartResult;
    try {
      started = await this.ipc.run(request, (event) => this.#onEvent(event, update));
    } catch (error) {
      this.testing = false;
      throw error;
    }
    if (!started.started) {
      this.testing = false;
      this.#refused(start, started.error, requests);
      return;
    }
    const view: RunView = { ...(pending ?? startView(start)), runId: started.runId };
    pending = null;
    this.run = view;
    this.open = true;
    this.testing = view.phase !== 'finished';
    void this.ipc.runCommand(request).then(
      (command) => update((current) => ({ ...current, command })),
      () => {},
    );
  }

  #onEvent(event: RunEvent, update: (change: (view: RunView) => RunView) => void): void {
    if (event.type === 'runStarted') {
      this.#loadOutlines(event.requests);
    } else if (event.type === 'requestFinished') {
      this.workspace.recordResult(event.result);
      if (event.result.error) {
        this.onError(event.result.error.kind);
      }
    } else if (event.type === 'runFinished') {
      this.testing = false;
    }
    update((view) => applyEvent(view, event, Date.now()));
  }

  #refused(start: RunStart, error: { kind: string; message: string; writingMethods?: string[] }, requests?: string[]): void {
    if (error.kind === PRODUCTION_CONFIRMATION_KIND) {
      const confirmation: Confirmation = { kind: 'run', environment: start.environment ?? '', paths: start.paths, methods: error.writingMethods ?? [] };
      this.guard.ask(requests ? { ...confirmation, requests } : confirmation);
      return;
    }
    this.onError(error.kind);
    this.run = refusedView(start, error);
    this.open = true;
  }

  /** URLs of rows not sent yet come from the outlines of their files; methods come with the plan. */
  #loadOutlines(planned: readonly PlannedRequest[]): void {
    const files = new Set(planned.map((request) => request.file));
    for (const relative of files) {
      const path = this.workspace.fileByRelative(relative)?.path;
      if (path && !this.tabs.get(path)?.outline) {
        this.workspace.loadOutline(path).catch(() => {});
      }
    }
  }

  /** Files inside the run's paths, relative, so their sidebar badges start over. */
  #relativesUnder(paths: readonly string[]): string[] {
    const files = this.workspace.workspace?.files ?? [];
    return files.filter((file) => paths.some((path) => file.path === path || file.path.startsWith(`${path}/`))).map((file) => file.relative);
  }
}
