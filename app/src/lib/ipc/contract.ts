// The IPC contract between the Svelte app and `relay-app` (Tauri). Shapes mirror the serde output
// of relay-core (camelCase). `client.ts` implements it over Tauri, `mock.ts` in memory for the
// browser and for tests. Changes here go together with `src-tauri/src/commands/` and docs/ipc.md.

import type { SchemaCheckEdit, SchemaCheckRequest, SchemaResult } from './specCheck';

export type * from './specCheck';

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
  /** `hint` for portability hints (`dialect.*` kinds) that never block a request. */
  severity: 'error' | 'warning' | 'hint';
}

/** The tool a file appears to be written for (relay-core `dialect`). */
export type Dialect = 'jetBrains' | 'restClient' | 'httpYac' | 'mixed';

export interface FileOutline {
  path: string;
  requestCount: number;
  diagnosticCount: number;
  requests: RequestOutline[];
  /** Parse diagnostics and dialect hints in source order. */
  diagnostics: Diagnostic[];
  dialect: Dialect;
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

/** An `http-client.env.json` or `http-client.private.env.json` below the root. */
export interface EnvFile {
  path: string;
  /** Relative to the workspace root, `/`-separated. */
  relative: string;
  kind: 'public' | 'private';
  /** A `.gitignore` file covers it; a private file without that is a risk (status bar warning). */
  gitignored: boolean;
}

export interface Workspace {
  root: string;
  name: string;
  files: HttpFile[];
  environments: Environment[];
  /** Every env file below the root, sorted by path (sidebar "Environment & spec"). */
  envFiles: EnvFile[];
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
  /** Upper case as written; `null` for a parse error. */
  method: string | null;
}

export interface Timings {
  dnsMs: number | null;
  connectMs: number | null;
  tlsMs: number | null;
  firstByteMs: number | null;
  downloadMs: number | null;
  totalMs: number;
}

/** Where a response body is kept: a request of a live run, or a history entry. */
export type BodySource = { runId: string; requestId: string } | { historyKey: string; entryId: string };

/** One redirect the engine followed before the final response. */
export interface Redirect {
  status: number;
  /** URL that answered with the redirect; masked like `request.url`. */
  url: string;
  /** Absolute URL the redirect pointed to, masked the same way; the last hop's is the final URL. */
  location: string;
}

/** Phase of a request on the wire, as named in the core (`engine::Phase`). */
export type TransportPhase = 'dns' | 'connect' | 'tls' | 'first_byte' | 'download';

export interface ReceivedResponse {
  status: number;
  durationMs: number;
  sizeBytes: number;
  timings: Timings;
  headers: [string, string][];
  /** Redirects followed before this response, in order; empty when there were none. */
  redirects: Redirect[];
}

/** A handler or body file a request refers to, as the peek shows it. */
export interface ReferencedFile {
  /** Absolute, symlinks resolved. */
  path: string;
  text: string;
  /** The file is longer than `text` (1 MiB is shown). */
  truncated: boolean;
}

/** Error of one request; `kind` is a stable code from docs/output-schema.md. */
export interface RequestError {
  kind: string;
  message: string;
  /** `transport.*` errors: the phase the request was in, e.g. what hung on a timeout. */
  phase?: TransportPhase;
  /** `script.*` errors from a handler file (`> handler.js`): that file, relative to the workspace, and the line in it. */
  location?: { file: string; line: number | null };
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
  error: RequestError | null;
  /** The response compared with the workspace's spec; absent or `null` without one. */
  schema?: SchemaResult | null;
}

export type RunEvent =
  | { type: 'runStarted'; requests: PlannedRequest[] }
  | { type: 'requestStarted'; request: PlannedRequest }
  /** The request entered a phase on the wire; arrives for each phase until the response or an error. */
  | { type: 'requestPhase'; id: string; phase: TransportPhase }
  | { type: 'responseReceived'; id: string; response: ReceivedResponse }
  | { type: 'checkResult'; id: string; check: Check }
  | { type: 'globalSet'; id: string; name: string }
  | { type: 'requestFinished'; result: RequestResult }
  | { type: 'runFinished'; summary: RunSummary };

/** The JSON report of a run (docs/output-schema.md), as `relay run --json` writes it. */
export interface RunSummary {
  schemaVersion: number;
  tool: { name: string; version: string };
  run: {
    startedAt: string;
    durationMs: number;
    environment: string | null;
    workspace: string;
    status: 'passed' | 'failed';
    /** docs/implementation.md §9; `130` when the run was cancelled. */
    exitCode: number;
    counts: { requests: number; passed: number; failed: number; skipped: number; errors: number };
  };
  results: RequestResult[];
}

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
  error: RequestError | null;
  /** Redirects followed before this response; empty when there were none. */
  redirects: Redirect[];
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
  /**
   * Values the user entered once for missing variables. They win over every other source for this
   * send only, are masked like private values and are never stored.
   */
  onceValues?: Record<string, string>;
}

export interface RunPaths {
  /** Absolute files or folders, run in this order. */
  paths: string[];
  environment: string | null;
  confirmedProduction: boolean;
  /** Only these request ids (`file#key`, as in `RequestResult.id`), in plan order; for "re-run failed". */
  requests?: string[];
  /** Stop after the first request that does not pass, as `relay run --bail`. */
  bail?: boolean;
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
  | 'preRequest'; // set by a pre-request handler of the block (read from its text, not run); value unknown before sending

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
  /** `null` when missing or not known before sending (dynamic, set by a pre-request handler). Private values are masked as `***`. */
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

export interface VariableListQuery {
  /** The `.http` file whose folder starts the env file lookup; `null` for the workspace root. */
  path: string | null;
  environment: string | null;
}

/** Variables screen: the active file (its unsaved text) or `null` for the workspace root. */
export interface VariableOverviewQuery {
  path: string | null;
  text: string | null;
  environment: string | null;
}

export interface VariableRevealQuery extends VariableOverviewQuery {
  name: string;
}

/** One row of the variables screen; `source: null` with `used: true` is a missing variable. */
export interface VariableEntry extends VariableInfo {
  /** The active file references `{{name}}` or a path below it. */
  used: boolean;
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

/** Interface language of Settings › General; `system` follows the system's preferred languages. */
export type Language = 'system' | 'en' | 'de';

/** App-wide settings the native side needs (the menu is built before the webview loads). */
export interface AppSettings {
  language: Language;
  /** Settings › General › Check for updates, off by default. */
  checkForUpdates: boolean;
}

/** Where requests go: the `*_PROXY` variables the app was started with, direct, or one proxy. */
export type ProxyMode = 'environment' | 'none' | 'manual';

/** Settings › Network, app-wide in `app.json`; the request's directives still win. */
export interface NetworkSettings {
  /** DNS, TCP and TLS together, 1 to 86 400 000 ms (default 60 000). */
  connectTimeoutMs: number;
  /** Waiting for the first byte and for the rest of the body, same range and default. */
  readTimeoutMs: number;
  /** Redirects followed before `transport.too_many_redirects`, 0 to 100 (default 10). */
  maxRedirects: number;
  proxy: ProxyMode;
  /** `http://host:port`, used when `proxy` is `manual`; credentials are refused. */
  proxyUrl: string;
  /** Hosts the manual proxy is not used for, comma-separated as in `NO_PROXY`. */
  noProxy: string;
}

/** The last known result of the update check; `checkedAt` is milliseconds since the epoch. */
export type UpdateStatus =
  | { kind: 'off' }
  | { kind: 'notChecked' }
  | { kind: 'upToDate'; checkedAt: number }
  | { kind: 'available'; version: string; checkedAt: number };

/** `checked` is true when this call sent the request. */
export interface UpdateCheck {
  checked: boolean;
  status: UpdateStatus;
}

/** The fixed pages of the repository. */
export type PageLink = 'repository' | 'docs' | 'changelog' | 'issues' | 'license';

/**
 * What the app opens in the browser; the webview names a page or an app version (semver, as the
 * update check reports it, opening `releases/tag/app-v<version>`), never a URL.
 */
export type ExternalLink = PageLink | { release: string };

export interface AppInfo {
  version: string;
  /** Build profile and platform, e.g. `release, macos-aarch64`. */
  build: string;
  /** The `ijhttp` version this release was verified against. */
  conformanceBaseline: string;
  links: Record<PageLink, string>;
}

/** An entry of File › Open Recent, newest first. */
export interface RecentFolder {
  root: string;
  name: string;
}

/** A value to write into the private env file (missing-variable action, concept §6.7). */
export interface PrivateVariable {
  /** The `.http` file the variable is missing in; the private env file next to the nearest public one is used. */
  path: string;
  environment: string;
  name: string;
  value: string;
}

export type CurlImport = { ok: true; text: string } | { ok: false; message: string };

/** Who provides `relay` on this Mac (M4-03): this app's link, a link from another copy of the app, Homebrew, anything else. */
export type CliState = 'installed' | 'stale' | 'homebrew' | 'other' | 'notInstalled';

export interface CliStatus {
  state: CliState;
  /** The `relay` the state is about; `null` when not installed. */
  path: string | null;
  /** Where "Install" puts the link, `/usr/local/bin/relay`. */
  linkPath: string;
  /** This build carries the CLI; `false` in builds made without `scripts/bundle-cli.sh`. */
  bundled: boolean;
}

export interface IjhttpInfo {
  path: string;
  /** `2025.2 (252.23892.409)`; `null` when `ijhttp --version` failed or timed out. */
  version: string | null;
}

import type { SpecIpc } from './spec-contract';
import type { DiffIpc } from './diff-contract';
import type { FormIpc } from './form-contract';

export type * from './spec-contract';
export type * from './diff-contract';
export type * from './form-contract';

export interface Ipc extends SpecIpc, DiffIpc, FormIpc {
  openWorkspace(root: string): Promise<Workspace>;
  /** Native folder picker; `null` when cancelled. */
  pickFolder(): Promise<string | null>;
  readFile(path: string): Promise<OpenedFile>;
  /**
   * The text of a file the `.http` file `path` refers to (`> checks.js`, `< ./body.json`), for
   * reading only. Resolved and confined like a send resolves it.
   */
  referencedFile(path: string, reference: string): Promise<ReferencedFile>;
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
  bodyUrl(source: BodySource): string;

  onWorkspaceEvent(listener: (event: WorkspaceEvent) => void): Promise<() => void>;
  onMenu(listener: (commandId: string) => void): Promise<() => void>;

  /** Value, source and overrides of the variable at `offset`; `null` when the offset is not in a variable. */
  explainVariable(query: VariableQuery): Promise<VariableInfo | null>;
  /** Every variable of the selected environment, explained and masked like `explainVariable`. */
  listVariables(query: VariableListQuery): Promise<VariableInfo[]>;
  /** Every name the active file can see in the environment, sorted, masked; env sources carry their line. */
  variableOverview(query: VariableOverviewQuery): Promise<VariableEntry[]>;
  /** The unmasked value of one variable, only on the user's explicit reveal; `null` when undefined. */
  revealVariable(query: VariableRevealQuery): Promise<string | null>;
  /** Forgets the window's `client.global` values. */
  clearGlobals(): Promise<void>;
  /** Trust of the open folder and what it would unlock. */
  trustNeeds(): Promise<TrustNeeds>;
  /** Grants or revokes trust for the open folder; stored per workspace in app data. */
  setTrust(trusted: boolean): Promise<void>;
  workspaceSettings(): Promise<WorkspaceSettings>;
  /** Rejects with `usage.invalid_production_pattern` for an empty or invalid pattern. */
  saveWorkspaceSettings(settings: WorkspaceSettings): Promise<void>;
  /** Removes the stored responses of every request of the open folder (Settings › Privacy). */
  clearHistory(): Promise<void>;
  appSettings(): Promise<AppSettings>;
  /** Stores app-wide settings and rebuilds the native menu in the chosen language. */
  saveAppSettings(settings: AppSettings): Promise<void>;
  /** Settings › Network as stored, the defaults when nothing is stored. */
  networkSettings(): Promise<NetworkSettings>;
  /**
   * Stores Settings › Network for the next run and send. Rejects with
   * `usage.invalid_connect_timeout`, `usage.invalid_read_timeout`, `usage.invalid_max_redirects`
   * or `usage.invalid_proxy` (also for a proxy URL with credentials).
   */
  saveNetworkSettings(settings: NetworkSettings): Promise<void>;
  appInfo(): Promise<AppInfo>;
  /** The stored result of the update check; sends nothing. */
  updateStatus(): Promise<UpdateStatus>;
  /**
   * Asks GitHub for the newest app release, only when the setting is on and, unless `manual`,
   * when the last attempt is a day old. Rejects with `app.update_check` when the request fails.
   */
  checkForUpdates(manual: boolean): Promise<UpdateCheck>;
  /** Opens one of the project's pages in the default browser. */
  openLink(link: ExternalLink): Promise<void>;
  /** Fills File › Open Recent; choosing an entry arrives as an `onOpenRequest` with its root. */
  setRecentFolders(folders: RecentFolder[]): Promise<void>;
  /** Turns a pasted `curl …` command into `.http` request text (`relay import` logic). */
  importCurl(command: string): Promise<CurlImport>;
  /** "Insert schema check as client.test": the text with the check in the request's response handler. Rejects with a `spec.*` kind. */
  insertSchemaCheck(request: SchemaCheckRequest): Promise<SchemaCheckEdit>;
  /** Creates an empty `.http` file inside the open folder; rejects when it exists or is outside. */
  createFile(relativePath: string): Promise<HttpFile>;
  /**
   * Writes `name: value` into `environment` of `http-client.private.env.json` (created next to the
   * nearest public env file, or at the workspace root, when missing) and resolves with the file,
   * relative to the workspace. Rejects with `resolve.path_outside_workspace`, `usage.invalid_variable_name`, `usage.invalid_env_file`, `usage.unwritable_file` or an `io.*` kind.
   */
  savePrivateVariable(variable: PrivateVariable): Promise<{ file: string }>;
  /** Copies the bundled example workspace into app data (once) and resolves with its absolute path. */
  exampleWorkspace(): Promise<string>;
  /** Writes a response body to a path the user picks in a save dialog; `null` when cancelled. */
  saveBody(source: BodySource, suggestedName: string): Promise<string | null>;
  /**
   * The `relay run` command line equivalent to `request`, relative to the workspace, with `--env`,
   * `--bail` and the trust flags (`--allow-env`, `--allow-outside-workspace`) the run needs (concept §8).
   */
  runCommand(request: RunPaths): Promise<string>;
  /** Writes the JUnit report of a finished run to a path chosen in a save dialog; `null` when cancelled. */
  exportJunit(runId: string): Promise<string | null>;
  /** `relay open <path>` / `relay://open?path=…` asked this app to open a folder or file. */
  onOpenRequest(listener: (path: string) => void): Promise<() => void>;
  /** Whether a tab holds unsaved edits; while it does, quitting and closing the window ask first (`onQuitRequest`). */
  setUnsaved(unsaved: boolean): Promise<void>;
  /** Quits the app without asking again. */
  quitApp(): Promise<void>;
  /** Quit (⌘Q) or closing the window was held back because of unsaved edits; the view decides. */
  onQuitRequest(listener: () => void): Promise<() => void>;

  /** Which `relay` is installed; checks the known locations, not `PATH`. */
  cliStatus(): Promise<CliStatus>;
  /** Links `relay` in `/usr/local/bin` to the bundled CLI, asking for administrator rights when needed. */
  installCli(): Promise<CliStatus>;
  /** Removes the link, only when it points into this app. */
  uninstallCli(): Promise<CliStatus>;
  /** The local `ijhttp` and its version; slow (starts a JVM), so only called by Settings › Terminal. */
  localIjhttp(): Promise<IjhttpInfo | null>;
}
