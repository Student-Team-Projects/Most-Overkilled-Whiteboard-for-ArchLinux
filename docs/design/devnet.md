# Design: dev network on one laptop

Topology and lifecycle of the namespace dev network (ADR 0017). Script: `scripts/devnet.sh`; bridge self-check `scripts/devnet-test.sh`.
Overview → `docs/architecture.md` · discovery contract → `docs/contracts/discovery.md`.

In bridge mode, namespaces are `wb0` through `wb<N-1>`, attached to bridge `wbbr0`. Namespace `wb<i>` uses
`10.77.0.<i+10>/24` and a default route via `eth0`. Netem affects both ends of each veth:
`chaos i delay 50ms` adds about 100 ms per round trip; `loss 20%` fails about 36% of exchanges.
`heal` flushes stale ARP entries. Self-check: `scripts/devnet-test.sh`.

Hole punching is proven by `scripts/devnet-hole-punch-test.sh` (ADR 0044). NAT scenarios use
`devnet.sh up N --nat port-restricted` or `--nat symmetric`. Each `wb<i>` then has a private `10.78.<i>.0/30` home link to router namespace
`wbr<i>`; the router's WAN link joins `wbbr0`. A separate `wbrext` namespace at
`10.77.0.250` is the external egress target.

Port-restricted mode keeps the home's port on a fixed external address; symmetric mode uses fully
randomized masquerade ports.

nftables and `sudo` are required. Forwarding rules stay in `wbr*`; the root namespace holds only
the bridge and veth endpoints. Chaos affects home `eth0` and router `lan0`; status shows the home
address. `devnet.sh down` removes both topologies. Optional NAT self-check:
`sudo bash scripts/devnet-nat-test.sh`.

```mermaid
flowchart TB
    subgraph bridge_mode["bridge mode only"]
    subgraph host["laptop · root namespace"]
        br["bridge wbbr0"]
    end
    subgraph n0["netns wb0 · 10.77.0.10"]
        a0["wb instance"] --- q0["netem: loss · latency"]
    end
    subgraph n1["netns wb1 · 10.77.0.11"]
        a1["wb instance"] --- q1["netem"]
    end
    subgraph nN["netns wbN-1 · 10.77.0.N+9"]
        aN["wb instance"] --- qN["netem"]
    end
    q0 ---|veth| br
    q1 ---|veth| br
    qN ---|veth| br
    end
```

```mermaid
flowchart LR
    up["devnet.sh up N"] --> run["devnet.sh run i cmd"]
    run --> chaos["devnet.sh chaos i netem…"]
    chaos --> clear["devnet.sh chaos i clear"]
    run --> partition["devnet.sh partition i"]
    partition --> heal["devnet.sh heal i"]
    clear --> down["devnet.sh down"]
    heal --> down
    status["devnet.sh status"]
```

## Reading guide

| Rule | Source |
|---|---|
| each bridge-mode instance has its own IP; broadcast works on the bridge | ADR 0017 |
| bridge mode needs `iproute2` (Arch base) + `sudo`; NAT mode also needs `nftables`; nothing persists | ADR 0017 |
| plain `127.0.0.1` ports stay for quick runs and CI | ADR 0017 |
| port range for the plain mode | open (G14) |
| real virtual network of the other team | open (G11) |
