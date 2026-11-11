#!/usr/bin/env bash
# Runs every conformance case (or the ones named as arguments) with ijhttp and relay against a fresh
# echo server, normalises both sides and diffs them. Exits 0 only when every case passes.
# With --cli as first argument it runs the CLI cases in cli-cases/ instead (local ijhttp only).
set -euo pipefail

ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
CLI=false
if [[ ${1:-} == --cli ]]; then
    CLI=true
    shift
fi
CASES="$ROOT/conformance/cases"
$CLI && CASES="$ROOT/conformance/cli-cases"
HARNESS=(python3 -I "$ROOT/conformance/harness.py")
MODE=${CONFORMANCE_IJHTTP:-local}
WORK=${CONFORMANCE_WORK:-$(mktemp -d "${TMPDIR:-/tmp}/relay-conformance.XXXXXX")}
ECHO_SERVER="$ROOT/target/debug/relay-echo-server"
RELAY=${CONFORMANCE_RELAY:-$ROOT/target/debug/relay}
SERVER_PID=""

stop_server() {
    if [[ -n $SERVER_PID ]]; then
        kill "$SERVER_PID" 2>/dev/null || true
        wait "$SERVER_PID" 2>/dev/null || true
        SERVER_PID=""
    fi
}
trap stop_server EXIT
trap 'stop_server; exit 130' INT TERM

if $CLI && [[ $MODE != local ]]; then
    echo "--cli supports only CONFORMANCE_IJHTTP=local" >&2
    exit 64
fi
case $MODE in
    local) command -v ijhttp >/dev/null || { echo "ijhttp not found (or set CONFORMANCE_IJHTTP=docker)" >&2; exit 64; } ;;
    docker) command -v docker >/dev/null || { echo "docker not found" >&2; exit 64; } ;;
    *) echo "CONFORMANCE_IJHTTP must be local or docker, got: $MODE" >&2; exit 64 ;;
esac

(cd "$ROOT" && cargo build --quiet -p relay-echo-server -p relay-cli)

# run_tool <case dir> <tool> <output dir>
run_tool() {
    local case_dir=$1 tool=$2 out=$3 port bind=127.0.0.1 arg code=0
    local argv=()
    mkdir -p "$out"
    port=$("${HARNESS[@]}" port)
    "${HARNESS[@]}" prepare --repo "$ROOT" --case "$case_dir" --tool "$tool" --out "$out" \
        --port "$port" --mode "$MODE" --relay "$RELAY"
    if [[ $tool == ijhttp && $MODE == docker ]]; then
        bind=0.0.0.0
    fi
    "$ECHO_SERVER" --port "$port" --bind "$bind" --record-all "$tool" 2>"$out/echo.log" &
    SERVER_PID=$!
    "${HARNESS[@]}" wait --port "$port"
    while IFS= read -r -d '' arg; do
        argv+=("$arg")
    done <"$out/argv"
    (cd "$out/files" && "${argv[@]}") >"$out/tool.log" 2>&1 || code=$?
    echo "$code" >"$out/exit"
    "${HARNESS[@]}" collect --port "$port" --tool "$tool" --out "$out"
    stop_server
}

# run_cli_tool <case dir> <tool> <output dir>: same argv for both tools, cwd is the copied case
run_cli_tool() {
    local case_dir=$1 tool=$2 out=$3 port closed arg code=0
    local argv=()
    mkdir -p "$out"
    port=$("${HARNESS[@]}" port)
    closed=$("${HARNESS[@]}" port)
    "${HARNESS[@]}" cli-prepare --case "$case_dir" --tool "$tool" --out "$out" \
        --port "$port" --closed-port "$closed" --relay "$RELAY"
    "$ECHO_SERVER" --port "$port" --bind 127.0.0.1 --record-all "$tool" 2>"$out/echo.log" &
    SERVER_PID=$!
    "${HARNESS[@]}" wait --port "$port"
    while IFS= read -r -d '' arg; do
        argv+=("$arg")
    done <"$out/argv"
    (cd "$out/files" && CONFORMANCE_CLI_VALUE=from-env "${argv[@]}") >"$out/tool.log" 2>&1 </dev/null || code=$?
    echo "$code" >"$out/exit"
    stop_server
}

names=("$@")
if [[ ${#names[@]} -eq 0 ]]; then
    for dir in "$CASES"/*/; do
        names+=("$(basename "$dir")")
    done
fi

mkdir -p "$WORK"
if [[ -n $(ls -A "$WORK") ]]; then
    echo "work directory is not empty: $WORK" >&2
    exit 64
fi
for name in "${names[@]}"; do
    case_dir="$CASES/$name"
    [[ -f $case_dir/case.toml ]] || { echo "unknown case: $name" >&2; exit 64; }
    for tool in ijhttp relay; do
        if $CLI; then
            run_cli_tool "$case_dir" "$tool" "$WORK/$name/$tool"
        else
            run_tool "$case_dir" "$tool" "$WORK/$name/$tool"
        fi
    done
    if $CLI; then
        "${HARNESS[@]}" cli-compare --case "$case_dir" --work "$WORK/$name"
    else
        "${HARNESS[@]}" compare --case "$case_dir" --work "$WORK/$name"
    fi
done

"${HARNESS[@]}" summary --work "$WORK"
