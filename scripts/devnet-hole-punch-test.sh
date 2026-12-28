#!/usr/bin/env bash
# Two peers behind different NATs join by session code through a public relay (ADR 0044).
# Port-restricted NATs must end on a direct connection, symmetric NATs on the relay.
# Run as root or with sudo; needs iproute2 and nftables.
set -Eeuo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"
source "$ROOT/scripts/support/transport.sh"
transport_init wb-hole-punch
DRAW="${PROBE%/link_probe}/draw_probe"
CODE='hole-punch-secret'
RELAY_ADDR=10.77.0.250:4001
pass=0 fail=0
cleanup() {
  trap - EXIT INT TERM
  "$D" down >/dev/null 2>&1 || true
  if ((fail)); then
    for log in "$LOGS"/*; do echo "--- $log"; cat "$log"; done
  fi
}
trap cleanup EXIT
trap 'exit 130' INT
trap 'exit 143' TERM
check() {
  local label=$1; shift
  if "$@"; then echo "PASS  $label"; pass=$((pass + 1));
  else echo "FAIL  $label"; fail=$((fail + 1)); fi
}
both_log() { grep -Eq "$2" "$LOGS/$1-a" && grep -Eq "$2" "$LOGS/$1-b"; }
same_board() {
  both_log "$1" '^SYNCED ' && [[ $(grep -h '^SYNCED ' "$LOGS/$1-a" "$LOGS/$1-b" | sort -u | wc -l) == 1 ]]
}
either_logs() { grep -Eq "$2" "$LOGS/$1-a" "$LOGS/$1-b"; }
no_code() { ! grep -Fq "$CODE" "$LOGS/$1-a" "$LOGS/$1-b"; }

# scenario <nat mode> <seconds> <upgrade outcome> <path>
scenario() {
  local mode=$1 seconds=$2 outcome=$3 path=$4 relay a b
  "$D" up 2 --nat "$mode"
  sudo ip netns exec wbrext "$PROBE" relay "$RELAY_ADDR" >"$LOGS/$mode-relay" 2>&1 &
  wait_for "$LOGS/$mode-relay" '^BOOTSTRAP_ADDR ' 5
  relay=$(awk '/^BOOTSTRAP_ADDR / {print $2}' "$LOGS/$mode-relay")
  # Each home advertises its private address, as the app does.
  start_process 0 "$mode-a" "$DRAW" 0 "$CODE" "$relay" 10.78.0.2 "$seconds"
  a=$LAST_PID
  start_process 1 "$mode-b" "$DRAW" 1 "$CODE" "$relay" 10.78.1.2 "$seconds"
  b=$LAST_PID
  wait "$a" "$b" || true
  check "$mode: both peers see each other's strokes and erasures" same_board "$mode"
  check "$mode: direct upgrade $outcome" either_logs "$mode" "direct upgrade with .* $outcome"
  check "$mode: the session runs $path" both_log "$mode" "connected $path"
  check "$mode: the session code is not logged" no_code "$mode"
  sudo ip netns pids wbrext | xargs -r sudo kill
}

[[ "$MODE" == devnet ]] || { echo 'NATs need namespaces' >&2; exit 2; }
cargo build --locked -p wb-net -p wb-backend --example link_probe --example draw_probe
scenario port-restricted 20 succeeded directly
scenario symmetric 45 failed 'through a relay'
echo "---- $pass passed, $fail failed; logs: $LOGS"
((fail == 0))
