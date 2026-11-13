# Command line interface `relay`

`relay` runs `.http` files in the JetBrains HTTP Client dialect without a GUI. Flags shared with `ijhttp` keep its names. This page describes the behaviour of the current build; `relay <command> --help` prints the same flag list.

## Commands

| Command | Purpose |
|---|---|
| [`relay run`](#relay-run) | Run files or folders, report the results |
| [`relay send`](#relay-send) | Send one request, print the response |
| [`relay check`](#relay-check) | Parse and resolve without sending (lint) |
| [`relay import curl`](#relay-import-curl) | Turn a curl command into a `.http` request |
| [`relay open`](#relay-open) | Open a folder or file in the desktop app |
| [`relay spec coverage`](#relay-spec-coverage) | List the operations of an OpenAPI spec with and without requests |
| [`relay completions`](#relay-completions) | Print a shell completion script |

`relay --version` prints `relay <version>`, `relay --help` the command list. `relay` without a command does nothing and exits `0`. An existing path in place of a command is short for `relay open <path>`; any other unknown command exits `64`.

`--color auto|always|never` is accepted by every command, see [Output](#output).

## Exit codes

| Code | Meaning | Error kinds |
|---|---|---|
| `0` | All requests sent, all checks passed | |
| `1` | At least one check failed, or a spec finding with `--spec-strict` | `script.*` (reported as a failed check) |
| `2` | Transport error in at least one request | `transport.*` |
| `3` | Parse or resolve error in at least one request | `parse.*`, `resolve.*` |
| `64` | Usage error, detected before any request is sent | `usage.*`, unknown flags |
| `130` | Interrupted with Ctrl+C | |

When a run ends with several kinds of failure, the most severe wins: `3` over `2` over `1`. `64` and `130` end a run on their own. Errors that end a command before or outside a report are printed on stderr, prefixed with `relay:`.

## `relay run`

```bash
relay run api/ --env staging --report junit
```

Runs `.http` and `.rest` files in the order given; folders are expanded to the files below them, sorted by path. Folders named `node_modules`, `vendor`, `target` and `var` are not searched. Requests run one after another; `client.global` values, global headers, OAuth tokens and cookies carry over across all files of one run.

Every file is read, parsed and given its environment before the first request is sent, so usage errors (unknown environment, unreadable file, broken env file) exit `64` with nothing sent. Paths that contain no request exit `64` with `usage.no_requests` and write no report.

| Flag | Behaviour |
|---|---|
| `<PATHS>...` | Files or folders, in this order |
| `-e`, `--env <ENV>` | Environment from the env files, see [Environments](#environments-and-env-files) |
| `-v`, `--env-file <FILE>` | Public env file instead of the lookup |
| `-p`, `--private-env-file <FILE>` | Private env file instead of the lookup |
| `-V`, `--env-variables name=value` | Variable, repeatable |
| `-P`, `--private-env-variables name=value` | Private variable, repeatable, masked in output |
| `-r`, `--report [junit\|json]` | Write `report.xml` (JUnit, the default) or `report.json` into the report folder. JUnit has a `Response` testcase per request, carrying the error when it was not sent, then one per check |
| `--report-dir <DIR>` | Report folder, default `reports` (relative to the current directory) |
| `--json` | Print the JSON report on stdout instead of the summary |
| `--allow-env [NAMES]` | Allow `{{$env.NAME}}`: all variables, or a comma-separated list |
| `--allow-outside-workspace` | Allow body, handler and `>>` files outside the workspace |
| `--yes` | Send writing requests to a production environment without asking |
| `--production-pattern <WORDS>` | Words that mark a production environment, default `prod\|production\|live` |
| `--show-secrets` | Print private values instead of `***` |
| `--bail` | Stop after the first request that does not pass |
| `--spec <FILE>` | Compare each response with this OpenAPI or Swagger file, see [Spec checks](#spec-checks) |
| `--spec-strict` | With `--spec`: schema deviations and undocumented status codes fail the request (exit `1`) |
| `-L`, `--log-level <LEVEL>` | Log each exchange and the handlers' `client.log` output above its result: `BASIC`, `HEADERS` or `VERBOSE` |
| `--connect-timeout <MS>`, `-t`, `--socket-timeout <MS>`, `--max-redirects <N>`, `--proxy <URL>`, `--no-proxy <HOSTS>` | Network settings for every request, see [Network](#network) |
| `--no-progress` | Accepted for `ijhttp` scripts and ignored |

The JSON format is described in [`output-schema.md`](output-schema.md). Reports are written even when requests fail; the summary ends with `Report: <path>`. The report file is not written through a symlink.

Ctrl+C stops the run after the current request, prints the partial summary with `cancelled, N requests not run`, writes requested reports and exits `130`. A second Ctrl+C exits `130` at once.

Pre-request handlers (`< {% %}` and `< file.js` before the request line) run before the request is resolved; values they set with `request.variables.set` are visible to `{{name}}` in that request only. Response handlers (`> {% %}` and `> file.js`) run after each response. The JavaScript API is listed in [`script-api.md`](script-api.md).

A pre-request handler that throws fails its request with `script.exception` (or `script.timeout`, `script.unsupported_api`) and the handler line; the request is not sent, the run goes on with the next request, and the exit code is `1`, as for a failing response handler. `ijhttp` 2025.2 stops the whole run at that point (exit code `1`, no report). Handler files follow the workspace trust rules below.

## `relay send`

```bash
relay send api/books.http#list --env local
relay send api/books.http:12 --raw | jq .
```

Sends one request and prints the status line, headers, a blank line and the body; JSON bodies are pretty-printed. Pre-request handlers run (also for `--as-curl`), with no globals from earlier requests; response handlers are not run. Exit codes follow the table above; the HTTP status does not change the exit code.

The target selects the request:

| Target | Selects |
|---|---|
| `file#name` | The request with that name or title; duplicates as `name#2` |
| `file#3` | The third request in the file |
| `file:12` | The request that contains line 12 |
| `file` | The only request in the file |

An unknown name exits `64` with `usage.unknown_request`, an ambiguous one with `usage.ambiguous_request`; both list the candidates with their lines.

| Flag | Behaviour |
|---|---|
| `--raw` | Print only the response body bytes, unchanged |
| `--as-curl` | Print the equivalent `curl` command instead of sending |
| `--yes`, `--production-pattern` | As for `run`, for this one request |
| `-e`, `--env-file`, `--private-env-file`, `-V`, `-P`, `--allow-env`, `--allow-outside-workspace` | As for `run` |
| `--connect-timeout`, `-t`, `--socket-timeout`, `--max-redirects`, `--proxy`, `--no-proxy` | As for `run`, see [Network](#network) |

`--as-curl` prints secrets unmasked, because copying the command is its purpose, and writes a note to stderr when the command contains private values.

## `relay check`

```bash
relay check api/ --env staging
```

Parses and resolves every request without network access and prints one line per problem, `file:line severity kind message` (a source snippet on a terminal), followed by a summary. Exits `3` when there is at least one error, `0` with warnings only, `64` for usage errors.

Takes `-e`, `--env-file`, `--private-env-file`, `-V`, `-P`, `--allow-env` and `--allow-outside-workspace` with the same rules as `run`, and `--spec <FILE>` (see [Spec checks](#spec-checks)).

Heuristics, because nothing runs:

- A missing variable is a warning instead of an error when a handler of an earlier request in the same check contains `client.global.set("<name>"` with that name (also with `'` or a backtick), or when a pre-request handler of the request itself contains `client.global.set("<name>"` or `request.variables.set("<name>"`. The scan is textual; a computed `request.variables.set` name turns every missing variable of that request into a warning, other computed names are not recognised.
- `{{$auth.token(...)}}` and `{{$auth.idToken(...)}}` are reported as warnings, because `check` acquires no tokens.

### Dialect hints

A file that uses syntax of the VS Code REST Client or httpYac gets a line `api.http: looks like httpYac (lines 3, 9)` (or `VS Code REST Client`, or both) and one diagnostic per line that runs differently in IntelliJ, `ijhttp` and relay. Each says what the other tools do and, where one exists, the JetBrains spelling, for example `{{$guid}}` to `{{$uuid}}`, `{{$processEnv NAME}}` to `{{$env.NAME}}` and `{{login.response.body.$.token}}` to `client.global.set` in the response handler of `login`. Hints never change the exit code and are counted separately in the summary (`2 requests, 0 errors, 1 warning, 1 hint`).

When another diagnostic starts on the same span, such as `resolve.unsupported_variable` on `{{$guid}}` or `resolve.missing_variable` on `{{login.token}}`, the line is reported once: the error keeps its kind and severity, and the hint follows as its help (`  help dialect.rest_client.guid: …` below the line, `help:` in the snippet). The app's outline does the same and appends the hint to the message.

Severity `warning` marks lines that are sent differently without any other diagnostic (`??` assertions and `{{ }}` script blocks sent as body text, `<@` file bodies, GraphQL bodies, `@ref`, `@import`, `@loop`, `@disabled`, `@no-reject-unauthorized`); severity `hint` marks lines that another diagnostic already reports or that only lose a convenience (`@note`, `@prompt`, httpYac metadata such as `@title`).

| Code | Line | JetBrains equivalent |
|---|---|---|
| `dialect.rest_client.request_variable` | `{{login.response.body.$.token}}` | `client.global.set` in the response handler of `login` |
| `dialect.rest_client.guid` | `{{$guid}}` | `{{$uuid}}` |
| `dialect.rest_client.process_env` | `{{$processEnv NAME}}` | `{{$env.NAME}}` (relay: `--allow-env NAME`) |
| `dialect.rest_client.dotenv` | `{{$dotenv NAME}}` | the value in `http-client.private.env.json` |
| `dialect.rest_client.datetime` | `{{$datetime …}}`, `{{$localDatetime …}}` | `{{$isoTimestamp}}` for `$datetime iso8601`, else a pre-request handler |
| `dialect.rest_client.random_int_range` | `{{$randomInt 1 50}}` | `{{$random.integer(1, 50)}}` (IntelliJ, `ijhttp`) |
| `dialect.rest_client.timestamp_offset` | `{{$timestamp -1 d}}` | none |
| `dialect.rest_client.aad_token` | `{{$aadToken}}`, `{{$oidcAccessToken}}` | `{{$auth.token("id")}}` with `Security.Auth` in the env file |
| `dialect.rest_client.prompt` | `# @prompt name` | the value in the private env file or `-P name=value` |
| `dialect.rest_client.note` | `# @note` | none (relay asks before production runs) |
| `dialect.rest_client.percent_encoded_variable` | `{{%name}}` | `{{name}}` |
| `dialect.rest_client.graphql_header` | `X-REQUEST-TYPE: GraphQL` | `GRAPHQL <url>` or a JSON body |
| `dialect.rest_client.file_body_variables` | `<@ ./file` | `< ./file` |
| `dialect.httpyac.script_block` | `{{` … `}}` | `< {% … %}` or `> {% … %}` |
| `dialect.httpyac.assertion` | `?? status == 200` | `client.test` in a response handler |
| `dialect.httpyac.expression` | `{{ Math.random() }}` | `request.variables.set` in a pre-request handler |
| `dialect.httpyac.response_reference` | `{{login.token}}` | `client.global.set` in the response handler of `login` |
| `dialect.httpyac.prompt_variable` | `{{$input …}}`, `{{$password …}}`, `{{$pick …}}` | the value in the private env file or `-P name=value` |
| `dialect.httpyac.ref` | `# @ref`, `# @forceRef` | file order and `client.global.set` |
| `dialect.httpyac.import` | `# @import ./file.http` | shared variables in `http-client.env.json` |
| `dialect.httpyac.loop` | `# @loop` | one request per case |
| `dialect.httpyac.no_reject_unauthorized` | `# @no-reject-unauthorized` | `SSLConfiguration.verifyHostCertificate` (IntelliJ, `ijhttp`; relay always verifies) |
| `dialect.httpyac.disabled` | `# @disabled` | comment the request out |
| `dialect.httpyac.metadata` | `# @title`, `# @sleep`, `# @jwt` and other httpYac metadata | `### title` for `@title`, else none |
| `dialect.httpyac.graphql_body` | a body starting with `query`, `mutation` or `fragment` | `GRAPHQL <url>` or a JSON body |

Environment files of the other tools are never read for their values; relay, like `ijhttp`, reads only `http-client.env.json` and `http-client.private.env.json`. `relay check` names the ones it finds in a note, one line each, for example `.vscode/settings.json: note dialect.rest_client.env_file …`:

| Code | File |
|---|---|
| `dialect.rest_client.env_file` | `.vscode/settings.json` in the workspace root with a `rest-client.environmentVariables` key |
| `dialect.rest_client.dotenv_file` | `.env` next to a checked file that uses `{{$dotenv NAME}}` |
| `dialect.httpyac.env_file` | `httpyac.config.js`, `.httpyac.json` or `.httpyac.js` in the workspace root |

Notes are not counted in the summary and never change the exit code.

In `relay run` and `relay send`, a `.http` file that looks written for another tool gets one line instead of its hints, ``api.http: looks like httpYac, 3 hints, run `relay check api.http` for details``: `run` prints it above its human output, `send` on stderr. `run --json` and the `--report` files never contain it.

### Spec hints

With `--spec openapi.yaml`, every request that resolves is matched to an operation and gets warnings, never errors, so the exit code does not change:

| Code | When |
|---|---|
| `spec.unknown_endpoint` | No operation for the method and path; names the methods the spec documents for that path |
| `spec.ambiguous_endpoint` | Several operations match equally well (severity `hint`) |
| `spec.missing_parameter` | A required query parameter, header or cookie is not sent |
| `spec.missing_body` | The operation requires a request body and the request has none |
| `spec.missing_body_field` | A required field of the JSON body schema is missing; `readOnly` fields are not required in requests |

## `relay import curl`

```bash
relay import curl 'curl -X POST https://example.test/books -H "Content-Type: application/json" -d "{\"title\":\"Dune\"}"'
pbpaste | relay import curl --to api/books.http
```

Prints a request block titled `### Imported from curl`, or appends it to the file given with `--to` (created if missing, separated by one blank line). Without a command argument the command is read from stdin. The command is split like a POSIX shell would (quotes, `$'…'`, backslash line continuations) and must start with `curl`; otherwise the exit is `64` with `usage.invalid_curl`.

| curl flag | Becomes |
|---|---|
| `-X`, `--request` | Method; otherwise `GET`, `POST` with a body, `HEAD` with `-I` |
| `-H`, `--header` | Header; `-H 'Name:'` removes a header curl would add |
| `-d`, `--data`, `--data-ascii`, `--data-binary`, `--data-raw`, `--data-urlencode` | Body, several joined with `&`; `@file` becomes `< file` |
| `--json` | Body plus the JSON headers curl adds |
| `-F`, `--form`, `--form-string` | `multipart/form-data` body with boundary `WebAppBoundary` |
| `-u`, `--user` | `Authorization: Basic user password` |
| `--oauth2-bearer` | `Authorization: Bearer <token>` |
| `-A`, `--user-agent`, `-e`, `--referer` | `User-Agent`, `Referer` |
| `-b`, `--cookie` | `Cookie` header when the value contains `=`; cookie files are skipped |
| `-G`, `--get` | Data moved into the query |
| `--url`, positional URL | URL; further URLs are skipped |

Other flags (`-k`, `-L`, `--compressed`, `-o`, `-x`, timeouts and more) are skipped with a note on stderr, so an import never fails on them.

## `relay open`

```bash
relay open                 # the current folder
relay open ~/Sites/shop    # a folder
relay api/auth.http        # short form for an existing path
```

Hands a folder or file to the desktop app, which shows it as the open workspace. The path defaults to `.`, is resolved to an absolute path with symlinks followed and must exist. The CLI then opens `relay://open?path=<percent-encoded path>`: on macOS with `open -b io.github.konradmichalik.relay`, which starts the app when it is not running, elsewhere with `xdg-open`. Nothing is sent and no file is changed.

A bare path works when it exists and is not a command name: for a folder named `run`, `relay run` is the command and `relay ./run` or `relay open run` opens the folder.

| Exit | When |
|---|---|
| `0` | The URL was handed over |
| `64` | The path does not exist, or no app handles `relay://` (`relay app not found`) |

Line (`file.http:12`), request (`#name`) and environment (`-e`) selection are not supported yet.

## `relay spec coverage`

```bash
relay spec coverage                      # the spec found below the current folder, .http files below it
relay spec coverage api/ --spec openapi.yaml --json
```

Lists every operation of the spec in spec order, `✓` with the first request that reaches it (`api/books.http:12 (+2)`) or `·` without one, then the requests that match no operation under `Not in spec`. The first line names the spec and counts, `9 of 24 operations have requests`. `--json` prints the document described in [`output-schema.md`](output-schema.md#relay-spec-coverage---json). The exit code is `0`; coverage never fails.

Requests are matched by their resolved URL; `-e`, `--env-file`, `-V` and the other env flags of `check` apply. A URL that does not resolve (no environment, a variable a handler sets) is matched with each `{{…}}` replaced: a leading one is taken for the host, any other fills one path segment, so `{{host}}/books/{{id}}` counts for `GET /books/{id}`.

Without `--spec`, coverage uses the one spec below the first path's folder, found like the app finds it (`openapi.*`, `swagger.*`, `*.openapi.*`, files below `docs/`, `api/`, `spec/` with an `openapi` or `swagger` root key). None exits `64` with `usage.no_spec`, several with `usage.ambiguous_spec` and their names. A found spec that is a symlink out of the workspace counts only with `--allow-outside-workspace`; otherwise the `usage.no_spec` message names it.

## Spec checks

`run` and `check` use a spec only when `--spec` names it. A spec in the repository is never picked up on its own, so a CI result cannot change because a file appeared. Only `relay spec coverage` looks for one.

The spec is read once before anything is sent: OpenAPI 3.0, 3.1 and Swagger 2.0, local `$ref` files inside the spec's workspace (or anywhere with `--allow-outside-workspace`), never URLs. A spec that cannot be used exits `64` with `usage.invalid_spec`; problems that leave it usable (an unresolved `$ref`) are printed on stderr. Details of loading and matching are in [`spec.md`](spec.md).

After each response, `relay run --spec` compares it with the operation the request matches:

1. The documented response for the status: exact code, then the range (`2XX`), then `default`. None is an undocumented status.
2. The content type against the documented media types (parameters ignored, `image/*` and `*/*` allowed). Only JSON bodies (`application/json`, `+json`) are validated further.
3. The body against the schema. Bodies above 10 MiB are skipped with a note.

Findings are deviations and undocumented status codes. They are warnings under the request in the summary (`⚠ schema: 1 schema deviation (GET /books/{id} 200 Book)` followed by `title: expected string, got integer 42`), counted in the last line (`· 1 schema finding`), written to the JSON report as `results[].schema`, and in JUnit as `<system-out>` of the request's `Response` testcase. Requests outside the spec and ambiguous matches are no findings.

With `--spec-strict`, each finding adds a failed check `Response matches the spec` to its request, so the run exits `1`, JUnit reports a `<failure>`, and the JSON counts the request as failed.

## `relay completions`

```bash
relay completions zsh > "${fpath[1]}/_relay"
relay completions bash > ~/.local/share/bash-completion/completions/relay
relay completions fish > ~/.config/fish/completions/relay.fish
```

Prints a completion script for `zsh`, `bash` or `fish` on stdout. It completes subcommands, flags and flag values. Request names inside `.http` files are not completed yet.

## Output

| Situation | Output |
|---|---|
| Terminal | Colours and source snippets for diagnostics |
| `NO_COLOR` set (any value) | No colours, snippets kept |
| `CI=true` or stdout not a terminal | Plain text, no escape codes |
| `--color always` / `--color never` | Overrides the detection |

Colour always repeats what a glyph or word already says; plain output is the same text without escape codes.

`--json` prints the JSON report on stdout and replaces the human summary; `--report json` writes the same document to `reports/report.json`. Both carry `schemaVersion`.

`-L` logs each exchange above its result, `>` for what was sent, `<` for what came back and `|` for what the handlers wrote with `client.log` or `console.log` (pre-request handlers before the request line, response handlers after the response):

| Level | Content |
|---|---|
| `BASIC` | Request line, status and handler output |
| `HEADERS` | Plus headers |
| `VERBOSE` | Plus bodies, cut at 64 KiB |

`# @no-log` does not affect this log, as in `ijhttp`. `ijhttp` 2025.2 prints no handler output at any level; relay shows it with every `-L` level and always writes it to `results[].logs` of the JSON report, private values masked.

In the JUnit report, a request whose pre-request handler threw has a skipped `Response` testcase (`<skipped message="not sent: the pre-request handler failed"/>`) next to the handler's failure, because the request was never sent; `testsuite` and `testsuites` count these in `skipped`.

## Environments and env files

Env files are `http-client.env.json` (public) and `http-client.private.env.json` (private). For each `.http` file relay looks in the file's folder, then each parent folder up to the workspace root; the nearest file of each kind wins, and the two kinds are found independently. `--env-file` and `--private-env-file` replace the lookup.

- Without `--env` no file values apply.
- An unknown environment exits `64` with `usage.unknown_environment` and lists the available names.
- A private value replaces the public value of the same top-level name; nested objects are not merged.
- `$shared` is an environment like any other, not a set of shared defaults.
- A discovered env file that resolves outside the workspace (a symlink) is refused with `usage.env_file_outside_workspace`; pass it explicitly to use it.

`ijhttp` 2025.2 does no lookup and requires `--env-file` or `--private-env-file` with `--env`; relay accepts both forms.

## Variables

Precedence, highest first, as observed in `ijhttp` 2025.2:

1. Per-request variables set by the request's pre-request handlers (`request.variables.set`)
2. In-place variables (`@name = value`), file-wide
3. Globals set by handlers (`client.global.set`)
4. `-P`
5. Private env file
6. `-V`
7. Public env file

In-place values see neither globals nor per-request variables.

The first source that defines a top-level name wins; `{{api.base}}` is not looked up further down when a higher source defines `api` without `base`.

A missing variable fails the request with `resolve.missing_variable` (exit `3`). `ijhttp` sends `{{name}}` literally instead. Inside `< file` bodies relay keeps undefined names literally, like `ijhttp`.

## Workspace trust

A `.http` file can read files (`< path`, `< handler.js`, `> handler.js`), write files (`>>`) and read the environment (`{{$env.NAME}}`). relay limits this per file, without stored trust:

- The workspace root of a file is the nearest folder containing `.git`, otherwise the file's folder.
- Below `vendor/` or `node_modules/` the root narrows to the package folder (`vendor/acme/` for `vendor/acme/pkg/x.http`), so a dependency cannot read the project around it.
- File references outside the root (absolute paths, `..`, symlinks) fail with `resolve.path_outside_workspace` (exit `3`) unless `--allow-outside-workspace` is given.
- `{{$env.NAME}}` fails with `resolve.env_not_allowed` (exit `3`) and names the variables unless `--allow-env` (all) or `--allow-env NAME,OTHER` allows them.

Both checks happen before the request is sent.

## Production guard

An environment counts as production when one of the words in `--production-pattern` (default `prod|production|live`) stands on its own in its name, case-insensitively: `prod`, `Production`, `prod-eu` and `eu_live` match, `product` and `preprod` do not. The pattern is a `|`-separated word list, not a regular expression.

When a run against such an environment contains `POST`, `PUT`, `PATCH` or `DELETE`, relay asks once on a terminal (`Send 2 writing requests (POST, DELETE) to production environment "prod"? [y/N]`). Only `y` or `yes` confirms. Without a terminal it needs `--yes`. A missing or declined confirmation exits `64` with `usage.production_confirmation_required` before anything is sent. `relay send` asks the same way for its one request.

## Masking

Values from the private env file, from `-P`, from `$env.*` and OAuth tokens are shown as `***` in the summary, the log, reports and error messages, unless `run --show-secrets` is given. Masking works by value, including URL-encoded forms. Values shorter than 4 characters are not masked. Every private env value and `-P` value is masked in each request's output, so one a handler copies into `request.variables` or a global stays masked too.

## OAuth 2.0

`{{$auth.token("id")}}` and `{{$auth.idToken("id")}}` use the `Security.Auth` configuration from the env files. Supported: `Mock` and `OAuth2` with the Client Credentials and Password grants, including custom request parameters and headers. Tokens are fetched before the request that needs them and cached for the run per auth id. An id from the private file wins over the same id in the public file. An unknown id fails with `resolve.unknown_auth`, an unsupported grant with `resolve.unsupported_auth_grant`, a failed token request with `resolve.auth_failed`. Interactive grants (Authorization Code, Device, Implicit) are not available in the CLI.

## Cookies

One cookie jar per run, shared across files and redirects. `# @no-cookie-jar` stops storing that response's cookies; stored cookies are still sent, as in `ijhttp`. Host-only cookies stay with their host.

## Redirects

Redirects are followed unless the request has `# @no-redirect`, up to 10 per request (`--max-redirects`); one more fails with `transport.too_many_redirects`. A redirect from `https` to `http` fails with `transport.insecure_redirect`, and `Proxy-Authorization` is dropped on cross-origin hops.

## Response redirects `>>` and `>>!`

`>> out.json` writes the response body to the first free name (`out.json`, `out-1.json`, …); `>>! out.json` overwrites. Every response is written, errors included. Paths are trust-checked before sending and never written through a symlink. `{{$projectRoot}}` is the workspace root and `{{$historyFolder}}` is `<workspace root>/.idea/httpRequests`. A response is never written to a hidden file or folder below the workspace root (`.git`, `.vscode`, `.github`, `.husky`, `.gitlab-ci.yml`, `.envrc`, `.idea` and the like), nor to `package.json`, `composer.json`, `Makefile` or `justfile`, with or without `--allow-outside-workspace`: a git client, an editor, a CI runner or a package manager runs what is in them. The one exception is `.idea/httpRequests`, the history folder. `..` is resolved as written, and the target is refused with `resolve.unwritable_file` before the request is sent. A failed write is `resolve.unwritable_file`; the response is still reported.

## Proxy

`http_proxy`, `https_proxy`, `all_proxy` and `no_proxy` are read from the environment (lowercase wins over uppercase). Only `http://` proxy URLs are supported; https goes through `CONNECT`. macOS system proxy settings are not read. `--proxy` and `--no-proxy` replace the variables, see [Network](#network).

## Network

`relay run` and `relay send` take these flags; the values apply to every request, OAuth token requests included, and a request's `# @timeout`, `# @connection-timeout` and `# @no-redirect` still win. Timeouts are whole milliseconds, as in `ijhttp`.

| Flag | Default | Behaviour |
|---|---|---|
| `--connect-timeout <MS>` | `60000` | DNS lookup, TCP connect, proxy `CONNECT` and TLS handshake together; `transport.timeout` in the phase that hung |
| `-t`, `--socket-timeout <MS>` | `60000` | Waiting for the first byte, then again for the rest of the body |
| `--max-redirects <N>` | `10` | Redirects followed per request; `0` fails at the first redirect |
| `--proxy <URL>` | none | `http://[user:password@]host:port` for http and https targets instead of `*_PROXY`; credentials become `Proxy-Authorization: Basic` and are never quoted in errors |
| `--no-proxy <HOSTS>` | none | Hosts reached without a proxy, comma-separated as in `NO_PROXY`, replacing `NO_PROXY`; `*` turns every proxy off |

A value that is not a positive whole number, a negative redirect count, or a `--proxy` URL relay cannot use (`socks://`, `https://`, no host) exits `64` before anything is sent (`usage.invalid_proxy` for the proxy). `--no-proxy` with a broken `*_PROXY` variable exits `2` with `transport.proxy`, as without the flag. There are no environment variables for these settings, because `ijhttp` has none. Prefer `HTTPS_PROXY` over `--proxy` for a proxy with credentials, so the password stays out of the shell history and CI logs.

## Migrating from ijhttp

For most CI scripts, replace `ijhttp` with `relay run`; the `ijhttp` short flags `-v`, `-p`, `-r`, `--env-variables`, `--private-env-variables` and `--no-progress` are accepted. What changes:

| `ijhttp` | relay |
|---|---|
| `--report=reports` (folder as value) | `--report` or `--report junit`, folder with `--report-dir` (default `reports`) |
| `--env` requires `--env-file` | `--env` alone looks up env files next to the `.http` file |
| `{{$env.NAME}}` always readable | Needs `--allow-env` or `--allow-env NAME` |
| Files outside the project readable | Need `--allow-outside-workspace` |
| Exit `1` for every failure | `1` failed check, `2` transport, `3` parse or resolve, `64` usage |
| Missing variables sent as `{{name}}` | Request fails with exit `3` |
| Writing requests to `prod` run unasked | Need `--yes` without a terminal |
| `--connect-timeout=<ms>`, default `3000` | Same flag and unit, default `60000` (as in the IDE) |
| `-t`, `--socket-timeout=<ms>`, default `10000` | Same flag and unit, default `60000` (as in the IDE) |
| `--proxy=<url>`, `http` or `socks` | Same flag; `http://` only, `socks` exits `64` |
| No flag for redirects or proxy exceptions | `--max-redirects` and `--no-proxy` |
| `--insecure` | Not supported: TLS is always verified (concept §12) |
| `-D`, `--docker-mode` | Not supported |

Scripts that check `exit != 0` keep working; scripts that compare against `1` need to accept `2` and `3`. Compatibility measurements against `ijhttp` 2025.2 are in [`conformance/README.md`](../conformance/README.md) and in §13 of [`implementation.md`](implementation.md).
