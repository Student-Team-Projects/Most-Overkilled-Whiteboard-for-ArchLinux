#!/usr/bin/env bash
# Live NAT self-check. Run with sudo; needs iproute2, nftables, ping, python3, setsid.
set -uo pipefail
D="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/devnet.sh"
pass=0 fail=0
HELPER_PIDS=()
TEST_TMP=''
stop_helpers() {
  local pid
  # Include a job interrupted between launch and registration, too. Each helper
  # owns a session, so sudo monitors and any descendants receive the signal.
  local -a pids=("${HELPER_PIDS[@]}")
  while read -r pid; do pids+=("$pid"); done < <(jobs -pr)
  for pid in "${pids[@]}"; do
    kill -TERM -- "-$pid" 2>/dev/null || true
    kill -TERM "$pid" 2>/dev/null || true
  done
  for pid in "${pids[@]}"; do wait "$pid" 2>/dev/null || true; done
  HELPER_PIDS=()
}
cleanup() {
  stop_helpers
  [[ -z "$TEST_TMP" ]] || rm -rf "$TEST_TMP"
  "$D" down >/dev/null 2>&1 || true
}
trap cleanup EXIT
trap 'exit 130' INT
trap 'exit 143' TERM
check() {
  local name=$1; shift
  if "$@" >/dev/null 2>&1; then printf 'PASS  %s\n' "$name"; ((pass+=1));
  else printf 'FAIL  %s\n' "$name"; ((fail+=1)); fi
}
has_rule() { sudo ip netns exec wbr0 nft list table ip wb_nat | grep -Eq "$1"; }
unreachable() { ! sudo ip netns exec "$1" ping -c1 -W1 "$2"; }
write_udp_helper() {
  cat >"$TEST_TMP/udp.py" <<'PY'
import secrets
import selectors
import socket
import sys
import time

ENDPOINTS = (("10.77.0.251", 47010), ("10.77.0.252", 47010), ("10.77.0.251", 47013))
MAPPING_PORT = 47011
FILTER_PORT = 47012  # Fresh private tuple: no mapping probes have used this port.
REPLY_TIMEOUT = 2
FILTER_WINDOW = 1


def send(sock, payload, peer):
    if sock.sendto(payload, peer) != len(payload):
        raise RuntimeError("incomplete UDP send")


def serve():
    selector = selectors.DefaultSelector()
    sockets = []
    for endpoint in ENDPOINTS:
        sock = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
        sock.bind(endpoint)  # Explicit address; no wildcard or SO_REUSEADDR.
        sockets.append(sock)
        selector.register(sock, selectors.EVENT_READ)
    print("ready", flush=True)
    while True:
        for key, _ in selector.select():
            sock = key.fileobj
            payload, peer = sock.recvfrom(1024)
            action, token = payload.decode("ascii").split()
            if action == "filter":
                if sock is not sockets[0]:
                    raise RuntimeError("filter contact must use endpoint A")
                # Send through the bound sockets, never a competing sender.
                send(sockets[1], f"blocked-ip {token}".encode(), peer)
                send(sockets[2], f"blocked-port {token}".encode(), peer)
                send(sockets[0], f"allowed {token}".encode(), peer)
            elif action != "probe":
                raise RuntimeError("unknown probe")
            # The public receiver reports the translated client tuple, and
            # echoes the nonce so a diagnostic or stale response cannot pass.
            send(sock, f"{token} {peer[0]} {peer[1]}".encode(), peer)


def observed(sock, endpoint, token):
    sock.settimeout(REPLY_TIMEOUT)
    send(sock, f"probe {token}".encode(), endpoint)
    payload, peer = sock.recvfrom(1024)
    nonce, address, port = payload.decode("ascii").split()
    if peer != endpoint or nonce != token or address != "10.77.0.100":
        raise RuntimeError("invalid public observation")
    port = int(port)
    if not 1 <= port <= 65535:
        raise RuntimeError("invalid translated port")
    print(f"observed {endpoint}: {address}:{port}", flush=True)
    return address, port


def mapping(mode):
    with socket.socket(socket.AF_INET, socket.SOCK_DGRAM) as sock:
        sock.bind(("0.0.0.0", MAPPING_PORT))
        peers = [observed(sock, endpoint, secrets.token_hex(16)) for endpoint in ENDPOINTS]
    if mode == "port-restricted":
        return len(set(peers)) == 1
    return len(set(peers)) == len(ENDPOINTS)


def filtering():
    with socket.socket(socket.AF_INET, socket.SOCK_DGRAM) as sock:
        sock.bind(("0.0.0.0", FILTER_PORT))  # This socket sends AND receives.
        token = secrets.token_hex(16)
        send(sock, f"filter {token}".encode(), ENDPOINTS[0])
        expected = {f"allowed {token}".encode()}
        observation = False
        deadline = time.monotonic() + REPLY_TIMEOUT
        while True:
            remaining = deadline - time.monotonic()
            if remaining <= 0:
                break
            sock.settimeout(remaining)
            try:
                payload, peer = sock.recvfrom(1024)
            except socket.timeout:
                break
            if peer != ENDPOINTS[0]:
                return False
            if payload in expected:
                expected.remove(payload)
            else:
                fields = payload.decode("ascii").split()
                if (observation or len(fields) != 3 or fields[0] != token
                        or fields[1] != "10.77.0.100" or not 1 <= int(fields[2]) <= 65535):
                    return False
                observation = True
            if not expected and observation:
                # Keep listening for blocked probes even if allowed arrived first.
                deadline = min(deadline, time.monotonic() + FILTER_WINDOW)
        return observation and not expected


if sys.argv[1] == "serve":
    serve()
elif sys.argv[1] == "mapping":
    sys.exit(0 if mapping(sys.argv[2]) else 1)
elif sys.argv[1] == "filtering":
    sys.exit(0 if filtering() else 1)
else:
    sys.exit("unknown helper mode")
PY
}
start_udp_echo() {
  local attempt
  setsid sudo ip netns exec wbrext python3 "$TEST_TMP/udp.py" serve >"$TEST_TMP/public.log" 2>&1 &
  HELPER_PIDS+=("$!")
  for ((attempt = 0; attempt < 40; attempt++)); do
    kill -0 "${HELPER_PIDS[0]}" 2>/dev/null || return 1
    grep -qx ready "$TEST_TMP/public.log" && return 0
    sleep 0.05
  done
  return 1
}
udp_home_check() {
  local pid rc
  setsid sudo ip netns exec wb0 python3 "$TEST_TMP/udp.py" "$@" >"$TEST_TMP/home.log" 2>&1 &
  pid=$!; HELPER_PIDS+=("$pid")
  wait "$pid"; rc=$?
  # It has been reaped; do not retain a PID that could later be reused.
  unset "HELPER_PIDS[${#HELPER_PIDS[@]}-1]"
  return "$rc"
}
udp_mapping_matches() { udp_home_check mapping port-restricted; }
udp_mapping_differs() { udp_home_check mapping symmetric; }
udp_filtering_proof() { udp_home_check filtering; }
check_mode() {
  local mode=$1
  if ! "$D" up 2 --nat "$mode"; then
    printf 'FAIL  %s: setup failed\n' "$mode"; ((fail+=1)); return 0
  fi
  if ! sudo ip -n wbrext address add 10.77.0.251/24 dev wbrextn ||
     ! sudo ip -n wbrext address add 10.77.0.252/24 dev wbrextn ||
     ! start_udp_echo; then
    printf 'FAIL  %s: UDP fixture setup failed\n' "$mode"; ((fail+=1))
    stop_helpers
    "$D" down || { printf 'FAIL  %s: teardown command failed\n' "$mode"; ((fail+=1)); }
    return 0
  fi
  check "$mode: home 0 cannot reach home 1" unreachable wb0 10.78.1.2
  check "$mode: home 1 cannot reach home 0" unreachable wb1 10.78.0.2
  check "$mode: egress to relay-side namespace" sudo ip netns exec wb0 ping -c1 -W1 10.77.0.250
  if [[ "$mode" == port-restricted ]]; then
    check "$mode: fixed external port range rule" has_rule 'snat to 10\.77\.0\.100:40000-60000'
    check "$mode: UDP mapping is endpoint-independent" udp_mapping_matches
    check "$mode: filtering admits contacted endpoint only" udp_filtering_proof
  else
    check "$mode: randomized masquerade rule" has_rule 'masquerade fully-random'
    check "$mode: UDP mapping is endpoint-dependent" udp_mapping_differs
  fi
  stop_helpers
  if ! "$D" down; then
    printf 'FAIL  %s: teardown command failed\n' "$mode"; ((fail+=1)); return 0
  fi
  check "$mode: down removes home/router namespaces" no_nat_namespaces
  check "$mode: down removes external endpoint" no_external_namespace
}
no_nat_namespaces() { ! ip netns list | grep -Eq '^(wb[0-9]+|wbr[0-9]+|wbrext)\b'; }
no_external_namespace() { ! ip netns list | grep -q '^wbrext\b'; }
command -v nft >/dev/null && command -v ip >/dev/null && command -v ping >/dev/null &&
  command -v python3 >/dev/null && command -v setsid >/dev/null || {
  echo 'iproute2, nftables, ping, python3, and setsid are required' >&2; exit 2;
}
TEST_TMP=$(mktemp -d) || exit 2
write_udp_helper || exit 2
check_mode port-restricted
check_mode symmetric
printf '%s\n' "---- $pass passed, $fail failed"
((fail == 0 && pass >= 15))
