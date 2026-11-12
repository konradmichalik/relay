# API specs

How relay reads OpenAPI and Swagger specs (concept §7, milestone M5). The code is `crates/relay-core/src/spec/`; this page describes what it does and where it stops. The app features (docs tab, hover, completion) and the checks of M6 build on this API.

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

### Positions

Mapping keys up to five levels deep get file, line and column: operations (`/paths/{path}/{method}`), responses, component schemas and their properties. Deeper nodes report the line of their nearest recorded ancestor. A schema that is a `$ref` reports the line of its target.

## Matching

`Spec::match_request(method, url)` takes the resolved request URL and returns `Matched`, `Ambiguous` (all equally good candidates) or `NotInSpec` (with the methods the spec documents for that path, if any).

1. Query and fragment are ignored. Path segments are percent-decoded one by one, so `%2F` stays inside its segment. Empty segments are dropped: a trailing or doubled slash does not matter.
2. The servers of the operation (its own, its path's, else the spec's, else `/`) are expanded with each variable's default and `enum` values, at most 64 combinations per server. A server whose host and port equal the request's and whose path is a prefix of the request path is stripped first. When no host matches (a local DDEV host against the production server), a matching server path is stripped without the host. When no server path is a prefix, the whole path is matched.
3. Templates are compared segment by segment. A literal segment beats a mixed one (`{id}.json`), which beats a plain parameter, from left to right: `/loans/overdue` wins over `/loans/{loanId}`.
4. Ranking: host match, then the longer stripped server path, then the template. Several operations on the best rank are ambiguous. The method is compared case-insensitively before the path ranking, so `GET /books/new` goes to `GET /books/{id}` even when only `POST /books/new` exists.

A server segment or host with a variable that has no definition matches any segment, and never counts as a host match.

## Limits

- Indexing a synthetic 5 MB spec takes about 42 ms (JSON) and 100 ms (YAML) in release mode (`docs/benchmarks.md`); matching one request against its 3,000 operations about 22 µs. The index is immutable: reload the file when it changes.
- Not read: `webhooks`, `callbacks`, `links`, security schemes, `externalValue` of examples, `x-` extensions, `components/pathItems` other than through `$ref`. OpenAPI 3.2 additions (`query` method) are ignored.
- No remote loading, no "ask the server" probing, no validation and no coverage in the core yet (M6).
