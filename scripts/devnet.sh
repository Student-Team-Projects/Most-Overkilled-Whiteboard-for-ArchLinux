#!/usr/bin/env bash
set -euo pipefail

# Show the supported commands and their arguments.
usage() {
  cat <<'EOF'
Usage:
  devnet.sh up N
  devnet.sh up N --nat port-restricted|symmetric
  devnet.sh down
  devnet.sh run <i> <cmd...>
  devnet.sh chaos <i> <netem args...>
  devnet.sh chaos <i> clear
  devnet.sh partition <i>
  devnet.sh heal <i>
  devnet.sh status

Bridge mode creates namespaces wb0 through wb<N-1> on wbbr0 (ADR 0017),
with addresses 10.77.0.<i+10>/24. NAT mode uses private 10.78.<i>.2/30.
`up` resets: it runs `down` first.
`heal <i>` clears any chaos on that peer; partition and chaos share the netem qdisc.
Chaos/partition netem is applied on both ends of the peer's veth, so values apply
in each direction: `chaos i delay 50ms` adds ~100 ms round trip with i; `loss 20%`
drops ~36% of request+reply exchanges. `heal` also flushes stale ARP entries so
the peer is reachable at once.

Bridge self-check (needs sudo + socat): scripts/devnet-test.sh
NAT self-check (needs sudo + nftables + python3 + setsid): scripts/devnet-nat-test.sh
NAT mode puts each home behind wbr<i> and creates wbrext (relay-side test host).
Router links are in wbr* namespaces; nftables rules are in those routers only.
NAT mode requires nftables.

No traffic across the bridge? Docker's br_netfilter may be filtering it:
  sudo sysctl net.bridge.bridge-nf-call-iptables=0
EOF
}

# Remove all namespaces and links owned by this script.
down() {
  local name i
  while read -r name _; do
    if [[ "$name" =~ ^wb([0-9]+|rext)$ ]] || [[ "$name" =~ ^wbr[0-9]+$ ]]; then
      sudo ip netns del "$name" 2>/dev/null || true
    fi
  done < <(sudo ip netns list)
  for ((i = 0; i < 50; i++)); do
    sudo ip link del "wbv${i}h" 2>/dev/null || true
    sudo ip link del "wbri${i}h" 2>/dev/null || true
    sudo ip link del "wbro${i}h" 2>/dev/null || true
  done
  sudo ip link del wbrevth 2>/dev/null || true
  sudo ip link del wbbr0 2>/dev/null || true
}

# Recreate a bridge and between one and fifty connected namespaces.
up() {
  local count=$1 mode=${2:-} i ns host peer address router inside outside
  if [[ ! "$count" =~ ^[0-9]+$ ]] || ((count < 1 || count > 50)); then
    echo "up requires N between 1 and 50" >&2
    return 2
  fi
  if [[ -n "$mode" && "$mode" != port-restricted && "$mode" != symmetric ]]; then
    echo "NAT mode must be port-restricted or symmetric" >&2; return 2
  fi
  if [[ -n "$mode" ]] && ! command -v nft >/dev/null; then
    echo "NAT mode requires nftables (nft)" >&2; return 2
  fi
  # A setup failure must not leave a partial network. Disable the trap before
  # invoking down from the handler to avoid recursive failure cleanup.
  trap 'local rc=$?; trap - ERR INT TERM; down || true; exit "$rc"' ERR
  trap 'trap - ERR INT TERM; down || true; exit 130' INT
  trap 'trap - ERR INT TERM; down || true; exit 143' TERM
  down
  sudo ip link add wbbr0 type bridge
  sudo ip link set wbbr0 up
  for ((i = 0; i < count; i++)); do
    ns="wb$i"
    host="wbv${i}h"
    peer="wbv${i}n"
    address=$((i + 10))
    sudo ip netns add "$ns"
    if [[ -z "$mode" ]]; then
      sudo ip link add "$host" type veth peer name "$peer"
      sudo ip link set "$host" master wbbr0
      sudo ip link set "$host" up
      sudo ip link set "$peer" netns "$ns"
      sudo ip -n "$ns" link set lo up
      sudo ip -n "$ns" link set "$peer" name eth0
      sudo ip -n "$ns" address add "10.77.0.$address/24" dev eth0
      sudo ip -n "$ns" link set eth0 up
      sudo ip -n "$ns" route add default dev eth0
    else
      router="wbr$i"; inside="wbri${i}h"; outside="wbro${i}h"
      sudo ip netns add "$router"
      sudo ip link add "$inside" type veth peer name "wbri${i}n"
      sudo ip link set "wbri${i}n" netns "$ns"
      sudo ip -n "$ns" link set lo up
      sudo ip -n "$ns" link set "wbri${i}n" name eth0
      sudo ip -n "$ns" address add "10.78.$i.2/30" dev eth0
      sudo ip -n "$ns" link set eth0 up
      sudo ip -n "$ns" route add default via "10.78.$i.1"
      sudo ip link set "$inside" netns "$router"
      sudo ip -n "$router" link set "$inside" name lan0
      sudo ip -n "$router" address add "10.78.$i.1/30" dev lan0
      sudo ip -n "$router" link set lan0 up
      sudo ip link add "$outside" type veth peer name "wbro${i}n"
      sudo ip link set "$outside" master wbbr0; sudo ip link set "$outside" up
      sudo ip link set "wbro${i}n" netns "$router"
      sudo ip -n "$router" address add "10.77.0.$((100+i))/24" dev "wbro${i}n"
      sudo ip -n "$router" link set "wbro${i}n" name wan0
      sudo ip -n "$router" link set wan0 up
      sudo ip -n "$router" link set lo up
      sudo ip netns exec "$router" sysctl -q -w net.ipv4.ip_forward=1
      if [[ "$mode" == port-restricted ]]; then
        sudo ip netns exec "$router" nft -f - <<EOF
table ip wb_nat {
  chain postrouting {
    type nat hook postrouting priority srcnat;
    oifname "wan0" ip saddr 10.78.$i.0/30 meta l4proto { tcp, udp } snat to 10.77.0.$((100+i)):1024-65535
    oifname "wan0" ip saddr 10.78.$i.0/30 snat to 10.77.0.$((100+i))
  }
  # Like a home router. Accepting a peer's early packet here would claim its port in conntrack
  # and move the home's own mapping, which breaks hole punching.
  chain input { type filter hook input priority filter; policy drop; }
  chain forward {
    type filter hook forward priority filter; policy drop;
    iifname "lan0" oifname "wan0" accept
    iifname "wan0" oifname "lan0" ct state established,related accept
  }
}
EOF
      else
        sudo ip netns exec "$router" nft -f - <<EOF
table ip wb_nat {
  chain postrouting {
    type nat hook postrouting priority srcnat;
    oifname "wan0" ip saddr 10.78.$i.0/30 masquerade fully-random
  }
  # Like a home router. Accepting a peer's early packet here would claim its port in conntrack
  # and move the home's own mapping, which breaks hole punching.
  chain input { type filter hook input priority filter; policy drop; }
  chain forward {
    type filter hook forward priority filter; policy drop;
    iifname "lan0" oifname "wan0" accept
    iifname "wan0" oifname "lan0" ct state established,related accept
  }
}
EOF
      fi
    fi
  done
  if [[ -n "$mode" ]]; then
    sudo ip netns add wbrext
    sudo ip link add wbrevth type veth peer name wbrextn
    sudo ip link set wbrevth master wbbr0; sudo ip link set wbrevth up
    sudo ip link set wbrextn netns wbrext
    sudo ip -n wbrext link set lo up
    sudo ip -n wbrext address add 10.77.0.250/24 dev wbrextn
    sudo ip -n wbrext link set wbrextn up
  fi
  trap - ERR INT TERM
}

# Run a command in a namespace as the user who invoked this script.
run() {
  local index=$1 user=${SUDO_USER:-$(id -un)}
  shift
  if [[ ! "$index" =~ ^[0-9]+$ ]] || ((index > 49)) || (($# == 0)); then
    echo "run requires a namespace index from 0 to 49 and a command" >&2
    return 2
  fi
  sudo --preserve-env=WAYLAND_DISPLAY,XDG_RUNTIME_DIR,DISPLAY,HOME \
    ip netns exec "wb$index" \
    sudo --preserve-env=WAYLAND_DISPLAY,XDG_RUNTIME_DIR,DISPLAY,HOME \
      -u "$user" -- "$@"
}

# Apply or clear a netem qdisc on a namespace interface.
chaos() {
  local index=$1
  shift
  if [[ ! "$index" =~ ^[0-9]+$ ]] || ((index > 49)) || (($# == 0)); then
    echo "chaos requires a namespace index from 0 to 49 and netem arguments" >&2
    return 2
  fi
  if [[ "$1" == clear ]]; then
    sudo ip netns exec "wb$index" tc qdisc del dev eth0 root 2>/dev/null || true
    if sudo ip netns exec "wbr$index" ip link show lan0 >/dev/null 2>&1; then
      sudo ip netns exec "wbr$index" tc qdisc del dev lan0 root 2>/dev/null || true
    else
      sudo tc qdisc del dev "wbv${index}h" root 2>/dev/null || true
    fi
    local ns
    while read -r ns _; do
      if [[ "$ns" =~ ^wb[0-9]+$ ]]; then
        sudo ip -n "$ns" neigh flush nud failed 2>/dev/null || true
        sudo ip -n "$ns" neigh flush nud incomplete 2>/dev/null || true
      fi
    done < <(sudo ip netns list)
  else
    sudo ip netns exec "wb$index" tc qdisc replace dev eth0 root netem "$@"
    if sudo ip netns exec "wbr$index" ip link show lan0 >/dev/null 2>&1; then
      sudo ip netns exec "wbr$index" tc qdisc replace dev lan0 root netem "$@"
    else
      sudo tc qdisc replace dev "wbv${index}h" root netem "$@"
    fi
  fi
}

# Print each managed namespace, address, and current qdisc.
status() {
  local i ns address qdisc
  for ((i = 0; i < 50; i++)); do
    ns="wb$i"
    if sudo ip netns exec "$ns" ip link show eth0 >/dev/null 2>&1; then
      address=$(sudo ip -n "$ns" -o -4 addr show dev eth0 | awk 'NR==1 {print $4}')
      qdisc=$(sudo ip netns exec "$ns" tc qdisc show dev eth0)
      printf '%s %s %s\n' "$ns" "$address" "$qdisc"
    fi
  done
}

if (($# == 0)); then
  usage
  exit 2
fi

command=$1
shift
# Opt-in root-owned backend; split argv without eval (no shell quoting in this variable).
if [[ -n ${WB_DEVNET_SUDO:-} ]]; then
  read -r -a backend <<< "$WB_DEVNET_SUDO"
  case "$command" in
    up|down) "${backend[@]}" "$command" "$@" ;;
    run|chaos|partition|heal)
      (($# >= 1)) && [[ $1 =~ ^([0-9]|[1-4][0-9])$ ]] || { echo 'index must be 0..49' >&2; exit 2; }
      ns="wb$1"
      shift
      case "$command" in
        run)
          (($# >= 1)) || { usage >&2; exit 2; }
          exec "${backend[@]}" exec "$ns" -- "$@"
          ;;
        partition|heal)
          (($# == 0)) || { usage >&2; exit 2; }
          profile=partition
          [[ $command != heal ]] || profile=clear
          "${backend[@]}" netem "$ns" "$profile"
          ;;
        chaos)
          case "$*" in
            clear) profile=clear ;;
            'loss 100%') profile=partition ;;
            'loss 20% delay 50ms') profile=loss-delay ;;
            *) echo 'wrapper supports only clear, loss 100%, or loss 20% delay 50ms' >&2; exit 2 ;;
          esac
          "${backend[@]}" netem "$ns" "$profile"
          ;;
      esac
      ;;
    status)
      (($# == 0)) || { usage >&2; exit 2; }
      while read -r ns _; do
        [[ $ns =~ ^wb([0-9]|[1-4][0-9])$ ]] || continue
        qdisc=$("${backend[@]}" exec "$ns" -- /usr/bin/tc qdisc show dev eth0)
        printf '%s 10.77.0.%s/24 %s\n' "$ns" "$(( ${ns#wb} + 10 ))" "$qdisc"
      done < <(ip netns list)
      ;;
    help) usage ;;
    *) usage >&2; exit 2 ;;
  esac
  exit
fi

case "$command" in
  help) usage ;;
  up) (($# == 1)) || { (($# == 3)) && [[ $2 == --nat ]] || { usage >&2; exit 2; }; }; up "$1" "${3:-}" ;;
  down) (($# == 0)) || { usage >&2; exit 2; }; down ;;
  run) (($# >= 2)) || { usage >&2; exit 2; }; run "$@" ;;
  chaos) (($# >= 2)) || { usage >&2; exit 2; }; chaos "$@" ;;
  partition) (($# == 1)) || { usage >&2; exit 2; }; chaos "$1" loss 100% ;;
  heal) (($# == 1)) || { usage >&2; exit 2; }; chaos "$1" clear ;;
  status) (($# == 0)) || { usage >&2; exit 2; }; status ;;
  *) usage >&2; exit 2 ;;
esac
