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
  - `ijhttp`: `reports/report.xml`. The synthetic testcase `Response` sets `error`, `Response Handler` sets `handler`; all others are tests.
  - relay: `reports/report.json`. An `error.kind` starting with `transport.`, `parse.` or `resolve.` sets `error`; `script.*` or a check named `Response Handler` sets `handler` to `failed`; the remaining checks are tests. The key comes from `id` minus the `file#` prefix, a numeric key becomes `#n`.
- `globals`: what the instrumentation posted, `null` when the case names none.

Differences print as path plus both values; equal differences at several indexes print once as `requests[*]… (Nx)`. An expected difference that did not occur is reported as a note.

## Observed `ijhttp` 2025.2 output

- `--report` needs `--report=<dir>`; a separate value is taken as a file. The report is always `report.xml`, one `testsuite` per file (named by the file stem), one group of testcases per request.
- Every sent request has a `Response` testcase and a `Response Handler` testcase, also without a handler. A request that could not be sent (for example a `URISyntaxException`) has only `Response`, with the failure.
- A failed `client.test` is a failure on its own testcase; an exception or an assert outside a test is a failure on `Response Handler`.
- Requests carry `Accept: */*` and `Accept-Encoding: br, deflate, gzip, x-gzip` by default.
- Globals persist across the files of one run.
- The exit code is `0` when all requests were sent and all checks passed, `1` otherwise.
