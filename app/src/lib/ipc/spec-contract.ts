// The spec part of the IPC contract (milestone M5, concept §7): specs of the open workspace,
// matching requests to operations, operation docs and remote specs. Kept apart from contract.ts so
// later spec work (M6 checks) adds its own commands next to these. Rust side:
// `src-tauri/src/commands/spec.rs`, `src-tauri/src/dto_spec.rs`; documented in docs/ipc.md.

/** Where a spec comes from (concept §7.2). `loadedAt` is milliseconds since the epoch. */
export type SpecSource =
  | { kind: 'file'; path: string; relative: string }
  | { kind: 'remote'; url: string; loadedAt: number | null };

/** A spec problem with a stable `code` from docs/spec.md (`spec.invalid_syntax`, …). */
export interface SpecProblem {
  code: string;
  severity: 'error' | 'warning';
  message: string;
  /** The file (relative to the workspace when inside it) or the URL of a remote spec. */
  file: string;
  /** 1-based; `null` when the problem has no position. */
  line: number | null;
  column: number | null;
}

export type SpecVersion = 'swagger2' | 'openApi30' | 'openApi31';

export interface SpecSummary {
  /** The relative path of a spec file, the URL of a remote spec. */
  id: string;
  source: SpecSource;
  /** `invalid`: the spec could not be used, spec features are off for it (concept §7.6). */
  state: 'ready' | 'invalid';
  title: string | null;
  version: SpecVersion | null;
  /** `info.version`. */
  apiVersion: string | null;
  operationCount: number;
  /** The error of an invalid spec, the warnings of a ready one. */
  problems: SpecProblem[];
}

/** An operation in lists, headers and completion. */
export interface SpecEndpoint {
  specId: string;
  /** Upper case. */
  method: string;
  /** The path template as written (`/books/{id}`). */
  path: string;
  summary: string | null;
  operationId: string | null;
  deprecated: boolean;
}

export interface SpecOverview {
  /** Spec files of the workspace by path, then remote specs in the order they were added. */
  specs: SpecSummary[];
  /** The operations of every ready spec, in spec order. */
  endpoints: SpecEndpoint[];
  /** The specs are being read; a `specsChanged` event follows. */
  indexing: boolean;
}

/** Names an operation across reloads of its spec (indices change when the spec does). */
export interface OperationRef {
  specId: string;
  method: string;
  path: string;
}

export interface SpecMatchQuery {
  path: string;
  /** Unsaved editor text; URLs are resolved from it like a send, without sending. */
  text: string;
  environment: string | null;
}

export interface SpecCoverageQuery {
  environment: string | null;
}

/** "N of M endpoints have requests" over every ready spec (concept §7.4), from the saved files. */
export interface SpecCoverage {
  covered: number;
  total: number;
  /** Operations no request reaches, in spec order. */
  uncovered: SpecEndpoint[];
}

/** What a request block matches (concept §7.3); `index` and `key` as in `RequestOutline`. */
export type RequestSpecMatch = { index: number; key: string } & (
  | {
      kind: 'matched';
      operation: SpecEndpoint;
      /** The operation was picked in the chooser of an ambiguous match. */
      chosen: boolean;
      /** The candidates when `chosen`, so the choice can be changed. */
      candidates: SpecEndpoint[];
    }
  | { kind: 'ambiguous'; candidates: SpecEndpoint[] }
  /** `methods`: methods the spec documents for the same path (a hint, never an error). */
  | { kind: 'notInSpec'; methods: string[] }
);

export interface OperationChoice {
  /** The `.http` file of the request. */
  path: string;
  /** `RequestOutline.key`. */
  key: string;
  /** `null` forgets the choice. */
  operation: OperationRef | null;
}

/** A JSON Schema made self-contained by the core (`Spec::bundle_schema`): `$ref`s point to `#/$defs/<name>`. */
export type JsonSchema = { [key: string]: unknown };

export interface SpecExample {
  /** The key in `examples`; `null` for a single `example`. */
  name: string | null;
  summary: string | null;
  value: unknown;
}

export interface SpecMediaType {
  mediaType: string;
  schema: JsonSchema | null;
  /** The component a `$ref` schema names (`Book`), for "source schema" labels. */
  schemaName: string | null;
  examples: SpecExample[];
}

export interface SpecParameter {
  name: string;
  in: 'path' | 'query' | 'header' | 'cookie';
  required: boolean;
  deprecated: boolean;
  description: string | null;
  schema: JsonSchema | null;
  enum: unknown[];
  examples: SpecExample[];
}

export interface SpecRequestBody {
  required: boolean;
  description: string | null;
  content: SpecMediaType[];
}

export interface SpecResponse {
  /** `"200"`, `"2XX"` or `"default"`, as written. */
  status: string;
  description: string | null;
  content: SpecMediaType[];
}

/** A line in a spec: `file` relative to the workspace (or the URL of a remote spec), 1-based `line`. */
export interface SpecLocation {
  file: string;
  line: number;
}

export interface OperationDocs extends SpecEndpoint {
  specTitle: string | null;
  description: string | null;
  tags: string[];
  parameters: SpecParameter[];
  requestBody: SpecRequestBody | null;
  responses: SpecResponse[];
  location: SpecLocation | null;
}

export interface AskServerQuery {
  /** The active `.http` file and its unsaved text: the host comes from its first request URL. */
  path: string | null;
  text: string | null;
  environment: string | null;
}

/** `found` is the URL that answered with a spec, `null` when none of `tried` did. */
export interface AskServerResult {
  origin: string;
  tried: string[];
  found: string | null;
  spec: SpecSummary | null;
}

export type SpecEvent = { type: 'specsChanged' };

export interface SpecIpc {
  /** Specs of the open workspace and their endpoints; reading happens off the UI thread. */
  specs(): Promise<SpecOverview>;
  /** Matches every request of `text` against the ready specs. Nothing is sent. */
  matchRequests(query: SpecMatchQuery): Promise<RequestSpecMatch[]>;
  /** Which operations the saved `.http` files of the workspace reach, resolved with `environment`. Nothing is sent. */
  specCoverage(query: SpecCoverageQuery): Promise<SpecCoverage>;
  /** Remembers (or forgets) the operation chosen for an ambiguous request, in app data. */
  chooseOperation(choice: OperationChoice): Promise<void>;
  /** Docs of one operation; `null` when the spec or operation no longer exists. */
  operationDocs(operation: OperationRef): Promise<OperationDocs | null>;
  /** Fetches a spec by URL (user action), caches it in app data and adds it to the workspace. */
  addRemoteSpec(url: string): Promise<SpecSummary>;
  /** Fetches a remote spec again; when that fails the cached copy stays and the promise rejects. */
  reloadRemoteSpec(url: string): Promise<SpecSummary>;
  removeRemoteSpec(url: string): Promise<void>;
  /** "Ask the server": tries the common spec paths on the current environment's host (user action). */
  askServer(query: AskServerQuery): Promise<AskServerResult>;
  /** Specs were re-read (a spec file changed, a remote spec was added); call `specs()` again. */
  onSpecEvent(listener: (event: SpecEvent) => void): Promise<() => void>;
}
