# IPC between the app view and `relay-app`

The Svelte view talks to the Rust side of the app only through the `Ipc` interface in [`app/src/lib/ipc/contract.ts`](../app/src/lib/ipc/contract.ts). Two implementations exist:

- `client.ts`: Tauri. One `invoke` per command, run events through a Tauri `Channel`, workspace and menu events through `listen`. Commands live in `app/src-tauri/src/commands/`.
- `mock.ts`: in memory, for the Vite dev server in a plain browser and for tests.

`app/src/lib/ipc/index.ts` exports `ipc`, the Tauri client when `'__TAURI_INTERNALS__' in window`, the mock otherwise.

Shapes are camelCase and follow the serde output of relay-core. Two places differ from the core on purpose:

- `RequestOutline.status` is `complete` for the core's `ready` and `incomplete` for `unsupported` and `invalid`; only `complete` can be sent.
- `History.entries` is oldest first (the core lists newest first), so the newest entry is position `m / m`.

## Commands

A command that cannot do its work rejects its promise with `{ kind, message }`. A run that is refused before anything is sent resolves with `{ started: false, error: StartError }` instead.

`readFile`, `saveFile` and `externalChange` only reach files inside the open folder, with symlinks resolved; anything else is `resolve.path_outside_workspace`, so a compromised webview cannot read or overwrite other files.

| `Ipc` method | Tauri command | Arguments | Result | Rejects with |
|---|---|---|---|---|
| `openWorkspace(root)` | `open_workspace` | `root` | `Workspace` | `usage.not_a_folder` |
| `pickFolder()` | `pick_folder` | none | path or `null` when cancelled | none |
| `readFile(path)` | `read_file` | `path` | `OpenedFile` (text, SHA-256 hex) | `usage.no_workspace`, `resolve.path_outside_workspace`, `usage.unreadable_file` |
| `saveFile(path, text, baseHash)` | `save_file` | `path`, `text`, `baseHash` | `SaveResult` | `usage.no_workspace`, `resolve.path_outside_workspace`, `usage.unreadable_file`, `usage.unwritable_file` |
| `outline(path, text)` | `outline` | `path`, `text` | `FileOutline` with `diagnostics` | none |
| `externalChange(baseHash, dirty, path)` | `external_change` | `baseHash`, `dirty`, `path` | `unchanged`, `reloadSilently` or `conflict` | `usage.no_workspace`, `resolve.path_outside_workspace`, `usage.unreadable_file` |
| `send(request, onEvent)` | `send` | `request: SendRequest`, `onEvent: Channel` | `StartResult` | `usage.no_workspace` |
| `run(request, onEvent)` | `run_paths` | `request: RunPaths`, `onEvent: Channel` | `StartResult` | `usage.no_workspace` |
| `cancel(runId)` | `cancel_run` | `runId` | nothing | none |
| `history(key)` | `history` | `key` (a result id, `<file>#<key>`) | `History` | `usage.no_workspace`, `history.unreadable` |
| `bodyUrl(source)` | none, builds a URL | | `relay-body` URL | |
| `onWorkspaceEvent(listener)` | event `workspace-event` | | unlisten function | |
| `onMenu(listener)` | event `menu` | | unlisten function | |

Notes per command:

- **openWorkspace** scans the folder (`relay_core::workspace::scan`), counts requests per file, lists environment names from every env file found (names starting with `$` are not environments), marks `production` with the default pattern `prod|production|live`, lists private env files no `.gitignore` covers, and starts the watcher. Opening another root starts a fresh session and history; reopening the same root keeps them.
- **saveFile** writes through a temporary file and a rename (`relay_core::paths::replace_file`) unless the file on disk no longer has `baseHash`; then it returns `{ saved: false, conflict: true, diskText, diskHash }` and leaves the disk alone. A symlink's target is written. A missing file is created.
- **send** plans the request at `index` from the unsaved `text`, not from disk. Before anything is sent it refuses with:
  - `usage.production_confirmation_required` and `writingMethods` when the environment is production, the request writes (`POST`, `PUT`, `PATCH`, `DELETE`) and `confirmedProduction` is false;
  - `resolve.missing_variable` and `missingVariables` when variables cannot be resolved with the environment and the window's globals (skipped while a run holds the session; the request then reports the error itself);
  - every usage error of planning: `usage.unknown_environment`, `usage.unknown_request`, `usage.invalid_env_file`, `usage.env_file_outside_workspace`, `transport.setup`.
- **run** expands folders like `relay run` and refuses with the production guard and planning errors, plus `usage.no_requests` and `usage.unreadable_file`. Missing variables are not checked up front, because an earlier request of the run may set them; they end up in that request's result.
- **cancel** stops the run at once: the request in flight is dropped and `runFinished` reports `cancelled: true` with the results so far.

### Workspace trust

Trust (M2-15) is not stored yet, so every workspace runs untrusted, as `relay run` without flags: `{{$env.NAME}}` fails with `resolve.env_not_allowed`, and `<`, `> file.js`, `>>` paths outside the workspace root fail with `resolve.path_outside_workspace`. Both arrive as the `error` of the request's result (in `requestFinished`), not as a `StartError`.

## Run events

`send` and `run` resolve with the run id; events then arrive on the channel, possibly before the promise resolves. Order, the same as `relay_core::runner::RunEvent` (asserted in `crates/relay-core/tests/runner_events.rs` and, for the mock, in `app/src/lib/ipc/mock.test.ts`):

```
runStarted (requests in run order)
  per request:
    requestStarted
    responseReceived      only when a response arrived
    checkResult           one per check
    globalSet             one per global name (never the value)
    requestFinished       the result as in the JSON report
runFinished               always last; summary is the JSON report
```

A transport error gives `requestStarted`, `requestFinished`. A parse or resolve error gives the same pair, with nothing sent. Requests skipped because of cancel get no events. Response bodies are not part of the events; use `bodyUrl`.

## Response bodies: `relay-body`

`bodyUrl` returns a URL of the custom scheme `relay-body`, built by Tauri's `convertFileSrc`:

| Platform | URL |
|---|---|
| macOS, Linux | `relay-body://localhost/<path>` |
| Windows | `http://relay-body.localhost/<path>` |

`<path>` is one percent-encoded segment (slashes become `%2F`):

- `run/<runId>/<requestId>`: a body from a run of this window, e.g. `relay-body://localhost/run%2Frun-3%2Fapi%2Fbooks.http%23login`
- `history/<entryId>/<historyKey>`: a stored history body

The id that may contain `/` or `#` comes last. Run bodies are kept in memory, at most 200 bodies and 128 MiB, oldest dropped first, and cleared when the workspace changes; history keeps older ones on disk (1 MiB per body, `bodyTruncated` marks a cut). Bodies are masked like the events. Responses carry the original `Content-Type`, `X-Content-Type-Options: nosniff`, `Content-Security-Policy: sandbox; default-src 'none'` and `Access-Control-Allow-Origin: *`; an unknown body is a `404`.

The view fetches bodies with `fetch(bodyUrl)`. The app CSP (`app/src-tauri/tauri.conf.json`) allows `relay-body:` and `http://relay-body.localhost` in `connect-src`, `img-src` and `media-src`. The HTML preview uses an `<iframe srcdoc sandbox="">`, which needs no scheme in `frame-src`; it inherits the app CSP, so it loads no scripts and nothing from the network.

The mock returns `data:` URLs instead.

## Session: globals and cookies

Globals (`client.global`), global headers, the cookie jar and OAuth tokens persist across every Send and run of a window, as in the IDE, until the window closes or another workspace is opened. The core keeps them in `relay_core::runner::RunSession`; the app holds one per workspace and passes it to `Runner::execute_in`. `relay run` and `relay send` still start each run in a fresh session. Runs in one window take the session in turn.

## History

History lives under the app data folder, `history/<first 16 hex digits of SHA-256 of the workspace root>/`, one folder per request key as described in `relay_core::history`. Every sent request of a Send or a run is stored, except requests marked `# @no-log` (`Plan::no_log_ids`, `Recorder::skipping`). Requests that were not sent (parse or resolve errors) are not stored.

## Workspace events

The watcher (`relay_core::workspace::watch`) emits `workspace-event` to the main window: `created`, `changed`, `removed`, `renamed` (`from`, `to`), `envChanged` and `rescan`, with absolute paths. On `changed` the view calls `externalChange` for an open file: `reloadSilently` replaces a clean buffer, `conflict` shows the toast. The app's own save also produces `changed`; `externalChange` then answers `unchanged`.

## Mock

`MockIpc` implements the same contract with a synthetic workspace at `/mock/bookshelf` (`auth.http`, `catalog.http`, `shelves/shelves.http`) and the environments `local`, `staging` and `production`. It follows the same rules: event order, the production guard, missing variables before sending, globals that persist across sends, `@no-log`, history oldest first, save conflicts. Scenarios: `List books` (200 JSON, passing check), `Cover image` (PNG), `Missing book` (404, failing check), `Unreachable mirror` (`transport.refused`), `Create a shelf` in `production` (guard), `Log in as a reader` in `production` (missing `password`), `Current account` (needs the global `token`, `# @no-log`). `new MockIpc({ stepDelayMs: 0 })` runs without delays in tests; `simulateExternalWrite(path, text)` emits a workspace event. Its outline parser is a small stand-in, not the core parser.
