# Fixtures

Synthetic `.http` files for the M0 compatibility spike (`docs/implementation.md` §5, M0-02). They run against the echo server in `conformance/echo-server/`, so every check is written against the echo JSON (method, path, query, headers, body) and passes when the files run in order.

All data is invented. The domain is a made-up "Bookshelf API". Hosts, paths, field names, tokens and ids exist only here. No file is copied or derived from a client project. The password in `project/http-client.private.env.json` is a fake value (`fixture-password`) and is committed on purpose, so the private env file is covered too.

## Layout

| Path | Content |
|---|---|
| `project/` | Four files shaped like a real project, with public and private env files |
| `docs/` | Small single-topic files derived from the JetBrains HTTP Client documentation, with their own env file |
| `docs/handlers/` | JavaScript handlers used by `docs/handler-from-file.http` (response) and `docs/pre-request-from-file.http` (pre-request) |
| `spec/bookshelf/` | OpenAPI 3.1 spec of the Bookshelf API in YAML, covering most paths of `project/` (the others are "not in spec" cases), with schemas in a second file that points back (`docs/spec.md`) |
| `spec/swagger/` | A Swagger 2.0 variant in JSON (body, form and file parameters, `basePath`) |
| `spec/broken/` | Specs that fail on purpose: invalid YAML and JSON, no root key, OpenAPI 4, broken references |
| `dialects/` | Files written for VS Code REST Client and httpYac, for dialect detection and portability hints; not run |

## Environments

Both env files define the same three environments with a single key, `host`:

| Environment | `host` | Use |
|---|---|---|
| `local` | `http://localhost:8787` | `ijhttp` or `relay` on the host |
| `docker` | `http://host.docker.internal:8787` | `ijhttp` Docker image, echo server bound to `0.0.0.0` |
| `ci` | `http://127.0.0.1:8787` | CI jobs that run `ijhttp` and the echo server on the same machine, by IP |

## Running

Start the echo server:

```bash
cargo run -p relay-echo-server -- --port 8787
```

Project fixtures (each global chain stays inside one file, so the file order does not matter; both tools would also share globals across files of one run):

```bash
ijhttp --env local \
  --env-file fixtures/project/http-client.env.json \
  --private-env-file fixtures/project/http-client.private.env.json \
  fixtures/project/*.http
```

Doc-derived fixtures:

```bash
ijhttp --env local --env-file fixtures/docs/http-client.env.json fixtures/docs/*.http
```

With the Docker image, start the echo server with `--bind 0.0.0.0`, use `--env docker` and pass `-D`. On Linux add `--add-host host.docker.internal:host-gateway` (see `docs/implementation.md` §8).

Checked with IntelliJ HTTP Client 2025.2 on macOS against the echo server: project 31 requests and 22 named tests, docs 25 requests and 23 named tests, all passed.

## Project fixtures

| File | Requests | Models |
|---|---|---|
| `project/auth.http` | 6 (5 GET, 1 POST) | Login chain: the POST returns a token through `__body`, its handler stores it with `client.global.set`, two requests send `Authorization: Bearer {{token}}`. The login body reads `{{password}}` from the private env file |
| `project/catalog.http` | 10 (10 GET) | Read-only listing and lookups, an id taken from one response and used in the next URL |
| `project/loans.http` | 8 (5 GET, 2 PUT, 1 DELETE) | Write requests without body, a global (`lastLoanPath`) that is set but only observed by the conformance harness |
| `project/shelves.http` | 7 (6 GET, 1 DELETE) | Global chain into a path segment, one `__status=404` request with a status check |

The first request of each file has no title and is addressed by position (`#1`).

### Feature inventory

The project fixtures reproduce the counts of a real project's `.http` files. Only counts were taken, no content.

| Feature | Count |
|---|---|
| `.http` files | 4 |
| Requests | 31 (26 GET, 1 POST, 2 PUT, 2 DELETE) |
| Requests named by a `###` title line | 27 in the fixtures; the real project has none (bare `###` separators, titles as `#` comments), the count came from a counting error |
| `#` comment lines (excluding `###` lines) | 39 |
| `# @name`, `//` comments | 0 |
| Inline response handlers `> {% ... %}` | 22 |
| `client.test` / `client.assert` | 22 / 22 |
| `response.body` | 26 |
| `client.global.set` | 4 |
| `Authorization: Bearer {{token}}` with the token from a login handler | 2 |
| `Content-Type: application/json` | 1 |
| `{{variable}}` uses | 36 |
| Environments in `http-client.env.json` | 3, flat, 1 key each |
| `http-client.private.env.json` | present |
| Directives, dynamic variables, `$env`, pre-request handlers, OAuth, file bodies | 0 |

One addition: the 404 check uses `response.status` once, which the source project does not use.

## Doc-derived fixtures

Each file covers one item from the verified facts in `docs/concept.md` §11.3.

| File | Requests | Models |
|---|---|---|
| `docs/short-form-get.http` | 2 | A URL-only line is a GET request |
| `docs/separators-and-titles.http` | 4 | `###` separators with and without a title, unnamed requests named by position |
| `docs/request-names.http` | 4 | `# @name`, `# @name =` and two requests with the same `###` title |
| `docs/comments.http` | 1 | `#` and `//` comment lines |
| `docs/in-place-variables.http` | 1 | `@name = value` declarations used in the query |
| `docs/headers.http` | 1 | Several headers, one custom |
| `docs/json-body.http` | 1 | POST with a JSON body, checked through the echoed `body` |
| `docs/multiline-url.http` | 1 | URL continued on indented `?` and `&` lines |
| `docs/handler-from-file.http` | 1 | Response handler from `handlers/check-echo.js` |
| `docs/global-chain.http` | 2 | `client.global.set` and `client.global.get`, the global used in a URL and a header |
| `docs/status-and-headers.http` | 3 | `response.status` for 201 and 404, `response.headers.valueOf`, `client.log` |
| `docs/pre-request-variables.http` | 2 | Pre-request handler with `request.variables.set` over an in-place variable, `client.global.set`, `request.method`, `request.url.getRaw`, `request.headers.findByName`; the next request sees only the global |
| `docs/pre-request-signature.http` | 1 | `crypto.hmac.sha256` and `crypto.sha256` over `request.body.tryGetSubstituted()`, checked against the echoed body hash |
| `docs/pre-request-from-file.http` | 1 | Pre-request handler from `handlers/prepare-request.js` using `crypto.md5` |

Observed `ijhttp` 2025.2 names: unnamed requests are reported as `#n` with their position in the file (`#1`, `#3`), and the two requests titled `Duplicate title` as `Duplicate title#1` and `Duplicate title#2`.

## Dialect fixtures

Synthetic files in the style of other tools, read by `crates/relay-core/tests/dialect_detect.rs`. They are not meant to run: most of their lines are what the portability hints of `relay check` point at, and `rest-client.http` and `httpyac.http` have parse or resolve errors on purpose.

| File | Detected as | Models |
|---|---|---|
| `dialects/rest-client.http` | VS Code REST Client | `# @prompt`, `# @note`, request variables, `{{%name}}`, REST Client system variables, `X-REQUEST-TYPE: GraphQL`, `<@` file body |
| `dialects/httpyac.http` | httpYac | `{{ }}` script blocks, `??` assertions, `@import`, `@ref`, `@loop`, `@no-reject-unauthorized`, other metadata, `$input` prompts, a named response reference, a GraphQL body, a JavaScript expression |
| `dialects/mixed.http` | both | A REST Client request variable next to httpYac `@ref` and `??` |
| `dialects/jetbrains.http` | JetBrains | The portable spelling: `$uuid`, `$timestamp`, `$env.NAME`, a response handler with `client.global.set`; no hints |
