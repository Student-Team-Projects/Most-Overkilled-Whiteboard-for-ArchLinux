# Contract: `Discovery`

Status: accepted · 2026-11-16 · finds peers and board sessions through libp2p (ADR 0032). Sans-IO
protocol state; adapter lifecycle is surfaced through `Link`.

## Operations

- `tick` — accepts injected current time and returns protocol effects for rendezvous and expiry.
- `on_link_event` — accepts `PeerUp` or `PeerDown` and injected time; returns protocol effects.
- `peers` — returns peers currently believed alive and their open board.
- `sessions` — returns board sessions available for the current session code.

## Guarantees

1. `peers()` never contains self.
2. The adapter owns connection establishment and does not replay messages; lifecycle comes
   from `Link`, and `BoardSync` starts full-log catch-up after `PeerUp` (ADR 0035).
3. The Kademlia provider key is `SHA-256("wb-rendezvous-v1" || session_code)`. The code is never
   published or logged. DHT observers see the hash and peer addresses.
4. Public-DHT lookup by code and manual `ip:port` or multiaddr join both remain supported.
   Only providers returned for the current code, or manually supplied peers, qualify for a
   `Link` board-protocol session (ADR 0036); bootstrap/routing peers alone do not.

## Conformance tests

| Guarantee | Coverage |
|---|---|
| 1 | Candidate and live-peer views exclude self |
| 2 | Lifecycle comes from Link; BoardSync starts catch-up after peer up |
| 3 | Same code derives the same provider key; the raw code is absent from publications and logs |
| 4 | Same-code lookup and manual join succeed; different codes sharing a bootstrap exchange no board traffic (Link guarantee 5) |

## Not guaranteed

- A synchronized peer view or a bound on discovery time.
- Session-code authorization: anyone with the code can join.
- Reachability when no DHT node offers a relay (ADR 0044).

## Impls

| Layer | Impl |
|---|---|
| M1 | public Kademlia rendezvous and direct/manual join |
| M4 | LAN / virtual network discovery |

## Connection

Dial discovered or manual endpoints directly. Public Amino bootstrap remains available with no
custom config; custom bootstrap addresses come only from the user's TOML or devnet config.
Peers behind NATs are published at a relay address and upgraded to a direct one (ADR 0044).
