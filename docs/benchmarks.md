# Benchmarks

Baseline numbers for M1-14 (`docs/implementation.md` §5), compared with the performance budget in `docs/concept.md` §10. The targets there are hypotheses; these numbers are the first measurement against them. Regression gates follow `docs/implementation.md` §10.

## Run

| | |
|---|---|
| Date | 2026-11-10 |
| Commit | `a48c6b4` plus uncommitted work in progress (benches, release tooling, conformance) |
| Machine | Apple M4 Pro, 24 GB, macOS 27.0.1 |
| Toolchain | rustc 1.92.0, release profile (`lto = true`, `codegen-units = 1`) |
| Tools | hyperfine 2.0.0, curl 8.7.1 (system), ijhttp 2025.2 (Java 17) |
| Load | Not idle: other builds ran in parallel, load average between 8 and 33 |

## Results

| Measurement | Result | Concept §10 target | Verdict |
|---|---|---|---|
| `relay --version` (hyperfine, 100 runs) | median 3.1 ms, min 2.3 ms, mean 6.0 ± 15.6 ms (one 136 ms outlier under load); an earlier run: 3.9 ± 0.7 ms | < 20 ms | met |
| Parse a 1,000-line `.http` file (criterion) | 151 µs | Re-parse after keystroke (1,000-line file) < 5 ms | met (full parse, the editor path does not exist yet) |
| Resolve one request with 21 variables (10 in-place, 7 public env, 4 private env) | 8.1 µs | none | not applicable |
| Response handler: one `client.test` with four asserts and one `client.global.set` on a 2 KB JSON body | 644 µs | Response handler (typical) < 2 ms | met |
| One GET against the in-process echo server, `HttpEngine` | 845 µs | none on its own | see next row |
| Same request as a raw hyper round trip (new connection, no TLS) | 164 µs | none | baseline |
| Engine overhead vs. raw hyper, in process | 0.68 ms | Overhead per request vs. raw `curl` < 5 ms | met |
| `relay run fixtures/project` (31 requests, 22 handlers), hyperfine, 30 runs | 38.8 ± 7.1 ms; an earlier run: 63.4 ± 14.6 ms | | |
| curl, the same 31 requests in one process (`--next`) | 25.4 ± 3.4 ms; earlier: 28.1 ± 1.4 ms | | |
| curl, one process per request | 268.2 ± 88.1 ms; earlier: 293.0 ± 84.6 ms | | |
| Overhead per request, `relay run` vs. one curl process | (38.8 − 25.4) / 31 = 0.43 ms; earlier run 1.1 ms. Includes relay startup, parsing, resolving and the handlers | < 5 ms | met |
| `ijhttp` on the same files, 5 runs | 4.72 ± 0.98 s, peak memory about 309 MiB | none | reference: relay is about 120 times faster end to end |

### App (M2-14)

Measured on 2026-11-11, same machine, locally built unsigned bundle (commit `fbe1a31` plus the `workspace-opened` trace point).

| Measurement | Result | Concept §10 target | Verdict |
|---|---|---|---|
| Cold start until the workspace is opened (`fixtures`, 10 runs) | median 422.7 ms, min 388.5 ms, max 439.9 ms | Cold start to interactive window < 500 ms | met |
| Cold start with the 200-file workspace (10 runs) | median 431.0 ms, max 533.0 ms | < 500 ms | met at the median |
| Open a workspace with 200 `.http` files, app running (10 runs) | median 99.0 ms, min 77.1 ms, max 113.0 ms, the URL handoff included | < 200 ms to sidebar | met |
| Render 1 MB JSON (pretty), Playwright WebKit against the IPC mock (8 renders) | median 53 ms, max 78 ms, the whole MB shown (read-only CodeMirror view, 2026-11-12); before: 89 ms for the first 256 KB, 237 ms at the first measurement | < 100 ms to first paint | met |
| Idle memory, one window, `fixtures` open (30 samples over 60 s) | median 126 MiB, max 251 MiB: app 31 MiB, WebContent 58 to 73 MiB, Networking 7 MiB, GPU 22 to 167 MiB | < 150 MB | met at the median, GPU process spikes above |
| App bundle size (`relay.app`) | 11.8 MiB | < 20 MB | met |

- Start times run from `open` to the app writing `workspace-opened`, after the folder scan, the outlines of all files and the environments; the sidebar paint after that is not included. The 200 synthetic files have about 270 lines and 28 requests each, built from `fixtures/project`.
- 1 MB JSON: the panel renders the first 256 KB, about 36,000 highlighted tokens; `formatJson` takes about 5 ms of that. The first measurement (237 ms) built one Svelte block per token and fetched every body twice. `response/jsonDom.ts` (replaced on 2026-11-12) then wrote the tokens as plain DOM nodes in blocks of 200 lines with `content-visibility: auto`, so only the visible blocks are laid out (138 ms with plain DOM nodes alone, 258 ms when appending chunks per frame, because every chunk re-laid out the whole `<pre>`). Measured in Playwright's WebKit 2336 with a patched `fetch` that returns the body, from the panel's `fetch` to the frame after the JSON is in the DOM.
- Since 2026-11-12 the body is a read-only CodeMirror view (`response/CodeView.svelte`) with folding and ⌘F search. It renders only the visible lines, so the cap rose from 256 KB to 2 MB and first paint dropped to 53 ms.
- Memory: `footprint` over the app process and the three WebKit processes it started. The GPU process alternates between about 22 MiB and 167 MiB while the window sits idle; the cause is not analysed yet.

```bash
(cd app && npm run tauri -- build --bundles app)
scripts/measure-app.sh        # MEASURE_RUNS=10; quits a running relay app
```

### Spec index (M5)

Measured on 2026-11-12, same machine, criterion in the release profile (commit `a1c3d17` plus the uncommitted `spec` module), load average about 12.

| Measurement | Result | Concept §7.6 target | Verdict |
|---|---|---|---|
| Load and index a synthetic 5.0 MB OpenAPI 3.1 spec, pretty JSON (1,512 paths, 3,024 operations) | 41.7 ms | Huge spec (several MB) < 300 ms for 5 MB | met |
| The same shape as block YAML, 5.0 MB (2,003 paths, 4,006 operations) | 100.0 ms | < 300 ms for 5 MB | met |
| Match one request against the 3,024 operations of the JSON spec | 21.7 µs | none | not applicable |

- The spec is generated in memory (`crates/relay-core/benches/spec.rs`): per path one GET and one PUT with path, query and `$ref` parameters, a `$ref` response, an inline example, and one component schema with nine properties. Loading includes parsing, recording key lines up to five levels deep, checking every `$ref` and building the index and the matcher.
- YAML is about 2.4 times slower than JSON for the same size, because `saphyr-parser` works per character and the YAML has more keys per megabyte.

### Spec check per response (M6)

Measured on 2026-11-12, same machine, criterion in the release profile (commit `ff3cf6b` plus the uncommitted validator cache), load average about 7.

| Measurement | Result |
|---|---|
| Check one 200 response (`check_response`: match, documented response, media type, JSON parse, validation) against a spec loaded just before, so the validator is compiled | 27.0 µs |
| The same response against a spec that checked this operation before, so the cached validator is reused | 2.5 µs |

- The spec is the generator of the index bench with 100 paths; the schema is one component with nine string properties and a `$ref` to a second component. The first number excludes loading and dropping the spec (`iter_batched`).
- Compiled validators are cached in the `Spec` per schema location and direction (`spec/validators.rs`), so the cache lives as long as the run (CLI) or the spec in the app's state. Bundling, translating and compiling take about 90 % of a first check; larger schemas shift the share further. `spec::validate::tests` proves with a counter that a second response of an operation does not compile again.

## Re-run before 0.1

| | |
|---|---|
| Date | 2026-12-11 |
| Commit | `a14df27` |
| Machine | Apple M4 Pro, macOS 27.0.1, rustc 1.92.0, release profile |
| Load | Not idle: Spotlight indexing, a browser and OrbStack ran, load average 5 to 12 |

| Measurement | 2026-11-10 | 2026-12-11 | Concept §10 target |
|---|---|---|---|
| `relay --version` (mean, 100 runs) | 6.0 ms | 7.5 ± 3.5 ms | < 20 ms |
| Parse a 1,000-line `.http` file | 151 µs | 116 µs | < 5 ms |
| Resolve one request with 21 variables | 8.1 µs | 10.9 µs | none |
| Response handler (`client.test`, 2 KB JSON) | 644 µs | 786 µs | < 2 ms |
| `HttpEngine` GET against the echo server | 845 µs | 91 µs | none |
| Raw hyper round trip | 164 µs | 88 µs | none |
| `relay run fixtures/project` (31 requests, mean) | 38.8 ms | 67.9 ± 25.0 ms | none |
| curl, one process (`--next`) | 25.4 ms | 16.0 ms | none |
| Overhead per request, `relay run` vs. one curl process | 0.43 ms | (67.9 − 16.0) / 31 = 1.7 ms | < 5 ms |
| `ijhttp` on the same files (5 runs) | 4.72 s | 4.07 s | none |
| Spec index, 5 MB JSON / YAML | | 43.7 ms / 101.9 ms | none |

All targets with a budget are met. The load was higher than in the first run, so the `relay run` mean (min 36.8 ms, max 156.6 ms) and the per-request overhead are upper bounds. The engine and raw hyper numbers are far below the first run. The cause is not analysed, so do not compare them across the two runs. Still not regression baselines: repeat on an idle machine for that.

## Reproduce

```bash
cargo bench -p relay-core                  # criterion: parse, resolve, script, request, spec
scripts/bench.sh                           # hyperfine: startup, relay run vs. curl vs. ijhttp
```

- `crates/relay-core/benches/core.rs`: parse, resolve and script benches. The 1,000-line file is built from the four `fixtures/project/*.http` files, repeated as whole blocks and padded with comment lines.
- `crates/relay-core/benches/engine.rs`: `HttpEngine` against `relay_echo_server::spawn` and a raw hyper round trip on a current-thread runtime, the runtime the CLI uses.
- `crates/relay-core/benches/spec.rs`: loading a synthetic 5 MB spec as JSON and as YAML, matching one request against it, and checking one response with a fresh and with a cached validator. Run alone with `cargo bench -p relay-core --bench spec`.
- `scripts/bench.sh` builds the release binaries, starts `relay-echo-server` on `127.0.0.1:18787` (`BENCH_PORT`), runs the fixtures with `--env ci -V host=…`, derives the curl request lists from the `relay run --json` report, and stops the server on exit. Results go to `target/bench/` as Markdown and JSON. `BENCH_RUNS` and `BENCH_IJHTTP_RUNS` set the run counts; ijhttp is skipped when it is not installed.

## `relay open` handoff (D13)

M2-09 measures the `relay://open` handoff against concept §10: window focused < 100 ms with the app running, interactive < 500 ms cold. If the running case misses 100 ms, the `0600` Unix socket of concept §8.1 is added; otherwise the URL scheme stays the only path.

```bash
(cd app && npm run tauri -- build --bundles app)   # then copy target/release/bundle/macos/relay.app to /Applications
scripts/measure-open.sh       # MEASURE_RUNS=10, RELAY_BIN=target/release/relay, path argument default fixtures
```

The script needs macOS and the bundled app installed (for example in `/Applications`), because only Launch Services delivers `relay://` URLs. It quits the app, lets `relay open` start it, then times `MEASURE_RUNS` handoffs with the app running and `MEASURE_RUNS` cold starts, quitting the app before each one.

Timing: with `RELAY_TRACE_OPEN=<file>` set, `relay open` appends `cli-start <unix µs>` and forwards the variable to an app it starts (`open --env`); the app appends `app-received <unix µs>` after it has focused the window and emitted `open-request`. The wall clock is used because the two timestamps come from different processes. The result includes CLI startup, `open`, Launch Services and the Apple Event, but not the frontend opening the folder, so the cold number is a lower bound for "interactive". Quitting uses an Apple Event, which may ask once for Automation permission for the terminal.

Result on 2026-11-11 (Apple M4 Pro, macOS 27.0.1, locally built unsigned bundle in `/Applications`, 10 runs each):

| Case | Min | Median | Max | Target |
|---|---|---|---|---|
| App running | 46.1 ms | 65.2 ms | 84.0 ms | < 100 ms |
| Cold start | 263.4 ms | 279.3 ms | 309.7 ms | < 500 ms |

Both cases meet the target, so the URL scheme stays the only handoff path and no socket is added.

## Caveats

- The machine was busy with parallel builds. Numbers varied by up to 1.6 times between two runs of the same script (relay run 63 ms, then 39 ms). Repeat on an idle machine before using them as regression baselines.
- The curl lists contain only method and URL from the relay report, no headers or bodies. curl therefore sends slightly less than relay, which makes the overhead estimate conservative.
- curl in one process may reuse the connection; relay opens a new connection per request, like ijhttp. The raw hyper baseline also opens a new connection per request.
- The engine bench keeps its measurement short and pauses 30 s between its two functions. Every request leaves a client port in `TIME_WAIT`, and a default 5 s criterion run exhausted the roughly 16,000 ephemeral ports of macOS (`os error 49`).
- `HttpEngine` takes about 0.68 ms more than a raw hyper round trip on the same connection pattern. The cause is not analysed yet; candidates are the per-request target and proxy handling, phase timing and header mapping. It stays well inside the budget, but it is the largest share of the per-request cost.
- The script bench includes creating a fresh QuickJS runtime and loading the prelude for every handler, as the runner does today.
- The parse target in concept §10 refers to re-parsing after a keystroke in the editor. The bench measures a full parse of the file, an upper bound for that case.
