// Send and "Test file" (concept §6.3): response state per tab from `ipc.send` events, the
// production guard, history of the active request and last-run glyphs.
import { t } from '../i18n';
import type { Ipc, ReceivedResponse, RequestOutline, RunEvent, StartResult } from '../ipc/contract';
import { errorMessage } from './errors';
import { fileName } from './files';
import { needsConfirmation, PRODUCTION_CONFIRMATION_KIND } from './guard';
import { requestId } from './history';
import type { TabsStore } from './tabs.svelte';
import type { Toasts } from './toasts.svelte';
import type { WorkspaceStore } from './workspace.svelte';

export const SEND_ECHO_MS = 150;

export type Confirmation =
  | {
      kind: 'send';
      environment: string;
      path: string;
      index: number;
      method: string;
      url: string;
      /** Values entered once for missing variables; sent with the confirmed request, never stored. */
      onceValues?: Record<string, string>;
    }
  | { kind: 'run'; environment: string; paths: string[]; methods: string[] };

export class RunStore {
  /** Shown while a writing request in production waits for ⇧⌘↵. */
  confirmation = $state<Confirmation | null>(null);
  testing = $state(false);
  #lastSend: { path: string; index: number; at: number } | null = null;
  /** Per file, the request whose last send was refused for missing variables. */
  readonly #refused = new Map<string, number>();

  private readonly ipc: Ipc;
  private readonly tabs: TabsStore;
  private readonly workspace: WorkspaceStore;
  private readonly toasts: Toasts;
  /** Sees every error kind of a result or refused start (the trust prompt reacts to some). */
  private readonly onError: (kind: string) => void;

  constructor(ipc: Ipc, tabs: TabsStore, workspace: WorkspaceStore, toasts: Toasts, onError: (kind: string) => void = () => {}) {
    this.ipc = ipc;
    this.tabs = tabs;
    this.workspace = workspace;
    this.toasts = toasts;
    this.onError = onError;
  }

  /** ⌘↵, the inline Send action or the Run menu. Ignored while a confirmation is shown. */
  async send(index?: number): Promise<void> {
    const tab = this.tabs.active;
    if (this.confirmation || !tab) {
      return;
    }
    const request = tab.outline?.requests.find((r) => r.index === (index ?? tab.activeRequest));
    // A block with a syntax error is never sent; the editor points at the error instead.
    if (!request || request.status === 'incomplete' || this.#isEcho(tab.path, request.index)) {
      return;
    }
    const environment = this.workspace.environment;
    if (environment && needsConfirmation(request.method, environment.production)) {
      this.confirmation = this.#sendConfirmation(tab.path, request);
      return;
    }
    await this.#send(tab.path, request, false);
  }

  /**
   * In Tauri one ⌘↵ can reach both the menu's `run.send` and the editor's own Mod-Enter binding.
   * A second send of the same request within the same keystroke window is that echo.
   */
  #isEcho(path: string, index: number): boolean {
    const now = Date.now();
    const last = this.#lastSend;
    this.#lastSend = { path, index, at: now };
    return last !== null && last.path === path && last.index === index && now - last.at < SEND_ECHO_MS;
  }

  #sendConfirmation(path: string, request: RequestOutline, onceValues?: Record<string, string>): Confirmation {
    const environment = this.workspace.environmentName ?? '';
    const confirmation: Confirmation = { kind: 'send', environment, path, index: request.index, method: request.method, url: request.url };
    return onceValues ? { ...confirmation, onceValues } : confirmation;
  }

  confirm(): void {
    const pending = this.confirmation;
    this.confirmation = null;
    if (pending?.kind === 'send') {
      const request = this.tabs.get(pending.path)?.outline?.requests.find((r) => r.index === pending.index);
      if (request) {
        void this.#send(pending.path, request, true, pending.onceValues);
      }
    } else if (pending?.kind === 'run') {
      void this.#run(pending.paths, true);
    }
  }

  /** Missing-variable action "Use once": sends the refused request again with `values` for this send only. */
  async sendOnce(path: string, values: Record<string, string>): Promise<void> {
    await this.#resend(path, values);
  }

  /** Missing-variable action "Save": writes `values` into the private env file of the environment, then sends again. */
  async savePrivate(path: string, values: Record<string, string>): Promise<void> {
    const environment = this.workspace.environmentName;
    if (environment === null || this.#refusedRequest(path) === null) {
      return;
    }
    let file: string | null = null;
    try {
      for (const [name, value] of Object.entries(values)) {
        ({ file } = await this.ipc.savePrivateVariable({ path, environment, name, value }));
      }
    } catch (error) {
      this.toasts.show({ tone: 'warn', title: t('missing.save.failed'), message: errorMessage(error), actions: [] });
      return;
    }
    if (file !== null) {
      this.toasts.show({ tone: 'info', title: t('missing.saved', { file }), actions: [] });
    }
    await this.#resend(path);
  }

  async #resend(path: string, onceValues?: Record<string, string>): Promise<void> {
    const request = this.#refusedRequest(path);
    if (!request || request.status === 'incomplete' || this.confirmation) {
      return;
    }
    const environment = this.workspace.environment;
    if (environment && needsConfirmation(request.method, environment.production)) {
      this.confirmation = this.#sendConfirmation(path, request, onceValues);
      return;
    }
    await this.#send(path, request, false, onceValues);
  }

  #refusedRequest(path: string): RequestOutline | null {
    const index = this.#refused.get(path);
    return this.tabs.get(path)?.outline?.requests.find((r) => r.index === index) ?? null;
  }

  dismissConfirmation(): void {
    this.confirmation = null;
  }

  async #send(path: string, request: RequestOutline, confirmed: boolean, onceValues?: Record<string, string>): Promise<void> {
    const tab = this.tabs.get(path);
    if (!tab) {
      return;
    }
    this.#refused.delete(path);
    const { method, url } = request;
    this.tabs.update(path, { response: { kind: 'sending', method, url, startedAt: Date.now(), phase: null }, position: null });
    let runId: string | null = null;
    let received: ReceivedResponse | null = null;
    let finishedId: string | null = null;
    const onEvent = (event: RunEvent): void => {
      if (event.type === 'requestPhase') {
        const current = this.tabs.get(path)?.response;
        if (current?.kind === 'sending') {
          this.tabs.update(path, { response: { ...current, phase: event.phase } });
        }
      } else if (event.type === 'responseReceived') {
        received = event.response;
      } else if (event.type === 'requestFinished') {
        const result = event.result;
        this.workspace.recordResult(result);
        if (result.error) {
          this.onError(result.error.kind);
        }
        const bodySource = received && runId ? { runId, requestId: result.id } : null;
        const bodyUrl = bodySource ? this.ipc.bodyUrl(bodySource) : null;
        const shown = { method: result.request?.method ?? method, url: result.request?.url ?? url };
        this.tabs.update(path, { response: { kind: 'done', ...shown, response: received, result, bodyUrl, bodySource } });
        finishedId = result.id;
      } else if (event.type === 'runFinished') {
        this.tabs.update(path, { runId: null });
        // The history entry is written when the run ends, not with the result.
        if (finishedId) {
          void this.#loadHistory(path, finishedId);
        }
      }
    };
    const environment = this.workspace.environmentName;
    const started = await this.ipc.send(
      { path, index: request.index, text: tab.text, environment, confirmedProduction: confirmed, ...(onceValues ? { onceValues } : {}) },
      onEvent,
    );
    if (started.started) {
      runId = started.runId;
      this.#patchBodyUrl(path, runId);
      return;
    }
    if (started.error.kind === PRODUCTION_CONFIRMATION_KIND) {
      this.tabs.update(path, { response: { kind: 'idle' } });
      this.confirmation = this.#sendConfirmation(path, request, onceValues);
      return;
    }
    this.onError(started.error.kind);
    if (started.error.missingVariables?.length) {
      this.#refused.set(path, request.index);
    }
    this.tabs.update(path, { response: { kind: 'refused', error: started.error } });
  }

  /** Events can arrive before `send` resolves with the run id; the body URL is added then. */
  #patchBodyUrl(path: string, runId: string): void {
    const response = this.tabs.get(path)?.response;
    if (response?.kind === 'done' && response.response && !response.bodyUrl) {
      const bodySource = { runId, requestId: response.result.id };
      this.tabs.update(path, { response: { ...response, bodyUrl: this.ipc.bodyUrl(bodySource), bodySource } });
    }
    const finished = response?.kind === 'done' || response?.kind === 'refused';
    this.tabs.update(path, { runId: finished ? null : runId });
  }

  async cancel(): Promise<void> {
    const runId = this.tabs.active?.runId;
    if (runId) {
      await this.ipc.cancel(runId);
    }
  }

  async #loadHistory(path: string, key: string): Promise<void> {
    const history = await this.ipc.history(key);
    if (this.tabs.get(path)) {
      this.tabs.update(path, { history });
    }
  }

  /** The cursor moved into another request: show that request's history. */
  async activeRequestChanged(path: string, index: number | null): Promise<void> {
    this.tabs.update(path, { activeRequest: index, position: null });
    const tab = this.tabs.get(path);
    const request = tab?.outline?.requests.find((r) => r.index === index);
    const file = this.workspace.fileByPath(path);
    if (!request || !file) {
      this.tabs.update(path, { history: null });
      return;
    }
    await this.#loadHistory(path, requestId(file.relative, request.key));
  }

  /** "Test file": runs the active file from disk and updates the sidebar badges (runner view is M3). */
  async testFile(): Promise<void> {
    const tab = this.tabs.active;
    if (!tab || this.confirmation || this.testing) {
      return;
    }
    await this.#run([tab.path], false);
  }

  async #run(paths: string[], confirmed: boolean): Promise<void> {
    const relatives = paths.flatMap((p) => this.workspace.fileByPath(p)?.relative ?? []);
    this.testing = true;
    this.workspace.startFileRun(relatives);
    let started: StartResult;
    try {
      started = await this.ipc.run({ paths, environment: this.workspace.environmentName, confirmedProduction: confirmed }, (event) => {
        if (event.type === 'requestFinished') {
          this.workspace.recordResult(event.result);
          if (event.result.error) {
            this.onError(event.result.error.kind);
          }
        } else if (event.type === 'runFinished') {
          this.testing = false;
        }
      });
    } catch (error) {
      this.testing = false;
      throw error;
    }
    if (started.started) {
      return;
    }
    this.testing = false;
    if (started.error.kind === PRODUCTION_CONFIRMATION_KIND) {
      const environment = this.workspace.environmentName ?? '';
      this.confirmation = { kind: 'run', environment, paths, methods: started.error.writingMethods ?? [] };
      return;
    }
    this.onError(started.error.kind);
    const name = paths.map(fileName).join(', ');
    this.toasts.show({ tone: 'warn', title: t('run.refused', { name }), message: started.error.message, actions: [] });
  }
}
