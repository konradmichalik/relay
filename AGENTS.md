# AGENTS.md

## Project overview

relay is a desktop client and CLI for `.http` files in the JetBrains HTTP Client dialect. The Rust core is shared by the CLI (`relay`) and, from milestone M2, a Tauri 2 + Svelte 5 app. M0 and M1 (CLI) are done; the work currently follows milestone M2 (GUI MVP).

- [`docs/concept.md`](docs/concept.md): product concept, UX, trust commitments
- [`docs/implementation.md`](docs/implementation.md): decisions (D1 to D14), milestones with issues, exit codes, conformance suite

Both documents are frozen until M0 and M2 deliver measurements. Deviations go into §13 of `docs/implementation.md`, not into the concept.

## Structure

- `crates/relay-core/src/`: one module per stage, in the order a request passes them
  - `syntax/`: lossless parser, `parse_file` never fails, diagnostics with spans
  - `env/`: env file lookup and loading, key line numbers (`lines.rs`), writing a private value (`write.rs`, the app's missing-variable action)
  - `resolve/`: variable resolution with provenance, URL encoding, trust checks, secret masking (`mask.rs`); module docs list the `ijhttp` rules it follows
  - `auth/`: OAuth 2.0 token pre-pass (Mock, Client Credentials, Password) that runs before `resolve`
  - `engine/`: HTTP/1.1 on hyper with platform TLS, phase timings, cookie jar, Basic/Digest, proxy
  - `script/`: QuickJS pre-request and response handlers (`prelude.js` is the JS API, `crypto.rs` the crypto API, `scan.rs` the textual scan for names a handler sets); module docs list the observed `ijhttp` semantics
  - `runner/`: `plan` reads and checks every file before anything is sent (production guard, `production.rs`), `plan_request` picks one request (`select.rs`), pre-request handlers in `pre_request.rs`, `execute_with` runs them in order and emits `RunEvent`s (`events.rs`) (cancel token, `-L` capture, `>>` redirects), carries globals, cookies and tokens, builds the `RunSummary`
  - `dialect/`: detects files written for VS Code REST Client or httpYac and emits portability hints (`Severity::Hint`, codes `dialect.*`, table in `docs/cli.md`)
  - `spec/`: OpenAPI 3.0/3.1 and Swagger 2.0 detection, loading with `$ref` trust checks, operation index and request matching, schema validation with `jsonschema` after OpenAPI 3.0/Swagger translation (`validate.rs`, `translate.rs`), pre-send hints, coverage and the generated `client.test` check (`docs/spec.md`); the runner hook is `runner/schema.rs`; YAML through `saphyr-parser` to keep line positions
  - `workspace/`: file discovery with the shared ignore list and `.gitignore`, outline per file, external-change conflict check, file watching (cargo feature `watch`, off for the CLI)
  - `edit/`: form edits on a parsed request (`request_form`, `apply_edit`) that change only the edited bytes and re-parse to refuse anything that would read differently
  - `diff/`: structural diff of two stored responses (status, headers with volatile ones flagged, JSON pointers, text lines), reusable by the CLI
  - `history/`: response history per request, masked, capped, stored in a folder the caller passes in
  - `report/`: JSON (`docs/output-schema.md`) and JUnit output, exit codes
  - `exchange.rs`: types passed between resolver, engine and script runtime
- `crates/relay-cli/`: the `relay` binary (clap); `relay run` in `src/run.rs` (guard, Ctrl+C), `send`/`check`/`import`/`spec coverage` in `src/commands/`, output in `output.rs`, `style.rs` (colours), `network.rs` (shared network flags), `log.rs` (`-L`), `snippet.rs` (miette)
- `app/`: Tauri 2 + Svelte 5 app (npm)
  - `src/lib/ipc/`: `contract.ts` (the IPC types, documented in `docs/ipc.md`), `client.ts` (Tauri), `mock.ts` (browser and tests, chosen in `index.ts`)
  - `src/lib/state/` (stores and pure logic), `shell/` (title bar, sidebar, tabs, environments), `editor/` (CodeMirror), `response/` (response panel), `runner/` (runner view, state in `state/runner*.ts`), `spec/` (docs tab, schema tree, completion and request-text helpers for API specs), `palette/` (⌘K palette, state in `state/palette.svelte.ts`), `variables/` (variables screen, state in `state/variables*.ts`), `form/` (Text/Form toggle and the form view); shared props in `views.ts`; `state/keys.ts` mirrors the accelerators of `menu.rs` (a test keeps them equal)
  - `src/lib/i18n/` message catalogs (en, de; a test fails on missing keys), `src/lib/styles/` design tokens
  - `src/lib/icons/`: Tabler Icons (MIT) through `Icon.svelte` (and `dom.ts` for code that builds DOM); only the icons in use sit in `paths.ts`. Components draw no `<svg>` of their own, a test fails otherwise
  - `src/lib/ui/tooltip.ts`: the `use:tooltip` action (hover and keyboard focus, Esc closes). Controls use it instead of a native `title`, a test fails otherwise
  - `src-tauri/`: crate `relay-app`, commands in `src/commands/`, `relay-body://` in `body_protocol.rs`, the `relay run` equivalent of a GUI run in `run_command.rs`, `relay://open` in `launch.rs`, trust, per-workspace and app settings (`app.json`) in `settings.rs`, menu with Open Recent in `menu.rs`, quit and window close with unsaved edits in `quit.rs`, Settings › Network in `network.rs`, About and links in `commands/app.rs`, CLI install and detection in `cli_install.rs`, loaded API specs in `spec_state.rs` (`commands/spec.rs`, the spec check seam in `commands/spec_check.rs`), the bundled example workspace in `example.rs` (`resources/example/`); file commands reach only the open folder
  - The bundle carries the CLI as `Contents/MacOS/relay-cli` (Tauri `externalBin`): `scripts/bundle-cli.sh` builds it into `target/sidecar/` as the `beforeBundleCommand`; without it `build.rs` writes an empty stub so cargo builds and tests keep working, and the app treats the stub as "not bundled"
- `app/lang-http/`: CodeMirror 6 language package for `.http` (Lezer grammar, highlighting only; `src/tokens.ts` mirrors `relay-core/src/syntax`, change both together)
- `conformance/echo-server/`: echo server for tests and the conformance suite (contract in its README)
- `fixtures/`: synthetic `.http` files, all checks pass under `ijhttp` and relay (except `dialects/`, which hold other tools' syntax and are not run)
- `docs/`: concept, implementation plan, output schema, script API inventory, IPC contract (`ipc.md`)

Split `relay-core` into further crates only when a second consumer needs a part of it.

## Development commands

```bash
cargo build
cargo nextest run                          # all tests
cargo nextest run -p relay-cli             # one crate
cargo fmt --all
cargo clippy --all-targets -- -D warnings
cargo deny check
cargo nextest run -p relay-core --features watch   # includes the file watcher tests
conformance/run.sh                         # relay vs ijhttp, needs ijhttp 2025.2 locally (see conformance/README.md)
```

App and editor package (npm, run inside the folder):

```bash
cd app/lang-http && npm ci && npm run check && npm test
cd app && npm ci && npm run check && npm test && npm run build
cd app && npm run dev                      # the app in the browser against the IPC mock
cd app && npm run tauri dev                # the app against the Vite dev server
```

Run the fixtures by hand:

```bash
cargo run -p relay-echo-server -- --port 8787 &
cargo run -p relay-cli -- run fixtures/project --env local
```

Tests start the echo server in-process on a free port; never hard-code `8787` in tests.

The toolchain is pinned in `rust-toolchain.toml`. `cargo-nextest` and `cargo-deny` are installed with `cargo install --locked`.

## Conventions

- Rust edition 2024, clippy `pedantic` as warnings, `unsafe_code` forbidden (workspace lints in `Cargo.toml`)
- Exit codes follow `docs/implementation.md` §9: `0` passed, `1` check failed, `2` transport, `3` parse or resolve, `64` usage, `130` interrupted
- Every machine-readable output carries `schemaVersion`
- English in code, docs, UI strings and commits
- Fixtures are synthetic. Never copy `.http` or env files from client projects into the repository, and never open a `http-client.private.env.json` outside this repository. The private env files under `fixtures/` contain only invented values
- New dependencies must pass `cargo deny check` (MIT-compatible licenses only)

## Git workflow

- Commit format: `<type>: <description>`, with type one of feat, fix, refactor, docs, test, chore, perf, ci
- One commit per logical change, no co-author trailers
