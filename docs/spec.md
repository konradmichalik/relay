# API specs

How relay reads OpenAPI and Swagger specs and checks requests and responses against them (concept §7, milestones M5 and M6). The code is `crates/relay-core/src/spec/`; this page describes what it does and where it stops. The CLI flags are in [`cli.md`](cli.md#spec-checks), the report fields in [`output-schema.md`](output-schema.md#resultsschema).

## Detection

`spec::detect(root)` lists spec files below a workspace root, sorted by path. It uses the same walk as the workspace scan, so hidden folders, `node_modules`, `vendor`, `target`, `var` and everything a `.gitignore` covers are skipped.

| Candidate | Rule |
|---|---|
| `openapi.{yaml,yml,json}`, `swagger.{yaml,yml,json}` | Anywhere, file name case-insensitive |
| `*.openapi.{yaml,yml,json}` | Anywhere |
| Any `.yaml`, `.yml` or `.json` | Below a folder named `docs`, `api` or `spec` (any depth) |

A candidate counts only when `spec::sniff` finds an `openapi` or `swagger` key at the root in the first 64 KiB, without parsing the file: YAML keys at column 0, JSON keys of the outermost object. Each result carries the format, the sniffed version and whether a symlink leads outside the root.

## Loading

| Function | Use |
|---|---|
| `load_file(path, &LoadOptions)` | A spec file; local `$ref` files are read and trust-checked |
| `load_bytes(bytes, label)` | A spec in memory, such as the cached copy of a remote spec; `label` names it in diagnostics. File references are not followed |

Supported: OpenAPI 3.0 and 3.1 (any `3.x` other than `3.0` is read as 3.1), Swagger 2.0. JSON is parsed with `serde_json`, YAML 1.2 with `saphyr-parser`: core schema scalars, keys kept as written (`200:` is `"200"`), anchors and aliases expanded with a node budget of ten times the file size, `<<` merge keys applied, only the first document read.

Swagger 2.0 is converted into the OpenAPI 3 shaped index: one server per `schemes` entry from `host` and `basePath`, the `body` parameter as request body per `consumes`, `formData` parameters as one object schema (`multipart/form-data` when a parameter is a file), response `schema` per `produces`. Its schemas stay Swagger schemas.

### References

- `#/…` inside a document, and relative files (`schemas/book.yaml#/Book`), relative to the file that contains the `$ref`.
- Files must resolve inside `LoadOptions::root`, symlinks resolved, unless `allow_outside_workspace` is set (decision D12). The spec file itself is read wherever it is, because the caller chose it.
- URLs (`https://…`, `//host/…`) are never fetched.
- Path items, parameters, request bodies, responses and examples are followed while indexing. Schemas keep their `$ref`s: `Spec::resolve_schema` follows a chain, `Spec::bundle_schema` returns a self-contained JSON Schema with every reachable target under `$defs` (recursive schemas stay finite).

### Diagnostics

A spec that cannot be used is the error of `load_*`; problems that leave the rest usable are warnings in `Spec::diagnostics`. Nothing panics on malformed input.

| Code | Severity | When |
|---|---|---|
| `spec.unreadable` | error | The file cannot be read |
| `spec.invalid_syntax` | error | Not valid JSON or YAML, with file:line:column; a warning when it is a referenced file |
| `spec.not_a_spec` | error | No `openapi` or `swagger` root key |
| `spec.unsupported_version` | error | OpenAPI 4 and later, Swagger other than 2.0 |
| `spec.invalid_structure` | warning | A path item, operation or parameter has the wrong shape and is skipped |
| `spec.unresolved_ref` | warning | A `$ref` target is missing, or a file reference in a spec loaded from bytes |
| `spec.ref_outside_workspace` | warning | A referenced file outside the root without trust |
| `spec.remote_ref` | warning | A `$ref` to a URL |

Each `$ref` is reported once per document.

`load_file` does not check the file it is given against the root, so callers that find specs on their own do: the app reports a found spec that is a symlink out of an untrusted workspace as `spec.outside_workspace` (error) and does not read it, and `relay spec coverage` skips it without `--allow-outside-workspace`.

### Positions

Mapping keys up to five levels deep get file, line and column: operations (`/paths/{path}/{method}`), responses, component schemas and their properties. Deeper nodes report the line of their nearest recorded ancestor. A schema that is a `$ref` reports the line of its target.

## Matching

`Spec::match_request(method, url)` takes the resolved request URL and returns `Matched`, `Ambiguous` (all equally good candidates) or `NotInSpec` (with the methods the spec documents for that path, if any).

1. Query and fragment are ignored. Path segments are percent-decoded one by one, so `%2F` stays inside its segment. Empty segments are dropped: a trailing or doubled slash does not matter.
2. The servers of the operation (its own, its path's, else the spec's, else `/`) are expanded with each variable's default and `enum` values, at most 64 combinations per server. A server whose host and port equal the request's and whose path is a prefix of the request path is stripped first. When no host matches (a local DDEV host against the production server), a matching server path is stripped without the host. The whole path is tried last, after every server path that is a prefix, so a template that spells out the server path (`/v1/health` under server `/v1`) still matches. A server URL without scheme or `//` is a path relative to the spec, so `url: v1` means `/v1`, not a host.
3. Templates are compared segment by segment. A literal segment beats a mixed one (`{id}.json`), which beats a plain parameter, from left to right: `/loans/overdue` wins over `/loans/{loanId}`.
4. Ranking: host match, then the longer stripped server path, then the template. Several operations on the best rank are ambiguous. The method is compared case-insensitively before the path ranking, so `GET /books/new` goes to `GET /books/{id}` even when only `POST /books/new` exists.

A server segment or host with a variable that has no definition matches any segment, and never counts as a host match.

## Validation

`spec::check_response(spec, method, url, status, content_type, body)` returns a `SchemaCheck`; the runner calls it after each response when `RunOptions::spec` is set (`relay run --spec`, the app).

1. The request is matched as above. `NotInSpec` and `Ambiguous` stop here and are no findings.
2. `Operation::response_for(status)`: exact code, `NXX` range, `default`. None is `UndocumentedStatus`, with the documented codes in the note.
3. A response without `content` is `NoSchema`. Otherwise the content type is compared with the documented media types: parameters and case ignored, then `type/*`, then `*/*`; a response without a content type matches when only one media type is documented. A media type the spec does not document is a deviation with keyword `contentType`.
4. Non-JSON media types stop here (`Matches`). A JSON body (`application/json`, `+json`) above 10 MiB (`SCHEMA_BODY_LIMIT`) is `Skipped`; one that does not parse is a deviation with keyword `json`.
5. The schema is bundled (`bundle_schema`), translated (below) and validated with the [`jsonschema`](https://crates.io/crates/jsonschema) crate: Draft 4 for OpenAPI 3.0 and Swagger 2.0, 2020-12 for OpenAPI 3.1, formats asserted, unknown formats (`int32`, `binary`, ...) ignored. A schema the validator rejects is `Skipped` with its error as the note.

Deviations are sorted by JSON pointer, at most 20 (`MAX_DEVIATIONS`) with the rest counted. Each names the place (`user.groups[0]`, `body`), the keyword, and expected and actual in plain words: `array<string>`, `Book`, `required field`, `one of "open", "returned"`, `format date-time` against `string "admin"`, `integer 42`, `missing`, `object`. Values are cut at 40 characters; the runner masks private values in them.

### Translation of OpenAPI 3.0 and Swagger 2.0

`translate.rs` rewrites schema objects only, never the names under `properties` or the values of `enum`, `example` and `default`:

| Written | Validated as |
|---|---|
| `nullable: true` (3.0), `x-nullable: true` (Swagger) | `null` added to `type` and to `enum`; a schema without `type` becomes `anyOf: [schema, {type: null}]` |
| `type: file` (Swagger) | no type constraint |
| `x-…` keys, `discriminator`, `xml`, `externalDocs`, `example` | dropped; `oneOf` and `anyOf` are validated as written, so a `discriminator` does not pick the branch |
| `exclusiveMinimum: true` and other Draft 4 forms | kept, the Draft 4 validator reads them |
| `readOnly` property in `required` | not required in a request body (all versions) |
| `writeOnly` property in `required` | not required in a response body (all versions); a `writeOnly` field that is present is not flagged |
| `$ref` the bundle could not resolve | accepts anything, named in the note |

OpenAPI 3.1 schemas are JSON Schema 2020-12 and pass unchanged, apart from the `readOnly`/`writeOnly` rule and unresolved references.

## Pre-send hints

`spec::request_hints(spec, request, resolved)` compares a resolved request with its operation, for `relay check --spec`. All are warnings with a `spec.*` code (`DiagnosticKind::Spec`), never errors: an unknown endpoint (with the methods the path documents), required query parameters, headers and cookies that are not sent (path parameters are needed to match at all), a required body that is missing, and required fields missing from a JSON body (validated with `readOnly` fields not required, only `required` findings reported). Ambiguous matches are hints.

## Coverage

`spec::coverage(spec, requests)` matches each `CoverageRequest` (`coverage_requests` builds them from a parsed file) and lists every operation with the requests that reach it, plus the requests outside the spec. An ambiguous request counts for every candidate. A request whose URL does not resolve is matched by `template_url`: a leading `{{…}}` is the host, every other one fills one segment. `Coverage::to_json` is the `relay spec coverage --json` document.

## `client.test` from the spec

`spec::client_test_script(spec, operation, status)` writes a `client.test` for the documented response of `status`: the status (`===` for a code, a range check for `2XX`, the received code for `default`), then for a JSON body whether it is an object or an array and the `required` keys (with those of `allOf` members, `$ref`s followed; for arrays per item). It is ES5 against the JetBrains handler API, so it runs in IntelliJ, `ijhttp` and relay. `insert_response_check(parsed, request, script)` returns the edit: before the `%}` of the request's inline response handler, or a new `> {% %}` block after the URL, headers and body (before a `>>` redirect). A handler file is left alone (`InsertError::HandlerFile`). Nothing relay-specific is written into the `.http` file.

## Limits

- Indexing a synthetic 5 MB spec takes about 42 ms (JSON) and 100 ms (YAML) in release mode (`docs/benchmarks.md`); matching one request against its 3,000 operations about 22 µs. The index is immutable: reload the file when it changes.
- Not read: `webhooks`, `callbacks`, `links`, security schemes, `externalValue` of examples, `x-` extensions, `components/pathItems` other than through `$ref`. OpenAPI 3.2 additions (`query` method) are ignored.
- The core fetches nothing: remote specs and "ask the server" are app features that run on user action and hand the cached bytes to `load_bytes` ([ipc.md](ipc.md#api-specs-m5)). No validation and no coverage yet (M6).
- The validator is compiled for every response; specs with very large schemas pay that per request. Request bodies are checked for missing required fields only, not for types.
