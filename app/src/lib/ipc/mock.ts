// In-memory `Ipc` for the browser dev server and for tests (docs/ipc.md, "Mock"). It mirrors the
// Tauri client's behaviour: the same event order, the production guard, missing variables before
// sending, globals that persist across sends, `@no-log`, history oldest first.
import type {
  AppInfo,
  AppSettings,
  BodySource,
  CliState,
  CliStatus,
  CurlImport,
  ExternalChange,
  ExternalLink,
  FileOutline,
  History,
  HistoryEntry,
  HttpFile,
  IjhttpInfo,
  Ipc,
  NetworkSettings,
  OpenedFile,
  ReferencedFile,
  PrivateVariable,
  RecentFolder,
  RequestResult,
  ResponseDiff,
  RunEvent,
  RunPaths,
  SaveResult,
  SchemaCheckEdit,
  SchemaCheckRequest,
  SendRequest,
  StartResult,
  TrustNeeds,
  UpdateCheck,
  UpdateStatus,
  VariableInfo,
  VariableListQuery,
  VariableQuery,
  Workspace,
  WorkspaceEvent,
  WorkspaceSettings,
} from './contract';
import { MOCK_APP_INFO, MOCK_DEFAULT_NETWORK, MOCK_DEFAULT_PRODUCTION_PATTERN, MOCK_ENV_FILES, MOCK_ENVIRONMENTS, MOCK_FILES, MOCK_LATEST_APP_VERSION, MOCK_ROOT, MOCK_UNPROTECTED_PRIVATE_ENV_FILES } from './mock-data';
import { mockOutline, mockRequests } from './mock-outline';
import { type MockBody, type MockSession, type MockStep, type StepOutcome, missingVariables, plannedId, simulate, stepEvents, summary } from './mock-run';
import { mockInsertSchemaCheck } from './mock-specCheck';
import { type MockSide, mockDiff, mockSeededHistory } from './mock-diff';
import { mockEditRequest, mockRequestForm } from './mock-form';
import type { RequestEditQuery, RequestForm } from './form-contract';
import { MOCK_IJHTTP, MockCli } from './mock-terminal';
import { MockSpecs } from './mock-spec';
import type { AskServerQuery, AskServerResult, OperationChoice, OperationDocs, OperationRef, RequestSpecMatch, SpecCoverage, SpecCoverageQuery, SpecEvent, SpecMatchQuery, SpecOverview, SpecSummary } from './spec-contract';
import { checkNewFile, explainMock, mockImportCurl, mockTrustNeeds, parsePattern } from './mock-wave3';
import type { VariableEntry, VariableOverviewQuery, VariableRevealQuery } from './contract';
import { type OverviewInput, mockOverview, mockReveal } from './mock-variables';

const WRITING = ['POST', 'PUT', 'PATCH', 'DELETE'];
const DAY_MS = 24 * 60 * 60 * 1000;

/** POSIX quoting as `run_command.rs` does it: safe words stay bare, others go in single quotes. */
const shellQuote = (word: string): string => (/^[A-Za-z0-9\-_./,:=@%+]+$/.test(word) ? word : `'${word.replaceAll("'", "'\\''")}'`);

export interface MockOptions {
  /** Delay before each event of a request, in milliseconds. */
  stepDelayMs?: number;
  /** Initial state of the fake `/usr/local/bin/relay` (default `notInstalled`). */
  cliState?: CliState;
  /** Whether the build carries the CLI (default `true`). */
  cliBundled?: boolean;
  /** The local `ijhttp` (default `MOCK_IJHTTP`). */
  ijhttp?: IjhttpInfo | null;
  /** Earlier responses of `List books` and `Cover image` for the Diff tab (`mock-diff.ts`); the dev server turns it on. */
  seedHistory?: boolean;
}

export async function sha256(text: string): Promise<string> {
  const digest = await crypto.subtle.digest('SHA-256', new TextEncoder().encode(text));
  return [...new Uint8Array(digest)].map((byte) => byte.toString(16).padStart(2, '0')).join('');
}

function bodyDataUrl(body: MockBody | undefined): string {
  if (!body) return 'data:text/plain,';
  return body.base64
    ? `data:${body.contentType};base64,${body.data}`
    : `data:${body.contentType};charset=utf-8,${encodeURIComponent(body.data)}`;
}

const sleep = (ms: number) => new Promise<void>((resolve) => setTimeout(resolve, ms));

export class MockIpc implements Ipc {
  private readonly disk = new Map<string, string>();
  private readonly session: MockSession = { globals: new Map(), trusted: false };
  private readonly runBodies = new Map<string, MockBody>();
  private readonly historyBodies = new Map<string, MockBody>();
  private readonly historyEntries = new Map<string, HistoryEntry[]>();
  /** Runs that sent `runFinished`; only those can be exported. */
  private readonly finishedRuns = new Set<string>();
  /** Values written by `savePrivateVariable`, per environment. */
  private readonly savedPrivate = new Map<string, Record<string, string>>();
  private readonly cancelled = new Set<string>();
  private readonly workspaceListeners = new Set<(event: WorkspaceEvent) => void>();
  private readonly lastRun = new Map<string, 'passed' | 'failed'>();
  private readonly openListeners = new Set<(path: string) => void>();
  private readonly quitListeners = new Set<() => void>();
  /** The last `setUnsaved` value and how often `quitApp` ran; read by tests. */
  unsaved = false;
  quits = 0;
  private productionPattern = MOCK_DEFAULT_PRODUCTION_PATTERN;
  private storedAppSettings: AppSettings = { language: 'system', checkForUpdates: false };
  private storedNetwork: NetworkSettings = { ...MOCK_DEFAULT_NETWORK };
  /** When the mock's update check last "ran"; it never touches the network. */
  private updateCheckedAt: number | null = null;
  /** What File › Open Recent would show; there is no native menu in the browser. */
  recentMenu: RecentFolder[] = [];
  private readonly stepDelayMs: number;
  private readonly cli: MockCli;
  private readonly ijhttp: IjhttpInfo | null;
  private runCounter = 0;
  /** Specs of the mock workspace, matching and remote specs (`mock-spec.ts`). */
  readonly specsMock = new MockSpecs(MOCK_ROOT, (path) => this.relative(path));

  constructor(options: MockOptions = {}) {
    this.stepDelayMs = options.stepDelayMs ?? 120;
    this.cli = new MockCli(options.cliState, options.cliBundled);
    this.ijhttp = options.ijhttp === undefined ? MOCK_IJHTTP : options.ijhttp;
    if (options.seedHistory) {
      for (const [key, seeds] of mockSeededHistory()) {
        this.historyEntries.set(key, seeds.map((seed) => seed.entry));
        for (const seed of seeds) this.historyBodies.set(seed.entry.id, seed.body);
      }
    }
    for (const [relative, text] of Object.entries(MOCK_FILES)) this.disk.set(`${MOCK_ROOT}/${relative}`, text);
  }

  async openWorkspace(root: string): Promise<Workspace> {
    this.session.globals.clear();
    const files: HttpFile[] = [...this.disk.keys()].sort().map((path) => ({
      path,
      relative: this.relative(path),
      readOnly: false,
      outsideRoot: false,
      requestCount: mockRequests(this.disk.get(path) ?? '').requests.length,
      lastRun: this.lastRun.get(path) ?? 'notRun',
    }));
    return {
      root,
      name: root.split('/').filter(Boolean).pop() ?? root,
      files,
      environments: Object.keys(MOCK_ENVIRONMENTS).map((name) => ({ name, production: this.isProduction(name) })),
      envFiles: MOCK_ENV_FILES,
      unprotectedPrivateEnvFiles: MOCK_UNPROTECTED_PRIVATE_ENV_FILES,
    };
  }

  async pickFolder(): Promise<string | null> {
    return MOCK_ROOT;
  }

  async readFile(path: string): Promise<OpenedFile> {
    const text = this.diskText(path);
    return { path, text, hash: await sha256(text) };
  }

  /** Stand-in for the core rules: any `.js` or `.json` reference without variables has a text. */
  async referencedFile(path: string, reference: string): Promise<ReferencedFile> {
    if (reference.includes('{{')) {
      throw { kind: 'usage.variable_path', message: `${reference} depends on variables; it is resolved when the request is sent` };
    }
    if (!/\.(js|json)$/.test(reference)) {
      throw { kind: 'resolve.missing_file', message: `${reference} does not exist` };
    }
    const name = reference.startsWith('/') ? reference : `${path.slice(0, path.lastIndexOf('/'))}/${reference.replace(/^\.\//, '')}`;
    const text = reference.endsWith('.json')
      ? '{\n  "title": "A Wizard of Earthsea"\n}\n'
      : "client.test('status is 200', () => {\n  client.assert(response.status === 200, 'expected 200');\n});\n";
    return { path: name, text, truncated: false };
  }

  async saveFile(path: string, text: string, baseHash: string): Promise<SaveResult> {
    const diskText = this.diskText(path);
    const diskHash = await sha256(diskText);
    if (diskHash !== baseHash) return { saved: false, conflict: true, diskText, diskHash };
    this.disk.set(path, text);
    return { saved: true, hash: await sha256(text) };
  }

  async outline(path: string, text: string): Promise<FileOutline> {
    return mockOutline(path, text);
  }

  async externalChange(baseHash: string, dirty: boolean, path: string): Promise<ExternalChange> {
    if ((await sha256(this.diskText(path))) === baseHash) return 'unchanged';
    return dirty ? 'conflict' : 'reloadSilently';
  }

  async send(request: SendRequest, onEvent: (event: RunEvent) => void): Promise<StartResult> {
    const target = mockRequests(request.text).requests.find((r) => r.index === request.index);
    if (!target) {
      return { started: false, error: { kind: 'usage.unknown_request', message: `no request #${request.index} in ${request.path}` } };
    }
    const step: MockStep = { planned: { id: plannedId(this.relative(request.path), target), file: this.relative(request.path), line: target.line, name: target.name, method: target.method }, request: target };
    const refused = this.guard([step], request.environment, request.confirmedProduction);
    if (refused) return refused;
    const env = { ...this.env(request.environment), ...request.onceValues };
    const missing = missingVariables(target, env, this.session);
    if (missing.length > 0) {
      const message = `${missing.length === 1 ? 'variable' : 'variables'} ${missing.map((name) => `\`${name}\``).join(', ')} not defined in environment "${request.environment ?? 'no environment'}"`;
      return { started: false, error: { kind: 'resolve.missing_variable', message, missingVariables: missing } };
    }
    return this.start([step], request.environment, onEvent, request.onceValues);
  }

  async run(request: RunPaths, onEvent: (event: RunEvent) => void): Promise<StartResult> {
    const steps = this.runSteps(request);
    if (steps.length === 0) {
      return { started: false, error: { kind: 'usage.no_requests', message: `no requests found in ${request.paths.join(', ')}` } };
    }
    return this.guard(steps, request.environment, request.confirmedProduction) ?? this.start(steps, request.environment, onEvent, {}, request.bail ?? false);
  }

  async runCommand(request: RunPaths): Promise<string> {
    // `run_command.rs`: the trust flags only the expanded files need, and only in a trusted folder.
    const files = [...this.disk.keys()].filter((path) => request.paths.some((p) => path === p || path.startsWith(`${p}/`)));
    const needs = mockTrustNeeds(files.map((path) => this.diskText(path)), this.session.trusted);
    const words = [
      'relay',
      'run',
      ...request.paths.map((path) => (path === MOCK_ROOT ? '.' : this.relative(path))),
      ...(request.environment ? ['--env', request.environment] : []),
      ...(request.bail ? ['--bail'] : []),
      ...(request.confirmedProduction ? ['--yes'] : []),
      ...(needs.trusted && needs.envNames.length > 0 ? ['--allow-env', needs.envNames.join(',')] : []),
      ...(needs.trusted && needs.outsidePaths.length > 0 ? ['--allow-outside-workspace'] : []),
    ];
    return words.map(shellQuote).join(' ');
  }

  async exportJunit(runId: string): Promise<string | null> {
    return this.finishedRuns.has(runId) ? '/Users/mock/Downloads/report.xml' : null;
  }

  private runSteps(request: RunPaths): MockStep[] {
    const files = [...this.disk.keys()].sort().filter((path) => request.paths.some((p) => path === p || path.startsWith(`${p}/`)));
    const steps = files.flatMap((path) =>
      mockRequests(this.diskText(path)).requests.map((r) => ({ planned: { id: plannedId(this.relative(path), r), file: this.relative(path), line: r.line, name: r.name, method: r.method }, request: r })),
    );
    return request.requests ? steps.filter((step) => request.requests?.includes(step.planned.id)) : steps;
  }

  async cancel(runId: string): Promise<void> {
    this.cancelled.add(runId);
  }

  async history(key: string): Promise<History> {
    return { key, entries: [...(this.historyEntries.get(key) ?? [])] };
  }

  async diffHistory(key: string, currentId: string, baseId: string): Promise<ResponseDiff> {
    const entries = this.historyEntries.get(key) ?? [];
    const side = (id: string): MockSide => {
      const entry = entries.find((candidate) => candidate.id === id);
      if (!entry) throw { kind: 'usage.unknown_body', message: 'the response is no longer stored' };
      return { status: entry.status, body: this.historyBodies.get(id) ?? null, truncated: entry.bodyTruncated };
    };
    return mockDiff(side(baseId), side(currentId));
  }

  bodyUrl(source: { runId: string; requestId: string } | { historyKey: string; entryId: string }): string {
    return 'runId' in source
      ? bodyDataUrl(this.runBodies.get(`${source.runId}\n${source.requestId}`))
      : bodyDataUrl(this.historyBodies.get(source.entryId));
  }

  async onWorkspaceEvent(listener: (event: WorkspaceEvent) => void): Promise<() => void> {
    this.workspaceListeners.add(listener);
    return () => this.workspaceListeners.delete(listener);
  }

  async onMenu(): Promise<() => void> {
    // No native menu in the browser; keyboard shortcuts reach the UI directly.
    return () => {};
  }

  async explainVariable(query: VariableQuery): Promise<VariableInfo | null> {
    const { text, offset, environment } = query;
    return explainMock({ text, offset, environment, file: this.relative(query.path), globals: this.session.globals, trusted: this.session.trusted });
  }

  async listVariables(query: VariableListQuery): Promise<VariableInfo[]> {
    const { environment } = query;
    const names = Object.keys(environment === null ? {} : (MOCK_ENVIRONMENTS[environment] ?? {})).sort();
    const file = query.path === null ? '' : this.relative(query.path);
    const explain = (name: string) =>
      explainMock({ text: `{{${name}}}`, offset: 2, environment, file, globals: this.session.globals, trusted: this.session.trusted });
    return names.map(explain).filter((info) => info !== null);
  }

  async variableOverview(query: VariableOverviewQuery): Promise<VariableEntry[]> {
    return mockOverview(this.overviewInput(query));
  }

  async revealVariable(query: VariableRevealQuery): Promise<string | null> {
    return mockReveal(this.overviewInput(query), query.name);
  }

  async clearGlobals(): Promise<void> {
    this.session.globals.clear();
  }

  private overviewInput(query: VariableOverviewQuery): OverviewInput {
    const { environment } = query;
    const file = query.path === null ? '' : this.relative(query.path);
    const text = query.path === null ? '' : (query.text ?? '');
    const saved = environment === null ? {} : (this.savedPrivate.get(environment) ?? {});
    return { text, file, environment, globals: this.session.globals, trusted: this.session.trusted, saved };
  }

  async trustNeeds(): Promise<TrustNeeds> {
    return mockTrustNeeds([...this.disk.values()], this.session.trusted);
  }

  async setTrust(trusted: boolean): Promise<void> {
    this.session.trusted = trusted;
  }

  async workspaceSettings(): Promise<WorkspaceSettings> {
    return { productionPattern: this.productionPattern };
  }

  async saveWorkspaceSettings(settings: WorkspaceSettings): Promise<void> {
    const parsed = parsePattern(settings.productionPattern);
    if (typeof parsed !== 'function') throw parsed;
    this.productionPattern = settings.productionPattern;
  }

  async clearHistory(): Promise<void> {
    this.historyEntries.clear();
    this.historyBodies.clear();
  }

  async appSettings(): Promise<AppSettings> {
    return { ...this.storedAppSettings };
  }

  async saveAppSettings(settings: AppSettings): Promise<void> {
    this.storedAppSettings = { ...settings };
  }

  async networkSettings(): Promise<NetworkSettings> {
    return { ...this.storedNetwork };
  }

  /** The native side's checks, reduced to what the browser can tell; nothing is sent. */
  async saveNetworkSettings(settings: NetworkSettings): Promise<void> {
    const refuse = (kind: string, message: string) => Promise.reject({ kind, message });
    const day = 24 * 60 * 60 * 1000;
    const timeout = (value: number) => Number.isInteger(value) && value >= 1 && value <= day;
    if (!timeout(settings.connectTimeoutMs)) {
      return refuse('usage.invalid_connect_timeout', 'must be between 1 ms and 24 hours');
    }
    if (!timeout(settings.readTimeoutMs)) {
      return refuse('usage.invalid_read_timeout', 'must be between 1 ms and 24 hours');
    }
    if (!Number.isInteger(settings.maxRedirects) || settings.maxRedirects < 0 || settings.maxRedirects > 100) {
      return refuse('usage.invalid_max_redirects', 'must be between 0 and 100');
    }
    const url = settings.proxyUrl.trim();
    const authority = url.replace(/^[a-z][a-z0-9+.-]*:\/\//i, '').split(/[/?#]/)[0];
    // The URL is stored in every mode, so credentials are refused in every mode.
    if (authority.includes('@')) {
      return refuse('usage.invalid_proxy', 'credentials are not stored; set HTTPS_PROXY with them and choose Environment');
    }
    if (settings.proxy === 'manual') {
      if (/^[a-z][a-z0-9+.-]*:\/\//i.test(url) && !/^http:\/\//i.test(url)) {
        return refuse('usage.invalid_proxy', 'invalid proxy URL: only http:// proxies are supported');
      }
      if (authority === '') {
        return refuse('usage.invalid_proxy', 'invalid proxy URL: invalid host');
      }
    }
    this.storedNetwork = { ...settings };
  }

  async appInfo(): Promise<AppInfo> {
    return structuredClone(MOCK_APP_INFO);
  }

  async updateStatus(): Promise<UpdateStatus> {
    if (!this.storedAppSettings.checkForUpdates) {
      return { kind: 'off' };
    }
    return this.updateCheckedAt === null
      ? { kind: 'notChecked' }
      : { kind: 'available', version: MOCK_LATEST_APP_VERSION, checkedAt: this.updateCheckedAt };
  }

  /** The same rules as the backend, with a fixed answer instead of a request. */
  async checkForUpdates(manual: boolean): Promise<UpdateCheck> {
    const due = this.updateCheckedAt === null || Date.now() - this.updateCheckedAt >= DAY_MS;
    if (!this.storedAppSettings.checkForUpdates || (!manual && !due)) {
      return { checked: false, status: await this.updateStatus() };
    }
    this.updateCheckedAt = Date.now();
    return { checked: true, status: await this.updateStatus() };
  }

  async openLink(link: ExternalLink): Promise<void> {
    if (typeof link === 'string') {
      globalThis.window?.open(MOCK_APP_INFO.links[link], '_blank', 'noopener,noreferrer');
      return;
    }
    // The backend parses the version as semver and refuses pre-releases; the mock mirrors that.
    if (!/^\d+\.\d+\.\d+$/.test(link.release)) {
      throw { kind: 'app.open_link', message: `${link.release} is not a released app version` };
    }
    globalThis.window?.open(`${MOCK_APP_INFO.links.repository}/releases/tag/app-v${link.release}`, '_blank', 'noopener,noreferrer');
  }

  async setRecentFolders(folders: RecentFolder[]): Promise<void> {
    this.recentMenu = folders.map((folder) => ({ ...folder }));
  }

  async importCurl(command: string): Promise<CurlImport> {
    return mockImportCurl(command);
  }

  async insertSchemaCheck(request: SchemaCheckRequest): Promise<SchemaCheckEdit> {
    return mockInsertSchemaCheck(request);
  }

  async requestForm(_path: string, text: string, index: number): Promise<RequestForm | null> {
    return mockRequestForm(text, index);
  }

  async editRequest(query: RequestEditQuery): Promise<{ text: string }> {
    return mockEditRequest(query);
  }

  async createFile(relativePath: string): Promise<HttpFile> {
    const relative = relativePath.replace(/^(\.\/)+/, '');
    const refused = checkNewFile(relative, (name) => this.disk.has(`${MOCK_ROOT}/${name}`));
    if (refused) throw refused;
    const path = `${MOCK_ROOT}/${relative}`;
    this.simulateExternalWrite(path, '');
    return { path, relative, readOnly: false, outsideRoot: false, requestCount: 0, lastRun: 'notRun' };
  }

  async savePrivateVariable(variable: PrivateVariable): Promise<{ file: string }> {
    this.savedPrivate.set(variable.environment, { ...this.savedPrivate.get(variable.environment), [variable.name]: variable.value });
    return { file: 'http-client.private.env.json' };
  }

  async exampleWorkspace(): Promise<string> {
    return MOCK_ROOT;
  }

  async saveBody(_source: BodySource, suggestedName: string): Promise<string | null> {
    return `/Users/mock/Downloads/${suggestedName}`;
  }

  async onOpenRequest(listener: (path: string) => void): Promise<() => void> {
    this.openListeners.add(listener);
    return () => this.openListeners.delete(listener);
  }

  async setUnsaved(unsaved: boolean): Promise<void> {
    this.unsaved = unsaved;
  }

  async quitApp(): Promise<void> {
    this.quits += 1;
  }

  async onQuitRequest(listener: () => void): Promise<() => void> {
    this.quitListeners.add(listener);
    return () => this.quitListeners.delete(listener);
  }

  async cliStatus(): Promise<CliStatus> {
    return this.cli.status();
  }

  async installCli(): Promise<CliStatus> {
    return this.cli.install();
  }

  async uninstallCli(): Promise<CliStatus> {
    return this.cli.uninstall();
  }

  async specs(): Promise<SpecOverview> {
    return this.specsMock.overview();
  }

  async matchRequests(query: SpecMatchQuery): Promise<RequestSpecMatch[]> {
    return this.specsMock.match(query);
  }

  async specCoverage(query: SpecCoverageQuery): Promise<SpecCoverage> {
    const files = [...this.disk.entries()].filter(([path]) => /\.(http|rest)$/.test(path)).map(([path, text]) => ({ path, text }));
    return this.specsMock.coverage(files, query.environment);
  }

  async chooseOperation(choice: OperationChoice): Promise<void> {
    this.specsMock.choose(choice);
  }

  async operationDocs(operation: OperationRef): Promise<OperationDocs | null> {
    return this.specsMock.docs(operation);
  }

  async addRemoteSpec(url: string): Promise<SpecSummary> {
    return this.specsMock.add(url);
  }

  async reloadRemoteSpec(url: string): Promise<SpecSummary> {
    return this.specsMock.reload(url);
  }

  async removeRemoteSpec(url: string): Promise<void> {
    this.specsMock.remove(url);
  }

  async askServer(query: AskServerQuery): Promise<AskServerResult> {
    return this.specsMock.ask(query);
  }

  async onSpecEvent(listener: (event: SpecEvent) => void): Promise<() => void> {
    return this.specsMock.listen(listener);
  }

  async localIjhttp(): Promise<IjhttpInfo | null> {
    return this.ijhttp;
  }

  /** Test and demo hook: `relay open <path>` asked the app to open `path`. */
  simulateOpenRequest(path: string): void {
    for (const listener of this.openListeners) listener(path);
  }

  /** Test and demo hook: ⌘Q or closing the window was held back by the native side. */
  simulateQuitRequest(): void {
    for (const listener of this.quitListeners) listener();
  }

  /** Test and demo hook: another program wrote `text` to `path`. */
  simulateExternalWrite(path: string, text: string): void {
    const existed = this.disk.has(path);
    this.disk.set(path, text);
    const event: WorkspaceEvent = existed ? { type: 'changed', path } : { type: 'created', path };
    for (const listener of this.workspaceListeners) listener(event);
  }

  private guard(steps: MockStep[], environment: string | null, confirmed: boolean): StartResult | null {
    if (confirmed || environment === null || !this.isProduction(environment)) return null;
    const writingMethods = steps
      .filter((step) => step.request.status === 'complete')
      .map((step) => step.request.method.toUpperCase())
      .filter((method) => WRITING.includes(method));
    if (writingMethods.length === 0) return null;
    const message = `${writingMethods.length} writing request(s) (${[...new Set(writingMethods)].join(', ')}) to production environment "${environment}" need confirmation`;
    return { started: false, error: { kind: 'usage.production_confirmation_required', message, writingMethods } };
  }

  private start(
    steps: MockStep[],
    environment: string | null,
    onEvent: (event: RunEvent) => void,
    onceValues: Record<string, string> = {},
    bail = false,
  ): StartResult {
    this.runCounter += 1;
    const runId = `mock-run-${this.runCounter}`;
    void this.execute(runId, steps, environment, onEvent, onceValues, bail);
    return { started: true, runId };
  }

  private async execute(
    runId: string,
    steps: MockStep[],
    environment: string | null,
    onEvent: (event: RunEvent) => void,
    onceValues: Record<string, string>,
    bail: boolean,
  ): Promise<void> {
    const startedAt = Date.now();
    let cancelled = false;
    const env = { ...this.env(environment), ...onceValues };
    const results: RequestResult[] = [];
    await sleep(0);
    onEvent({ type: 'runStarted', requests: steps.map((step) => step.planned) });
    for (const step of steps) {
      if (this.cancelled.has(runId)) {
        cancelled = true;
        break;
      }
      onEvent({ type: 'requestStarted', request: step.planned });
      // Phases as the engine reports them; the mock has no TLS and no measurable download.
      onEvent({ type: 'requestPhase', id: step.planned.id, phase: 'connect' });
      await sleep(this.stepDelayMs / 2);
      onEvent({ type: 'requestPhase', id: step.planned.id, phase: 'first_byte' });
      await sleep(this.stepDelayMs / 2);
      const outcome = simulate(step, env, this.session);
      if (outcome.body) this.runBodies.set(`${runId}\n${outcome.result.id}`, outcome.body);
      for (const event of stepEvents(outcome)) onEvent(event);
      results.push(outcome.result);
      this.record(step, outcome, environment);
      if (bail && (outcome.result.error !== null || outcome.result.checks.some((check) => check.status === 'failed'))) break;
    }
    this.cancelled.delete(runId);
    this.finishedRuns.add(runId);
    onEvent({ type: 'runFinished', summary: summary(results, environment, MOCK_ROOT, startedAt, cancelled) });
  }

  private record(step: MockStep, outcome: StepOutcome, environment: string | null): void {
    const { result, body } = outcome;
    if (result.request === null || step.request.noLog) return;
    const entry: HistoryEntry = {
      id: `mock-entry-${Date.now()}-${Math.random().toString(36).slice(2, 8)}`,
      timestampMs: Date.now(),
      environment,
      method: result.request.method,
      url: result.request.url,
      status: result.response?.status ?? null,
      durationMs: result.response?.durationMs ?? null,
      sizeBytes: result.response?.sizeBytes ?? null,
      headers: outcome.response?.headers ?? [],
      bodyTruncated: false,
      checks: result.checks,
      error: result.error,
      redirects: outcome.response?.redirects ?? [],
    };
    this.historyEntries.set(result.id, [...(this.historyEntries.get(result.id) ?? []), entry].slice(-50));
    if (body) this.historyBodies.set(entry.id, body);
    const path = `${MOCK_ROOT}/${result.file}`;
    const failed = result.error !== null || result.checks.some((check) => check.status === 'failed');
    this.lastRun.set(path, failed ? 'failed' : 'passed');
  }

  private isProduction(environment: string): boolean {
    const matches = parsePattern(this.productionPattern);
    return typeof matches === 'function' && matches(environment);
  }

  private env(environment: string | null): Record<string, string> {
    return environment === null ? {} : { ...MOCK_ENVIRONMENTS[environment], ...this.savedPrivate.get(environment) };
  }

  private diskText(path: string): string {
    const text = this.disk.get(path);
    if (text === undefined) throw new Error(`cannot read ${path}: not found`);
    return text;
  }

  private relative(path: string): string {
    return path.startsWith(`${MOCK_ROOT}/`) ? path.slice(MOCK_ROOT.length + 1) : path;
  }
}
