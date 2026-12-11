# relay: implementation plan

> Version 1.3 · November 2026 · companion to `docs/concept.md` (v1.3) · fact-checked against the JetBrains documentation (concept §11.3)
> This document turns the concept into work: decisions, repository layout, milestones with issues and acceptance criteria, the conformance suite, contracts (JSON output, exit codes, errors) and the quality gates.
> Changes in 1.3 (pre-M0 review): engine on `hyper` with platform TLS from M0 (D6, D11), workspace trust (D12, M1-13, M2-15), M0 scoped to the fixture inventory and re-estimated, synthetic fixtures, echo-server based conformance observation, CLI conformance, exit code precedence and error kinds aligned, launch handoff via URL scheme, Homebrew packaging, UI test strategy without WebDriver on macOS.

---

## 1. Ground rules

1. **CLI before GUI.** M0 and M1 build and validate the Rust core through the CLI. The GUI (M2+) consumes a core that already passes the conformance suite.
2. **Measure, then decide.** Performance targets (concept §10) and open UI choices (font, runner placement) are settled with prototypes and numbers, not discussion.
3. **The concept is frozen** until M0 and M2 are done. Changes go into a short "deviations" list at the end of this document and are folded back into the concept afterwards.
4. **Small crates, rule of three.** Start with `relay-core` and `relay-cli`. Split `relay-core` only when a second consumer needs a part of it.
5. **Every machine-readable output carries `schemaVersion`.**
6. **English everywhere** in code, docs, UI source strings and commit messages. German is a translation.
7. **The fixtures decide the scope of M0.** A feature enters M0 only if a fixture uses it.

---

## 2. Decision log

| # | Decision | Status | Consequence |
|---|---|---|---|
| D1 | Name: `relay`, fallback package name `relay-http` | Final | Check availability on crates.io, Homebrew, npm, GitHub org before first release, and which other tools ship a binary named `relay` (PATH collisions); binary is always `relay` |
| D2 | License: MIT | Final | `LICENSE` file, SPDX headers optional, `cargo-deny` allows only MIT-compatible dependencies |
| D3 | UI language: English, German first translation | Final | Message catalog from the first GUI commit; CI fails on missing keys |
| D4 | Stack: Rust core + CLI, Tauri 2 + Svelte 5 + CodeMirror 6 GUI | Final | See §4 |
| D5 | Script engine: QuickJS via `rquickjs` | Final for M0, re-evaluated if the API inventory reveals gaps | Same engine in CLI and GUI; needs an async event loop (timers, `sleep`), a bundled DOM for XML bodies and a Rust-backed Crypto API |
| D6 | HTTP: `hyper` (via `hyper-util`) with a custom connector from M0 | Final | `@no-auto-encoding` needs the request target sent as written, which `reqwest`/`url::Url` cannot do; phase timings need connector hooks. Redirects, cookies (`cookie_store`), decompression and proxy are implemented in the core. Header-name case on HTTP/1 is preserved where hyper allows it, otherwise normalised in conformance |
| D7 | Pre-request handlers in v0.2 | Final unless the M0 fixture inventory shows otherwise | Parser recognises them from day one, execution later |
| D8 | Font (Plex vs. SF) | Decided 2026-11-13: IBM Plex | Plex bundled and the default; Settings › Appearance › Font switches to the system fonts (SF Pro, SF Mono) |
| D9 | Runner placement (replace response panel vs. tab) | Decided 2026-11-12: replace the response panel | Confirm after the first runs in M3; a tab can be added later |
| D10 | Release tooling for the CLI: `cargo-dist` (binaries, checksums, Homebrew formula) | Provisional | Revisit if signing integration with the app bundle needs a custom pipeline |
| D11 | TLS: rustls with `rustls-platform-verifier` | Final | macOS trust store incl. mkcert roots (DDEV); system store on Linux CI; no bundled `webpki-roots` |
| D12 | Workspace trust (concept §12.1) | Final | File references confined to the workspace root; `$env.*` and outside paths need trust (GUI) or flags (CLI) |
| D13 | Launch handoff via `relay://` URL scheme | Decided in M2-09 (65 ms running, 279 ms cold) | Unix socket only if the URL path misses the 100 ms target |
| D14 | Homebrew: CLI as formula, app as cask depending on it | Final | No duplicate `bin/relay` link; cask does not link the bundled CLI |

---

## 3. Repository layout

```
relay/
├── Cargo.toml                 # workspace
├── rust-toolchain.toml        # pinned stable
├── deny.toml                  # cargo-deny: licenses, advisories, bans
├── crates/
│   ├── relay-core/            # library: parse, env, resolve, engine, script, runner, report
│   │   ├── src/
│   │   │   ├── syntax/        # lexer, parser, AST with spans, dialect detection
│   │   │   ├── env/           # env file loading, merging, selection
│   │   │   ├── resolve/       # variable resolution with provenance, dynamic variables, trust checks
│   │   │   ├── engine/        # HTTP execution behind a trait, timings, cookies, redirects, TLS
│   │   │   ├── script/        # rquickjs runtime, client/request/response API
│   │   │   ├── runner/        # orchestration, ordering, cancellation
│   │   │   └── report/        # pretty, JSON (schemaVersion), JUnit
│   │   ├── tests/
│   │   └── benches/
│   └── relay-cli/             # binary `relay` (clap)
├── app/                       # Tauri 2 + Svelte 5 (from M2)
│   ├── src-tauri/
│   └── src/
├── conformance/               # suite comparing relay with ijhttp (see §8)
│   ├── cases/
│   ├── cli-cases/             # flags, exit codes, report locations
│   ├── echo-server/           # small Rust HTTP server that records requests per run
│   └── run.sh
├── fixtures/                  # synthetic .http files modelled on real projects + doc examples
├── docs/
│   ├── concept.md
│   ├── implementation.md
│   ├── cli.md
│   ├── output-schema.md
│   └── script-api.md          # inventory and support status (§6)
└── .github/workflows/
```

### Tooling

| Purpose | Tool |
|---|---|
| Formatting / linting | `rustfmt`, `clippy` (`-D warnings`, selected pedantic lints) |
| Tests | `cargo-nextest`; snapshot tests with `insta` for parser and reports |
| Benchmarks | `criterion` |
| Supply chain | `cargo-deny` (licenses, advisories, duplicate versions) |
| Release (CLI) | `cargo-dist` |
| Frontend | `npm` (see §13), Svelte 5, Vite, CodeMirror 6, Playwright (against the dev server, see §10) |
| Commits | Conventional commits; changelog generated at release |

### Core dependencies (initial)

`tokio`, `hyper` + `hyper-util`, `rustls` + `tokio-rustls` + `rustls-platform-verifier`, `cookie_store`, `async-compression`, `rquickjs`, `serde` + `serde_json` + `serde_yaml`, `clap`, `notify` (from M2), `quick-xml` (JUnit), `uuid`, `rand`, `time`, `thiserror`, `miette` (CLI diagnostics with source spans), `jsonschema` (from M6).

Crate names and APIs are checked against the current versions when M0-01 starts.

---

## 4. Architecture recap (implementation view)

```
            ┌──────────── relay-cli ────────────┐      ┌──────────── app (Tauri) ───────────┐
            │ clap → commands → report renderer │      │ Svelte UI ⇄ Tauri commands/events  │
            └───────────────┬───────────────────┘      └───────────────┬────────────────────┘
                            │                                          │
                            └──────────────► relay-core ◄──────────────┘
   syntax ──► resolve(env, trust) ──► script(pre) ──► engine ──► script(post) ──► runner ──► report
```

Key interfaces in `relay-core` (sketch, names provisional):

```rust
pub struct Workspace { pub root: PathBuf, pub trust: Trust, /* files, env sources */ }

pub fn parse_file(path: &Path, text: &str) -> ParsedFile;          // never fails; errors are diagnostics
pub fn load_env(ws: &Workspace, env: Option<&str>) -> EnvSet;       // public + private, with provenance
pub fn resolve(req: &Request, ctx: &ResolveCtx) -> Result<ResolvedRequest, Vec<Diagnostic>>; // applies trust rules

#[async_trait]
pub trait Engine { async fn send(&self, req: &ResolvedRequest, cancel: CancelToken) -> Result<Response, TransportError>; }

pub struct Runner { /* engine, script runtime, globals, options */ }
impl Runner {
    pub async fn run(&mut self, plan: RunPlan, sink: &mut dyn EventSink) -> RunSummary; // streams events
}
```

- **Events, not return values:** the runner emits `RequestStarted`, `Phase`, `ResponseReceived`, `CheckResult`, `GlobalSet`, `RequestFinished`, `RunFinished`. The CLI renders them as text/JSON; the GUI forwards them over a Tauri channel. One code path for both.
- **Diagnostics carry spans** (file, byte range, line/column) so CLI (`miette`) and GUI (editor markers) show the same errors.
- **`Trust`** is a value passed into resolution: the CLI builds it from flags, the GUI from app data. The core never stores it.

---

## 5. Milestones

Each milestone ends with a short written result: what was measured, what deviated from the concept.

Durations assume focused full-time work. As a side project, plan with a factor of two to three.

### M0 · Compatibility spike (3–4 weeks)

**Goal:** prove that relay produces the same results as `ijhttp` on files that look like the author's real projects.

**Exit criterion:** on 10–20 synthetic fixtures modelled on real `.http` files plus the doc-derived cases, `relay run` and `ijhttp` agree on requests sent, check results and globals set (normalised comparison, §8). Any intentional difference is documented.

Issues:

- [ ] **M0-01 Workspace scaffold.** Cargo workspace, toolchain pin, `deny.toml`, CI (fmt, clippy, nextest on macOS + Linux). *Done when* CI is green on an empty `relay --version`.
- [x] **M0-02 Fixture inventory and synthetic fixtures.** List which syntax, directives, script APIs, auth types and handler kinds the author's real `.http` files use (counts only, no content leaves the projects). Write 10–20 synthetic fixtures that reproduce those patterns with invented hosts, paths, field names and values; no file from a client project is copied, even sanitised, because the repository is public. Add cases derived from the JetBrains documentation. *Done when* fixtures are committed with a README describing what each one models, and the inventory decides what M0 covers (pre-request handlers and interactive OAuth included if fixtures need them, see D7).
- [x] **M0-03 Parser v0.** Requests incl. short-form GET (URL only) and indented multi-line URLs, `###` separators with titles, `# @name` / `# @name =`, comments (`#`, `//`), in-place variables `@x = …`, headers, bodies, body-from-file `< path`, multipart parts, response handlers `> {% %}` and `> file.js`, response redirect `>>` / `>>!`, pre-request handler blocks recognised but not executed, directives recorded (all of them, execution as far as the inventory needs), WebSocket/GraphQL/gRPC requests detected and marked unsupported. `.http` and `.rest` files. Positional request ids (`#1`) and duplicate-name handling as in IntelliJ. Spans for every node. *Done when* all fixtures parse, and a round-trip test (tokens → original text) passes for every fixture.
- [x] **M0-04 Env loading.** `http-client.env.json` and `http-client.private.env.json` with nested JSON values, the `$shared` environment (confirm against the documentation first), lookup in the `.http` file's directory, then parent directories, then the project; environment selection, unknown environment error (`usage.unknown_environment`); `Security.Auth` blocks parsed (used in M1). Public/private override verified against `ijhttp` (documentation is contradictory). *Done when* conformance env cases pass.
- [x] **M0-05 Resolver with provenance and trust.** JSONPath semantics for `{{…}}` (dotted names address nested values, bracket syntax for keys with dots); precedence between environment, global, in-place and per-request variables as observed in `ijhttp` (documented order: environment > global > in-place > per-request; to be confirmed). Dynamic variables (`$uuid`, `$random.uuid`, `$timestamp`, `$isoTimestamp`, `$randomInt`, `$random.integer/float/alphabetic/alphanumeric/hexadecimal/email`; faker classes approximated), `$env.NAME` behind the trust check. File references resolved relative to the `.http` file and checked against the workspace root after following symlinks. Collections detected and reported as "iteration not supported yet". Every resolved value records its source. *Done when* unit tests cover precedence, JSONPath names, missing-variable diagnostics and the trust rules (`resolve.env_not_allowed`, `resolve.path_outside_workspace`).
- [x] **M0-06 Engine v0.** `hyper` behind the `Engine` trait (D6) with rustls and the platform verifier (D11): methods, headers, bodies (incl. file bodies and multipart), `Authorization: Basic user password` encoding, request target sent as written with `@no-auto-encoding`, redirects on/off, connect and read timeouts (60 s defaults), phase timings, total duration, response bytes, gzip/br decoding, cookie jar per run with `@no-cookie-jar`, response redirect to file (`>>`, `>>!`) inside the workspace. Digest challenge handling only if the inventory needs it, otherwise M1. *Done when* echo-server tests pass, including one against a certificate from a locally generated root CA in the trust store.
- [x] **M0-07 Script runtime v0.** `rquickjs` context per request with an async event loop; `client.test`, `client.assert`, `client.log`, `console.log`, `client.global.set/get`, `response.body` (parsed JSON or text), `response.status`, `response.headers.valueOf/valuesOf`, `jsonPath()`, `await sleep()`, `setTimeout`/`clearTimeout`. Unsupported members raise `script.unsupported_api`. Time and memory limits. *Done when* doc-derived handler cases pass.
- [x] **M0-08 Runner + reports.** Sequential execution in file order, globals shared across the run, pretty output, JSON (`schemaVersion: 1`), JUnit XML at `reports/report.xml`, exit code precedence (§9). *Done when* reports validate against `docs/output-schema.md` and JUnit is accepted by a CI test reporter.
- [x] **M0-09 Conformance harness.** Echo server that records every request (method, raw target, headers in received order and case, body hash) per run, keyed by a run id header. An instrumentation handler appended to each case reports `client.global` values to the echo server after the case's own handlers, because `ijhttp` only writes JUnit. Runner script that executes each case with `ijhttp` (Docker image `jetbrains/intellij-http-client`) and with `relay`, a normaliser (dynamic values such as `$uuid`, `$timestamp`, faker output replaced by placeholders, volatile headers dropped) and a diff. *Done when* the harness runs locally and in CI and one deliberately broken case fails.
- [x] **M0-10 Script API inventory.** Fill §6 from the JetBrains documentation and the fixture inventory; mark what M0 covers. *Done when* every API member has a priority.

Moved out of M0 compared with 1.2: baseline benchmarks (now M1-14), Digest auth unless needed (M1-15), proxy support (M1-16).

### M1 · CLI (3–4 weeks)

**Exit criterion:** relay replaces `ijhttp` in one real CI pipeline.

- [ ] **M1-01 Command surface.** `open`, `run`, `send`, `check`, `import curl`, `completions`, `--version`, `--help` (concept §8.1, §8.2). Bare paths map to `open`; subcommand names win over paths.
- [x] **M1-02 Flags.** `ijhttp`-compatible: `--env`, `--env-file`, `--private-env-file`, `-V name=value`, `-P name=value`, `-L HEADERS|VERBOSE`, `--report` (JUnit at `reports/report.xml`), plus the aliases `-v`, `-p`, `-r`, `--env-variables`, `--private-env-variables` and an ignored `--no-progress`. relay additions: `--report json`, `--json`, `--bail`, `--yes`, `--production-pattern`.
- [x] **M1-03 Exit codes and error taxonomy** (§9), including precedence when several kinds of failure occur. Tests for each code.
- [x] **M1-04 Output modes.** TTY detection, `NO_COLOR`, `CI=true`, plain output when piped, `--raw` for `send`.
- [x] **M1-05 Cancellation.** `Ctrl+C` stops after the current request, prints a partial summary, exit 130.
- [x] **M1-06 Diagnostics.** `miette` rendering with source snippets for parse/resolve errors.
- [x] **M1-07 cURL import.** Parse common cURL flags (`-X`, `-H`, `-d`, `--data-raw`, `-F`, `-u`, `--url`), output `.http` text.
- [x] **M1-08 Copy as cURL.** `relay send … --as-curl`.
- [x] **M1-09 Release pipeline.** `cargo-dist`: macOS (universal), Linux binaries, checksums, Homebrew formula (fallback name if needed, D14).
- [x] **M1-10 OAuth 2.0 (non-interactive).** `{{$auth.token("id")}}` and `{{$auth.idToken("id")}}` from `Security.Auth`: types `Mock` and `OAuth2` with Client Credentials and Password grants, token cache per run, custom request parameters/headers. A CLI capability `ijhttp` does not offer. Interactive grants (Authorization Code + PKCE, Device, Implicit) follow in the GUI via the system browser and a loopback redirect.
- [x] **M1-11 Remaining P1 script API.** `client.global.isEmpty/clear/clearAll`, `client.global.headers.set/clear`, `client.exit`, `client.variables.*`, `response.contentType`, `response.cookies()`/`cookiesByName()`, `request.environment.get`, XML bodies as DOM `Document` (bundled DOM).
- [x] **M1-12 Docs.** `docs/cli.md`, README with trust commitments (concept §3.4), migration note for `ijhttp` users (binary swap, `--allow-env`, exit codes).
- [x] **M1-13 Trust and production flags.** `--allow-env`, `--allow-env NAME,…`, `--allow-outside-workspace`; production guard in the CLI (concept §8.2.1): prompt on a TTY, `--yes` otherwise, `usage.production_confirmation_required`. Masking of `$env.*` values in all outputs.
- [x] **M1-14 Baseline benchmarks.** Parse (1,000-line file), resolve, script execution, `relay --version` startup, per-request overhead vs. `curl`. *Done when* numbers are recorded in `docs/benchmarks.md`.
- [x] **M1-15 Digest auth** (if not done in M0).
- [x] **M1-16 Proxy.** `HTTP(S)_PROXY`/`NO_PROXY` in the CLI; macOS system proxy settings for the app (M2).
- [x] **M1-17 CLI conformance.** `conformance/cli-cases/`: the same invocation against `ijhttp` and `relay` compares flags accepted, report location and exit status for pass, failed check, transport error and parse error. Intentional differences listed with reasons.

### M2 · GUI MVP (5–7 weeks)

**Exit criterion:** two weeks of daily use without falling back to the IDE for requests.

- [x] **M2-01 App scaffold.** Tauri 2 + Svelte 5 + Vite; window with overlay title bar; native menu skeleton; message catalog (en, de); `NSLocalNetworkUsageDescription` in `Info.plist`.
- [x] **M2-02 IPC contract.** Tauri commands (open workspace, send, run, cancel, set env, set trust), event channel for runner events, custom protocol `relay-body://` for response bodies. Documented in `docs/ipc.md`. A typed IPC mock for UI tests lives next to the contract.
- [x] **M2-03 Workspace & file watching.** `notify` with debounce, ignore rules (concept §6.7), outline per file, external-change conflict detection.
- [x] **M2-04 Editor.** CodeMirror 6 with a Lezer grammar for `.http`, embedded JSON/JS highlighting, variable highlighting, gutter/inline send action. Outline, request boundaries and diagnostics come only from the core; the Lezer grammar highlights and is tested against the same fixtures.
- [x] **M2-05 Main view v2.** Layout per design (three columns, collapsible sidebar ⌘B and response panel), response header with resolved URL and history `‹ n / m ›`, body/header/raw tabs, body view switcher (JSON/text/hex, source/preview for HTML/XML, image preview), collapsed checks line, timing on demand, "Test file" entry in the tab bar, sidebar badges (request count + last-run glyph ✓/✕/–). No Text/Form toggle and no "Diff to previous" tab in this build.
- [x] **M2-05b Tabs.** Shrinking tabs with ellipsis, folder suffix for duplicate names, "+n" overflow menu with search, preview tab, dirty dot, `⌘W`/`⌘⇧T`/`⌘1–9`, context menu.
- [x] **M2-07 Environments.** Switcher (⌘E), 2 px title line, production detection pattern, confirmation with `⇧⌘↵` for writing methods (plain `↵` and `⌘↵` ignored while it is shown), missing-variable blocking with actions.
- [x] **M2-08 History store.** Per request, capped, bodies truncated above threshold; `[` / `]` navigation.
- [x] **M2-09 Launch from CLI.** *(median 65 ms running, 279 ms cold, see docs/benchmarks.md)* `relay://open` URL scheme as the only handoff path (D13); measure against < 100 ms with app running and < 500 ms cold; add the `0600` Unix socket only if the measurement misses.
- [x] **M2-10 States for MVP features.** All applicable rows of concept §6.7 (empty folder, no selection, sending/cancel, refused, timeout, TLS, large body, binary/image, HTML, redirects, syntax error, script error, external conflict, untrusted workspace).
- [x] **M2-11 Window variants.** Light/dark tokens with signal colours at ≥ 3:1 against all surfaces, narrow layout (< 1100 px), increased contrast, reduced motion, text size.
- [x] **M2-12 cURL paste.** Paste cURL into editor → converted request.
- [x] **M2-13 Decide D8 and D9** with the running prototype; record results. *(D9: replace the response panel; D8: IBM Plex, system fonts selectable in the settings)*
- [x] **M2-14 Performance check** *(see docs/benchmarks.md; idle memory meets the target at the median, the WebKit GPU process spikes above it)* against concept §10; record numbers. Memory is the sum of the app process and its WebKit processes, measured with `footprint`.
- [x] **M2-15 Workspace trust UI.** Prompt listing blocked `$env.*` names and outside paths, "Trust this folder", revoke in settings, trust stored per workspace in app data.

(M2-06 from 1.2, the switch to `hyper` for phase timings, is obsolete: the engine uses `hyper` from M0.)

### M3 · Runner (2 weeks)

- [x] **M3-01** Runner view per design (live progress, grouped results, "failures only", copyable CLI command incl. trust flags, "‹ Response" / `⎋` back to the response panel).
- [x] **M3-02** Run file/folder (⌘⇧R), cancel, re-run failed.
- [x] **M3-03** JUnit export from the GUI.

### M4 · Polish & release 0.1 (2–3 weeks)

- [x] **M4-01** Native menus complete, shortcuts audit (concept §6.3), settings window (⌘,) with the sections of concept §6.9 as far as MVP features exist (no API specs before M5, no `ijhttp` cross-check), including About with conformance baseline and local `ijhttp` detection.
- [x] **M4-02** Command palette (⌘K) with requests, commands, variables.
- [x] **M4-03** First-launch window, "install command line tool" (skipped when a Homebrew install exists).
- [x] **M4-04** Accessibility pass: keyboard-only, VoiceOver, contrast in all themes, no information by colour alone.
- [x] **M4-05** Opt-in update check, Homebrew cask that depends on the formula (D14).
- [ ] **M4-06** README, docs site (optional), screenshots, release notes.

### After 0.1

| Milestone | Content |
|---|---|
| v0.2 | Pre-request handlers; VS Code REST Client and httpYac dialect detection with portability hints |
| M5 · Spec read (done 2026-11-12) | Spec detection, matching, docs tab, hover descriptions, completion (concept §7) |
| M6 · Spec checks (done 2026-11-12) | Schema validation (`jsonschema`), coverage, `--spec` / `--spec-strict` |
| Later | Form view, variables screen and "Diff to previous" done 2026-11-12; "Cross-check with ijhttp", Postman/HAR/Insomnia/OpenAPI import, protocols |

---

## 6. Script API inventory

Source: JetBrains documentation, checked November 2026 (concept §11.3). Behaviour details still have to be confirmed against `ijhttp`; priority reflects expected use in real files and is adjusted by the M0 fixture inventory.

| Member | Purpose | Priority | Milestone |
|---|---|---|---|
| `client.test(name, fn)` | Named test, executed after the handler | P0 | M0 |
| `client.assert(cond, message)` | Assertion | P0 | M0 |
| `client.log(text)`, `console.log(...)` | Script output | P0 | M0 |
| `client.global.set/get` | Variables across requests | P0 | M0 |
| `client.global.isEmpty/clear/clearAll` | Global housekeeping | P1 | M1 |
| `client.global.headers.set/clear` | Headers applied to subsequent requests | P1 | M1 |
| `client.exit()` | Stop handler execution | P1 | M1 |
| `client.variables.environment/global/file/request` | Unified variable access | P1 | M1 |
| `response.body` | JSON object, string, DOM `Document` (XML) or text stream | P0 (JSON, text) · P1 (XML) · P3 (streams) | M0 / M1 / later |
| `response.status` | Status code | P0 | M0 |
| `response.headers.valueOf/valuesOf` | Header access | P0 | M0 |
| `response.contentType.mimeType/charset` | Content type | P1 | M1 |
| `response.cookies()`, `response.cookiesByName(name)` | Cookies from `Set-Cookie` | P1 | M1 |
| `request.variables.get/set` | Per-request variables (pre-request) | P1 | v0.2 |
| `request.environment.get(name)` | Environment value | P1 | M1 |
| `request.url`, `request.body`, `request.headers`, `request.method` | Request inspection (raw/substituted in pre-request) | P2 | v0.2 |
| `request.iteration()`, `request.templateValue(i)` | Collection iteration | P2 | later |
| `jsonPath(value, expr)` | JSONPath helper | P0 | M0 |
| `await sleep(ms)`, `setTimeout`, `clearTimeout` | Timing | P1 | M0 |
| Crypto API (`crypto.sha256()`, `crypto.hmac.sha256()` …) | Signatures in pre-request scripts | P2 | v0.2 |
| `response.body.onEachLine/onEachMessage` | Streams, WebSocket, GraphQL | P3 | later |

Rule: anything not implemented produces `script.unsupported_api` with the member name and the line, never a silent pass.

---

## 7. Output contract (JSON, `schemaVersion: 1`)

Draft, to be finalised in M0-08 and published as `docs/output-schema.md` with a JSON Schema file.

```json
{
  "schemaVersion": 1,
  "tool": { "name": "relay", "version": "0.1.0" },
  "run": {
    "startedAt": "2026-11-20T09:14:03Z",
    "durationMs": 2410,
    "environment": "staging",
    "workspace": "/Users/me/Sites/typo3-pulse",
    "status": "failed",
    "exitCode": 1,
    "counts": { "requests": 11, "passed": 9, "failed": 1, "skipped": 1, "errors": 0 }
  },
  "results": [
    {
      "id": "api/pages.http#create-page",
      "file": "api/pages.http",
      "line": 40,
      "name": "Seite anlegen",
      "request": { "method": "POST", "url": "https://staging.pulse.test/api/v1/pages" },
      "response": { "status": 403, "durationMs": 88, "sizeBytes": 61 },
      "checks": [
        { "name": "Seite wurde angelegt", "status": "failed",
          "message": "expected response.status === 201", "line": 52 }
      ],
      "globalsSet": [],
      "error": null
    }
  ]
}
```

Rules: additive changes keep `schemaVersion`; removals or semantic changes bump it. Secrets from the private env file and values from `$env.*` are masked in all outputs unless `--show-secrets` is given.

---

## 8. Conformance suite

**Purpose:** guarantee that relay behaves like the JetBrains HTTP Client on the same files.

```
conformance/cases/<case-name>/
├── requests.http
├── http-client.env.json          # optional
├── http-client.private.env.json  # optional
├── case.toml                     # env name, expected differences, tags, normalisation rules
└── expected/                     # optional golden output (normalised)
```

**Flow per case**

1. Start the echo server. It returns method, path, headers and body as JSON, supports configurable status/latency via query parameters, and records every request it receives per run id (`X-Conformance-Run` header added by the harness through a `-V`/env variable).
2. Append the instrumentation handler to the last request of the case: it posts the values of all `client.global` keys named in `case.toml` to the echo server, so globals become observable for both tools.
3. Run `ijhttp` (Docker image `jetbrains/intellij-http-client`, `-D` to reach the host's `localhost`; on Linux add `--add-host host.docker.internal:host-gateway`) with `--report`. Cases for features `ijhttp` does not support (OAuth 2.0, SSL configuration, trust rules) are compared against documented behaviour and golden files instead.
4. Run `relay run --json` (with `--allow-env` where the case uses `$env.*`).
5. Normalise both: request order, method, raw request target, sent headers (minus volatile ones; header-name case compared case-insensitively unless the case tests it), body hash, check names/results from JUnit and JSON, globals from the echo-server record; dynamic values replaced by typed placeholders (`<uuid>`, `<timestamp>`, `<faker:name>`).
6. Diff. A difference fails the case unless listed in `case.toml` under `expected_differences` with a reason.

**Case groups:** syntax (separators, comments, names, directives, `.rest`), variables (precedence, missing, dynamic, `$shared`), env files (lookup, private override, unknown env), bodies (JSON, form, multipart, from file), handlers (tests, asserts, globals chain, exceptions), redirects, timeouts, cookies, TLS (local root CA), synthetic project fixtures. CLI cases (M1-17) live in `conformance/cli-cases/`.

**CI:** on every PR (relay side against stored golden outputs) and weekly with a fresh `ijhttp` run to detect upstream changes.

---

## 9. Exit codes and error taxonomy

| Exit code | Meaning |
|---|---|
| 0 | All requests sent, all checks passed |
| 1 | At least one check failed (or schema deviation with `--spec-strict`) |
| 2 | Transport error (DNS, connect, TLS, timeout) in at least one request |
| 3 | Parse or resolve error (syntax, missing variable, missing file, trust rule) in at least one request |
| 64 | Usage error (unknown flag, unknown environment, ambiguous request name, production confirmation missing); detected before any request is sent |
| 130 | Interrupted (Ctrl+C) |

Precedence when a run ends with several kinds of failure: `3` > `2` > `1`. `64` and `130` end the run on their own.

Error kinds (stable identifiers, used in JSON output and GUI states). The prefix determines the exit code:

| Kind | Exit | Examples |
|---|---|---|
| `parse.*` | 3 | `parse.header_missing_colon`, `parse.unclosed_handler` |
| `resolve.*` | 3 | `resolve.missing_variable`, `resolve.missing_file`, `resolve.env_not_allowed`, `resolve.path_outside_workspace`, `resolve.nesting_too_deep`, `resolve.unwritable_file`, `resolve.unknown_auth`, `resolve.unsupported_auth_grant`, `resolve.auth_failed` |
| `transport.*` | 2 | `transport.dns`, `transport.refused`, `transport.tls_untrusted`, `transport.tls`, `transport.timeout`, `transport.invalid_url`, `transport.invalid_request`, `transport.too_many_redirects`, `transport.body_too_large`, `transport.insecure_redirect`, `transport.proxy`, `transport.setup`, `transport.io` |
| `script.*` | 1 | `script.exception`, `script.timeout`, `script.unsupported_api` (reported as a failed check of that request) |
| `usage.*` | 64 | `usage.unknown_environment`, `usage.unknown_request`, `usage.ambiguous_request`, `usage.invalid_curl`, `usage.unwritable_file`, `usage.unknown_flag`, `usage.production_confirmation_required`, `usage.env_file_outside_workspace`, `usage.no_requests` |

---

## 10. Quality gates

**Definition of done (every issue)**

- Tests added (unit, snapshot or conformance case as appropriate).
- `fmt`, `clippy`, `nextest`, `cargo-deny` green.
- User-facing strings in the catalog (GUI) or `docs/cli.md` (CLI).
- No new network access without an explicit user action.
- No new way to read files outside the workspace or the environment without going through the trust check.
- Deviations from the concept recorded in §13.

**Performance gates** (from M2, checked before each release; targets from concept §10)

| Check | How |
|---|---|
| CLI startup | `hyperfine 'relay --version'` |
| Request overhead | echo server, `hyperfine` relay vs. curl, 100 requests |
| Parse / script | `criterion` benches, regression threshold 10 % |
| App cold start / handoff | scripted launch with timestamps from the app log |
| Memory | `footprint` summed over the app and its WebKit processes on a reference workspace |

**UI test gates** (from M2). WKWebView has no WebDriver, so the macOS app cannot be driven by Playwright (confirm against the current Tauri documentation in M2-01):

| Layer | How |
|---|---|
| Main flows (open, send, run, switch environment, production guard, trust prompt) | Playwright against the Vite dev server with the typed IPC mock |
| App smoke test | `tauri-driver` on Linux CI |
| macOS specifics (menus, title bar, URL handoff, keychain TLS) | Manual checklist before each release |

**Accessibility gates** (from M2): keyboard-only walkthrough of main flows, VoiceOver labels for all icon buttons, contrast check in light, dark and increased contrast (text ≥ 4.5:1, signal fills and focus rings ≥ 3:1), no state carried by colour alone.

---

## 11. CI/CD

| Workflow | Trigger | Jobs |
|---|---|---|
| `ci.yml` | PR, main | fmt, clippy, nextest (macOS, Linux), cargo-deny, conformance against golden outputs |
| `conformance-upstream.yml` | weekly | fresh `ijhttp` run (request and CLI cases), opens an issue on differences |
| `bench.yml` | main, manual | criterion + hyperfine, results as artifact |
| `cli-release.yml` | tag `cli/v*` | cargo-dist build, checksums, formula pushed to the tap |
| `app.yml` | PR touching `app/` (from M2) | lint, typecheck, Playwright against the dev server, `tauri-driver` smoke test on Linux, i18n key check |
| `app-release.yml` | tag `app-v*` (from M4) | universal build, DMG and zip on the GitHub release; the cask update once the tap token exists. Never signed or notarised |

Shared steps can reuse existing reusable GitHub Actions workflows where they fit.

---

## 12. First weeks (M0 schedule)

| Week | Work |
|---|---|
| 1 | M0-01 scaffold and CI; reserve names (crates.io/GitHub), check binary collisions; M0-02 fixture inventory and synthetic fixtures; M0-10 script API inventory draft |
| 1–2 | M0-03 parser with spans and round-trip tests |
| 2 | M0-04 env loading, M0-05 resolver with trust rules |
| 2–3 | M0-06 engine on `hyper` with platform TLS, echo server with request recording |
| 3 | M0-07 script runtime |
| 3–4 | M0-08 runner and reports; M0-09 conformance harness with instrumentation handler, first full comparison |
| 4 | Write M0 result: matches, gaps, deviations, what the inventory moved into or out of scope |

---

## 13. Deviations from the concept

Entries as `date · area · deviation · reason`; folded back into the concept after M0 and M2.

- 2026-11-10 · M0 scope · The fixture inventory (one real project, 4 files, 31 requests) uses only `###` titles, `#` comments, `GET`/`POST`, headers incl. `Authorization: Bearer {{token}}`, one JSON body, inline response handlers with `client.test`, `client.assert`, `client.global.set`, `response.body`, and flat env files with a private file. No directives, dynamic variables, pre-request handlers, OAuth, file bodies or `$env`. M0-06 and M0-07 therefore cover only this subset plus `response.status`; directive execution, Digest, `>>`/`>>!` and multipart move to M1. The parser (M0-03) still recognises the full syntax. · A broader inventory (more projects) can pull features back into M0.
- 2026-11-10 · Request ids · `ijhttp` 2025.2 numbers duplicate titles among the duplicates (`Duplicate title#1`, `Duplicate title#2`), not by file position as concept §6.7 and §11.3 say; unnamed requests use their 1-based file position (`#3`). relay follows `ijhttp`. · Observed while validating the fixtures.
- 2026-11-10 · Engine · hyper 1.12 cannot preserve header-name case through a public API, so relay sends title case (`X-Api-Key`), and repeated header names are written together at their first position. HTTP/1.1 only, one connection per request. The conformance normaliser compares header names case-insensitively and repeated headers as groups. · `preserve_header_case` needs a crate-private extension.
- 2026-11-10 · Env lookup · `ijhttp` 2025.2 does not look up env files (`-e` without `--env-file` is an error); relay keeps the lookup next to the `.http` file and its parents as specified. · relay is a superset here.
- 2026-11-10 · Variable precedence · Observed in `ijhttp` 2025.2, highest first: in-place, global, `-P`, private file, `-V`, public file. Private values replace public ones without deep merge; `$shared` has no effect. relay follows this; the documented order is wrong. Details and probes in `crates/relay-core/src/resolve/mod.rs`. · Confirms the open point in §14.
- 2026-11-10 · Missing variables · `ijhttp` sends `{{name}}` literally; relay fails the request with `resolve.missing_variable` (concept §6.7 "send blocked"), except inside file bodies, where it keeps the literal like `ijhttp`. · Intended difference.
- 2026-11-10 · URL encoding · relay reproduces `ijhttp`'s default encoding (space as `%20` in the path, query re-encoded like `java.net.URLEncoder`) and `@no-auto-encoding`, but always percent-encodes non-ASCII, keeps odd queries in the URL and sends binary file bodies unchanged. · hyper rejects raw UTF-8 targets; `ijhttp` corrupts binary bodies.
- 2026-11-10 · Script API · `ijhttp` 2025.2 (GraalJS) has no `sleep`, `setTimeout`/`clearTimeout`, top-level `await`, `response.cookies`, `client.variables` or `crypto`; relay implements the timing helpers as JetBrains documents them and reports the rest as `script.unsupported_api`. `client.test` only registers tests, they run after the handler body; a failing `client.assert` outside a test stops the handler and discards its globals; globals persist across files in one run. · Observed with probes, see `crates/relay-core/src/script/mod.rs`.
- 2026-11-10 · Default headers · relay sends `Accept: */*` unless the request sets `Accept`, as `ijhttp` does; `Accept-Encoding` is not sent because M0 does not decode compressed bodies. · Found by the conformance suite, the only difference across all 21 cases.
- 2026-11-10 · M0 result · `conformance/run.sh`: 21 of 21 cases match `ijhttp` 2025.2 (synthetic project and doc fixtures plus rule cases). Open for M0: CI run (M0-01), Docker mode of the harness. · Exit criterion met on synthetic fixtures; a run on the real project files is up to the author.
- 2026-11-10 · M0 result, real project · On the author's real project (4 files, 27 requests, against its stage environment) relay and `ijhttp` 2025.2 both report 27 requests and 9 failed tests, with the same failures at the same lines and messages where both outputs were compared. The failures come from the data, not from either tool. The fixture inventory had counted titles that the real files do not have (bare `###` separators); the fixtures keep their titles and the README says so. · M0 exit criterion met on real files.
- 2026-11-10 · Trust boundary · The workspace root for trust checks is computed per `.http` file (nearest `.git`, else the file's folder) and narrowed to the package folder below `vendor/` or `node_modules/`; discovered env files must resolve inside it. A run without any request is a usage error. · `/k-check` security review: a dependency's `.http` file could read the project's `.env`; an empty folder run was a false green in CI.
- 2026-11-10 · Redirects · relay refuses redirects from https to http (`transport.insecure_redirect`) and drops `Proxy-Authorization` cross-origin; `ijhttp` behaviour for downgrades is unverified. · Headers and bodies sent over TLS must not continue in plain text.
- 2026-11-10 · Production guard · The production pattern is a `|`-separated list of whole words (`prod|production|live`), matched case-insensitively between non-alphanumeric boundaries, not a regex: `prod-eu` and `eu_live` match, `product` and `preprod` do not. A declined prompt also exits 64 with `usage.production_confirmation_required`. · Avoids a regex dependency and keeps the concept's notation.
- 2026-11-10 · Masking · Secrets are masked by value (and their URL-encoded forms), not by position, with a 4-character minimum; a secret copied into a global by a script is not masked. · The URL is re-encoded after substitution, so positions do not survive.
- 2026-11-10 · Cookies · One cookie jar per run, shared across files and redirect hops (Domain, Path, Expires, Max-Age, Secure; no public suffix list, so a Domain without an inner dot is refused). `@no-cookie-jar` only stops storing that response's cookies and still sends stored ones, as `ijhttp` does. relay keeps host-only cookies with their host; `ijhttp` also sends cookies from `localhost` to `127.0.0.1`. · Observed with probes.
- 2026-11-10 · Script API M1 · `client.variables` and `response.cookies*` are missing in `ijhttp` 2025.2 and stay unsupported; `client.exit` exists there and is implemented with its semantics; `client.global.headers.clear` is a relay addition. XML bodies use an own parser (about 16 KB of binary): malformed XML stays text (`ijhttp` parses leniently) and qualified names such as `a:x` match. · Resolves the open DOM question in §14.
- 2026-11-10 · send and check · `relay send` runs no response handlers and asks the production guard like `run`; `--as-curl` prints secrets unmasked with a warning on stderr, because copying the command is its purpose. `relay check` treats a missing variable as a warning when an earlier handler in the same run contains `client.global.set("name"`. · Decisions while building M1-01, -07, -08.
- 2026-11-10 · Output · Colours only on a terminal without `NO_COLOR` and with `CI` not `true`; `--color auto|always|never` overrides. Plain output is byte-identical to the uncoloured one. Diagnostics show a source snippet when the style allows it. `-L BASIC|HEADERS|VERBOSE` logs each exchange with `>`/`<` lines; relay's BASIC adds the status line (`ijhttp` prints only the request line), and `# @no-log` has no effect on the CLI log, as in `ijhttp`. · Observed with probes where `ijhttp` has the feature.
- 2026-11-10 · Cancellation · The first Ctrl+C stops after the current request, prints the partial summary with `cancelled, N requests not run`, writes requested reports and exits 130; a second Ctrl+C exits 130 at once. · Concept §8.2.1.
- 2026-11-10 · Response redirect · `>>` picks the first free name (`out.json`, `out-1.json`, …), `>>!` overwrites; every response is written, errors included, as in `ijhttp`. Paths are trust-checked before sending and written via temp file and rename, never through a symlink. `{{$projectRoot}}` is the trust root and `{{$historyFolder}}` is `<trust root>/.idea/httpRequests`; `ijhttp` maps both to the file's folder. A failed write is `resolve.unwritable_file`, the response is kept. · Safety over parity for the two predefined variables.
- 2026-11-10 · OAuth · A token pre-pass before `resolve` acquires `$auth.token`/`$auth.idToken` (Mock, Client Credentials, Password), cached per run per auth id while the resolved settings are equal and `expires_in` has not passed; tokens are secrets. Assumptions (no `ijhttp` to compare): `basic` sends `client_id:client_secret` unencoded, `Acquire Automatically` and refresh tokens are ignored, custom parameters with `Use: Everywhere` apply to the token request only, `$auth.*` inside `< file` bodies is not acquired, auth configs from the private env file win for the same id. `relay check` reports unacquired tokens as warnings. · Details in `crates/relay-core/src/auth/mod.rs`.
- 2026-11-10 · Basic and Digest · `Authorization: Basic user password` (exactly two tokens after case-sensitive `Basic`) is sent base64-encoded, as `ijhttp` does; for `basic …` relay sends the header as written while `ijhttp` drops it. `ijhttp` 2025.2 sends `Digest user password` literally, password in clear text, and never answers a challenge; relay sends no credentials first and answers one Digest challenge (MD5, SHA-256, `-sess`, `qop=auth`) on the same origin. Reports and `--as-curl` show the shorthand as written. · Security over parity.
- 2026-11-10 · Proxy · `http(s)_proxy`, `all_proxy` (lowercase wins) and `no_proxy` (hosts, suffixes, `*`, IPs; no CIDR); only `http://` proxy URLs, default port 80; https through `CONNECT`. macOS system proxy settings are not read by the CLI. · M1-16.
- 2026-11-10 · Multipart · relay re-encodes `multipart/form-data` bodies like `ijhttp` (CRLF on structural lines, normalised part headers with computed `content-length`, `*/*` default type, `charset=UTF-8` for text parts, `--B--\r\n` ending, `< file` parts trust-checked) but keeps the boundary written in the file instead of `ijhttp`'s random hex boundary, drops a preamble and substitutes variables in part headers too. Bodies count as form-data when a part has `Content-Disposition: form-data`. The conformance normaliser must ignore the boundary before multipart cases are added. · `ijhttp`'s boundary is random, so no client can match it byte for byte.
- 2026-11-10 · Release · cargo-dist 0.34 builds per-target archives for macOS (aarch64, x86_64) and Linux (x86_64, aarch64) plus a shell installer and a Homebrew formula `relay` in the tap `konradmichalik/homebrew-tap`; no universal macOS binary. Release tags are `cli/v0.1.0` (`tag-namespace = "cli"`), because dist rejects `cli-v0.1.0`; the workflow is `.github/workflows/cli-release.yml`. Homebrew publishing stays off until the `HOMEBREW_TAP_TOKEN` secret exists. Names: crates.io `relay` and `relay-cli` are taken, `relay-http` is free; Homebrew formula `relay` is free, but the cask `relay` is taken, so the app cask needs another name (e.g. `relay-http`). · Replaces §11 `release-cli.yml` and the `cli-v*` pattern.
- 2026-11-10 · CLI parity with ijhttp · `conformance/run.sh --cli` (32 cases) compares the CLIs. Same: `--env`/`-e`, `--env-file`, `--private-env-file`, `-V`, `-P`, `-L`/`--log-level`, `--report` to `reports/report.xml`, per-request outcomes and tests in JUnit. Different: relay needs the `run` subcommand (concept §8.2 promised a pure binary swap; bare paths are reserved for `relay open`), finer exit codes (2, 3, 64 where `ijhttp` uses 1 or 2), strict parsing (malformed headers and unclosed handlers fail), `$env` needs `--allow-env`, env files are found without `--env-file`, `--report=<dir>` is read as a format, JUnit suite and class names differ and relay writes no `Response Handler` testcase. The short `ijhttp` aliases (`-v`, `-p`, `-r`, `--env-variables`, `--private-env-variables`, `--no-progress`) are accepted, and every request gets a `Response` testcase as in `ijhttp`. Tables in `conformance/README.md`. · Measured.
- 2026-11-10 · Benchmarks · All CLI-side targets of concept §10 are met on an M4 Pro (`docs/benchmarks.md`): `relay --version` about 3 ms, full parse of 1,000 lines 151 µs, handler 0.64 ms, about 0.4 to 1.1 ms overhead per request against curl, `fixtures/project` in 39 ms versus 4.7 s with `ijhttp`. Numbers come from a loaded machine and are not yet regression baselines. · M1-14.
- 2026-11-10 · Ownership · relay is a private project of Konrad Michalik; resolves the open point in §14.
- 2026-11-11 · Frontend tooling · npm instead of pnpm (pnpm is not installed; a global install needs approval), lock files committed. TypeScript 6, because svelte-check 4.7 does not accept 7. Tauri 2.12. macOS minimum 13.0 to match the Vite target `safari16`. The native menu reads the same message catalog as the webview. · Tooling availability.
- 2026-11-11 · Licenses · `deny.toml` allows MPL-2.0 for the unmodified Tauri dependencies cssparser, cssparser-macros, selectors, dtoa-short and option-ext, and CC0-1.0 for `notify`, each as a per-crate exception; RUSTSEC-2024-0370 (`proc-macro-error`, unmaintained, Linux GTK chain only) is ignored. · Owner decision; MPL-2.0 is file-level copyleft and new MPL crates still fail.
- 2026-11-11 · Dark tokens · Dark signal text colours `warn-text` `#F0A84B` and `risk-text` `#FF7B7F` are not on the board (only `ok-text` `#3DD68C` is); fills keep their light values (≥ 3.9:1 on dark surfaces). To be checked in M2-11. · Board gap.
- 2026-11-11 · Workspace scan · The workspace skips all of `var/` (not only `var/cache`, concept §6.7) so CLI and app share one list: `node_modules`, `vendor`, `target`, `var` and hidden folders. Only `.gitignore` files count, also outside Git; `.git/info/exclude` and global excludes do not, so scans and the "private env not gitignored" warning are the same on every machine. The watcher classifies created/changed/removed from its own file list, because FSEvents event kinds are unreliable. File watching is the cargo feature `watch`, off for the CLI. · One shared ignore list, reproducible scans.
- 2026-11-11 · Runner events · There is no live `Phase` event: the engine measures phase timings only after the response is complete, so they travel as `timings` in `responseReceived`. `globalSet` carries the name, not the value. Response bodies are not part of serialised events (planned: `relay-body://`). A single Send runs in a fresh session. · No streaming phase hooks in the engine; a global can hold a secret.
- 2026-11-11 · History · Stored masked like the JSON report (URL, header values, UTF-8 bodies; binary bodies as received), one folder per request key hash with `index.json` and raw `.body` files, position 1 is the newest, 50 entries and 1 MiB bodies by default. · Concept §7 and §12; avoids rewriting up to 50 MiB on every append.
- 2026-11-11 · Editor grammar · JSON in bodies is detected from the body's first character (`{` or `[`), because the grammar cannot read `Content-Type`. The grammar knows `<> file` (response reference) and `<@ file` (include with variables); the core treats both as body text, which is a gap in the core. · Highlighting only; outline and diagnostics stay in the core.
- 2026-11-11 · M1 exit criterion · No real pipeline runs `ijhttp`: the candidate project (ver.di) runs its `.http` files only by hand in the IDE. The M0 run against its stage system (27 requests, identical results to `ijhttp`) stands in for "replaces ijhttp in one real CI pipeline" until a project with an `ijhttp` job exists. · No pipeline to replace.
- 2026-11-11 · App session and history · Globals and cookies persist across sends and runs of one window until another folder is opened (`RunSession`, `Runner::execute_in`), as in the IDE. History is shown oldest first so the newest response is `m / m`; `# @no-log` requests are not stored. · Owner decision.
- 2026-11-11 · App file access · `readFile`, `saveFile` and `externalChange` reach only files inside the open folder, symlinks resolved; every workspace runs untrusted until M2-15 (`$env.*` and outside paths fail per request). · Concept §12.1; the webview must not read arbitrary files.
- 2026-11-11 · App keys · Inside Tauri the native menu owns the menu shortcuts (⌘O, ⌘W, ⌘⇧T, ⌘B, ⌘⌥R, ⌘↵, ⌘⇧R, ⌘E); the webview binds them only in the browser. Two sends of the same request within 150 ms count as one, because the editor and the menu can both see ⌘↵. ⎋ goes to the production confirmation first, then cancels a running send. · Avoid double firing.
- 2026-11-11 · Environment colours · Production (pattern match) is red, names with the whole words stage, staging, test, testing, qa, uat, preprod, preview or integration are orange, all others grey. · The concept names only "staging-like"; rule to confirm in M2-13.
- 2026-11-11 · Editor and response details · The Send chip shows on every request (filled on the active one, quiet elsewhere) for discoverability; GET is set in `--text`, writing methods in ink, DELETE in risk-text, so the three tiers differ. The body view switcher is a native select. State actions that cannot be wired yet (send again, trust host, go to line) are left out instead of shown inert. Missing variables are detected before sending from the resolver's messages. · Board deviations, to review with the running app.
- 2026-11-11 · Launch handoff · `relay open [PATH]` and a bare `relay <PATH>` (an existing path that is not a subcommand name) hand off `relay://open?path=<canonical path>` to the app by bundle id (`open -b`), exit 64 when no app handles the scheme; `relay` alone still prints nothing. The app accepts only that URL form with an absolute, existing path without `..`, focuses its window and opens the folder; it never sends, runs or trusts anything from a URL. A cold start picks the path up through `take_open_request`. `:line`, `#request` and `-e` are not passed yet. No single-instance plugin: macOS delivers the URL to the running app, and the plugin's Linux dependencies are unmaintained; on Linux a second launch opens a second window. Measured median 65 ms with the app running and 279 ms cold (`scripts/measure-open.sh`), so no socket. · Owner decision on the plugin; D13 confirmed by measurement.
- 2026-11-11 · Trust and settings storage · Per workspace in `<app data>/workspaces/<root key>.json` (`trusted`, `productionPattern`), never in the repository. Trust means `$env` for every name and paths outside the workspace, like `--allow-env` plus `--allow-outside-workspace`. The trust prompt is a non-blocking banner under the title bar; revoke is in settings. · Concept §12.1.
- 2026-11-11 · Variable explanation · Uses the resolver's own lookup; values from the private env file, `-P` and `$env` show as `***`, globals equal to a private value too. Env sources carry no line number yet; nested definitions are not shown as a chain. · Reuse of the resolver, no second precedence implementation.
- 2026-11-11 · Contrast tokens · Light `ok-text` is `#187B42` instead of `#1A7F45`, which reached only 4.42:1 on `bar`. Dark mode uses `#D0342C` for the production fill and title line (≥ 3.3:1 on dark surfaces, white text 5:1). Increased contrast changes lines, muted text and focus width; the dark values are not on the board. A test checks every fill (3:1) and text token (4.5:1) on all surfaces in four variants. · WCAG 1.4.3 and 1.4.11.
- 2026-11-11 · Licenses · `tiny-keccak` (CC0-1.0, Linux-only via tauri-plugin-deep-link) allowed as a per-crate exception. · Owner decision, same pattern as `notify`.
- 2026-11-11 · App performance · Measured against concept §10: cold start 423 ms, 200-file workspace 99 ms, idle memory 126 MiB median, bundle 11.8 MiB, all met. Rendering 1 MB of JSON took 237 ms against < 100 ms (one Svelte block per token, body fetched twice); after rendering the tokens as plain DOM nodes in `content-visibility: auto` blocks it takes 89 ms. The concept names virtualised rendering; blocks the browser skips off screen keep the text in the DOM for selection and find. · Met after the fix.
- 2026-11-11 · States (M2-10) · Live sending phase (`requestPhase` events), timeout phase (`error.phase`), redirect chain with each hop's `location` (in responses and history), handler file in `error.location`, send disabled for blocks with syntax errors, missing-variable actions, "Open example" and "Save body" are in. Deferred: streaming bodies above 5 MB to disk with JSONPath filter and search (the core keeps up to 100 MB in memory and the panel shows the first 256 KB), the per-host TLS exception, and showing external conflicts in the status row instead of a toast. · Deferred items before 0.1 or later; no owner decision needed yet.
- 2026-11-11 · Missing variables · One password field per missing name with "Use once" and "Save to private env file". Once values win over every source for that send only, are masked as secrets and never stored. Saving writes into the private file the env lookup already uses for that `.http` file, so the next send reads it; only when there is none is a file created next to the nearest public env file or at the workspace root. · The concept names the two actions, not their form.
- 2026-11-11 · Example workspace · "Open example" copies a bundled synthetic workspace (requests against `https://httpbin.org`) into app data once and opens it; user edits are kept. Requests go out only when the user sends one. · Example target to confirm before 0.1.
- 2026-11-11 · Screen reader announcements · The response status row is no longer an `aria-live` region (the 100 ms timer was announced); one hidden live region announces the start of a send and its outcome, not every phase. · Follows concept §6.7 "status changes announced via `aria-live`".
- 2026-11-12 · Method colours · One colour per HTTP method (GET teal, POST orange, PUT blue, PATCH violet, DELETE red, others muted) in the sidebar, the editor and the response header, from `--method-*` tokens with at least 4.5:1 on every surface in all four window variants. · Owner decision; replaces concept §6.4 "methods in three tiers by effect, not one colour per method".
- 2026-11-12 · Font setting · Settings › Appearance › Font switches between the bundled IBM Plex and the system fonts, stored per app, so D8 can be decided in daily use. Plex has no ⌘ or ↵ glyphs, so shortcut hints use the system font in both settings. · D8 stays open until the owner decides.
- 2026-11-12 · Response body view · JSON, text, XML and HTML source bodies are shown in a read-only CodeMirror view with folding (JSON), ⌘F search scoped to the view, and the first 2 MB instead of 256 KB; 1 MB of JSON paints in 53 ms. Adds `@codemirror/lang-json` 6.0.2. · Owner request; the concept lists search only for bodies above 5 MB and no folding. JSONPath filtering and streaming large bodies to disk stay open.
- 2026-11-12 · Runner (M3) · The runner replaces the response panel (D9); "‹ Response" or ⎋ returns and a "Last run" button in the response header reopens it. Re-run failed sends only the failed ids (`RunPaths.requests`), "Stop at first failure" maps to `bail`, the CLI command is built by the backend with only the trust flags the run needs, JUnit export writes the same XML as `relay run --report junit`. The sidebar got a context menu with "Test" for files and folders. · Follows concept §6.3 and §6.7.
- 2026-11-12 · Cancelled runs · The JSON report now says `exitCode: 130` for a cancelled run (it said `0`); the CLI's process exit code was already 130. The production guard now counts only the requests that will run, so a single send no longer asks for confirmation because of other writing requests in the same file. · Bug fixes found while building M3.
- 2026-11-12 · Shortcuts and menus (M4-01) · ⌘O opens the folder picker; recent folders live in File › Open Recent instead of behind ⌘O (concept §6.3). New: ⌘. cancels the running file run, otherwise the send; ⌘⇧F finds in the response (⌘F stays with the focused view); ⌘S and ⌘⇧A moved into the menu. `[` and `]` keep their bare keys in the response panel; their menu twins have no accelerator. On macOS "About relay" opens Settings › About (conformance baseline, trust commitments) instead of the native panel.
- 2026-11-12 · Settings (M4-01, M4-03) · The settings stay an in-window sheet with General, Workspace, Network, Appearance, Terminal, Privacy and About. Network was added later the same day (see the Network settings entry). The interface language is stored twice, in `app.json` for the native menu and in the webview's storage for the first render; switching reloads the window, keeps the folder and closes the tabs. "On launch" offers the start window (default) or the last folder. No update check toggle before M4-05.
- 2026-11-12 · Command palette (M4-02) · ⌘K lists requests of every file (outlines loaded like the sidebar does), commands with a handler and their shortcuts, and the variables of the active environment through the new `listVariables` IPC, masked like the hover popover. Choosing a variable copies the reference `{{name}}`, never the value. Filters: `>` commands, `#` requests, `$` variables.
- 2026-11-12 · CLI install (M4-03) · The app bundles the CLI as a Tauri sidecar (`Contents/MacOS/relay-cli`, signed with the app) and links it to `/usr/local/bin/relay`, asking for administrator rights only when a direct link fails. It refuses when a Homebrew `relay` exists (D14), when another `relay` sits at the link path, and when the app runs from a disk image or AppTranslocation. Uninstall removes only a link into this bundle. The administrator prompt, the universal build and signing of the sidecar are verified only by the first signed release build.
- 2026-11-12 · Accessibility (M4-04) · New token `--selection` for every highlighted row, unchanged under increased contrast, so text and method colours keep 4.5:1 on it. Dark `--action` is `#4566ec` instead of the board's `#3d5fe8`, so the focus ring reaches 3:1 on `raised`. The tab close button is pointer-only for assistive tech (⌘W and the tab context menu close by keyboard). Native menu commands are ignored while a sheet or the palette is open, except that sheet's own command and the help links. Still open: a VoiceOver pass in the Tauri build (editor content, order of live regions, dialogs in WKWebView, macOS keyboard navigation setting).
- 2026-11-12 · Unsigned 0.1 (M4-05) · There is no Apple Developer membership, so 0.1 ships unsigned and not notarised; docs/app.md explains the first launch. `app-release.yml` builds the universal app and DMG on an `app-v*` tag and checks that the bundled CLI is not the empty stub. The cask template lives in `packaging/homebrew/relay-app.rb` (name `relay-app`, depends on the formula, never links the bundled CLI) until the tap token exists. The update check is off by default (Settings › General): when on, at most one request a day to the GitHub releases API through relay-core's engine, only `app-v*` releases without draft or prerelease count, and a newer version shows a toast with the release page; "Check now" ignores the daily limit.
- 2026-11-12 · Spec core (M5) · New `relay_core::spec`: detection per concept §7.2 by root-key sniffing, OpenAPI 3.0 and 3.1 in JSON and YAML, Swagger 2.0 converted into the 3.x model, local `$ref`s with the workspace trust rule (never URLs). YAML is parsed with `saphyr-parser` because serde-based crates drop positions needed for "link to the spec line". Matching filters by method before ranking paths (host match, longer server path, literal over parameter segments). Measured 42 ms for a 5 MB JSON spec and 100 ms for 5 MB YAML (target 300 ms). Not read yet: webhooks, callbacks, links, security schemes.
- 2026-11-12 · Dialect hints (v0.2) · `relay_core::dialect` classifies a file as JetBrains, REST Client, httpYac or mixed and reports portability hints with a third severity `Hint` (codes `dialect.rest_client.*`, `dialect.httpyac.*`, snake_case like the other codes). `warning` when the line would silently be sent differently, `hint` otherwise; exit codes never change. `relay check` prints them, the editor underlines them muted, the status bar names the detected dialect. A hint on the same start offset as another diagnostic is folded into it as help text (`dialect::explain`), so a line reports once. The other tools' environment files (`.vscode/settings.json` with `rest-client.environmentVariables`, `httpyac.config.js`, `.httpyac.json`/`.js`, a `.env` next to a file using `$dotenv`) are detected by presence only and noted in `relay check`; values are never read. `run` and `send` print one summary line per such file in human output only. The app deduplicates the CodeMirror and Lezer packages that the linked `lang-http` brings (`resolve.dedupe` in `app/vite.config.ts`).
- 2026-11-12 · Pre-request handlers (v0.2, D7) · `< {% %}` and `< file.js` run before the OAuth pre-pass with `request.variables`, `client.global`, `client.log`, request inspection (`getRaw`, `tryGetSubstituted`) and the crypto API; semantics probed against `ijhttp` 2025.2 and recorded in `runner/pre_request.rs`. Precedence: once values > per-request > in-place > globals > `-P` > private env > `-V` > public env. Dynamic values are pinned so a signed body equals the sent one. Deliberate differences: relay runs a handler once (ijhttp twice), an exception fails only that request with `script.*` and exit 1 (ijhttp aborts the run with 1), and two handlers in one block both run with the warning `parse.multiple_pre_request_handlers` (replaces `parse.pre_request_handler_not_executed`). The app's missing-variable check and the variable hover ("Set by the pre-request handler") count literal names the block's handlers set, without running them.
- 2026-11-12 · Spec checks (M6) · `run` and `check` use a spec only when `--spec` names it, so CI results never change because a file appeared; `relay spec coverage` finds one on its own when exactly one exists. Validation after each response uses the `jsonschema` crate (Draft 4 for OpenAPI 3.0 and Swagger 2.0 after translating `nullable`, `type: file`, `readOnly`/`writeOnly`; 2020-12 for 3.1), advisory by default; `--spec-strict` adds a failed check "Response matches the spec", so exit 1 also covers strict spec findings and `schemaVersion` stays 1 (`results[].schema` is additive). New usage codes `usage.invalid_spec`, `usage.no_spec`, `usage.ambiguous_spec`. `jsonschema` adds 27 crates (one MIT-0 exception in `deny.toml`) and grows the release CLI from 5.6 to 10.6 MiB; a lighter validator stays an option behind `spec::validate::validate`. The app checks against the first spec it finds until the M5 app state replaces that seam (`commands/spec_check.rs`).
- 2026-11-12 · Spec features in the app (M5) · Specs load in the background when a folder opens and reload when the watcher reports a changed spec document (new `WatchEvent::DocumentChanged`; `$ref` files outside the workspace are not watched). Matching uses `runner::request_targets`, which resolves URLs without sending; unresolved variables match a path parameter. The block header shows the operation or a muted "not in spec"; ambiguous matches get a chooser stored per request by spec id, method and path. Header labels are pointer-only; the Docs tab carries the same chooser for the keyboard. The editor cannot open spec files, so "link to the spec line" is shown as `file:line`. Remote specs and "ask the server" fetch only on user action, capped at 20 MiB, and keep the cached copy on failure. The M6 seam reads the first loaded spec and loads directly only while the first background load runs.
- 2026-11-12 · Script follow-ups · `request.variables.get` in response handlers follows `ijhttp` 2025.2 as probed: values keep their type, `null` and `undefined` read as the text `"null"`, names not set by this request's pre-request handler are `null`, `set` is undefined. Handler output (`client.log`, `console.log`) is never shown by `ijhttp`; relay shows it with `-L` as `  | line`, adds `results[].logs` to the JSON report and to `requestFinished` (additive, `schemaVersion` 1), masked with every private value. A request stopped by its pre-request handler has a skipped `Response` testcase in JUnit plus a `skipped` count. Spec validators are compiled once per `Spec` and reused (27 µs down to 2.5 µs per response).
- 2026-11-12 · Network settings · Connect and read timeouts, a redirect limit and the proxy (environment, none, manual `http://` URL with a no-proxy list) are configurable through `RunOptions.request_defaults`, the CLI (`--connect-timeout`, `-t`/`--socket-timeout` in ms with `ijhttp`'s names but relay's 60 s defaults; `--proxy`, plus relay-only `--max-redirects` and `--no-proxy`) and Settings › Network (global, `app.json`). Per-request directives still win. Proxy URLs with credentials are refused so no password lands in `app.json`; credentials go through `HTTPS_PROXY`. Not built: HTTP/2, cookie settings, per-host certificate exceptions, a streaming threshold and the macOS system proxy.
- 2026-11-12 · App follow-ups · Schema deviations are marked in the response body (wavy underline plus title) and each one in the schema line jumps to its field; a missing required field marks its parent object. The sidebar shows "N of M endpoints have requests" from saved files and lists the uncovered endpoints. The update link opens `releases/tag/app-v<version>` for a validated version. `runStarted` carries each planned request's method, and the runner's "failures only" filter persists like `--bail`.
- 2026-11-12 · Variables screen · Replaces the response panel like the runner (View › Variables, ⌘⇧E, palette); a sheet would cover the editor its "open definition" jumps into, and the sidebar is too narrow. Per name: effective value, deciding source with `file:line` (env sources now carry lines), and what it overrides; missing names first. Masking stays in Rust: `variableOverview` returns what `explainVariable` would, `revealVariable` returns one value on request and is never logged. Env files are not edited in place. Once values are not listed (they exist for one send only); `$shared` is not shown as a source because neither `ijhttp` 2025.2 nor relay applies it.
- 2026-11-12 · Diff to previous · A Diff tab in the response panel compares two history entries through `relay_core::diff` (the live response counts as the newest entry, as with `[` and `]`). Volatile headers (Date, ETag, request ids, rate-limit counters and similar) are flagged by the core and hidden by the view until ticked. `{` and `}` move the base. Limits: 256 KiB per JSON or text side, 1000 JSON changes, 2000 diff lines, 4M LCS cells; above them the tab says so. Truncated history bodies make the comparison partial. No `relay diff` CLI command yet.
- 2026-11-12 · Form view · Text/Form toggle above the editor (⌥⌘F, View › Toggle Form View), kept per tab. `relay_core::edit` applies one structured edit (name, method, URL, query parameters, headers, body) and changes only those bytes; line endings are kept, and every result is parsed again and refused (`edit.unsupported`) if the request, any other request or the error count would read differently. Tested over every fixture and conformance file, as written and as CRLF. Fields write on blur or ↵, one undo step each. Spaces stay allowed in URLs and query values (the `query-encoding` conformance case runs under `ijhttp`). Removing the last parameter drops the `?`; a URL edit across continuation lines joins them. Handlers, `>>` redirects and `< file` bodies stay read-only with "Edit in text". Unverified in the Tauri window: whether ⌘Z in form mode reaches the web view before the native Undo item.
- 2026-11-13 · Visual system "Signal" · "Graphite & Cobalt" (concept §6.4) is developed into "Signal" as an update of `app/src/lib/styles/tokens.css`, not as a second token set. Token names, the values of `ok`/`warn`/`risk` and their `-text` variants, the method colours (GET green and POST orange since the geometry entry below), `--selection`, `action` for primary action, links and focus only, the ✓/✕/– glyphs, the 11/12/13 px scale with `--text-scale` and the production chip `#b42318` stay (radii: see the geometry entry below). Adopted: editor and response as separate cards on `surface` with a 1 px `line` edge (gap, radius and shadow: see the geometry entry below); a status tile for the result (figure 22 px bold mono on a 12 % tint of the signal colour, in its `-text` colour, 4.5:1 on the card; see "Result row" below); the blue to cyan line as sending indicator, animated only under `prefers-reduced-motion: no-preference`, a static line and the word "Sending" otherwise; the active request keeps its raised block and gets a 2 px `action` bar on the left (a gradient cannot run across the editor's separate line boxes; forced colours use a `Highlight` border because box-shadow is dropped there); one status bar with the same content on every screen. Not adopted: Inter and JetBrains Mono (D8 is unchanged: IBM Plex stays the default and Settings › Appearance › Font keeps the system fonts as an option), the translucent sidebar (see the spike below), `#F5A524` and `#18A957` as fills (2.0:1 and 2.8:1 on `surface`), the 12.5 px code size and 23 px line, accent as selection tint, a status dot without glyph, the guide line from a request to its file (not needed for 0.1). Method labels keep 11 px and widen their column. · The review of the Signal board set (2026-11-13) found token values below those M4-04 had raised and rules that contradict §6.3, §6.4 and the Accessibility entry; the gain (cards, result tile, motif) does not need them.
- 2026-11-13 · Signal, gates before the restyle is done · (1) `tokens.test.ts` covers any new syntax colour in light, dark and increased contrast. (2) Dark variants of the runner, variables screen, palette and dialogs are checked in the app (runner, variables screen, palette, import and settings seen on 2026-11-13; the production confirmation is not yet). (3) Hover, focus and pressed states: the palette has one selection state for hover and keyboard (`pointermove` moves `aria-activedescendant`, so there is no second highlight), focus rings are global (`:focus-visible` in `base.css`), and pressed states stay minimal as in concept §6.6 (`:active` in three components), so no sheet is needed. (4) Every `forced-colors: active` block still holds for cards and tile (seen with forced colors emulated on 2026-11-13: card borders, tile with outline, sending line as `Highlight`). (5) Tile and checks line fit in German at `--text-scale` 1.16 (seen 2026-11-13; the spec line already wrapped to two rows and the response body scrolls sideways at that width, both unrelated to the tile). (6) The VoiceOver pass from the Accessibility entry covers the new layout. · A static board cannot show these regressions.
- 2026-11-13 · Signal, spike: translucent sidebar · The window is opaque (`titleBarStyle: Overlay`, no `transparent`, no `windowEffects`), and `backdrop-filter` in the webview blurs only page content, so glass over a flat `surface` shows nothing. Tauri 2 has `windowEffects` and `set_effects` for macOS vibrancy. Not verified: whether a transparent window needs `macOSPrivateApi` here, how "Reduce transparency" behaves, and whether sidebar text keeps 4.5:1 over every wallpaper. The sidebar stays on `bar` until a spike answers this. · An unverified effect must not decide the layout.
- 2026-11-13 · Signal, hover-only information · Workspace path and the schema header's operation line move into a tooltip only if the same information is reachable by keyboard. The app has no tooltip component, only `title` attributes (11 on buttons and links), which keyboard users never see. Until one exists the information stays in the Docs tab and the Variables screen. · Concept §6.6 allows minimal hover effects, not hover-only content.
- 2026-11-13 · Save body · The response toolbar shows a download icon with "Save" (`response.save.short`); the full "Save body …" stays as accessible name and tooltip. · The long label was cut off in a narrow response panel.
- 2026-11-13 · Text/Form switch · The switch moves from its own 32 px row above the editor into the tab bar, before "Test file" (`form/ViewToggle.svelte`, shown through the `trailing` snippet of `Tabs`). `EditorPane` keeps the form and puts the cursor back on the shown request when the view returns to the text. · The row held only the switch, the choice belongs to the open tab, and the editor gains the row's height.
- 2026-11-13 · Result row · A response with a status code gets a taller row (`--hero-height`, 56 px): the tile (tinted, as on the Signal and Foundations boards, not filled), the reason phrase, time and size with their captions, a small bar chart of the phases next to the live time (history keeps only the total), and a pill with the checks ("2/2 checks", red when one failed). The pill is hidden from assistive tech; the checks line below the body keeps the details and the announcement. · Closes the first three differences found in the board comparison.
- 2026-11-13 · Syntax colours · Tokens `--syntax-key`, `--syntax-string` and `--syntax-number` (values of the Signal board, replacing `--code-string`) colour JSON keys, strings and numbers in the response body, and strings and numbers in the editor's scripts. Request bodies and header names stay uncoloured because the `.http` grammar does not parse JSON bodies. The colours sit on the card and the raised block only: the light green reaches 4.40:1 on `bar`, so `tokens.test.ts` checks them on `content` and `raised`. · They were listed as adopted in the first draft and then not built; this closes it.
- 2026-11-13 · Signal, differences to the boards still open · Updated after the alignment work (window shell, sidebar group, tabs, result chip, response card, status bar, geometry). Still different: the sidebar is not translucent (spike above) and shows a result glyph per file, not a dot per request; the JSONPath filter behind the response search is not built; the runner has the per-row check pills (a fixed slot keeps the columns in line) but not the failure actions (open line, view response, copy as cURL); the variables screen shows only the active environment and replaces only the response (boards: a matrix over all environments with the resolution chain, replacing both cards); the palette has no "In API docs" group and uses `>` `#` `/` `$` (boards: chips with `@` for variables, ⌥↵ to create); the response header has no schema pill; the boards' Send button is taller (26 px) than the editor's 24 px line allows; the trust banner sits between toolbar and cards (boards: none). · Each is a layout or data change of its own.
- 2026-11-13 · Icons · Every icon comes from Tabler Icons 3.49.0 (MIT, outline set, 24 px grid) through one component, `icons/Icon.svelte`; the elements of the icons in use are copied into `icons/paths.ts` and the license sits next to it, so the package is not a dependency. A test fails when a component draws its own `<svg>` (only `AppMark` and `Icon` may). Version 3.49.0, not the newest 3.51.0 of 2026-11-08, because a release must be two weeks old (`k-lint`). To add an icon, copy its elements from `icons/outline/<name>.svg` into `paths.ts`. · Owner request in the second design review: icons in the whole app, to save space; the earlier hand-drawn ones (38 places in 22 files) differed in stroke and size.
- 2026-11-13 · Second design review, in the app · (1) The form view has a Send button next to the URL and ⌘↵ sends from its fields, after the edits still in flight (boards: "Main view form"); the editor's chip is out of reach there. (2) "Test file" is a bordered button; the runner's actions are an icon with a short label (the full text stays as accessible name and tooltip), Cancel, Copy and the two switches carry icons. (3) The title bar shows the arrow as a glyph without the dark tile (`AppMark glyph`), which was hard to see at 20 px. (4) `trafficLightPosition.y` is 22 instead of 15 to centre the window controls in the 44 px bar; the Tauri docs only say the position differs per macOS version, so this is unverified until `tauri dev` shows it. (5) A selection inside the active request block was invisible, because the block's opaque background covers CodeMirror's selection layer; the layer now sits above the lines (CodeMirror's own rule is `!important`). (6) Time and size share one line height, the phase chart no longer makes the first column taller. · Pins of the second review.
- 2026-11-13 · Tooltips · `ui/tooltip.ts`, a Svelte action (`attachTooltip` for the editor's chip): shown after 450 ms of hovering or at once on keyboard focus, closed by leaving, blur, click, scrolling or Esc, inverted colours as on the Foundations board. The trigger keeps its own `aria-describedby` and gains the tooltip's while it shows, none when its `aria-label` already says the same. All 39 native `title` attributes on controls were converted; a test fails on a new one (only `iframe` and the `EmptyState` prop are exempt). · The concept allowed minimal hover effects only; a `title` was visible to the mouse alone, which the first review's hover-only finding called out.
- 2026-11-13 · Environment & spec in the sidebar · The sidebar lists the env files and the API specs of the folder under the file tree (`EnvSpecGroup`), as on the Signal boards: a key icon per env file, the active environment on private ones, a warning on a private file no `.gitignore` covers, and per spec its coverage (`9/24`, one ready spec) or its operation count (several), `!` for an invalid one. An env file opens the variables screen, a spec the spec settings, because the editor opens only `.http` files. `openWorkspace` now returns `envFiles`, which the core's scan already had. · The owner asked where the env files are; the boards showed the answer.
- 2026-11-13 · Window shell · Concept §6.2 is changed to the Signal boards: the sidebar reaches from the top to the bottom of the window and carries the window controls, the workspace card (mark, name, `parent folder · N files`, opens the folder picker) and, at the bottom, the env and spec group; the toolbar (search, environment, with the 2 px environment line) and the status bar sit in the column next to it. With the sidebar hidden (⌘B) or in the narrow layout the sidebar switch appears at the left of the toolbar, with room for the window controls. The narrow overlay has no window-control row of its own. · The owner asked to align the app with the boards consistently.
- 2026-11-13 · Tabs and block header · Tabs are chips on the card with a file icon, the selected one tinted (boards: "Main view"). Every request block shows the latest result of its request in front of Send, "200 · 184 ms · 2/2" with a green or red dot (`ResultChip`, kept per request id by the workspace store from every send and run, forgotten when another folder opens). The chip has an `aria-label` with the full sentence and a tooltip. · Owner review against the boards.
- 2026-11-13 · Response card, tabs and foot · The tabs of the response are a segmented control (the selected one a raised chip) and the Header tab carries the number of headers, decorative so its name stays "Header". A foot under the checks names the globals a handler set as chips (`token → global`) and says when the response came ("just now", "5 minutes ago", kept current every 30 s; history entries use their stored time). The globals moved out of the checks line, so each fact has one place. · Owner review against the boards.
- 2026-11-13 · Status bar · Content as on the boards: "In sync · parent/folder" (the full path as tooltip) while a folder is open, "Saved" or "Unsaved changes" for the active file, the format, "UTF-8", the warnings, and on the right the environment with a dot in its tone, then the cursor. The boards say "Saved · autosave"; the app has no autosave (⌘S saves), so only the state is shown. The environment appears here as well as in the toolbar, as on the boards, although the first review (F5) wanted one place for it. · Owner review against the boards.
- 2026-11-13 · Response search field · The tab bar of a text body has a search field (boards: "editor · 1 of 1"): typing marks every hit in the body, the current one stronger, with a counter; Enter and Shift+Enter step through the hits, Esc clears. It is a state field of the body view (`searchHits.ts`) beside CodeMirror's own search, which ⌘F and ⌘⇧F still open. It searches the text as written, ignoring case; a JSONPath filter, which the boards hint at, is not built. In a narrow card the Save action shows only its icon (container query). · Owner review against the boards.
- 2026-11-13 · Geometry and method colours as on the boards · Replaces the earlier choices in "Visual system Signal" (owner: align consistently). Cards: 14 px radius, 10 px gap (`CARD_GAP`, a test keeps the CSS token and the layout code equal) and the board's soft shadow; inner boxes 12 px, controls 8 px (`--radius-l`, `--radius-m`); list rows 28 px. GET is green and POST orange as on the boards, but a shade darker than the board values (`#09704c` for `#0b7f55`, `#a8450a` for `#b93f0a`), because the board values reach only 3.94:1 and 4.36:1 on the selected row, below the 4.5:1 `tokens.test.ts` demands; dark values are the board's. Unchanged by decision: IBM Plex and the arrow mark. · Owner review against the boards.
- 2026-11-13 · New request · The sidebar ends in a dashed "New request ⌘N" slot (boards) and File › New Request (⌘N) does the same: it adds `### New request` and `GET <base>/` to the end of the open file, on the base URL the file already uses (a placeholder host without one), and puts the cursor on the request line, through the same insert the palette's "create request" uses. Without an editable file open it says so. · Owner review against the boards.
- 2026-11-13 · Title bar logo · The app icon, redrawn as a 20 px inline SVG without gradient, sits between the sidebar toggle and the workspace name and is hidden from assistive tech. · The window showed no mark anywhere; the title bar is the one place that is always visible. The arrow is the only mark (decided 2026-11-13): one component, `shell/AppMark.svelte`, draws it in the title bar (20 px), on the welcome screen (40 px, replacing the "r/" tile) and in Settings › About (40 px, next to the name). The "r/" tile with the gradient in the Settings and Layouts boards is dropped, because the arrow is already the app icon and needs no font.
- 2026-11-13 · Font (D8) · IBM Plex stays the default: sizes, line heights, the send chip, contrast checks and target sizes were tuned and verified with it, Plex Mono separates `0`/`O` and `1`/`l`/`I` clearly in tokens and URLs, and it looks the same on Linux. The four bundled cuts add about 160 KB and no network access. Settings › Appearance › Font keeps "System" (SF Pro, SF Mono) for a native look. Mixing SF for the interface with Plex Mono for code was rejected as two families in a small app.
- 2026-11-13 · CLI size · The release CLI stays at about 10.6 MiB with `jsonschema` (was 5.6 MiB); a lighter validator remains possible behind `spec::validate::validate` if size becomes a problem.
- 2026-11-13 · Response redirect targets · `>>` and `>>!` refuse a target that is a hidden file or folder below the workspace root, or one of `package.json`, `composer.json`, `Makefile`, `justfile`, whatever the trust state and also with `--allow-outside-workspace`; only `.idea/httpRequests` (the `{{$historyFolder}}`) stays open. `..` is resolved as written, names match without regard to case, and the check runs again on the real folder before the rename. Concept §12.1 allows both operators inside the workspace root without trust. · A hostile `.http` file from a clone or a fork pull request could overwrite `.git/config` with a response (`core.fsmonitor`), `.husky/pre-commit`, `.gitlab-ci.yml` or `package.json`, which run the next time anyone opens or builds the repository. `ijhttp` has no such rule; relay is stricter here. A target outside the root (with the flag) is not checked: the flag is the owner's decision, and Windows spellings such as `.git.` or `GIT~1` are not covered.
- 2026-11-13 · File modes · A new private env file and every history file are created readable by their owner only (0600 on Unix); saving over an existing file keeps the mode it has, which `replace_file` did not do before (a file set to 0600 came back 0644). Other files the app writes keep the default mode. · Private values and masked-but-recorded responses were readable by other local users.
- 2026-11-13 · Masking in schema deviations · The spec check receives the run's masker (`check_response_redacted`) and applies it to a value from the body before it is cut to 40 characters; masking the cut text missed a secret longer than the preview. The path and the pointer of a deviation are masked too (a key of the body can be a secret), and the masker knows the forms a JSON body echoes a value in (quotes, backslashes and control characters escaped, and non-ASCII as `\uXXXX`). Inside a private object or array only the strings become needles, so a number or a flag in it does not mask every `true` or `12345`. The plain `check_response` redacts nothing and is meant for output that stays local. · A private value a response echoes into a field that fails the schema showed as a prefix in reports.
- 2026-11-13 · Production guard · A request needs confirmation in a production environment unless its method is `GET`, `HEAD`, `OPTIONS` or `TRACE`; before, only `POST`, `PUT`, `PATCH` and `DELETE` did. `is_writing` in the core and `isWritingMethod` in the app (`state/guard.ts`) are the same test, and `WRITING_METHODS` is gone. · `PURGE`, `MOVE`, `LOCK` and custom verbs change state as well and went through unasked.
- 2026-11-13 · Missing variables that are paths · The values form (concept §6.7) asks only for plain names. A missing `user.token` or `items[0].id` is listed with a note and has no field, and without a plain name the form shows no actions. · The resolver reads the root of a path, so a flat value for the whole path never resolved, and "Save" wrote a key nothing reads.
- 2026-11-13 · Env files in the sidebar · A click on an env file shows the variables screen and never switches it off; the lookup starts next to that file (without an open file, next to the first env file, since the root often holds none) and the search is filled with its path, so the list shows the names the file defines, overridden ones included. Opening another file or closing the screen ends that narrowing, a search typed by hand stays. Before, every env file opened the same screen, a second click closed it, and a project with its env files below the root got "no environments defined". · Owner review of the app on a real project.
- 2026-11-13 · Response stats, tree, scrollbar, recent folders · Time and size in the response header carry a clock and a file icon in front of the value instead of a caption row (the names stay for assistive tech and as tooltip); the method column of a file in the tree is as wide as its longest method; scrollbars are 8 px wide in the muted colour instead of the 15 px system bar a mouse brings up on macOS; a recent folder's name never wraps, its path shortens first. The `file` icon is Tabler 3.49.0, as the others. The scrollbar rule is a `::-webkit-scrollbar` one, checked in Chromium only, not yet in the WebKit view of `tauri dev`. · Owner review of the app on a real project.
- 2026-11-13 · Variables screen layout · The count ("3 variables · 1 missing") moved into the title bar, the toolbar is one row at any width (search with a magnifier and no visible label, the filter, and the session globals as a trash icon with tooltip and accessible name), and the table has two columns: name, and value with its source in small print below (kind, `file:line` with copy, overridden sources). The three columns broke a long value in a 30 % column in the narrow response column. The `trash` icon is Tabler 3.49.0. · Owner review of the app on a real project.
- 2026-11-13 · Editor width with a spec loaded · `.cm-content` has `min-width: 0`. As a flex item of the scroller its automatic minimum was its min-content width, which the floating block header (spec label, result chip and Send) can push past the pane, giving a horizontal scrollbar and empty space on the right after a spec was loaded. Not reproducible in Chromium (header 327 px in a 525 px pane); the fix targets the suspected cause in WebKit and is unverified there. · Owner review of the app on a real project.
- 2026-11-13 · API spec screen · A click on a spec under "Environment & spec" shows the spec itself in the response column (`SpecPanel`): its title and version, a search and every operation with method, path and summary (a dot where no request reaches it yet, deprecated ones struck through); an operation opens its docs with "Create request", and the gear leads to the spec settings, which a click on a spec no longer does. The runner, the variables and this screen share one title bar (`PanelHeader`) and take the response column one at a time. · Owner review of the app on a real project.
- 2026-11-13 · Docs tab layout · The method is a badge in front of the path, the parameters are a list one under the other (name, where it goes, required) instead of a three-column table, and every section starts with the same small heading on a rule. · Owner review of the app on a real project.
- 2026-11-13 · Settings, context menus, Text/Form icons, preview tabs, logo · A gear in the title bar opens the settings. Right click (or the context menu key, ⇧F10) offers: on a file Open, Test and both paths; on a folder Test and the paths; on a request Open, Send and the URL; on an env file Show variables and both paths; on a spec Show spec, Spec settings and its location; on a tab Close, Close others, Close to the right and Copy path. `copyText` on the app state is the one place that copies and says so. The Text/Form switch carries `code` and `forms` icons (the lock replaces the second for a read-only file). A preview tab is no longer italic (the name still says "preview" to assistive tech). The welcome screen has the dot and arrow of the logo, large and faint, in the lower right corner of the white surface. · Owner review of the app on a real project.
- 2026-11-13 · Block header, one line each · The result and Send chips float at the end of the first line of the block (title or comment) and the spec route at the end of the request line, so a header never needs a line of its own and the active block stays one surface; the rows between lines of the earlier layout did not take its tint. Up to 24 characters of the first line the chips show in full, up to 43 they shorten (the status without time and count, Send as icon and shortcut, `data-tier`), beyond that they move to the request line. The route takes what the request line and the chips leave and is cut with an ellipsis, down to nothing; `.cm-content` has `min-width: 0` so a header can never widen the pane. The widths assume the monospace editor font (`ch`). · Owner review of the app on a real project.
- 2026-11-13 · Opening a large project · The file watcher is built on a thread of its own after the workspace is returned, with a rescan when it is ready, and only once per workspace (`claim_watcher`). Building it walks every folder below the root, `vendor`, `node_modules` and `var` included, which `scan` skips: 424 ms for 100,000 files in those folders (synthetic tree, warm cache), more on a cold cache or in a bigger project, and the folder did not show until it was done. · Owner report: five seconds of nothing after clicking a recent TYPO3 project. The cause is derived from the code and that measurement, not yet confirmed on the project itself.
- 2026-11-13 · Board comparison, decisions · (1) The Send button stays 24 px, the board's 26 px does not fit the editor line. (2) The trust banner stays, a non-blocking banner under the toolbar; the boards show none. (3) The environment stays in the toolbar and the status bar for now (first review F5 wanted one place; revisit after use). The board "Implemented state" carries these decisions and the list of deliberate differences. · Owner decisions after the board comparison.
- 2026-12-11 · No signing (M4-05) · The app is never signed or notarised: there is no Apple Developer membership and none is planned. This replaces "signing and notarisation" in M4-05 and concept §14. The cask clears the quarantine flag in `postflight` like the other casks in the tap. Homebrew 7 audits Gatekeeper signing only for the official tap (`cask/audit.rb`), so an unsigned cask in `konradmichalik/tap` installs. A test install of a locally built DMG succeeded; Gatekeeper was off on that machine, so the first-launch block itself is unverified.

---

## 14. Open points carried forward

| Point | When |
|---|---|
| Font (D8), runner placement (D9) | M2 |
| Variable precedence (documentation is contradictory) and public/private override | Confirmed by conformance in M0 |
| `$shared` environment: behaviour and documentation | M0-04 |
| Pre-request handlers and interactive OAuth in M0/M1 or later | M0-02 inventory |
| URL scheme handoff fast enough, or socket needed (D13) | M2-09 |
| Package name availability (`relay` vs. `relay-http`), binary collisions | M0-01 |
| Facts marked ⚠ in concept §3.1, §11.3, §17 | Before the README is written (M1-12) |
| Apple Developer Program membership | Before M4 |
