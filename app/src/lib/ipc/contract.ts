// The IPC contract between the Svelte app and `relay-app` (Tauri). Shapes mirror the serde output
// of relay-core (camelCase). `client.ts` implements it over Tauri, `mock.ts` in memory for the
// browser and for tests. Changes here go together with `src-tauri/src/commands/` and docs/ipc.md.

export type RequestStatus = 'complete' | 'incomplete';

export interface ByteSpan {
  start: number;
  end: number;
}

export interface RequestOutline {
  index: number;
  /** `Name` or `#3`, as used in `<file>#<key>` ids. */
  key: string;
  name: string | null;
  method: string;
  url: string;
  /** 1-based line of the request line. */
  line: number;
  /** Byte span of the whole block, separator included. */
  span: ByteSpan;
  status: RequestStatus;
}

export interface Diagnostic {
  kind: string;
  message: string;
  /** 1-based. */
  line: number;
  /** Byte span in the file text. */
  span: ByteSpan;
  severity: 'error' | 'warning';
}

export interface FileOutline {
  path: string;
  requestCount: number;
  diagnosticCount: number;
  requests: RequestOutline[];
  diagnostics: Diagnostic[];
}

export interface HttpFile {
  path: string;
  /** Relative to the workspace root, `/`-separated. */
  relative: string;
  readOnly: boolean;
  outsideRoot: boolean;
  requestCount: number;
  /** Result glyph of the last run in this window: ✓ passed, ✕ failed, – not run. */
  lastRun: 'passed' | 'failed' | 'notRun';
}

export interface Environment {
  name: string;
  /** Matched the production pattern (`prod|production|live` by default). */
  production: boolean;
}

export interface Workspace {
  root: string;
  name: string;
  files: HttpFile[];
  environments: Environment[];
  /** Private env files `.gitignore` does not cover (status bar warning). */
  unprotectedPrivateEnvFiles: string[];
}

export interface OpenedFile {
  path: string;
  text: string;
  /** SHA-256 hex of the text as read; pass it back to `saveFile`. */
  hash: string;
}

export type SaveResult = { saved: true; hash: string } | { saved: false; conflict: true; diskText: string; diskHash: string };

export type ExternalChange = 'unchanged' | 'reloadSilently' | 'conflict';

export type WorkspaceEvent =
  | { type: 'created'; path: string }
  | { type: 'changed'; path: string }
  | { type: 'removed'; path: string }
  | { type: 'renamed'; from: string; to: string }
  | { type: 'envChanged'; path: string }
  | { type: 'rescan' };

export interface PlannedRequest {
  id: string;
  file: string;
  line: number;
  name: string | null;
}

export interface Timings {
  dnsMs: number | null;
  connectMs: number | null;
  tlsMs: number | null;
  firstByteMs: number | null;
  downloadMs: number | null;
  totalMs: number;
}

export interface ReceivedResponse {
  status: number;
  durationMs: number;
  sizeBytes: number;
  timings: Timings;
  headers: [string, string][];
}

export interface Check {
  name: string;
  status: 'passed' | 'failed' | 'skipped';
  message: string | null;
  line: number | null;
}

/** One entry of `results` in docs/output-schema.md. */
export interface RequestResult {
  id: string;
  file: string;
  line: number;
  name: string | null;
  request: { method: string; url: string } | null;
  response: { status: number; durationMs: number; sizeBytes: number } | null;
  checks: Check[];
  globalsSet: string[];
  warnings: { kind: string; message: string; line: number }[];
  error: { kind: string; message: string; location?: unknown } | null;
}

export type RunEvent =
  | { type: 'runStarted'; requests: PlannedRequest[] }
  | { type: 'requestStarted'; request: PlannedRequest }
  | { type: 'responseReceived'; id: string; response: ReceivedResponse }
  | { type: 'checkResult'; id: string; check: Check }
  | { type: 'globalSet'; id: string; name: string }
  | { type: 'requestFinished'; result: RequestResult }
  | { type: 'runFinished'; summary: unknown };

export interface HistoryEntry {
  id: string;
  timestampMs: number;
  environment: string | null;
  method: string;
  url: string;
  status: number | null;
  durationMs: number | null;
  sizeBytes: number | null;
  headers: [string, string][];
  bodyTruncated: boolean;
  checks: Check[];
  error: { kind: string; message: string } | null;
}

/** Oldest first: `entries[i]` is position `i + 1` of `entries.length`, the newest is `m / m`. */
export interface History {
  key: string;
  entries: HistoryEntry[];
}

export interface SendRequest {
  /** Absolute path of the `.http` file. */
  path: string;
  /** Index from `RequestOutline.index`. */
  index: number;
  /** Unsaved editor text; the request is planned from this text, not from disk. */
  text: string;
  environment: string | null;
  /** The user confirmed a writing request in a production environment (⇧⌘↵). */
  confirmedProduction: boolean;
}

export interface RunPaths {
  paths: string[];
  environment: string | null;
  confirmedProduction: boolean;
}

/** A refused start: usage errors that stop a run before anything is sent. */
export interface StartError {
  kind: string;
  message: string;
  /** Present for `usage.production_confirmation_required` (§9): the writing methods that need ⇧⌘↵. */
  writingMethods?: string[];
  /** Present for `resolve.missing_variable`: names to offer as actions. */
  missingVariables?: string[];
}

export type StartResult = { started: true; runId: string } | { started: false; error: StartError };

// Wave 3 (M2-04 variables, M2-07 settings, M2-09 launch, M2-12 cURL, M2-15 trust).

export type VariableSourceKind =
  | 'inline' // `@name = value` in the file
  | 'global' // `client.global.set` in this window's session
  | 'publicEnv'
  | 'privateEnv'
  | 'dynamic' // `$uuid`, `$timestamp`, …
  | 'processEnv' // `$env.NAME`, needs workspace trust
  | 'request'; // `{{request.…}}` style references resolved at send time

export interface VariableSource {
  kind: VariableSourceKind;
  /** Env file or `.http` file the value comes from, relative to the workspace root. */
  file: string | null;
  environment: string | null;
  /** 1-based line in `file` when known. */
  line: number | null;
}

/** What `{{name}}` resolves to, for the hover popover and ⌘I (concept §6.3). */
export interface VariableInfo {
  name: string;
  /** `null` when missing or not known before sending (dynamic, request references). Private values are masked as `***`. */
  value: string | null;
  masked: boolean;
  /** The winning source; `null` when the variable is missing. */
  source: VariableSource | null;
  /** Lower-precedence sources this value overrides, highest first. */
  overrides: VariableSource[];
  /** `$env.NAME` in an untrusted workspace. */
  blockedByTrust: boolean;
}

export interface VariableQuery {
  path: string;
  text: string;
  /** Byte offset in `text` inside or right after `{{name}}`. */
  offset: number;
  environment: string | null;
}

/** What workspace trust would unlock for the open folder (M2-15 prompt). */
export interface TrustNeeds {
  trusted: boolean;
  /** `$env.NAME` names used in the workspace's `.http` files, sorted. */
  envNames: string[];
  /** Referenced files outside the workspace (bodies, handlers, `>>` targets), relative or absolute as written. */
  outsidePaths: string[];
}

export interface WorkspaceSettings {
  /** Words that mark an environment as production, `|`-separated (default `prod|production|live`). */
  productionPattern: string;
}

export type CurlImport = { ok: true; text: string } | { ok: false; message: string };

export interface Ipc {
  openWorkspace(root: string): Promise<Workspace>;
  /** Native folder picker; `null` when cancelled. */
  pickFolder(): Promise<string | null>;
  readFile(path: string): Promise<OpenedFile>;
  saveFile(path: string, text: string, baseHash: string): Promise<SaveResult>;
  /** Parses unsaved text with the core parser (outline, request boundaries, diagnostics). */
  outline(path: string, text: string): Promise<FileOutline>;
  externalChange(baseHash: string, dirty: boolean, path: string): Promise<ExternalChange>;

  /** Events stream through `onEvent` until `runFinished`. Globals and cookies persist per window. */
  send(request: SendRequest, onEvent: (event: RunEvent) => void): Promise<StartResult>;
  run(request: RunPaths, onEvent: (event: RunEvent) => void): Promise<StartResult>;
  cancel(runId: string): Promise<void>;

  history(key: string): Promise<History>;
  /** URL for a response body, served by the `relay-body://` protocol. */
  bodyUrl(source: { runId: string; requestId: string } | { historyKey: string; entryId: string }): string;

  onWorkspaceEvent(listener: (event: WorkspaceEvent) => void): Promise<() => void>;
  onMenu(listener: (commandId: string) => void): Promise<() => void>;

  /** Value, source and overrides of the variable at `offset`; `null` when the offset is not in a variable. */
  explainVariable(query: VariableQuery): Promise<VariableInfo | null>;
  /** Trust of the open folder and what it would unlock. */
  trustNeeds(): Promise<TrustNeeds>;
  /** Grants or revokes trust for the open folder; stored per workspace in app data. */
  setTrust(trusted: boolean): Promise<void>;
  workspaceSettings(): Promise<WorkspaceSettings>;
  /** Rejects with `usage.invalid_production_pattern` for an empty or invalid pattern. */
  saveWorkspaceSettings(settings: WorkspaceSettings): Promise<void>;
  /** Turns a pasted `curl …` command into `.http` request text (`relay import` logic). */
  importCurl(command: string): Promise<CurlImport>;
  /** Creates an empty `.http` file inside the open folder; rejects when it exists or is outside. */
  createFile(relativePath: string): Promise<HttpFile>;
  /** `relay open <path>` / `relay://open?path=…` asked this app to open a folder or file. */
  onOpenRequest(listener: (path: string) => void): Promise<() => void>;
}
