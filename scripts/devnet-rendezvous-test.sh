#!/usr/bin/env bash
# #71 Kademlia rendezvous scenario. Default uses ADR 0017 namespaces; --localhost uses loopback.
set -Eeuo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"
D="$ROOT/scripts/devnet.sh"
PROBE="$ROOT/target/debug/examples/link_probe"
MODE=${1:-devnet}
[[ "$MODE" == devnet || "$MODE" == --localhost ]] || { echo 'usage: devnet-rendezvous-test.sh [--localhost]' >&2; exit 2; }
LOGS=$(mktemp -d "${TMPDIR:-/tmp}/wb-rendezvous.XXXXXX")
CODE='rendezvous-secret-71'
PIDS=()
NETNS=0
pass=0 fail=0
SELF=$$
FINALIZED=0
CHECKS=(
  'build rendezvous probe'
  'bootstrap starts and advertises a reachable address'
  'peer A connects to bootstrap'
  'peer B joins the same session'
  'A and B discover each other through Kademlia provider lookup'
  'A and B receive an envelope in both directions'
  'peer C on a different code does not connect to A or B'
  'session code is absent from all probe output and provider-key hex is present'
)
completed=()
cleanup() {
  trap - EXIT INT TERM ERR
  for pid in "${PIDS[@]}"; do kill "$pid" 2>/dev/null || true; done
  if ((NETNS)); then
    if [[ -z ${WB_DEVNET_SUDO:-} ]]; then
      for i in 0 1 2; do sudo ip netns pids "wb$i" | xargs -r sudo kill 2>/dev/null || true; done
    fi
    "$D" down >/dev/null 2>&1 || true
  fi
  wait 2>/dev/null || true
}
on_exit() {
  local status=$?
  trap - EXIT INT TERM ERR
  cleanup
  finish "$status"
  status=$?
  exit "$status"
}
finish() {
  local status=$1 label
  ((FINALIZED)) && return
  FINALIZED=1
  if ((status != 0)); then
    for label in "${CHECKS[@]}"; do
      if [[ ! " ${completed[*]} " == *"|$label|"* ]]; then
        echo "FAIL  $label (scenario aborted; logs: $LOGS)"
        fail=$((fail + 1))
      fi
    done
  fi
  if ((fail)); then
    for log in "$LOGS"/*; do [[ -f "$log" ]] && { echo "--- $log"; cat "$log"; }; done
  fi
  printf '\n---- %s passed, %s failed; runtime=%ss; evidence: %s\n' "$pass" "$fail" "$SECONDS" "$LOGS"
  ((fail == 0 || status != 0)) || status=1
  return "$status"
}
trap on_exit EXIT
trap 'exit 130' INT
trap 'echo "FAIL wall-clock budget exceeded" >&2; exit 1' TERM
trap 'status=$?; trap - ERR; echo "FAIL unexpected command error at line $LINENO (status $status)" >&2; exit "$status"' ERR
(sleep 170; kill -TERM "$SELF") & PIDS+=("$!")
mark() { completed+=("|$1|"); }
check() {
  local label=$1; shift
  if "$@"; then echo "PASS  $label"; pass=$((pass+1));
  else echo "FAIL  $label (logs: $LOGS)"; fail=$((fail+1)); fi
  mark "$label"
}
wait_for() {
  local file=$1 pattern=$2 deadline=$((SECONDS+$3))
  until grep -Eq "$pattern" "$file" 2>/dev/null; do
    ((SECONDS < deadline)) || { echo "timed out: $pattern in $file" >&2; return 1; }
    sleep .1
  done
}
start() {
  local index=$1 name=$2; shift 2
  if [[ "$MODE" == devnet ]]; then "$D" run "$index" "$PROBE" rendezvous "$@" >"$LOGS/$name" 2>&1 &
  else "$PROBE" rendezvous "$@" >"$LOGS/$name" 2>&1 & fi
  LAST_PID=$!; PIDS+=("$LAST_PID")
}
command -v cargo >/dev/null
check 'build rendezvous probe' timeout 60 cargo build --locked --manifest-path "$ROOT/Cargo.toml" -p wb-net --example link_probe
((fail == 0)) || exit 1
if [[ "$MODE" == devnet ]]; then
  if [[ -z ${WB_DEVNET_SUDO:-} ]]; then sudo -v; fi
  NETNS=1; "$D" up 3
  IP0=10.77.0.10; IP1=10.77.0.11; IP2=10.77.0.12
else
  IP0=127.0.0.1; IP1=127.0.0.1; IP2=127.0.0.1
fi
echo "Evidence: $LOGS"
start 0 bootstrap bootstrap "$IP0"
wait_for "$LOGS/bootstrap" '^BOOTSTRAP_ADDR ' 8
BOOTSTRAP=$(awk '/^BOOTSTRAP_ADDR / {print $2; exit}' "$LOGS/bootstrap")
[[ -n "$BOOTSTRAP" ]] || { echo 'bootstrap address missing' >&2; exit 1; }
if [[ -n "${WB_RENDEZVOUS_BOOTSTRAP_OVERRIDE:-}" ]]; then BOOTSTRAP=$WB_RENDEZVOUS_BOOTSTRAP_OVERRIDE; fi
check 'bootstrap starts and advertises a reachable address' grep -q '^BOOTSTRAP_ADDR ' "$LOGS/bootstrap"
start 1 peer-a host "$CODE" "$BOOTSTRAP" "$IP1"
wait_for "$LOGS/peer-a" '^PeerUp peer=' 15
mark 'peer A connects to bootstrap'
echo 'PASS  peer A connects to bootstrap'; pass=$((pass+1))
sleep 2
start 2 peer-b join "$CODE" "$BOOTSTRAP" "$IP2"
wait_for "$LOGS/peer-a" '^LISTEN ' 8; wait_for "$LOGS/peer-b" '^LISTEN ' 8
aid=$(awk '/^LISTEN / {print $4; exit}' "$LOGS/peer-a")
bid=$(awk '/^LISTEN / {print $4; exit}' "$LOGS/peer-b")
bootstrap_id=$(awk '/^LISTEN / {print $4; exit}' "$LOGS/bootstrap")
mark 'peer B joins the same session'
echo 'PASS  peer B joins the same session'; pass=$((pass+1))
start 2 peer-c join 'different-session-71' "$BOOTSTRAP" "$IP2"
wait_for "$LOGS/peer-c" '^LISTEN ' 8
wait_for "$LOGS/peer-c" "^PeerUp peer=$bootstrap_id$" 12
check 'A and B discover each other through Kademlia provider lookup' bash -c 'deadline=$((SECONDS+35)); until grep -q "^PeerUp peer=$2$" "$1/peer-a" && grep -q "^PeerUp peer=$3$" "$1/peer-b"; do ((SECONDS < deadline)) || exit 1; sleep .1; done' _ "$LOGS" "$bid" "$aid"
check 'A and B receive an envelope in both directions' bash -c 'deadline=$((SECONDS+5)); until grep -q "^Received peer=$2 " "$1/peer-a" && grep -q "^Received peer=$3 " "$1/peer-b"; do ((SECONDS < deadline)) || exit 1; sleep .1; done' _ "$LOGS" "$bid" "$aid"
wait "$LAST_PID"
grep -q '^FINISHED$' "$LOGS/peer-c"
check 'peer C on a different code does not connect to A or B' bash -c '! grep -Eq "^PeerUp peer=($2|$3)$" "$1/peer-c"' _ "$LOGS" "$aid" "$bid"
check 'session code is absent from all probe output and provider-key hex is present' bash -c '! grep -R -F "$2" "$1" >/dev/null && grep -Eq "^PROVIDER_KEY [0-9a-f]{64}$" "$1/peer-a" && grep -Eq "^PROVIDER_KEY [0-9a-f]{64}$" "$1/peer-b"' _ "$LOGS" "$CODE"
finish 0
