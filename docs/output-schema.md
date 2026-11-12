# Output schema

`relay run --report json` and `--json` write one JSON document per run. Its shape is versioned by `schemaVersion`. Additive changes keep the version, removals or changes of meaning raise it. The implementation is `crates/relay-core/src/report/`.

## schemaVersion 1

```json
{
  "schemaVersion": 1,
  "tool": { "name": "relay", "version": "0.1.0" },
  "run": {
    "startedAt": "2026-11-10T09:00:00Z",
    "durationMs": 2410,
    "environment": "local",
    "workspace": "/Users/me/Sites/bookshelf",
    "status": "failed",
    "exitCode": 1,
    "counts": { "requests": 2, "passed": 1, "failed": 1, "skipped": 0, "errors": 0 }
  },
  "results": [
    {
      "id": "api/books.http#2",
      "file": "api/books.http",
      "line": 9,
      "name": "Create book",
      "request": { "method": "POST", "url": "http://localhost:8787/books" },
      "response": { "status": 403, "durationMs": 12, "sizeBytes": 61 },
      "checks": [
        { "name": "created", "status": "failed", "message": "expected 201", "line": 12 }
      ],
      "globalsSet": [],
      "warnings": [],
      "error": null,
      "schema": null,
      "logs": [{ "handler": "response", "message": "created 403" }]
    }
  ]
}
```

| Field | Meaning |
|---|---|
| `run.startedAt` | UTC, RFC 3339, second precision |
| `run.status` | `passed` when `exitCode` is `0`, otherwise `failed` |
| `run.workspace` | Repository of the first path, used to show paths; the trust boundary is determined per file (concept §12.1) |
| `run.exitCode` | Exit code of the CLI, see `docs/implementation.md` §9; `130` when the run was cancelled (Ctrl+C, cancel in the app), whatever the results so far |
| `run.counts.passed` | Requests that ran and whose checks all passed |
| `run.counts.failed` | Requests with a failed check or a `script.*` error |
| `run.counts.errors` | Requests that ended with a `transport.*`, `parse.*` or `resolve.*` error |
| `run.counts.skipped` | Always `0` in version 1, reserved for unsupported requests |
| `results[].id` | `file#key`, the key is the request name or its position (`#3`); a parse error outside every request block is reported as `file#line:N` with `name` and `request` set to `null` |
| `results[].file` | Path relative to the workspace |
| `results[].line` | Line of the request in the file, 1-based |
| `results[].request` | `null` when the request could not be resolved |
| `results[].response` | `null` when no response arrived |
| `results[].checks[].line` | Line of the check in the `.http` file, `null` when unknown |
| `results[].globalsSet` | Names of `client.global` values the handler set; values are not written |
| `results[].error.kind` | Stable code such as `transport.refused` or `script.exception` |
| `results[].error.phase` | Only for `transport.*` errors that happened on the wire: the phase the request was in, `dns`, `connect`, `tls`, `first_byte` or `download`, e.g. what hung on a `transport.timeout`. Absent otherwise |
| `results[].error.location` | Only for `script.*` errors of a handler file (`> handler.js`): `{ "file": "checks/login.js", "line": 4 }`, `file` relative to the workspace and `/`-separated, `line` 1-based in that file or `null` when unknown. Absent for inline handlers and every other error |
| `results[].warnings` | Problems that did not stop the request, e.g. an in-place variable that became empty because it references an undefined name. Always an array; warnings never change `run.status`, `run.exitCode` or `run.counts` |
| `results[].warnings[].kind` | Stable code such as `resolve.missing_variable` |
| `results[].warnings[].line` | Line where the problem was found; for an in-place variable its definition line |
| `results[].schema` | The response compared with the spec of `--spec`; `null` without `--spec` or when no response arrived. See below |
| `results[].logs` | What the handlers wrote with `client.log` and `console.log`, in call order: pre-request handlers first, then response handlers. Always an array, also kept when a handler failed. Added in version 1 without a version change (a new key) |
| `results[].logs[].handler` | `preRequest` or `response` |
| `results[].logs[].message` | The arguments of one call joined with spaces, strings as they are, other values as JSON |

Values from the private env file, from `-P` and from `$env.*` appear as `***` in `results[].request.url`, `checks[].message`, `warnings[].message`, `error.message` and `logs[].message`, unless `--show-secrets` is given. In `logs[].message` every private value of the environment is masked, also one the request does not use. They are replaced by value, including their URL-encoded forms; values shorter than 4 characters are not masked.

### `results[].schema`

Added in version 1 without a version change: a new key, and without `--spec` it is always `null`. A finding fails a request only with `--spec-strict`, and then as a failed check named `Response matches the spec`, so `run.status`, `run.exitCode` and `run.counts` keep their meaning.

```json
"schema": {
  "status": "deviates",
  "matchedOperation": { "method": "GET", "path": "/catalog/books/{bookId}", "operationId": "getBook" },
  "response": "200",
  "schemaName": "Book",
  "mediaType": "application/json",
  "deviations": [
    {
      "path": "title",
      "pointer": "/title",
      "keyword": "type",
      "expected": "string",
      "actual": "integer 42",
      "message": "title: expected string, got integer 42"
    }
  ],
  "moreDeviations": 0,
  "note": null
}
```

| Field | Meaning |
|---|---|
| `status` | `matches`, `deviates`, `undocumentedStatus`, `noSchema` (documented without a body schema), `notInSpec`, `ambiguous` (several operations match, nothing validated) or `skipped` (see `note`). Only `deviates` and `undocumentedStatus` are findings |
| `matchedOperation` | `null` for `notInSpec` and `ambiguous` |
| `response` | The documented response that applied: the status code, an `NXX` range or `default`; `null` when none applies |
| `schemaName` | The component the body schema refers to; `Book[]` for an array of them, `null` for an inline schema |
| `mediaType` | The documented media type the response was compared with |
| `deviations[].path` | Place in the body, `user.groups[0]`; `body` for the body itself |
| `deviations[].pointer` | The same place as a JSON pointer, `""` for the body |
| `deviations[].keyword` | The JSON Schema keyword that failed, or `contentType` (a media type the spec does not document) and `json` (the body does not parse) |
| `deviations[].expected`, `.actual` | In plain words, values shortened to 40 characters and masked like messages |
| `moreDeviations` | Deviations beyond the 20 listed |
| `note` | Why nothing was validated (body above 10 MiB, a schema the validator rejects), or the references that did not resolve and were accepted as anything |

## `relay spec coverage --json`

A document of its own with its own `schemaVersion` (1), same rules:

```json
{
  "schemaVersion": 1,
  "spec": { "file": "openapi.yaml", "title": "Bookshelf API", "version": "1.4.0" },
  "counts": { "operations": 18, "covered": 2, "requests": 3, "notInSpec": 1 },
  "operations": [
    { "method": "GET", "path": "/health", "operationId": "getHealth", "summary": "Health check", "deprecated": false, "requests": [] },
    { "method": "GET", "path": "/catalog/books", "operationId": "listBooks", "summary": "List books", "deprecated": false,
      "requests": [{ "id": "api.http#1", "file": "api.http", "line": 1 }] }
  ],
  "notInSpec": [{ "id": "api.http#3", "file": "api.http", "line": 7, "method": "GET", "url": "/catalog/genres" }]
}
```

`operations` lists every operation in spec order. A request that matches several operations equally well counts for each. `notInSpec[].url` is the resolved URL, or the written one with every `{{…}}` replaced when it does not resolve. `counts.requests` counts requests, not matches.
