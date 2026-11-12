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
| `outline(path, text)` | `outline` | `path`, `text` | `FileOutline` with `diagnostics` (severity `error`, `warning` or `hint`; dialect hints carry `dialect.*` kinds; a hint on the span of a parse diagnostic is appended to that diagnostic's `message` on a new line instead of being listed) and `dialect` (`jetBrains`, `restClient`, `httpYac` or `mixed`) | none |
| `externalChange(baseHash, dirty, path)` | `external_change` | `baseHash`, `dirty`, `path` | `unchanged`, `reloadSilently` or `conflict` | `usage.no_workspace`, `resolve.path_outside_workspace`, `usage.unreadable_file` |
| `send(request, onEvent)` | `send` | `request: SendRequest`, `onEvent: Channel` | `StartResult` | `usage.no_workspace` |
| `run(request, onEvent)` | `run_paths` | `request: RunPaths`, `onEvent: Channel` | `StartResult` | `usage.no_workspace` |
| `cancel(runId)` | `cancel_run` | `runId` | nothing | none |
| `runCommand(request)` | `run_command` | `request: RunPaths` | the `relay run` command line | `usage.no_workspace`, `usage.unreadable_file` |
| `exportJunit(runId)` | `export_junit` | `runId` | chosen path or `null` when cancelled | `usage.unknown_run`, `usage.unwritable_file` |
| `history(key)` | `history` | `key` (a result id, `<file>#<key>`) | `History` | `usage.no_workspace`, `history.unreadable` |
| `bodyUrl(source)` | none, builds a URL | | `relay-body` URL | |
| `onWorkspaceEvent(listener)` | event `workspace-event` | | unlisten function | |
| `onMenu(listener)` | event `menu` | | unlisten function | |
| `explainVariable(query)` | `explain_variable` | `query: VariableQuery` (`path`, `text`, `offset`, `environment`) | `VariableInfo` or `null` | `usage.no_workspace`, `resolve.path_outside_workspace`, `usage.unreadable_file`, `usage.unknown_environment`, `usage.invalid_env_file`, `usage.env_file_outside_workspace` |
| `listVariables(query)` | `list_variables` | `query: VariableListQuery` (`path` or `null`, `environment`) | `VariableInfo[]` | `usage.no_workspace`, `resolve.path_outside_workspace`, `usage.unreadable_file`, `usage.unknown_environment`, `usage.invalid_env_file`, `usage.env_file_outside_workspace` |
| `trustNeeds()` | `trust_needs` | none | `TrustNeeds` | `usage.no_workspace` |
| `setTrust(trusted)` | `set_trust` | `trusted` | nothing | `usage.no_workspace`, `usage.unwritable_file` |
| `workspaceSettings()` | `workspace_settings` | none | `WorkspaceSettings` | `usage.no_workspace` |
| `saveWorkspaceSettings(settings)` | `save_workspace_settings` | `settings: WorkspaceSettings` | nothing | `usage.no_workspace`, `usage.invalid_production_pattern`, `usage.unwritable_file` |
| `clearHistory()` | `clear_history` | none | nothing | `usage.no_workspace`, `history.unwritable` |
| `appSettings()` | `app_settings` | none | `AppSettings` | none |
| `saveAppSettings(settings)` | `save_app_settings` | `settings: AppSettings` | nothing | `usage.unwritable_file`, `app.menu` |
| `networkSettings()` | `network_settings` | none | `NetworkSettings` | none |
| `saveNetworkSettings(settings)` | `save_network_settings` | `settings: NetworkSettings` | nothing | `usage.invalid_connect_timeout`, `usage.invalid_read_timeout`, `usage.invalid_max_redirects`, `usage.invalid_proxy`, `usage.unwritable_file` |
| `appInfo()` | `app_info` | none | `AppInfo` | none |
| `openLink(link)` | `open_link` | `link: ExternalLink` | nothing | `app.open_link` |
| `updateStatus()` | `update_status` | none | `UpdateStatus` | none |
| `checkForUpdates(manual)` | `check_for_updates` | `manual` | `UpdateCheck` | `app.update_check`, `usage.unwritable_file` |
| `setRecentFolders(folders)` | `set_recent_folders` | `folders: RecentFolder[]` | nothing | `app.menu` |
| `importCurl(command)` | `import_curl` | `command` | `CurlImport` | none |
| `insertSchemaCheck(request)` | `insert_schema_check` | `request: SchemaCheckRequest` (`path`, `text`, `index`, `method`, `operationPath`, `status`) | `SchemaCheckEdit` (`text`) | `usage.no_workspace`, `spec.none`, `spec.unknown_operation`, `spec.undocumented_status`, `spec.handler_file`, `usage.unknown_request` |
| `createFile(relativePath)` | `create_file` | `relativePath` | `HttpFile` | `usage.no_workspace`, `usage.invalid_file_name`, `resolve.path_outside_workspace`, `usage.file_exists`, `usage.unwritable_file` |
| `savePrivateVariable(variable)` | `save_private_variable` | `variable: PrivateVariable` (`path`, `environment`, `name`, `value`) | `{ file }`, relative to the workspace | `usage.no_workspace`, `resolve.path_outside_workspace`, `usage.unreadable_file`, `usage.invalid_variable_name`, `usage.invalid_env_file`, `usage.unwritable_file` |
| `exampleWorkspace()` | `example_workspace` | none | absolute path of the example folder | `usage.example_unavailable`, `usage.unwritable_file` |
| `saveBody(source, suggestedName)` | `save_body` | `source: BodySource`, `suggestedName` | chosen path or `null` when cancelled | `usage.unknown_body`, `usage.unwritable_file` |
| `onOpenRequest(listener)` | event `open-request` | | unlisten function | |
| `cliStatus()` | `cli_status` | none | `CliStatus` | none |
| `installCli()` | `install_cli` | none | `CliStatus` after the install | `cli.not_bundled`, `cli.move_app`, `cli.homebrew`, `cli.conflict`, `cli.cancelled`, `cli.install_failed` |
| `uninstallCli()` | `uninstall_cli` | none | `CliStatus` after the removal | `cli.not_ours`, `cli.cancelled`, `cli.install_failed` |
| `localIjhttp()` | `local_ijhttp` | none | `IjhttpInfo` or `null` when none is found | none |

Notes per command:

- **openWorkspace** scans the folder (`relay_core::workspace::scan`), counts requests per file, lists environment names from every env file found (names starting with `$` are not environments), marks `production` with the workspace's production pattern (default `prod|production|live`), lists private env files no `.gitignore` covers, and starts the watcher. Opening another root starts a fresh session and history; reopening the same root keeps them.
- **saveFile** writes through a temporary file and a rename (`relay_core::paths::replace_file`) unless the file on disk no longer has `baseHash`; then it returns `{ saved: false, conflict: true, diskText, diskHash }` and leaves the disk alone. A symlink's target is written. A missing file is created.
- **send** plans the request at `index` from the unsaved `text`, not from disk. Before anything is sent it refuses with:
  - `usage.production_confirmation_required` and `writingMethods` when the environment matches the workspace's production pattern, the request writes (`POST`, `PUT`, `PATCH`, `DELETE`) and `confirmedProduction` is false;
  - `resolve.missing_variable` and `missingVariables` when variables cannot be resolved with the environment and the window's globals (skipped while a run holds the session; the request then reports the error itself);
  - every usage error of planning: `usage.unknown_environment`, `usage.unknown_request`, `usage.invalid_env_file`, `usage.env_file_outside_workspace`, `transport.setup`.
- **run** expands folders like `relay run` and refuses with the production guard and planning errors, plus `usage.no_requests` and `usage.unreadable_file`. Missing variables are not checked up front, because an earlier request of the run may set them; they end up in that request's result.
  - `requests` (optional) restricts the run to these result ids (`file#key`, as in `RequestResult.id`, parse errors as `file#line:N`), for "re-run failed". They run in plan order, not in the order given, and `runStarted` lists only them. An id the expanded paths do not contain refuses the run with `usage.unknown_request`, naming the unknown ids; an empty list with `usage.no_requests`. The production guard counts only the requests that run.
  - `bail` (optional, default `false`) stops after the first request that does not pass, as `relay run --bail`; the rest get no events and are not in the results.
  - The summary of every finished run (not of a send) is kept for `exportJunit`, the last 20 runs of the window, oldest dropped first.
- **cancel** stops the run at once: the request in flight is dropped and `runFinished` carries the results so far with `run.exitCode: 130` and `run.status: failed`.
- **runCommand** returns the `relay run` command line equivalent to `run(request)`, to be run from the workspace root: the paths relative to the root (`.` for the root itself, `/`-separated; a path outside the root stays absolute), then `--env <name>` when an environment is set, `--bail` when set, `--yes` only when `confirmedProduction` is true. In a trusted workspace it adds the trust flags the run gets implicitly, but only those the expanded files need (`relay_core::runner::trust_needs`, the logic of `trustNeeds`): `--allow-env NAME,…` with the sorted `$env.NAME` names they use, and `--allow-outside-workspace` when they reference files outside their trust root. An untrusted workspace gets no trust flags, as its run gets no trust. Every word is quoted for a POSIX shell: words of letters, digits and `-_./,:=@%+` stay bare, anything else is put in single quotes with `'` written as `'\''`. `requests` has no CLI equivalent and is ignored: the command covers the full paths. A path that cannot be read while the trust flags are computed is `usage.unreadable_file`.
- **exportJunit** writes the JUnit XML of a finished run kept by `run` (`relay_core::report::to_junit`, the same XML `relay run --report junit` writes, masked the same way) to a path picked in the native save dialog, suggested name `report.xml`. A run id that is unknown, still running, from a send, or no longer kept is `usage.unknown_run`.
- **explainVariable** parses the unsaved `text` as the content of `path` (a file inside the open folder) and explains the `{{…}}` whose span contains the byte `offset` (from the first `{` to right after the last `}`), or returns `null`. It uses the resolver's own lookup (`relay_core::runner::explain_variable`, `relay_core::resolve::explain`): env files found from `path` as a send finds them, the selected `environment`, the window's globals and the workspace's trust. Precedence, highest first: `inline` (`@name = value`), `global`, `privateEnv`, `publicEnv`; the first source that defines the top-level name wins, `overrides` lists the other sources that define it. Names the pre-request handlers of the request around `offset` set with a literal name are read from the handlers' text without running them (`relay_core::script::assigned_names`, `Explanation::with_handler_names`; handler files that cannot be read are skipped) and have `source.kind: preRequest`: a `request.variables.set` name ranks above `inline`, a `client.global.set` name right below it. When `preRequest` wins, `value` is `null`, since the handler decides it while sending. Computed names (`request.variables.set(name, …)`) are not recognised. `value` is `***` with `masked: true` for private env values and `$env.*`; a global or inline value equal to or containing a private value is masked too. `value` is `null` when nothing defines the name (`source: null`), when a pre-request handler sets it (`source.kind: preRequest`), for dynamic variables and `$auth.*` tokens (`source.kind: dynamic`), for an unset `$env.NAME`, and for `$env.NAME` in an untrusted workspace (`blockedByTrust: true`, `source.kind: processEnv`). `file` is relative to the workspace root; `line` is set for `inline` only. While a run holds the session, globals are left out rather than waiting for it.
- **listVariables** lists every top-level name of the selected `environment` from the public and private env file, sorted, for the command palette. Each entry is what `explainVariable` would return for `{{name}}` in an empty file at `path` (`relay_core::runner::list_variables`): env files found from the folder of `path`, or of the workspace root when `path` is `null`, the window's globals, private values masked as `***`. Without an environment the list is empty.
- **importCurl** converts with `relay_core::curl` like `relay import curl`: `{ ok: true, text }` with a `### Imported from curl` block, or `{ ok: false, message }` when the text is not a curl command. Flags without a `.http` equivalent are skipped silently (the CLI prints them as notes).
- **insertSchemaCheck** (concept §7.4 "Generate") finds the operation `method` + `operationPath` (from `result.schema.matchedOperation`) in the workspace's spec, builds a `client.test` for the documented response of `status` that checks the status and the required keys of the JSON body (`relay_core::spec::client_test_script`), and inserts it into the request at `index` of the unsaved `text` (`insert_response_check`): before the `%}` of its inline response handler, or as a new `> {% %}` block after the body. It returns the whole new text; the view applies it as an edit of the buffer, so it is undoable and unsaved. A request whose handler is a file is `spec.handler_file`. Nothing but portable JavaScript is written.
- **createFile** creates an empty `.http` or `.rest` file below the open folder, with missing folders. `relativePath` must not be absolute or contain `..`, and the nearest existing folder must resolve inside the root (no symlinked folder leading out); an existing file is never overwritten. The watcher then reports `created`.
- **send** takes optional `onceValues` (name to value) from the missing-variable prompt. They win over every other source, in-place variables included, count as defined for the `resolve.missing_variable` refusal, are masked like private env values in every event, result and history entry, and are never written anywhere.
- **savePrivateVariable** writes `name: value` into `environment` of the private env file a send of `path` reads (`relay_core::env::private_env_target`): the private file the env lookup finds for `path`, else `http-client.private.env.json` next to the nearest public env file, else one at the workspace root. `path` must be inside the open folder, and so must the target file and its folder; anything else is `resolve.path_outside_workspace`. Other environments and keys keep their order and values; a missing environment is added. The file is written as 2-space JSON with a trailing newline through a temporary file and a rename. An empty name or one containing `{` or `}` is `usage.invalid_variable_name`; a file that is not a JSON object, or an environment that is not an object, is `usage.invalid_env_file` and is left alone. The value never appears in an error or a log. The watcher then emits `envChanged`.
- **exampleWorkspace** copies the bundled example (`app/src-tauri/resources/example`, synthetic requests against `https://httpbin.org` with a `demo` environment, no private env file) to `<app data>/example` the first time and returns that path; later calls return the existing folder unchanged, so the user's edits survive. The view then opens it with `openWorkspace`.
- **saveBody** looks up the body as `relay-body` serves it (masked like the events) for `{ runId, requestId }` or `{ historyKey, entryId }`, shows the native save dialog with `suggestedName` and writes the bytes to the chosen path, which may be anywhere. A body no longer kept is `usage.unknown_body`.
- **onOpenRequest** receives the absolute path from `relay open <path>` and `relay://open?path=…`, emitted by the launch handoff (`src-tauri/src/launch.rs`).

### Command line tool

The bundle carries the CLI as `Contents/MacOS/relay-cli` (`bundle.externalBin`, built by `scripts/bundle-cli.sh` as the `beforeBundleCommand`); plain cargo builds get an empty stub from `build.rs`, which counts as not bundled (`bundled: false`). Logic in `src-tauri/src/cli_install.rs`, commands in `src-tauri/src/commands/terminal.rs`.

- **cliStatus** looks for `relay` in `/opt/homebrew/bin`, `/usr/local/bin`, `~/.cargo/bin` and `~/.local/bin` (a GUI app does not get the login shell's `PATH`). `state` is `installed` (resolves to this bundle's CLI), `homebrew` (resolves into a Homebrew `Cellar`), `stale` (a link to `…/*.app/Contents/MacOS/relay-cli` of another copy, for example after the app was moved), `other` or `notInstalled`, picked in that order of precedence: `installed`, `homebrew`, `stale`, `other`. `path` is the `relay` the state is about, `linkPath` is always `/usr/local/bin/relay`.
- **installCli** links `/usr/local/bin/relay` to the bundled CLI. It refuses when Homebrew provides `relay` (`cli.homebrew`, D14), when a `relay` the app did not link sits at the link path (`cli.conflict`), and when the app runs translocated or from a disk image (`cli.move_app`). Its own and stale links are replaced through a temporary link and a rename. When the folder is not writable it runs `/bin/mkdir -p … && /bin/ln -sfn … …` once through `osascript … with administrator privileges`, the command passed as an argument with every path shell-quoted; a dismissed prompt is `cli.cancelled`.
- **uninstallCli** removes the link only when it resolves to this bundle's CLI (`cli.not_ours` otherwise); with administrator rights the shell command checks `readlink` again before `rm`.
- **localIjhttp** looks for `ijhttp` in `/opt/homebrew/bin`, `/usr/local/bin`, `~/.local/bin` and `~/bin` and runs `ijhttp --version` off the main thread with a fixed `PATH` and a 10 s timeout. `version` is `2025.2 (252.23892.409)` style, `null` when the call failed. The view calls it only when Settings › Terminal opens, once per window.

### Workspace trust and settings

A workspace is untrusted until `setTrust(true)`, as `relay run` without flags: `{{$env.NAME}}` fails with `resolve.env_not_allowed`, and `<`, `> file.js`, `>>` paths outside the file's trust root fail with `resolve.path_outside_workspace`. Both arrive as the `error` of the request's result (in `requestFinished`), not as a `StartError`. A trusted workspace runs Send and run with `allow_env = All` and `allow_outside_workspace = true` (`--allow-env` for every name plus `--allow-outside-workspace`).

`trustNeeds` lists what trust would unlock: the sorted `$env.NAME` names used in any `.http` file of the scan, and the body files, handler files and `>>` targets that the run's own checks would refuse (`relay_core::runner::trust_needs`), as written in the file. Paths with variables in a body file reference and `>>` paths whose variables need an environment are not listed; sending reports them.

The production pattern (`productionPattern`, words separated by `|`, default `prod|production|live`) marks `production` in `openWorkspace` and drives the Send and run guard. `saveWorkspaceSettings` validates it with `ProductionPattern::parse`; an empty pattern or an empty word is `usage.invalid_production_pattern`. A changed pattern applies to the next send; the view reopens the workspace to refresh the `production` flags.

Trust and settings are stored per workspace in the app data folder, never in the repository: `workspaces/<first 16 hex digits of SHA-256 of the workspace root>.json` (the same key as the history folder), written through a temporary file and a rename. Content: `{ "trusted": true, "productionPattern": "prod|live" }`; `productionPattern` is `null` for the default. A missing or unreadable file means untrusted with default settings.

### App settings, About and the native menu

The interface language (`AppSettings.language`: `system`, `en` or `de`) has two copies. The native menu is built in Rust before the webview loads, so `saveAppSettings` writes `<app data>/app.json` (`{ "language": "de", "checkForUpdates": false }`, same write path as the workspace files; missing or unreadable means `system`) and rebuilds the menu with that catalog. The webview needs the locale before its first render and keeps its own copy in `localStorage` (`relay.language`); after `saveAppSettings` it reloads itself, and the folder that was open comes back (`sessionStorage`), the tabs do not. At start the view compares both copies and pushes its own when `app.json` differs. Theme, font, text size and the launch behaviour are webview-only and live in `localStorage` like the recent folders.

`appInfo` returns the package version, a build string (`debug` or `release`, OS and architecture), the conformance baseline (the `ijhttp` version of `conformance/README.md`, asserted by a test) and the project links. `openLink` takes one of `repository`, `docs`, `changelog`, `issues`, `license`, or `{ release: "<version>" }`, never a URL, and hands the fixed GitHub address to the platform opener (`open`, `xdg-open`, `explorer`); anything else does not deserialize. A release opens `https://github.com/konradmichalik/relay/releases/tag/app-v<version>`; the version must parse as semver (anything else does not deserialize), and one with a pre-release or build part is refused with `app.open_link`, since the update check never reports one.

The update check (concept §6.7, §6.9) is off until `AppSettings.checkForUpdates` is `true`. `checkForUpdates(manual)` returns `{ checked: false }` with the stored status, and sends nothing, when the setting is off or, for `manual: false`, when the last attempt is less than 24 hours old (a clock that moved back counts as due). Otherwise it sends one `GET https://api.github.com/repos/konradmichalik/relay/releases?per_page=50` through relay-core's `HttpEngine` (platform TLS, environment proxy, no cookie jar) with only `User-Agent: relay/<version>` and `Accept: application/vnd.github+json`, 4 s connect and read timeouts and 8 s in total. Of the answer it reads `tag_name`, `draft` and `prerelease`: only non-draft, non-prerelease tags `app-v<semver>` without a pre-release part count, the highest wins, everything else (CLI tags `cli/v*`, tags that do not parse) is skipped. `UpdateStatus` is `{ kind: "off" }`, `{ kind: "notChecked" }`, `{ kind: "upToDate", checkedAt }` or `{ kind: "available", version, checkedAt }` (`checkedAt` in milliseconds since the epoch), compared with the running version when it is read. Every attempt is stored in `app.json` as `updateCheck` (`attemptedAt`, `succeededAt`, `latestVersion`); a failure updates only `attemptedAt`, so the daily limit holds and the last answer stays. `appSettings` returns `updateCheck` as well; `saveAppSettings` ignores it and keeps the stored one. The view calls `checkForUpdates(false)` after launch and ignores its errors; a newer version found by that call shows a toast whose action is `openLink({ release: version })`, and Settings › General offers the same "Open release page"; never a URL from the answer. Settings › General calls `updateStatus` when it opens and `checkForUpdates(true)` for Check now, which shows the error message. The mock answers with a fixed `0.2.0` and never uses the network.

Settings › Network is stored in `app.json` as `network`: `{ "connectTimeoutMs": 60000, "readTimeoutMs": 60000, "maxRedirects": 10, "proxy": "environment", "proxyUrl": "", "noProxy": "" }`, the defaults when the key or a field is missing. `proxy` is `environment` (the `*_PROXY` variables the app process was started with, as before), `none` or `manual` (`proxyUrl` for http and https targets, hosts in `noProxy` reached directly, same rules as `NO_PROXY`). `saveNetworkSettings` refuses timeouts outside 1 ms to 24 hours, more than 100 redirects, and for `manual` a URL relay cannot use or one with `user:password@` (`usage.invalid_proxy`), so `app.json` never holds proxy credentials; `saveAppSettings` keeps the stored `network`. `send` and `runPaths` read the stored settings on every call and pass them as `RunOptions.request_defaults`; `# @timeout`, `# @connection-timeout` and `# @no-redirect` of a request still win. A stored manual URL that no longer parses (edited by hand) refuses the start with `usage.invalid_proxy`. `runCommand` appends `--connect-timeout`, `--socket-timeout`, `--max-redirects`, `--proxy` and `--no-proxy` (`*` for `none`) for every value that differs from the default. The update check and remote spec downloads keep their own timeouts and the environment proxy. The mock checks the same rules without a network.

`setRecentFolders` fills File › Open Recent (at most 10, newest first) and rebuilds the menu. The view calls it at start and whenever its recent list changes. Choosing an entry does not go through `menu`: Rust emits `open-request` with the folder's root, so it opens exactly like `relay open <folder>`. The custom menu ids and their handlers are listed in `app/src/lib/commands.ts`; `app.about` opens Settings › About.

`clearHistory` removes the whole history folder of the open workspace (`HistoryStore::clear_all`); the next send creates it again.

### API specs (M5)

Types in [`app/src/lib/ipc/spec-contract.ts`](../app/src/lib/ipc/spec-contract.ts) (re-exported by `contract.ts`; `Ipc` extends `SpecIpc`), commands in `src-tauri/src/commands/spec.rs`, logic in `src-tauri/src/spec_state.rs`.

| `Ipc` method | Tauri command | Arguments | Result | Rejects with |
|---|---|---|---|---|
| `specs()` | `specs` | none | `SpecOverview` | `usage.no_workspace` |
| `matchRequests(query)` | `match_requests` | `query: SpecMatchQuery` (`path`, `text`, `environment`) | `RequestSpecMatch[]` | `usage.no_workspace`, `resolve.path_outside_workspace`, `usage.unreadable_file`, `usage.unknown_environment`, `usage.invalid_env_file`, `usage.env_file_outside_workspace` |
| `chooseOperation(choice)` | `choose_operation` | `choice: OperationChoice` | nothing | `usage.no_workspace`, `resolve.path_outside_workspace`, `usage.unwritable_file` |
| `operationDocs(operation)` | `operation_docs` | `operation: OperationRef` | `OperationDocs` or `null` | `usage.no_workspace` |
| `addRemoteSpec(url)` | `add_remote_spec` | `url` | `SpecSummary` | `usage.no_workspace`, `spec.invalid_url`, `spec.fetch_failed`, a `spec.*` load error, `usage.unwritable_file` |
| `reloadRemoteSpec(url)` | `reload_remote_spec` | `url` | `SpecSummary` | as `addRemoteSpec` |
| `removeRemoteSpec(url)` | `remove_remote_spec` | `url` | nothing | `usage.no_workspace`, `usage.unwritable_file` |
| `askServer(query)` | `ask_server` | `query: AskServerQuery` (`path`, `text`, `environment`) | `AskServerResult` | `usage.no_workspace`, `spec.no_host`, `resolve.path_outside_workspace`, the env errors of `matchRequests`, `usage.unwritable_file` |
| `specCoverage(query)` | `spec_coverage` | `query: SpecCoverageQuery` (`environment`) | `SpecCoverage` (`covered`, `total`, `uncovered: SpecEndpoint[]`) | `usage.no_workspace` |
| `onSpecEvent(listener)` | event `spec-event` | | unlisten function | |

- **Loading.** The first `openWorkspace` of a folder starts a background thread. It lists spec files with `relay_core::spec::detect` and loads each with `load_file`; `$ref` files may leave the workspace only when the workspace is trusted, so `setTrust` reads the specs again. Remote specs are loaded from their cached copy with `load_bytes`, the URL as label. While the thread runs, `specs()` answers with the previous state and `indexing: true`. When the result is stored, `spec-event` (`{ "type": "specsChanged" }`) goes to the main window. A newer load drops the result of an older one. A spec that cannot be used has `state: invalid`; its only problem is the error, with `file` relative to the workspace (or the URL) and a 1-based `line` and `column` where known. Spec features skip it and nothing else changes; the view names it in the status bar. Ready specs list their warnings as problems. Ids: the relative path, `/`-separated, for files; the URL for remote specs.
- **Watching.** The watcher reports changed `.json`, `.yaml` and `.yml` files (`WatchEvent::DocumentChanged`) to the app, never to the view. The specs are read again when the file is a document of a loaded spec (the spec file or a file its `$ref`s loaded), or when its first 64 KiB carry an `openapi` or `swagger` root key. Referenced files outside the workspace are not watched.
- **matchRequests** resolves the URL of every request of the unsaved `text` with the environment, env files, trust and the window's globals (left out while a run holds the session), as a send would, without sending (`relay_core::runner::request_targets`). References that do not resolve stay as `{{name}}` and match a path parameter. The URLs never leave the backend. Each URL is matched against every ready spec (`Spec::match_request`):
  - Candidates in one spec: `matched` (`chosen: false`, `candidates: []`) or `ambiguous`.
  - Candidates in several specs: `ambiguous` with all of them.
  - None: `notInSpec`, with the methods the specs document for that path.
  - A choice remembered for `<relative file>#<key>` that is among the candidates turns `ambiguous` into `matched` with `chosen: true` and the candidates.
  - Without any ready spec the result is `[]`.
- **specCoverage** counts which operations the saved `.http` and `.rest` files of the workspace reach (concept §7.4 "Generate", "9 of 24 endpoints have requests"): every file of the scan is read from disk (unsaved buffers do not count), its requests resolved with the environment, env files, trust and the window's globals like `matchRequests` (`relay_core::spec::coverage_requests`; a file whose env files lack the environment, or are broken, counts with its written URLs), and matched against every ready spec with `relay_core::spec::coverage`, the logic of `relay spec coverage`. An ambiguous request counts for each candidate; remembered choices do not narrow it. `covered` and `total` are summed over the ready specs, `uncovered` lists the operations no request reaches in spec order. Without a ready spec the result is `{ covered: 0, total: 0, uncovered: [] }`. The sidebar asks again when the specs, the environment, the file list or a saved buffer change.
- **chooseOperation** stores `operation` for `<relative file>#<key>`; `null` removes it.
- **operationDocs** finds the operation by spec id, method (case-insensitive) and path template. Schemas are made self-contained with `Spec::bundle_schema`: `$ref`s point to `#/$defs/<name>`, and `schemaName` names the component a `$ref` schema points to. `location` is the method key of the operation in its file, relative to the workspace (or the URL), with a 1-based line. The view shows it as `file:line`; the editor opens `.http` files only.
- **Remote specs** are fetched only by `addRemoteSpec`, `reloadRemoteSpec` and `askServer`, all user actions in Settings › Workspace, through relay-core's `HttpEngine`: platform TLS, the environment proxy, no cookie jar. The request is a `GET` with `User-Agent: relay/<version>` and `Accept: application/json, application/yaml;q=0.9, */*;q=0.8`, with 10 s connect and read timeouts, 20 s in total, and 20 MiB at most. Only `http` and `https` URLs with a host are accepted (`spec.invalid_url`). An answer outside 2xx or a transport error is `spec.fetch_failed`. A body that is not a usable spec is refused with its `spec.*` code and nothing is stored. On success the body goes to `<app data>/specs/<root key>/<first 16 hex digits of SHA-256 of the URL>` through a temporary file and a rename. The URL and `loadedAt` (milliseconds since the epoch) go into the workspace file, and the specs are read again. A failed reload leaves the cached copy and its date, so the spec keeps working "as of" that date. `removeRemoteSpec` drops the entry and the cached copy.
- **askServer** takes the origin (`scheme://host[:port]`) of the first request of `text` whose resolved URL is absolute, or has no scheme and gets `http://` like a send. A URL that starts with `/` or still holds a variable in its host does not count; with none left, `spec.no_host`. It tries `/openapi.json`, `/v3/api-docs`, `/swagger.json` and `/api-docs` in this order. The first 2xx answer that loads as a spec is stored as a remote spec under that URL. The result lists `tried`; `found` and `spec` are `null` when no path answered with a spec.
- **Storage:** the workspace file `workspaces/<root key>.json` gains `"remoteSpecs": [{ "url": "…", "loadedAt": 1700000000000 }]` and `"operationChoices": { "api/books.http#login": { "specId": "openapi.yaml", "method": "POST", "path": "/auth/login" } }`. Both are left out when empty, and `saveWorkspaceSettings` and `setTrust` keep them.

## Run events

`send` and `run` resolve with the run id; events then arrive on the channel, possibly before the promise resolves. Order, the same as `relay_core::runner::RunEvent` (asserted in `crates/relay-core/tests/runner_events.rs` and `runner_states.rs` and, for the mock, in `app/src/lib/ipc/mock.test.ts`):

```
runStarted (requests in run order)
  per request:
    requestStarted
    requestPhase          one per phase entered on the wire, again for every redirect hop
    responseReceived      only when a response arrived
    checkResult           one per check
    globalSet             one per global name (never the value)
    requestFinished       the result as in the JSON report
runFinished               always last; summary is the JSON report
```

`runStarted.requests` and `requestStarted.request` are `PlannedRequest`s: `id`, `file`, `line`, `name` and `method` (upper case as written, `GET` for a URL-only request, `null` for a parse error), so the runner names a row's method before any outline is loaded.

`requestPhase` carries `id` and `phase`: `dns`, `connect`, `tls` (https only), `first_byte` (request sent, waiting for the answer) or `download` (`relay_core::engine::Phase`). A transport error gives `requestStarted`, the phases reached, `requestFinished`; the result's `error.phase` names the phase it failed in (`transport.*` only, e.g. what hung on a timeout). A `script.*` error from a handler file (`> handler.js`) has `error.location: { file, line }`, the file relative to the workspace and the line in it (`null` when unknown); inline handlers have no `location`.

`responseReceived.response.redirects` lists the redirects followed before the response, in order, each `{ status, url, location }`: `url` answered with `status`, `location` is the absolute URL it pointed to (the next hop's `url`; the last one's is the final URL). Both are masked like `request.url`. It is empty when there were none and with `# @no-redirect`. History entries carry the same `redirects` and `error` (with `phase` and `location`); entries stored before them read as `redirects: []`.

`requestFinished.result.schema` is the spec check of the response (`docs/output-schema.md`), `null` when the workspace has no spec that loads. Send and run use the spec `commands::spec_check::loaded_spec` returns: for now the first spec below the workspace root that loads (`relay_core::spec::detect`), read on each start; files a symlink leads out of the root count only in a trusted workspace. The app never runs strict: a deviation is shown, it does not fail the request.

`requestFinished.result.logs` lists what the handlers wrote with `client.log` and `console.log`, each `{ handler, message }` with `handler` `preRequest` or `response`, in call order and masked like the rest of the result (`docs/output-schema.md`). It is also filled when a handler failed, and for a pre-request handler that stopped the request.

A parse or resolve error gives `requestStarted`, `requestFinished`, with nothing sent. Requests skipped because of cancel or `bail` get no events. Response bodies are not part of the events; use `bodyUrl`.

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

`MockIpc` implements the same contract with a synthetic workspace at `/mock/bookshelf` (`admin.http`, `auth.http`, `catalog.http`, `shelves/shelves.http`) and the environments `local`, `staging` and `production`. It follows the same rules: event order, the production guard, missing variables before sending, globals that persist across sends, `@no-log`, history oldest first, save conflicts. Scenarios: `List books` (200 JSON, passing check), `Cover image` (PNG), `Missing book` (404, failing check), `Unreachable mirror` (`transport.refused`), `Create a shelf` in `production` (guard), `Log in as a reader` in `production` (missing `password`), `Current account` (needs the global `token`, `# @no-log`). Wave 3: `admin.http` reads `{{$env.API_TOKEN}}` (blocked in explanations and failing with `resolve.env_not_allowed` until `setTrust(true)`) and a body file `../shared/body.json` outside the folder, both listed by `trustNeeds`; in `local` the private `host` overrides the public one (`explainVariable` shows `***` with the public source in `overrides`); the production pattern round-trips and drives `production` and the guard; `importCurl` handles `-X`, `-H`, `-d`/`--data*`/`--json` and the URL; `createFile` follows the app's path rules and emits `created`. M5: `MockSpecs` (`mock-spec.ts`, data in `mock-spec-data.ts`) serves an OpenAPI 3.1 spec `api/openapi.yaml` that documents most requests, a Swagger 2.0 spec `legacy/swagger.json` that overlaps it on `DELETE /loans/{…}` and `POST /session` (ambiguous in `imported/rest-client.http`), and `docs/broken.openapi.yaml`, invalid at line 12. Matching substitutes the mock environments and ranks templates like the core (literal before parameter); choices, remote specs and `askServer` live in memory, a URL containing `unreachable` fails with `spec.fetch_failed`, and the "server" answers `askServer` on `/v3/api-docs`. `List books` answers with a `BookList` body plus two keys the spec does not list (`isbn`, `nextCursor`). `new MockIpc({ stepDelayMs: 0 })` runs without delays in tests; `simulateExternalWrite(path, text)` emits a workspace event, `simulateOpenRequest(path)` calls the `onOpenRequest` listeners. Its outline parser is a small stand-in, not the core parser. The command line tool is a fake `/usr/local/bin/relay`: `new MockIpc({ cliState, cliBundled, ijhttp })` sets the initial state (default `notInstalled`, bundled, ijhttp `2025.2` at `/opt/homebrew/bin/ijhttp`); install and uninstall flip it with the backend's refusals. App settings live in memory, `appInfo` reports version `0.1.0`, build `browser mock` and baseline `2025.2`, `openLink` opens the GitHub page in a new browser tab, `setRecentFolders` only records the list in `recentMenu`, and `clearHistory` empties every stored entry. `runCommand` builds the command like `run_command.rs`: the same word order, `--yes`, the trust flags from `trustNeeds` of the expanded files, and the same POSIX quoting. `specCoverage` counts with the mock matching over the files in memory; every mock request reaches an operation, so only a remote spec (Settings › Workspace) adds an uncovered one (`GET /status`). An explanation names `preRequest` for literal `request.variables.set` and `client.global.set` names of the block's inline `< {% %}` handlers.
