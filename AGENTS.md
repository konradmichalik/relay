# AGENTS.md

## Project overview

relay is a desktop client and CLI for `.http` files in the JetBrains HTTP Client dialect. The Rust core is shared by the CLI (`relay`) and, from milestone M2, a Tauri 2 + Svelte 5 app. The work currently follows milestone M0 (compatibility spike, CLI only): `relay run` works end to end and `conformance/run.sh` matches `ijhttp` on all cases.

- [`docs/concept.md`](docs/concept.md): product concept, UX, trust commitments
- [`docs/implementation.md`](docs/implementation.md): decisions (D1 to D14), milestones with issues, exit codes, conformance suite

Both documents are frozen until M0 and M2 deliver measurements. Deviations go into §13 of `docs/implementation.md`, not into the concept.

## Structure

- `crates/relay-core/src/`: one module per stage, in the order a request passes them
  - `syntax/`: lossless parser, `parse_file` never fails, diagnostics with spans
  - `env/`: env file lookup and loading
  - `resolve/`: variable resolution with provenance, URL encoding, trust checks, secret masking (`mask.rs`); module docs list the `ijhttp` rules it follows
  - `auth/`: OAuth 2.0 token pre-pass (Mock, Client Credentials, Password) that runs before `resolve`
  - `engine/`: HTTP/1.1 on hyper with platform TLS, phase timings, cookie jar, Basic/Digest, proxy
  - `script/`: QuickJS response handlers (`prelude.js` is the JS API); module docs list the observed `ijhttp` semantics
  - `runner/`: `plan` reads and checks every file before anything is sent (production guard, `production.rs`), `execute` runs them in order (cancel token, `-L` capture, `>>` redirects), carries globals, cookies and tokens, builds the `RunSummary`
  - `report/`: JSON (`docs/output-schema.md`) and JUnit output, exit codes
  - `exchange.rs`: types passed between resolver, engine and script runtime
- `crates/relay-cli/`: the `relay` binary (clap); `relay run` in `src/run.rs` (guard, Ctrl+C), `send`/`check`/`import` in `src/commands/`, output in `output.rs`, `style.rs` (colours), `log.rs` (`-L`), `snippet.rs` (miette)
- `conformance/echo-server/`: echo server for tests and the conformance suite (contract in its README)
- `fixtures/`: synthetic `.http` files, all checks pass under `ijhttp` and relay
- `docs/`: concept, implementation plan, output schema, script API inventory

Split `relay-core` into further crates only when a second consumer needs a part of it.

## Development commands

```bash
cargo build
cargo nextest run                          # all tests
cargo nextest run -p relay-cli             # one crate
cargo fmt --all
cargo clippy --all-targets -- -D warnings
cargo deny check
conformance/run.sh                         # relay vs ijhttp, needs ijhttp 2025.2 locally (see conformance/README.md)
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
