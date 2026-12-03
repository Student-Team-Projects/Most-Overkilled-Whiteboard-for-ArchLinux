#!/usr/bin/env bash
# Shared process mechanics. Callers own traps, cleanup and scenario assertions.
transport_init() {
  local prefix=$1
  shift
  D="$ROOT/scripts/devnet.sh"
  PROBE="${CARGO_TARGET_DIR:-$ROOT/target}/debug/examples/link_probe"
  MODE=${1:-devnet}
  [[ "$MODE" == devnet || "$MODE" == --localhost ]] || { echo "usage: ${0##*/} [--localhost]" >&2; exit 2; }
  LOGS=$(mktemp -d "${TMPDIR:-/tmp}/$prefix.XXXXXX")
  PIDS=()
  NETNS=0
}

wait_for() {
  local file=$1 pattern=$2 deadline=$((SECONDS + ${3:-10}))
  until grep -Eq "$pattern" "$file" 2>/dev/null; do
    ((SECONDS < deadline)) || { echo "timed out: $pattern in $file" >&2; return 1; }
    sleep 0.1
  done
}

start_process() {
  local ns=$1 name=$2
  shift 2
  if [[ "$MODE" == devnet ]]; then
    "$D" run "$ns" "$@" >"$LOGS/$name" 2>&1 &
  else
    "$@" >"$LOGS/$name" 2>&1 &
  fi
  LAST_PID=$!
  PIDS+=("$LAST_PID")
}
