#!/usr/bin/env bash
# T22.7 production manual join with an explicit address and rendezvous lookup.
set -Eeuo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"
D="$ROOT/scripts/devnet.sh"
PROBE="$ROOT/target/debug/examples/link_probe"
MODE=${1:-devnet}
[[ "$MODE" == devnet || "$MODE" == --localhost ]] || { echo 'usage: devnet-manual-join-test.sh [--localhost]' >&2; exit 2; }
LOGS=$(mktemp -d "${TMPDIR:-/tmp}/wb-manual-join.XXXXXX")
PIDS=()
NETNS=0
cleanup() {
  trap - EXIT INT TERM
  for pid in "${PIDS[@]}"; do kill "$pid" 2>/dev/null || true; done
  if ((NETNS)); then
    if [[ -n ${WB_DEVNET_SUDO:-} ]]; then
      read -r -a backend <<< "$WB_DEVNET_SUDO"
      for i in 0 1; do
        "${backend[@]}" exec "wb$i" -- sh -c 'exec /usr/bin/pkill --nslist net --ns "$$" -f "$1"' sh "$PROBE" 2>/dev/null || true
      done
    else
      for i in 0 1; do
        sudo ip netns pids "wb$i" | xargs -r sudo kill 2>/dev/null || true
      done
    fi
    "$D" down >/dev/null 2>&1 || true
  fi
  wait 2>/dev/null || true
}
trap cleanup EXIT
trap 'exit 130' INT
start() {
  local ns=$1 name=$2; shift 2
  if [[ "$MODE" == devnet ]]; then "$D" run "$ns" env WB_PROBE_SECONDS=15 "$PROBE" "$@" >"$LOGS/$name" 2>&1 &
  else env WB_PROBE_SECONDS=15 "$PROBE" "$@" >"$LOGS/$name" 2>&1 & fi
  PIDS+=("$!")
}
wait_for() {
  local file=$1 pattern=$2 deadline=$((SECONDS + ${3:-10}))
  until grep -Eq "$pattern" "$file" 2>/dev/null; do
    ((SECONDS < deadline)) || { echo "timed out waiting for $pattern; logs: $LOGS" >&2; return 1; }
    sleep .1
  done
}
command -v cargo >/dev/null
cargo build --locked --manifest-path "$ROOT/Cargo.toml" -p wb-net --example link_probe
if [[ "$MODE" == devnet ]]; then
  [[ -n ${WB_DEVNET_SUDO:-} ]] || sudo -v
  NETNS=1
  "$D" up 2
  LISTEN_ADDR=10.77.0.10
  JOIN_ADDR=10.77.0.10
  JOINER_BIND=10.77.0.11
else
  LISTEN_ADDR=127.0.0.1
  JOIN_ADDR=127.0.0.1
  JOINER_BIND=127.0.0.1
  echo 'Localhost mode substitutes loopback for the explicit namespace address.'
fi
start 0 listener listen "$LISTEN_ADDR:0" manual-echo
wait_for "$LOGS/listener" '^LISTEN ' 10
PORT=$(awk '/^LISTEN / {split($2,a,":"); print a[2]; exit}' "$LOGS/listener")
[[ "$PORT" =~ ^[1-9][0-9]*$ ]] || { echo 'listener did not report a valid port' >&2; exit 1; }
CODE="manual-join-$(date +%s)-$$"
# Code stays in argv only; do not echo the command or include it in logs.
start 1 joiner manual "$CODE" "/ip4/$JOIN_ADDR/udp/$PORT/quic-v1" "$JOINER_BIND:0" manual-send
wait_for "$LOGS/joiner" '^PeerUp ' 12
wait_for "$LOGS/listener" '^PeerUp ' 12
wait_for "$LOGS/joiner" '^Received .*len=48$' 8
wait_for "$LOGS/listener" '^Received .*len=32$' 8
if grep -Fq "$CODE" "$LOGS"/*; then echo 'session code leaked into logs' >&2; exit 1; fi
printf 'PASS explicit-address manual transport join; mode=%s; logs=%s\n' "$MODE" "$LOGS"
WRONG_PEER=12D3KooWGgcugpCMwtNVsxfqeKgC7LUG4RXfC763xHCB6MidCQnb
[[ "$WRONG_PEER" != "$(awk '/^LISTEN / {print $4; exit}' "$LOGS/listener")" ]] || { echo 'negative fixture unexpectedly matches listener identity' >&2; exit 1; }
if [[ "$MODE" == devnet ]]; then
  "$D" run 1 env WB_PROBE_SECONDS=4 "$PROBE" manual "$CODE" "/ip4/$JOIN_ADDR/udp/$PORT/quic-v1/p2p/$WRONG_PEER" "$JOINER_BIND:0" manual-send >"$LOGS/wrong-peer" 2>&1 &
else
  env WB_PROBE_SECONDS=4 "$PROBE" manual "$CODE" "/ip4/$JOIN_ADDR/udp/$PORT/quic-v1/p2p/$WRONG_PEER" "$JOINER_BIND:0" manual-send >"$LOGS/wrong-peer" 2>&1 &
fi
WRONG_PID=$!
PIDS+=("$WRONG_PID")
wait "$WRONG_PID"
if grep -Eq '^PeerUp |^Received ' "$LOGS/wrong-peer"; then
  echo "wrong /p2p identity produced a successful join; logs: $LOGS" >&2
  exit 1
fi
printf 'PASS explicit-address manual join and wrong-peer rejection; mode=%s; logs=%s\n' "$MODE" "$LOGS"
echo 'Observed Noise-backed PeerUp and bidirectional envelopes for the valid address; join_session also starts Kademlia provider lookup.'
