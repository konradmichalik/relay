#!/usr/bin/env bash
# Measures app start for M2-14 (docs/benchmarks.md): cold start until a workspace is opened, and
# opening a 200-file workspace with the app running. Times run from `open` to the `workspace-opened`
# trace line the app writes when `RELAY_TRACE_OPEN` is set.
# Usage: scripts/measure-app.sh [bundle]   (default: target/release/bundle/macos/relay.app)
# Env: MEASURE_RUNS (default 10)
set -euo pipefail

ROOT=$(cd "$(dirname "$0")/.." && pwd)
BUNDLE=${1:-$ROOT/target/release/bundle/macos/relay.app}
RUNS=${MEASURE_RUNS:-10}
APP_ID=io.github.konradmichalik.relay
SMALL=$ROOT/fixtures

[[ $(uname) == Darwin ]] || { echo "measure-app: macOS only" >&2; exit 1; }
[[ -d $BUNDLE ]] || { echo "measure-app: build the bundle first: (cd app && npm run tauri -- build --bundles app)" >&2; exit 1; }

WORK=$(mktemp -d -t relay-measure-app)
LOG=$WORK/trace
trap 'rm -f "$LOG" && find "$WORK" -name "*.http" -delete && find "$WORK" -depth -type d -empty -delete' EXIT

# 200 synthetic files of about 270 lines each, built from the fixtures, in 10 folders.
LARGE=$WORK/workspace
for i in $(seq -w 1 200); do
  mkdir -p "$LARGE/area$((10#$i % 10))"
  cat "$ROOT"/fixtures/project/*.http >"$LARGE/area$((10#$i % 10))/api-$i.http"
done

now() { perl -MTime::HiRes=time -e 'printf "%d\n", time * 1e6'; }
running() { [[ $(osascript -e "application id \"$APP_ID\" is running") == true ]]; }

quit_app() {
  if running; then
    osascript -e "tell application id \"$APP_ID\" to quit" >/dev/null
  fi
  for _ in $(seq 100); do
    running || { sleep 0.5; return; }
    sleep 0.1
  done
  echo "measure-app: the app did not quit" >&2
  exit 1
}

# Opens a folder through the URL scheme in exactly this bundle (not the installed app).
open_folder() { open -a "$BUNDLE" "$@"; }

# Milliseconds from $1 (unix µs) to the $2-th workspace-opened line.
wait_opened() {
  for _ in $(seq 2000); do
    local at
    at=$(grep '^workspace-opened ' "$LOG" | sed -n "$2p" | cut -d' ' -f2 || true)
    if [[ -n $at ]]; then
      awk -v s="$1" -v t="$at" 'BEGIN { printf "%.1f\n", (t - s) / 1000 }'
      return
    fi
    sleep 0.005
  done
  echo "measure-app: no workspace-opened within 10 s" >&2
  exit 1
}

summary() {
  sort -n | awk -v label="$1" '{ v[NR] = $1 }
    END { printf "%-14s runs %d  min %.1f ms  median %.1f ms  max %.1f ms\n",
          label, NR, v[1], v[int((NR + 1) / 2)], v[NR] }'
}

cold() {
  for _ in $(seq "$RUNS"); do
    quit_app
    : >"$LOG"
    local start
    start=$(now)
    open_folder --env RELAY_TRACE_OPEN="$LOG" "relay://open?path=$1"
    wait_opened "$start" 1
  done
}

cold "$SMALL" | summary "cold, fixtures"
cold "$LARGE" | summary "cold, 200"

# App running: alternate the folders so every URL switches the workspace.
quit_app
: >"$LOG"
open_folder --env RELAY_TRACE_OPEN="$LOG" "relay://open?path=$SMALL"
wait_opened "$(now)" 1 >/dev/null
sleep 2
opened=1
for _ in $(seq "$RUNS"); do
  start=$(now)
  open_folder "relay://open?path=$LARGE"
  opened=$((opened + 1))
  wait_opened "$start" "$opened"
  sleep 0.5
  open_folder "relay://open?path=$SMALL"
  opened=$((opened + 1))
  wait_opened "$(now)" "$opened" >/dev/null
  sleep 0.5
done | summary "running, 200"
quit_app
