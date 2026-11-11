#!/usr/bin/env bash
# Measures the `relay open` handoff (D13, docs/benchmarks.md): time from the CLI starting to the app
# receiving the relay:// URL, with the app already running and from a cold start (app quit).
# Needs macOS and the relay app installed, so Launch Services knows the relay:// scheme.
# Usage: scripts/measure-open.sh [path]   (default: fixtures)
# Env: MEASURE_RUNS (default 10), RELAY_BIN (default target/release/relay)
set -euo pipefail

ROOT=$(cd "$(dirname "$0")/.." && pwd)
TARGET=${1:-$ROOT/fixtures}
RUNS=${MEASURE_RUNS:-10}
RELAY=${RELAY_BIN:-$ROOT/target/release/relay}
APP_ID=io.github.konradmichalik.relay

[[ $(uname) == Darwin ]] || { echo "measure-open: macOS only" >&2; exit 1; }
[[ -x $RELAY ]] || cargo build --release -p relay-cli --manifest-path "$ROOT/Cargo.toml"

LOG=$(mktemp -t relay-open-trace)
trap 'rm -f "$LOG"' EXIT
# relay open writes cli-start and forwards the variable to an app it starts; the app writes app-received.
export RELAY_TRACE_OPEN=$LOG

running() {
  [[ $(osascript -e "application id \"$APP_ID\" is running") == true ]]
}

quit_app() {
  if running; then
    osascript -e "tell application id \"$APP_ID\" to quit" >/dev/null
  fi
  for _ in $(seq 100); do
    running || { sleep 0.5; return; }
    sleep 0.1
  done
  echo "measure-open: the app did not quit" >&2
  exit 1
}

# One handoff in milliseconds: app-received minus cli-start from the trace file.
measure() {
  : >"$LOG"
  "$RELAY" open "$TARGET"
  for _ in $(seq 1000); do
    if grep -q '^app-received ' "$LOG"; then
      awk '$1 == "cli-start" { s = $2 } $1 == "app-received" { r = $2 }
           END { printf "%.1f\n", (r - s) / 1000 }' "$LOG"
      return
    fi
    sleep 0.01
  done
  echo "measure-open: no app-received within 10 s; is the app built with RELAY_TRACE_OPEN support?" >&2
  exit 1
}

summary() {
  sort -n | awk -v label="$1" '{ v[NR] = $1 }
    END { printf "%-8s runs %d  min %.1f ms  median %.1f ms  max %.1f ms\n",
          label, NR, v[1], v[int((NR + 1) / 2)], v[NR] }'
}

# The app must be started by relay open so that it inherits RELAY_TRACE_OPEN.
quit_app
measure >/dev/null
sleep 2

for _ in $(seq "$RUNS"); do
  measure
  sleep 0.3
done | summary running

for _ in $(seq "$RUNS"); do
  quit_app
  measure
done | summary cold
