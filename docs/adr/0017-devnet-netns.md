# 0017 — Dev network: Linux namespaces on one laptop

Status: accepted · 2026-10-14

Amended by ADR 0037 (2026-12-03): direct, manual, and LAN proof is required; NAT traversal,
relay, and DCUtR proof are deferred. Amended by ADR 0044 (2026-12-28): the NAT topologies prove
hole punching and the relay fallback.

- **Context:** the other team's virtual network will be usable late in the semester; we need several
  "devices" with real networking from M1.
- **Decision:** `scripts/devnet.sh` creates N network namespaces on one bridge — each instance gets its
  own IP, broadcast works, `tc netem` adds loss / latency / partitions. Plain `127.0.0.1` ports stay
  for quick runs and CI (no root).
- **Constraints:** Basic bridge mode needs Arch Linux `iproute2` (in base) and `sudo`; it is light and fully reversible —
  `devnet.sh down` removes everything, nothing persists across reboot.
- **Amendment (2026-11-29):** Optional per-home router namespaces provide port-restricted or symmetric NAT via nftables; NAT mode requires `iproute2`, `nftables`, and `sudo`, and all forwarding/NAT rules remain inside `wbr*` namespaces.
