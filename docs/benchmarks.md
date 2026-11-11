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

Not measurable yet, because the app does not exist before M2: cold start to interactive window, `relay .` handoff, opening a workspace with 200 files, rendering 1 MB of JSON, idle memory and bundle size.

## Reproduce

```bash
cargo bench -p relay-core                  # criterion: parse, resolve, script, request
scripts/bench.sh                           # hyperfine: startup, relay run vs. curl vs. ijhttp
```

- `crates/relay-core/benches/core.rs`: parse, resolve and script benches. The 1,000-line file is built from the four `fixtures/project/*.http` files, repeated as whole blocks and padded with comment lines.
- `crates/relay-core/benches/engine.rs`: `HttpEngine` against `relay_echo_server::spawn` and a raw hyper round trip on a current-thread runtime, the runtime the CLI uses.
- `scripts/bench.sh` builds the release binaries, starts `relay-echo-server` on `127.0.0.1:18787` (`BENCH_PORT`), runs the fixtures with `--env ci -V host=…`, derives the curl request lists from the `relay run --json` report, and stops the server on exit. Results go to `target/bench/` as Markdown and JSON. `BENCH_RUNS` and `BENCH_IJHTTP_RUNS` set the run counts; ijhttp is skipped when it is not installed.

## Caveats

- The machine was busy with parallel builds. Numbers varied by up to 1.6 times between two runs of the same script (relay run 63 ms, then 39 ms). Repeat on an idle machine before using them as regression baselines.
- The curl lists contain only method and URL from the relay report, no headers or bodies. curl therefore sends slightly less than relay, which makes the overhead estimate conservative.
- curl in one process may reuse the connection; relay opens a new connection per request, like ijhttp. The raw hyper baseline also opens a new connection per request.
- The engine bench keeps its measurement short and pauses 30 s between its two functions. Every request leaves a client port in `TIME_WAIT`, and a default 5 s criterion run exhausted the roughly 16,000 ephemeral ports of macOS (`os error 49`).
- `HttpEngine` takes about 0.68 ms more than a raw hyper round trip on the same connection pattern. The cause is not analysed yet; candidates are the per-request target and proxy handling, phase timing and header mapping. It stays well inside the budget, but it is the largest share of the per-request cost.
- The script bench includes creating a fresh QuickJS runtime and loading the prelude for every handler, as the runner does today.
- The parse target in concept §10 refers to re-parsing after a keystroke in the editor. The bench measures a full parse of the file, an upper bound for that case.
