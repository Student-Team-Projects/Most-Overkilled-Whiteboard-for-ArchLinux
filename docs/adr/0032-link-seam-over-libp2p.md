# 0032 — Network model: Link seam over libp2p

Status: accepted · 2026-11-16 · amends ADR 0003, 0004, 0006, 0019, 0021, 0025, 0031

Amended by ADR 0034 (2026-12-02): relay reservation timing, relay ownership/configuration,
and the private devnet path signal are specified there.

- **Decision:**
  1. **Seam:** `Link` replaces `Transport`. `send(peer, bytes)` is best-effort and accepts at most
     1200 bytes. Events are `Received(peer, message)`, `PeerUp(peer)`, and `PeerDown(peer)`; the
     driver feeds them to the sans-IO core. There is no delivery, order, or duplicate guarantee.
     `BoardSync` owns broadcast and full-log catch-up (ADR 0035); its wire unit is a message.
  2. **Framing:** messages use one libp2p stream with a u16 big-endian length prefix. The prefix
     is outside the limit; the ADR 0021 envelope itself is at most 1200 B. A length over 1200
     resets the stream. Invalid envelopes within the limit are dropped and counted (`WrongMagic`,
     `UnknownVersion`, `Undecodable`, `ForeignBoard`); the stream stays up.

     `ForeignBoard` filters another board's envelopes; it is not admission control.
  3. **Identity:** each run creates an ephemeral libp2p keypair. `PeerId(u64)` is the first eight
     bytes, big-endian, of SHA-256(libp2p `PeerId` bytes), retaining ADR 0006's fresh-per-run identity.
  4. **Lifecycle:** the adapter reconnects with backoff from about 1 s to 30 s and forgets a peer
     after about 2 min without contact. The protocol sees only `PeerUp`/`PeerDown`; the adapter
     does not replay messages. `BoardSync` sends the full log after `PeerUp` (ADR 0035).
  5. **Testing:** `Sim` implements `Link` with seeded loss, duplication, reordering, partitions,
     and up/down events. Test the real libp2p adapter only in the ADR 0017 devnet integration:
     direct, DCUtR, and relay paths.
  6. **Bootstrap and relay:** the homelab Kademlia bootstrap and Circuit Relay v2 address live
     only in a user config file (TOML in the user config directory, e.g. `bootstrap = ["<multiaddr>"]`); it is never committed to the repo. The devnet supplies its own config file. With no user config file, use Amino bootstrap and manual join only; there is no relay. Connect order and relay proof are amended by ADR 0034.
  7. **Rendezvous:** key = `SHA-256("wb-rendezvous-v1" || session_code)`; never publish or log the code. It is
     needed to find and address the right board. Only peers discovered under that code or supplied
     manually may open a board-protocol session (ADR 0036); routing peers alone cannot. Anyone
     with the code can join; this is not cryptographic authorization.

     DHT observers see the hash and peer addresses.

     *Amended 2026-12-03 (#146):* the board's `BoardId` is the first eight bytes of
     this key, so every peer with the code is on the same board (ADR 0016, amended).
  8. **Manual join:** `join <code> [ip:port | multiaddr]`. Translate `ip:port` to
     `/ip4/<ip>/udp/<port>/quic-v1`. The code remains required to find and address the intended
     board. Explicit manual endpoints qualify for board-protocol sessions (ADR 0036).
     `ForeignBoard` still drops and counts envelopes for another board.
  9. **Local instances — Settles G14 (#14):** by default each instance listens on
     `/ip4/0.0.0.0/udp/0/quic-v1`, letting the OS choose an ephemeral port. `--port <n>` overrides
     the port. Each run has a fresh libp2p key, so many instances on one machine work without
     coordination. To manually join a local instance, use `join <code> 127.0.0.1:<port>`.
  10. **Runtime:** GUI has its own thread. The net thread runs a Tokio runtime (`current_thread`
     is sufficient) that owns the swarm and drives timers and `RejectLog::tick`. Tokio supplies `now` to the sans-IO core; the core never
     awaits, preserving deterministic simulation. GUI and net thread use bounded
     `tokio::sync::mpsc` channels in both directions. The UI uses `try_send` and never blocks; a

     A full channel means board operations wait in a bounded outbox and are retried until the net
     thread accepts them (ADR 0033). It uses `try_recv` each frame. Net events wake the UI with
     egui `request_repaint`.
  11. **M1 network done:** two peers on different networks draw together using a session code,
      directly or through the homelab relay; manual LAN join works; links use Noise encryption;
      the ADR 0017 devnet NAT scenario is the proof.
- **Consequences:** ADR 0003's best-effort message semantics remain visible to protocols on top of
  reliable streams. ADR 0021 keeps its envelope and rejection accounting; its 1200 B limit applies
  to the envelope. ADR 0025's discovery flow and ADR 0031's initial network choices are replaced
  as detailed above. ADR 0006 retains fresh per-run peer identity.

## Open

- Session-code admission is not cryptographic authorization; anyone who knows the code can join.

Amended by ADR 0033 (2026-12-01): a full UI→net channel queues board operations in a bounded
outbox for retry until net-thread acceptance.
