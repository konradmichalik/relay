#!/usr/bin/env bash
# CLI baseline benchmarks with hyperfine (docs/benchmarks.md):
#   1. `relay --version` startup
#   2. `relay run fixtures/project` against a local echo server
#   3. the same requests with curl, one process per request and one process for all
#   4. the same files with ijhttp, if installed
# Usage: scripts/bench.sh [output-dir]   (default: target/bench)
# Env: BENCH_PORT (default 18787), BENCH_RUNS (default 30), BENCH_IJHTTP_RUNS (default 5)
set -euo pipefail

ROOT=$(cd "$(dirname "$0")/.." && pwd)
OUT=${1:-$ROOT/target/bench}
PORT=${BENCH_PORT:-18787}
RUNS=${BENCH_RUNS:-30}
IJHTTP_RUNS=${BENCH_IJHTTP_RUNS:-5}
RELAY=$ROOT/target/release/relay
ECHO_SERVER=$ROOT/target/release/relay-echo-server
PROJECT=$ROOT/fixtures/project

command -v hyperfine >/dev/null || { echo "hyperfine not found" >&2; exit 64; }
command -v python3 >/dev/null || { echo "python3 not found" >&2; exit 64; }

(cd "$ROOT" && cargo build --release -p relay-cli -p relay-echo-server)

mkdir -p "$OUT"
WORK=$(mktemp -d)
SERVER_PID=
cleanup() {
    if [[ -n $SERVER_PID ]]; then
        kill "$SERVER_PID" 2>/dev/null || true
        wait "$SERVER_PID" 2>/dev/null || true
    fi
    rm -rf "$WORK"
}
trap cleanup EXIT

"$ECHO_SERVER" --port "$PORT" --bind 127.0.0.1 2>"$WORK/echo.log" &
SERVER_PID=$!
for _ in $(seq 50); do
    curl -s -o /dev/null "http://127.0.0.1:$PORT/ready" && break
    sleep 0.1
done

# The fixture env `ci` points at 127.0.0.1:8787; -V moves it to the benchmark port.
HOST=http://127.0.0.1:$PORT
RELAY_RUN=("$RELAY" run "$PROJECT" --env ci -V "host=$HOST")

# The request list comes from one relay run, so curl sends the URLs relay resolved, globals included.
"${RELAY_RUN[@]}" --json >"$WORK/run.json"
python3 - "$WORK/run.json" "$WORK" <<'PY'
import json, shlex, sys

report = json.load(open(sys.argv[1]))
work = sys.argv[2]
requests = [r["request"] for r in report["results"]]
each = ["#!/bin/sh", "set -e"]
each += [f"curl -s -o /dev/null -X {r['method']} {shlex.quote(r['url'])}" for r in requests]
single = []
for i, r in enumerate(requests):
    if i:
        single.append("--next")
    single += ["-s", "-o", "/dev/null", "-X", r["method"], r["url"]]
open(f"{work}/curl-each.sh", "w").write("\n".join(each) + "\n")
open(f"{work}/curl-single.sh", "w").write(
    "#!/bin/sh\nexec curl " + " ".join(shlex.quote(a) for a in single) + "\n"
)
status = report["run"]["status"]
print(f"{len(requests)} requests, run status {status}")
if status != "passed":
    sys.exit("relay run did not pass, the comparison would be meaningless")
PY
chmod +x "$WORK/curl-each.sh" "$WORK/curl-single.sh"

hyperfine --warmup 5 --runs 100 -N --export-markdown "$OUT/startup.md" --export-json "$OUT/startup.json" \
    "$RELAY --version"

hyperfine --warmup 3 --runs "$RUNS" --export-markdown "$OUT/run.md" --export-json "$OUT/run.json" \
    -n "relay run" "$(printf '%q ' "${RELAY_RUN[@]}")" \
    -n "curl, one process per request" "$WORK/curl-each.sh" \
    -n "curl, one process" "$WORK/curl-single.sh"

if command -v ijhttp >/dev/null; then
    hyperfine --shell=default --warmup 1 --runs "$IJHTTP_RUNS" --export-markdown "$OUT/ijhttp.md" --export-json "$OUT/ijhttp.json" \
        -n "ijhttp" "cd $(printf '%q' "$WORK") && ijhttp --env-file $(printf '%q' "$PROJECT/http-client.env.json") --private-env-file $(printf '%q' "$PROJECT/http-client.private.env.json") --env ci -V host=$HOST $(printf '%q ' "$PROJECT"/*.http)"
else
    echo "ijhttp not found, skipping the reference run" >&2
fi

echo "Results in $OUT"
