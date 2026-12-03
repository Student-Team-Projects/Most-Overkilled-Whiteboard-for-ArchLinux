#!/usr/bin/env bash
# #70 real link checks. Default needs sudo; --localhost proves the process scenarios without netns.
# Logs are retained and printed on failure. Warm-build + scenarios have a 285 s wall-clock budget.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"
D="$ROOT/scripts/devnet.sh"
PROBE="$ROOT/target/debug/examples/link_probe"
MODE=${1:-devnet}
BASE_PORT=${WB_LINK_PORT_BASE:-47070}
[[ "$BASE_PORT" =~ ^[1-9][0-9]{0,4}$ ]] && ((BASE_PORT <= 65533)) || { echo 'WB_LINK_PORT_BASE must be 1..65533' >&2; exit 2; }
FRAME_PORT=$BASE_PORT
CYCLE_PORT=$((BASE_PORT + 1))
FORGET_PORT=$((BASE_PORT + 2))
[[ "$MODE" == devnet || "$MODE" == --localhost ]] || { echo 'usage: devnet-link-test.sh [--localhost]' >&2; exit 2; }
LOGS=$(mktemp -d "${TMPDIR:-/tmp}/wb-link.XXXXXX")
PIDS=()
NETNS=0
pass=0 fail=0
SELF=$$
cleanup() {
  trap - EXIT INT TERM
  for pid in "${PIDS[@]}"; do kill -CONT "$pid" 2>/dev/null || true; kill -TERM "$pid" 2>/dev/null || true; done
  for pid in "${PIDS[@]}"; do kill -KILL "$pid" 2>/dev/null || true; done
  # sudo's run wrapper can outlive its parent shell; stop namespace processes before teardown.
  if ((NETNS)); then
    if [[ -z ${WB_DEVNET_SUDO:-} ]]; then
      for i in 0 1 2 3; do
        sudo ip netns pids "wb$i" | xargs -r sudo kill 2>/dev/null || true
      done
    fi
    "$D" down >/dev/null 2>&1 || true
  fi
  wait 2>/dev/null || true
}
trap cleanup EXIT
trap 'exit 130' INT
trap 'echo "FAIL wall-clock budget exceeded; logs: $LOGS" >&2; exit 1' TERM
# A hard bound also catches an unexpected startup or wait failure. Cleanup kills this watchdog.
(sleep 285; kill -TERM "$SELF") &
PIDS+=("$!")

check() {
  local label=$1
  shift
  if "$@"; then echo "PASS  $label"; pass=$((pass + 1));
  else echo "FAIL  $label (logs: $LOGS)"; fail=$((fail + 1)); fi
}
wait_for() {
  local file=$1 pattern=$2 deadline=$((SECONDS + $3))
  until grep -Eq "$pattern" "$file" 2>/dev/null; do
    ((SECONDS < deadline)) || { echo "timed out: $pattern in $file" >&2; return 1; }
    sleep 0.1
  done
}
start() {
  local ns=$1 log=$2 seconds=$3
  shift 3
  if [[ "$MODE" == devnet ]]; then
    "$D" run "$ns" env WB_PROBE_SECONDS="$seconds" \
      WB_PROBE_QUEUE_TRIGGER="$LOGS/queue-$ns" WB_PROBE_RECONNECT_TRIGGER="$LOGS/redial-$ns" \
      "$PROBE" "$@" >"$LOGS/$log" 2>&1 &
  else
    env WB_PROBE_SECONDS="$seconds" \
      WB_PROBE_QUEUE_TRIGGER="$LOGS/queue-$ns" WB_PROBE_RECONNECT_TRIGGER="$LOGS/redial-$ns" \
      "$PROBE" "$@" >"$LOGS/$log" 2>&1 &
  fi
  LAST_PID=$!
  PIDS+=("$LAST_PID")
}
# Only the fixed eth0 state transition needs privilege in this scenario.
set_link() {
  if [[ -n ${WB_DEVNET_SUDO:-} ]]; then
    local -a backend
    read -r -a backend <<< "$WB_DEVNET_SUDO"
    "${backend[@]}" link "wb$1" "$2"
  else
    sudo ip -n "wb$1" link set eth0 "$2"
  fi
}
peer_up() { wait_for "$LOGS/$1" '^PeerUp ' 15; }
received() { grep -Eq "^Received .*len=$2$" "$LOGS/$1"; }

# Check actual endpoint connect traces, not retransmitted UDP packets or a predicted schedule.
# A still-pending QUIC handshake may suppress the 3 s retry; skipped deadlines are allowed.
backoff() {
  awk '
    /^PeerDown / && !down {split($2,a,"="); down=a[2]}
    /^Attempt / && down {
      split($2,a,"="); t=a[2]-down
      if (t < 0 || t-last < 500) next
      last=t; n++; ok=0
      for (i=1;i<=7;i++) if (t>=due[i]-350 && t<=due[i]+1500) {ok=1; slots[i]=1}
      if (!ok) bad=1
    }
    BEGIN {split("1000 3000 7000 15000 31000 61000 91000",due," ")}
    END {exit !(down && n>=5 && slots[1] && slots[5] && slots[6] && slots[7] && !bad)}
  ' "$LOGS/forget-dial"
}
forgotten() {
  awk '
    /^PeerDown / && !down {split($2,a,"="); down=a[2]}
    /^Attempt / && down {split($2,a,"="); if (a[2]-down >= 120000) late=1}
    /^ForgetObservation / {observed=1}
    /^FINISHED / {split($2,a,"="); quiet=(a[2]-down>=155000)}
    END {exit !(down && observed && quiet && !late)}
  ' "$LOGS/forget-dial"
}
reconnected() {
  local first second
  first=$(awk '/^PeerUp / {print $3; exit}' "$LOGS/cycle-dial")
  second=$(awk '/^PeerUp / {n++; if(n==2) {print $3; exit}}' "$LOGS/cycle-dial")
  [[ -n "$second" ]] || return 1
  if [[ "$MODE" == devnet ]]; then [[ "$first" == "$second" ]]; else [[ "$first" != "$second" ]]; fi
}
no_replay() {
  grep -Eq '^QUEUED_DOWN .*accepted=32 len=64$' "$LOGS/cycle-dial" &&
    grep -q '^DownSend .*Err(Disconnected)' "$LOGS/cycle-dial" &&
    received "$CYCLE_RECEIVE" 80 && ! received cycle-listen 64 && ! received "$CYCLE_RECEIVE" 64
}

malformed_continues() {
  awk '
    /^PeerUp / {ups++}
    /^PeerDown / {down=1}
    /^Received .*len=32$/ {good=(ups==1 && !down)}
    END {exit !good}
  ' "$LOGS/malformed-listen"
}
raw_recovers() {
  grep -q '^SENT oversize-followup len=48 new_stream=true same_identity=true$' "$LOGS/oversize-dial" &&
  awk '
    /^PeerUp / {ups++; if (ups==1) peer=$3; if (ups==2) same=($3==peer && down)}
    /^PeerDown / {down=1}
    /^Received .*len=48$/ {good=(ups==2 && same && $3==peer)}
    END {exit !good}
  ' "$LOGS/oversize-listen"
}
raw_reset() {
  wait_for "$LOGS/oversize-dial" '^RawStreamClosed ' 15 &&
    wait_for "$LOGS/oversize-listen" '^StreamResetObserved ' 2 &&
    grep -q '^RAW_OVERSIZE prefix=1201 body_bytes=0$' "$LOGS/oversize-dial"
}

command -v cargo >/dev/null
check 'build probe' timeout 60 cargo build --locked --manifest-path "$ROOT/Cargo.toml" -p wb-net --example link_probe
((fail == 0)) || exit 1
if [[ "$MODE" == devnet ]]; then
  if [[ -z ${WB_DEVNET_SUDO:-} ]]; then sudo -v; fi
  NETNS=1
  "$D" up 4
  REMOTE=10.77.0.11
  FORGET_REMOTE=10.77.0.13
  BIND=0.0.0.0
else
  REMOTE=127.0.0.1
  FORGET_REMOTE=127.0.0.1
  BIND=127.0.0.1
  echo 'Localhost: kill/restart creates a NEW peer; explicit address rediscovery is used only here.'
  echo 'Devnet: veth down/up keeps the listener process and identity, testing same-peer reconnect.'
fi

echo "Evidence: $LOGS"
start 1 size-listen 6 listen "$BIND:$FRAME_PORT" receive
FRAME_LISTENER=$LAST_PID
wait_for "$LOGS/size-listen" '^LISTEN ' 5
start 0 size-dial 4 dial "$REMOTE:$FRAME_PORT" "$BIND:0" send-sizes
wait "$LAST_PID"
check 'QUIC + Noise + identify + exactly 1200 B Received' bash -c \
  'grep -q "^PeerUp " "$1/size-dial" && grep -q "^PeerUp " "$1/size-listen" && grep -q "SENT max len=1200" "$1/size-dial" && grep -q "^Received .*len=1200$" "$1/size-listen"' _ "$LOGS"
wait "$FRAME_LISTENER"

start 1 malformed-listen 7 listen "$BIND:$FRAME_PORT" receive
FRAME_LISTENER=$LAST_PID
wait_for "$LOGS/malformed-listen" '^LISTEN ' 5
start 0 malformed-dial 4 dial "$REMOTE:$FRAME_PORT" "$BIND:0" send-malformed
wait "$LAST_PID"
check 'malformed envelope increments counter' grep -Eq '^Reject wrong_magic=[1-9]' "$LOGS/malformed-listen"
check 'valid follow-up after malformed is Received on the original stream' malformed_continues
wait "$FRAME_LISTENER"

start 1 oversize-listen 10 listen "$BIND:$FRAME_PORT" expect-oversize
wait_for "$LOGS/oversize-listen" '^LISTEN ' 5
start 0 oversize-dial 8 raw-oversize "$REMOTE:$FRAME_PORT" "$BIND:0"
check 'raw prefix-only 1201 B frame closes/resets the stream' raw_reset
wait "$LAST_PID"
check 'later valid envelope is Received on a new stream with the same raw identity' raw_recovers

# Independent pairs let the >2 min expiry observation overlap the down/up scenario.
start 1 cycle-listen 95 listen "$BIND:$CYCLE_PORT" receive
CYCLE_LISTENER=$LAST_PID
CYCLE_RECEIVE=cycle-listen
start 3 forget-listen 180 listen "$BIND:$FORGET_PORT" receive
FORGET_LISTENER=$LAST_PID
wait_for "$LOGS/cycle-listen" '^LISTEN ' 5
wait_for "$LOGS/forget-listen" '^LISTEN ' 5
start 0 cycle-dial 90 dial "$REMOTE:$CYCLE_PORT" "$BIND:0" lifecycle
start 2 forget-dial 180 dial "$FORGET_REMOTE:$FORGET_PORT" "$BIND:0" lifecycle
FORGET_DIAL=$LAST_PID
peer_up cycle-dial
peer_up forget-dial
wait_for "$LOGS/cycle-listen" '^Received .*len=32$' 5
if [[ "$MODE" == devnet ]]; then
  set_link 1 down
  set_link 3 down
else
  # Stop reads first so the old-stream queue can be filled, then kill both listeners.
  kill -STOP "$CYCLE_LISTENER"
fi
touch "$LOGS/queue-0"
wait_for "$LOGS/cycle-dial" '^QUEUED_DOWN ' 3
if [[ "$MODE" == --localhost ]]; then
  kill -KILL "$CYCLE_LISTENER" "$FORGET_LISTENER"
  wait "$CYCLE_LISTENER" 2>/dev/null || true
  wait "$FORGET_LISTENER" 2>/dev/null || true
fi
check 'veth outage / listener death emits PeerDown' wait_for "$LOGS/cycle-dial" '^PeerDown ' 20
wait_for "$LOGS/forget-dial" '^PeerDown ' 20
# Cover early exponential retry gaps before healing; a capped retry can then recover at ~61 s.
sleep 34
if [[ "$MODE" == devnet ]]; then
  set_link 1 up
else
  start 1 cycle-restarted 75 listen "$BIND:$CYCLE_PORT" receive
  wait_for "$LOGS/cycle-restarted" '^LISTEN ' 5
  CYCLE_RECEIVE=cycle-restarted
  touch "$LOGS/redial-0"
fi
check 'PeerUp after recovery (same identity on veth; new identity after localhost restart)' wait_for "$LOGS/cycle-dial" '^PeerUp .*count=2$' 40
check 'recovered identity matches scenario' reconnected
if [[ "$MODE" == --localhost ]]; then
  wait_for "$LOGS/cycle-restarted" '^Received .*len=80$' 5
fi
check 'fresh post-reconnect envelope is Received' wait_for "$LOGS/$CYCLE_RECEIVE" '^Received .*len=80$' 5
# The independent expiry run also gives the recovery pair time to finish, exposing delayed replay.
check 'expiry probe completes full quiet observation window' wait "$FORGET_DIAL"
check '32 accepted old-stream queued envelopes are never replayed; sends after PeerDown reject' no_replay
check 'real reconnect attempt timestamps obey capped 1–30 s backoff' backoff
check 'disconnected peer forgotten after ~2 min; no further attempts through >=155 s down' forgotten
printf '\n---- %s passed, %s failed; runtime=%ss; evidence: %s\n' "$pass" "$fail" "$SECONDS" "$LOGS"
# A marker is an inference from real attempt silence; the adapter has no public forget event.
grep -E '^(PeerDown|Attempt|ForgetObservation|FINISHED) ' "$LOGS/forget-dial"
if ((fail)); then
  for log in "$LOGS"/*; do [[ -f "$log" ]] && { echo "--- $log"; cat "$log"; }; done
fi
((fail == 0))
