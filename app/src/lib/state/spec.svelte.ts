// API specs of the open workspace (concept §7, milestone M5): which specs exist, what each request
// block matches, the docs of matched operations and the remote specs of Settings › Workspace.
// Matching is asked again whenever the text or the environment changes, debounced like outlines.
import type { Ipc, OperationDocs, OperationRef, RequestSpecMatch, SpecCoverage, SpecEndpoint, SpecOverview, SpecSummary } from '../ipc/contract';
import { t } from '../i18n';
import { errorMessage } from './errors';

export const MATCH_DEBOUNCE_MS = 250;

export const refKey = (ref: OperationRef): string => `${ref.specId}\n${ref.method}\n${ref.path}`;

/** The operation a match points at, `null` for ambiguous and "not in spec". */
export function matchedOperation(match: RequestSpecMatch | null | undefined): SpecEndpoint | null {
  return match?.kind === 'matched' ? match.operation : null;
}

interface MatchQuery {
  text: string;
  environment: string | null;
}

export class SpecStore {
  overview = $state.raw<SpecOverview | null>(null);
  /** Matches per `.http` path, in request order. */
  matches = $state.raw<Record<string, RequestSpecMatch[]>>({});
  /** Docs loaded so far, by `refKey`; `null` when the operation no longer exists. */
  docs = $state.raw<Record<string, OperationDocs | null>>({});
  /** "N of M endpoints have requests" for the sidebar; `null` without a ready spec. */
  coverage = $state.raw<SpecCoverage | null>(null);
  /** Bumped by the block header label: the response panel switches to its Docs tab. */
  docsRequest = $state(0);
  /** The spec screen of the response column: the spec shown and the operation opened in it. */
  screen = $state<{ specId: string; selected: OperationRef | null } | null>(null);
  /** Settings › Workspace: a remote action is running, its error and its last result. */
  busy = $state(false);
  error = $state<string | null>(null);
  notice = $state<string | null>(null);

  /** Specs that could not be read, for the status bar (concept §7.6). */
  invalid: SpecSummary[] = $derived(this.overview?.specs.filter((spec) => spec.state === 'invalid') ?? []);
  endpoints: SpecEndpoint[] = $derived(this.overview?.endpoints ?? []);

  #seq = 0;
  #coverageSeq = 0;
  #matchSeq = new Map<string, number>();
  #timers = new Map<string, ReturnType<typeof setTimeout>>();
  #queries = new Map<string, MatchQuery>();
  #pendingDocs = new Map<string, Promise<OperationDocs | null>>();
  private readonly ipc: Ipc;

  constructor(ipc: Ipc) {
    this.ipc = ipc;
  }

  /** A new workspace: forget everything and read its specs. */
  async open(): Promise<void> {
    this.screen = null;
    this.matches = {};
    this.coverage = null;
    this.#queries.clear();
    this.error = null;
    this.notice = null;
    await this.reload();
  }

  /** The specs changed (watcher, remote spec): read the overview, drop docs, match again. */
  async reload(): Promise<void> {
    const seq = ++this.#seq;
    let overview: SpecOverview | null;
    try {
      overview = await this.ipc.specs();
    } catch {
      // Without a workspace there are no specs; spec features simply stay off.
      overview = null;
    }
    if (seq !== this.#seq) return;
    this.overview = overview;
    this.docs = {};
    this.#pendingDocs.clear();
    await Promise.all([...this.#queries.entries()].map(([path, query]) => this.#match(path, query)));
  }

  /** Matches the requests of `text` after a pause in typing; the latest call wins. */
  rematch(path: string, text: string, environment: string | null, delay = MATCH_DEBOUNCE_MS): void {
    const query = { text, environment };
    const last = this.#queries.get(path);
    if (last && last.text === text && last.environment === environment && path in this.matches) return;
    this.#queries.set(path, query);
    clearTimeout(this.#timers.get(path));
    if (delay <= 0) {
      void this.#match(path, query);
      return;
    }
    this.#timers.set(
      path,
      setTimeout(() => void this.#match(path, query), delay),
    );
  }

  /** Matches at once, e.g. every file when the palette opens. */
  async matchNow(path: string, text: string, environment: string | null): Promise<void> {
    clearTimeout(this.#timers.get(path));
    const query = { text, environment };
    this.#queries.set(path, query);
    await this.#match(path, query);
  }

  async #match(path: string, query: MatchQuery): Promise<void> {
    const seq = (this.#matchSeq.get(path) ?? 0) + 1;
    this.#matchSeq.set(path, seq);
    let matches: RequestSpecMatch[] = [];
    if ((this.overview?.endpoints.length ?? 0) > 0) {
      try {
        matches = await this.ipc.matchRequests({ path, text: query.text, environment: query.environment });
      } catch {
        // A broken env file shows up when sending; the headers just stay empty meanwhile.
        matches = [];
      }
    }
    if (this.#matchSeq.get(path) !== seq) return;
    this.matches = { ...this.matches, [path]: matches };
  }

  /** Coverage of the saved files with `environment`; the latest call wins. */
  async loadCoverage(environment: string | null): Promise<void> {
    const seq = ++this.#coverageSeq;
    let coverage: SpecCoverage | null = null;
    if ((this.overview?.endpoints.length ?? 0) > 0) {
      try {
        coverage = await this.ipc.specCoverage({ environment });
      } catch {
        // A broken env file shows up when sending; the count just stays away meanwhile.
        coverage = null;
      }
    }
    if (seq === this.#coverageSeq) this.coverage = coverage;
  }

  matchFor(path: string, index: number | null): RequestSpecMatch | null {
    if (index === null) return null;
    return this.matches[path]?.find((match) => match.index === index) ?? null;
  }

  matchByKey(path: string, key: string): RequestSpecMatch | null {
    return this.matches[path]?.find((match) => match.key === key) ?? null;
  }

  /** Loads the docs of `ref` once; later calls share the request. */
  loadDocs(ref: OperationRef): Promise<OperationDocs | null> {
    const key = refKey(ref);
    if (key in this.docs) return Promise.resolve(this.docs[key]);
    const pending = this.#pendingDocs.get(key);
    if (pending) return pending;
    const seq = this.#seq;
    const request = this.ipc
      .operationDocs(ref)
      .catch(() => null)
      .then((docs) => {
        if (seq === this.#seq) {
          this.docs = { ...this.docs, [key]: docs };
          this.#pendingDocs.delete(key);
        }
        return docs;
      });
    this.#pendingDocs.set(key, request);
    return request;
  }

  docsOf(ref: OperationRef | null): OperationDocs | null {
    return ref ? (this.docs[refKey(ref)] ?? null) : null;
  }

  /** The chooser of an ambiguous match; the choice is stored per request in app data. */
  async choose(path: string, key: string, operation: OperationRef | null): Promise<void> {
    await this.ipc.chooseOperation({ path, key, operation });
    const query = this.#queries.get(path);
    if (query) await this.#match(path, query);
  }

  showDocs(): void {
    this.docsRequest++;
  }

  showScreen(specId: string): void {
    this.screen = { specId, selected: null };
  }

  selectOperation(selected: OperationRef | null): void {
    if (this.screen) this.screen = { ...this.screen, selected };
  }

  closeScreen(): void {
    this.screen = null;
  }

  async addRemote(url: string): Promise<boolean> {
    return this.#remote(async () => {
      const spec = await this.ipc.addRemoteSpec(url.trim());
      return t('spec.remote.loaded', { title: spec.title ?? spec.id });
    });
  }

  async reloadRemote(url: string): Promise<boolean> {
    return this.#remote(async () => {
      const spec = await this.ipc.reloadRemoteSpec(url);
      return t('spec.remote.loaded', { title: spec.title ?? spec.id });
    });
  }

  async removeRemote(url: string): Promise<boolean> {
    return this.#remote(async () => {
      await this.ipc.removeRemoteSpec(url);
      return null;
    });
  }

  /** "Ask the server" (concept §7.2): only on this explicit action, never in the background. */
  async askServer(path: string | null, text: string | null, environment: string | null): Promise<boolean> {
    return this.#remote(async () => {
      const result = await this.ipc.askServer({ path, text, environment });
      return result.found
        ? t('spec.remote.found', { url: result.found })
        : t('spec.remote.notFound', { origin: result.origin, paths: result.tried.map((url) => url.slice(result.origin.length)).join(', ') });
    });
  }

  /** Runs a remote action; the spec event that follows reloads the overview, but not in tests. */
  async #remote(action: () => Promise<string | null>): Promise<boolean> {
    this.busy = true;
    this.error = null;
    this.notice = null;
    try {
      this.notice = await action();
      await this.reload();
      return true;
    } catch (error) {
      this.error = errorMessage(error);
      return false;
    } finally {
      this.busy = false;
    }
  }
}
