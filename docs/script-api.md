# Script API inventory

Every member of the JetBrains HTTP Client script API that relay knows about, with its priority and the milestone that implements it (M0-10 in `docs/implementation.md`). Source: JetBrains documentation, checked November 2026 (`docs/concept.md` §11.3), and the fixtures in `fixtures/`. Behaviour details are confirmed against `ijhttp` in the conformance suite.

Rule: a member relay does not implement raises `script.unsupported_api` with the member name and the line, never a silent pass.

## Members

"Used by fixtures" counts the uses in `fixtures/` as project / docs (`fixtures/project/` / `fixtures/docs/`, including `docs/handlers/`).

| Member | Purpose | Priority | Milestone | Used by fixtures |
|---|---|---|---|---|
| `client.test(name, fn)` | Named test, executed after the handler | P0 | M0 | 22 / 17 |
| `client.assert(cond, message)` | Assertion | P0 | M0 | 22 / 19 |
| `client.log(text)` | Script output in pre-request and response handlers: arguments joined with spaces, objects as JSON. Shown with `relay run -L`, in `results[].logs` of the JSON report and in the app's run events, private values masked. `ijhttp` 2025.2 prints none of it on the command line | P0 | M0, v0.2 (output) | 0 / 1 |
| `console.log(...)` | Same as `client.log` | P0 | M0, v0.2 (output) | 0 / 0 |
| `client.global.set(name, value)` | Store a variable for later requests | P0 | M0 | 4 / 1 |
| `client.global.get(name)` | Read a stored variable | P0 | M0 | 0 / 1 |
| `client.global.isEmpty/clear/clearAll` | Global housekeeping | P1 | M1 | 0 / 0 |
| `client.global.headers.set/clear` | Headers applied to every later request of the run, across files; a header the request sets itself wins. `clear` is a relay addition (`ijhttp` 2025.2 has only `set`) | P1 | M1, done | 0 / 0 |
| `client.exit()` | Stop the handler without failing it; registered tests do not run and the handler's `client.global.set` calls are discarded, as in `ijhttp`; inside a test it fails only that test | P1 | M1, done | 0 / 0 |
| `client.variables.environment/global/file/request` | Unified variable access; missing in `ijhttp` 2025.2, so relay keeps reporting `script.unsupported_api` | P1 | deferred | 0 / 0 |
| `response.body` | JSON object, string, DOM `Document` (XML) or text stream. XML (`application/xml`, `text/xml`, `*+xml`) is a read-only DOM from relay's own parser (`script/xml.js`): `getElementsByTagName`, `getElementById`, `documentElement`, `childNodes`, `firstChild`, `lastChild`, `parentNode`, sibling links, `textContent`, `getAttribute`, `nodeType`, `nodeName`, `nodeValue`, `tagName`; malformed XML stays text | P0 (JSON, text), P1 (XML), P3 (streams) | M0 / M1, done / later | 26 / 20 |
| `response.status` | Status code | P0 | M0 | 1 / 2 |
| `response.headers.valueOf/valuesOf` | Header access | P0 | M0 | 0 / 2 (`valueOf`) |
| `response.contentType.mimeType/charset` | Content type | P1 | M1 | 0 / 0 |
| `response.cookies()`, `response.cookiesByName(name)` | Cookies from `Set-Cookie`; missing in `ijhttp` 2025.2, so relay keeps reporting `script.unsupported_api` | P1 | deferred | 0 / 0 |
| `request.variables.get/set` | Per-request variables in pre-request handlers: visible to `{{name}}` in that request only, above in-place variables; `get` returns only what a pre-request handler of the request set. Response handlers have `get` only (`set` is undefined, as in `ijhttp` 2025.2): it returns what the request's pre-request handlers set with its type, a value set to `null` as the text `"null"`, and `null` for every other name | P1 | v0.2, done | 0 / 6 |
| `request.environment.get(name)` | Value from the selected environment (private over public), `null` when unknown | P1 | M1, done | 0 / 0 |
| `request.url`, `request.body`, `request.headers`, `request.method` | Request inspection in pre-request handlers: `url.getRaw/tryGetSubstituted`, `body.getRaw/tryGetSubstituted` (`null` without a body), `headers.all/findByName` with `name`, `getRawValue`, `tryGetSubstitutedValue`. Raw is the text as written (URL with `http://` added), substituted has what was known before the handler ran, unknown references as written, not percent-encoded. In response handlers only `method` | P2 | v0.2, done | 0 / 6 |
| `request.iteration()`, `request.templateValue(i)` | Collection iteration | P2 | later | 0 / 0 |
| `jsonPath(value, expr)` | JSONPath helper | P0 | M0 | 0 / 0 |
| `await sleep(ms)`, `setTimeout`, `clearTimeout` | Timing | P1 | M0 | 0 / 0 |
| Crypto API (`crypto.sha1/sha256/sha384/sha512/md5()`, `crypto.hmac.*().withTextSecret/withHexSecret/withBase64Secret()`, `updateWithText(text, charset)/updateWithHex/updateWithBase64(text, urlSafe)`, `digest().toHex()/toBase64(urlSafe)`, `crypto.randomUUID()`) | Signatures in pre-request handlers. Charsets: UTF-8 (default), ISO-8859-1, US-ASCII. `crypto.subtle` is `script.unsupported_api`; response handlers have no `crypto` (`ijhttp` 2025.2 neither) | P2 | v0.2, done | 0 / 3 |
| `response.body.onEachLine/onEachMessage` | Streams, WebSocket, GraphQL | P3 | later | 0 / 0 |

## Pre-request handlers

`< {% %}` and `< file.js` before the request line run before the request is resolved. There, `client` has only `global` (with `headers`) and `log`; `client.test`, `client.assert`, `client.exit` and `response` are undefined, as in `ijhttp` 2025.2. `jsonPath`, `console.log` and the timing helpers are available. Several pre-request handlers in one block run in order and share `request.variables`; `ijhttp` skips such a request, so relay warns (`parse.multiple_pre_request_handlers`). A failing pre-request handler fails only its request, which is not sent; the globals and `client.global.headers` it set are discarded. Observed `ijhttp` semantics and relay's differences are listed in `crates/relay-core/src/runner/pre_request.rs`.

## M0 subset

The project fixtures need only `client.test`, `client.assert`, `client.global.set`, `response.body` (parsed JSON) and `response.status`. The source project itself uses no `response.status`. The fixtures add one use for the `__status=404` check.

The doc fixtures additionally use `client.global.get`, `client.log` and `response.headers.valueOf`, and load one handler from a file (`> handlers/check-echo.js`).

The rest of the P0 members (`console.log`, `response.headers.valuesOf`, `jsonPath`) and the timing helpers are planned for M0 (M0-07) without fixture coverage yet. Doc-derived cases for them are added when M0-07 starts.
