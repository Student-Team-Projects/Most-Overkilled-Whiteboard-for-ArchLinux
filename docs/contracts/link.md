# Contract: `Link`

Status: accepted · 2026-11-16 · carries protocol messages between peers (ADR 0032). The
`Libp2pLink` adapter carries protocol traffic in the application. The deterministic simulator
uses the concrete `Sim` API; there is no shared `Link` trait (ADR 0041).

## Operations

- `send` — accepts destination `PeerId` and one message of at most 1200 bytes; reports local
  acceptance or a local error, not remote delivery.
- Events — `Received(peer, message)`, `PeerUp(peer)`, and `PeerDown(peer)` report a complete
  incoming message and the adapter's current peer lifecycle view. The driver feeds these events
  to the sans-IO core.

## Guarantees

1. A message accepted by `send` is delivered as one complete message or not delivered; it is never
   merged with another message or silently truncated.
2. The maximum message is 1200 bytes. The length prefix on the libp2p stream is outside this cap;
   the ADR 0021 envelope is the capped unit.
3. Messages use a u16 big-endian length prefix. A decoded length above 1200 resets the stream;
   framing cannot resynchronize. A malformed envelope within the limit is dropped and counted by
   the T26 reject counters while the stream stays open.
4. The adapter reconnects with backoff of about 1 s to 30 s and forgets a peer after about 2 min
   without contact. It emits lifecycle events and does not replay messages.
5. Open a board-protocol session only to a peer returned as a provider for the current session
   code or explicitly supplied by manual join (ADR 0036). Accept inbound sessions from any peer;
   the code is not admission control (ADR 0032 §7). Bootstrap/routing connections and protocol
   support alone never make `Link` open a session. An existing transport connection may be reused
   once the peer qualifies for an outbound session.
6. A peer behind a NAT is reachable through a relay (ADR 0044). `Link` tries to replace a relayed
   connection with a direct one before it opens the board session, and opens it on the relay if
   that fails. The relay itself never gets a session.

## Not guaranteed

- Delivery, ordering, or duplicate suppression. Protocols tolerate loss, reordering, and repeats.
- A lasting session on a relay: public relays limit time and bytes (ADR 0044).
- A bound on peer detection or reconnection time.
- Cryptographic session-code authorization; discovery scoping does not prove knowledge of a secret.

## Implementations

| Use | Implementation |
|---|---|
| Application | `Libp2pLink`, backed by libp2p |
| Deterministic simulation | concrete `Sim`, with seeded loss, duplication, reordering, partitions, and lifecycle events |

These implementations do not implement a common Rust trait, and there is no shared conformance
suite. The tables below describe the intended behavior and where it is exercised; they do not
claim that every behavior is tested against both implementations.

## Coverage

| Guarantee | Coverage |
|---|---|
| 1 | Simulation tests exercise complete messages under seeded loss, duplication, and reordering |
| 2 | Devnet: an envelope up to 1200 bytes is delivered; an over-limit frame resets its stream |
| 3 | Devnet: malformed envelope is counted and dropped; stream remains up |
| 4 | Simulation tests exercise up/down events under partitions. Devnet: reconnect backoff, ~2 min expiry, and no replay after reconnect |
| 5 | A peer with a different code, reachable through the same DHT, gets no session and no `PeerUp` at either side because neither side opens one |
| 5 | Same-code provider and explicit manual endpoint each establish a session; a provider already connected for DHT traffic still qualifies |
| 5 | Inbound sessions are accepted regardless of code; no outbound session is opened without a same-code provider result or manual endpoint |
| 6 | Localhost: peers that cannot dial each other meet through a relay and keep talking after it is gone. Devnet: port-restricted NATs end on a direct session, symmetric NATs on a relayed one |
| Integration | Devnet (ADR 0017, amended by ADR 0037): direct, manual, and LAN connectivity |

The backend simulation exercises `SimpleLocalBoard` and `BoardSync` over `Sim`. It does not
exercise `Backend`, bounded queues, or the net thread. The behavior of those components is covered
by backend tests and the real adapter integration, not by `wb-sim`.

For `Sim`, dropping a peer handle unregisters it and discards queued messages to and from it.
Each currently connected neighbour gets one `PeerDown`; an already partitioned neighbour gets
no duplicate notification. Sends to a departed id return `Disconnected`, and a later join receives
a fresh id. `Simulation` drives only its own peers: settling ignores arrivals addressed to a live
external handle, whose owner remains responsible for polling it.

## Thread boundary

The backend owns the net thread, bounded channels and operation outbox. The frontend polls its
facade and publishes after input and paint; network events call the supplied wake callback.
The guarantees and frame boundary are in [Backend](backend.md). The net thread owns the Tokio
runtime and swarm (ADR 0032); the channel and outbox limits remain those of ADR 0033.
