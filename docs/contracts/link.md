# Contract: `Link`

Status: accepted · 2026-11-16 · carries protocol messages between peers (ADR 0032). Used by
protocol drivers and `Sim`; protocol logic never touches the libp2p swarm.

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

## Not guaranteed

- Delivery, ordering, or duplicate suppression. Protocols tolerate loss, reordering, and repeats.
- A bound on peer detection or reconnection time.
- Cryptographic session-code authorization; discovery scoping does not prove knowledge of a secret.

## Impls

| Layer | Impl |
|---|---|
| M1 | libp2p adapter · `Sim` with seeded loss, duplication, reordering, partitions, and lifecycle events |

## Conformance tests

| Guarantee | Coverage |
|---|---|
| 1 | Sim conformance: `Received` complete messages under seeded loss, duplication, and reordering |
| 2 | Devnet: an envelope up to 1200 bytes is delivered; an over-limit frame resets its stream |
| 3 | Devnet: malformed envelope is counted and dropped; stream remains up |
| 4 | Sim conformance: up/down events under partitions. Devnet: reconnect backoff, ~2 min expiry, and no replay after reconnect |
| 5 | A peer with a different code, reachable through the same DHT, gets no session and no `PeerUp` at either side because neither side opens one |
| 5 | Same-code provider and explicit manual endpoint each establish a session; a provider already connected for DHT traffic still qualifies |
| 5 | Inbound sessions are accepted regardless of code; no outbound session is opened without a same-code provider result or manual endpoint |
| Integration | Devnet (ADR 0017, amended by ADR 0037): direct, manual, and LAN connectivity |

## Thread boundary

The GUI and net thread use bounded `tokio::sync::mpsc` channels in both directions. The UI never
blocks: it uses `try_send`; board operations that cannot enter a full UI→net channel wait in a bounded outbox and are retried until accepted (ADR 0033).
The UI uses `try_recv` each frame; net events request an egui repaint. The net thread owns the
Tokio runtime and swarm (ADR 0032).
