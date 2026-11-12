# Conformance suite

Runs the same `.http` files with `ijhttp` and with `relay` against the echo server, normalises what both sent and reported, and diffs the results (`docs/implementation.md` §8).

## Running

```bash
conformance/run.sh                      # all cases
conformance/run.sh not-found variable-precedence  # selected cases
CONFORMANCE_IJHTTP=docker conformance/run.sh
```

Requirements: `cargo`, `python3` (3.11 or later, standard library only), and either a local `ijhttp` (checked with 2025.2) or Docker with the image `jetbrains/intellij-http-client`.

| Variable | Effect |
|---|---|
| `CONFORMANCE_IJHTTP` | `local` (default) runs `ijhttp` from `PATH`, `docker` runs the image with `-D` |
| `CONFORMANCE_WORK` | Work directory, must be empty or missing. Default: a new temporary directory |
| `CONFORMANCE_RELAY` | relay binary. Default: `target/debug/relay` |

The script builds `relay-echo-server` and `relay-cli` once, then for every case and tool starts a fresh echo server on a free port with `--record-all <tool>`, runs the tool, fetches `/__runs/<tool>` and `/__globals/<tool>`, and stops the server. The summary line counts cases as passed, failed and expected-diff. The exit code is `0` only when no case failed; a missing or failing relay binary makes its cases fail.

The work directory keeps everything per case: `<case>/<tool>/files/` (the copied files and the tool's `reports/`), `argv`, `tool.log`, `exit`, `runs.json`, `globals.json`, and `<case>/<tool>.normalized.json`.

## Cases

Each case is a directory in `cases/` with a `case.toml`:

```toml
description = "What the case shows"
tags = ["variables"]
files = ["fixtures/project/auth.http"]   # relative to the repo root; default: requests.http in the case directory
env = "local"                            # --env
env_file = "fixtures/project/http-client.env.json"          # default: http-client.env.json in the case directory, if present
private_env_file = "fixtures/project/http-client.private.env.json"
variables = { f = "V" }                  # -V f=V
private_variables = { c = "P" }          # -P c=P
globals = ["token"]                      # client.global values to compare

[[expected_differences]]
path = "requests[*].headers.accept"      # path in the normalised JSON, [*] matches any index, a prefix matches everything below it
reason = "Why the difference is accepted"
```

The harness always passes `-V host=http://localhost:<port>` and `-V authority=localhost:<port>`, so cases write `{{host}}` and fixture env files with a fixed port still work. Files are copied to the work directory together with their whole directory, so handler files and env files next to them resolve as in the repository.

When `globals` is set, the copy of the last file gets two requests appended (the originals stay untouched): `conformance: collect globals` with a handler that stores `JSON.stringify` of the named globals (missing ones as `null`) in the global `conformanceGlobals`, and `conformance: post globals`, which posts `{{conformanceGlobals}}` to `/__globals/<tool>`. Their check results are left out of the comparison.

## Normalised form

```json
{
  "passed": true,
  "requests": [{ "method": "GET", "target": "/x?a=1", "headers": { "accept": ["*/*"] }, "bodySha256": "…" }],
  "checks": [{ "request": "auth#Log_in_as_a_reader", "error": false, "handler": "passed", "tests": [{ "name": "…", "status": "passed" }] }],
  "globals": { "token": "fixture-token-1" }
}
```

- `passed`: the tool's exit code was `0`.
- `requests`: from the echo server, in arrival order. `target` is raw; UUIDs become `<uuid>`, ISO 8601 and 10 or 13 digit epoch values become `<timestamp>` in targets, header values and bodies. Header names are lowercase; `user-agent`, `host`, `content-length`, `accept-encoding`, `connection`, `date` and `x-conformance-run` are dropped. Values of one header are sorted and compared as a group. `bodySha256` is the echo hash, or the hash of the body after placeholder substitution.
- `checks`: one entry per request. `request` is `<file stem>#<key>` with every character outside `[A-Za-z0-9_-]` replaced by `_`, as in `ijhttp`'s JUnit classname (`#1` becomes `_1`). `error` means the request was not sent; `handler` is `passed`, `failed` or `null` (not run).
  - `ijhttp`: `reports/report.xml`. The synthetic testcase `Response` sets `error`, `Response Handler` sets `handler`, a failed `Pre-request Handler` sets `handler` to `failed` (a passed one is ignored); all others are tests.
  - relay: `reports/report.json`. An `error.kind` starting with `transport.`, `parse.` or `resolve.` sets `error`; `script.*` or a check named `Response Handler` sets `handler` to `failed`; the remaining checks are tests. The key comes from `id` minus the `file#` prefix, a numeric key becomes `#n`.
- `globals`: what the instrumentation posted, `null` when the case names none.

Differences print as path plus both values; equal differences at several indexes print once as `requests[*]… (Nx)`. An expected difference that did not occur is reported as a note.

## Observed `ijhttp` 2025.2 output

- `--report` needs `--report=<dir>`; a separate value is taken as a file. The report is always `report.xml`, one `testsuite` per file (named by the file stem), one group of testcases per request.
- Every sent request has a `Response` testcase and a `Response Handler` testcase, also without a handler, and a `Pre-request Handler` testcase before them when it has a pre-request handler. A request that could not be sent (for example a `URISyntaxException`) has only `Response`, with the failure.
- A failed `client.test` is a failure on its own testcase; an exception or an assert outside a test is a failure on `Response Handler`.
- Requests carry `Accept: */*` and `Accept-Encoding: br, deflate, gzip, x-gzip` by default.
- Globals persist across the files of one run.
- The exit code is `0` when all requests were sent and all checks passed, `1` otherwise.

## CLI cases

`conformance/run.sh --cli [case …]` runs the cases in `cli-cases/` (local `ijhttp` only, about 15 seconds per case). Each case calls both binaries with the same arguments from a copy of its directory, with a fresh echo server, and compares exit status, the files the run created and the JUnit structure. The summary and the exit code work as in the request suite; an exit code that does not match the pinned one fails the case.

```toml
description = "What the case shows"
args = ["{bin}", "--report", "-V", "host={host}", "requests.http"]   # {bin}: `ijhttp` or `relay run`
relay_args = ["{bin}", "--report", "--report-dir", "out", "…"]        # optional: the relay spelling, to show the flag change
exit = { ijhttp = 0, relay = 0 }                                     # pinned exit codes
mkdir = ["empty"]                                                    # optional: empty folders to create

[[expected_differences]]
path = "exit.code"
reason = "Why"
```

`{host}` is the echo server, `{closed}` a free port nobody listens on. Runs see `CONFORMANCE_CLI_VALUE=from-env` in their environment. `cli-cases/expected.toml` holds the differences every case may show (JUnit suite names, classnames and raw counts).

Normalised form: `exit` (`zero`, `code`) and `report` with `files` (created by the run, relative to its working directory) and `junit`: `suiteNames`, `classnames`, `totals` (summed testsuite attributes), `failedTests` and `requests`, keyed `<file stem>#<key>` as in the request suite, each with `outcome` (`sent`, `error` when it was not sent, `handler-failed`) and the tests with their status. `ijhttp`'s `Response`, `Request Validation` and `Response Handler` testcases set the outcome; in relay's JUnit an `<error>` or `<failure>` whose `type` is an error kind does.

## Switching from ijhttp to relay in CI

Results of `run.sh --cli` with `ijhttp` 2025.2: 33 cases, 1 identical, 32 with expected differences only.

| `ijhttp` invocation | With relay | Case |
|---|---|---|
| `ijhttp …` | `relay run …`. A bare `relay file.http` is an unknown subcommand (64) | all |
| `--env`, `-e`, `--env-file`, `--private-env-file`, `-V`, `-P`, `--flag=value`, `-Vname=value` | Unchanged | `env-flags`, `env-flags-equals` |
| `-v`, `-p`, `--env-variables`, `--private-env-variables` | Unchanged (aliases of `--env-file`, `--private-env-file`, `-V`, `-P`) | `env-short-flags-unchanged`, `env-short-flags` |
| `-L BASIC\|HEADERS\|VERBOSE`, `--log-level=…` | Unchanged (log text differs, §13 Output) | `log-*` |
| `--report` (JUnit at `reports/report.xml`) | Unchanged, same location | `exit-pass`, `report-structure` |
| `--report=<dir>` | `--report --report-dir <dir>`; `--report=<dir>` is read as a format (64) | `report-dir`, `report-dir-relay-syntax` |
| `-r` | Unchanged (alias of `--report`) | `report-short-flag` |
| `--report file.http` | Fails in both: `ijhttp` takes the file as report path (2), relay as format (64). Put `--report` after the files or before another flag | `report-before-file` |
| `--no-progress` | Unchanged (accepted and ignored) | `no-progress` |
| `{{$env.NAME}}` in files | Add `--allow-env NAME` (otherwise exit 3, `resolve.env_not_allowed`) | `env-access`, `env-access-allowed` |
| `--insecure`, `--proxy`, `-D`, `--connect-timeout`, `-t`, `--js` | Not accepted (64); relay reads `HTTP(S)_PROXY` | not covered |

Exit codes: `0` and non-zero agree in every case except the ones below. A script that only checks `$? -ne 0` keeps working; one that tests for `1` must accept relay's 1, 2, 3 and 64 (§9).

| Situation | `ijhttp` | relay | Case |
|---|---|---|---|
| All passed | 0 | 0 | `exit-pass` |
| Failed check, handler exception | 1 | 1 | `exit-failed-check`, `exit-handler-exception` |
| Pre-request handler exception | 1, run stops, no report | 1, next request sent, report written | `exit-pre-request-exception` |
| Connection refused | 1 | 2 | `exit-transport-error` |
| Request line without URL | 1 | 3 | `exit-parse-error` |
| Undefined variable | 1 (sent literally) | 3 | `exit-missing-variable` |
| Header without colon, unclosed handler | **0** (ignored) | **3** | `parse-lenient` |
| Unknown environment | 1 (sent with `{{host}}`) | 64 | `exit-unknown-env` |
| Missing env file, missing `.http` file, unknown flag | 2 | 64 | `exit-missing-env-file`, `exit-missing-file`, `unknown-flag` |
| `--env` without `--env-file` | **2** | **0** (lookup next to the file) | `env-lookup` |
| Empty folder | 2 | 64 | `exit-empty-folder` |
| File without requests | **0** | **64** | `exit-no-requests` |
| Folder with `.http` files | **2** | **0** | `folder-with-requests` |

JUnit: same file and location; a testsuite per file, named `requests` by `ijhttp` and `requests.http` by relay; classnames `http.Ping_ok` against `requests.http#Ping ok`. Both write a `Response` testcase for every request, carrying the error when it was not sent; when relay's pre-request handler threw, that `Response` is `<skipped>` and the handler's testcase has the failure. `ijhttp` adds a `Response Handler` testcase to every request, so its counts are higher; relay adds one testcase per check and a failure for a handler that threw. Per request, outcome and test results match in every case.
