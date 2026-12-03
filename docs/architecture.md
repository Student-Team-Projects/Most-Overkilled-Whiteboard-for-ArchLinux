# Architecture

Crates, seams, and runtime structure. Intent → `docs/README.md` · decisions → `docs/adr/` · words →
`GLOSSARY.md` · contracts → `docs/contracts/` · complex flows → `docs/design/`.

## Crates and dependencies

```mermaid
flowchart TD
    app["wb-app"] --> net["wb-net"]
    app --> core["wb-core"]
    net --> core
    app --> gui["eframe / egui"]
```

`wb-core` knows no IO, GUI, or sockets. `wb-net` owns the sans-IO protocol and its libp2p adapter.

## Network seams

```mermaid
flowchart LR
    link["Link: libp2p adapter + Sim · M1"]
    disc["Discovery: Kademlia by code · manual join"]
    sync["BoardSync: best-effort broadcast + full log on join / reconnect"] -->|later| gossip["Gossip"]
    link --> disc
    si0["SpatialIndex: LinearIndex · M0"] -->|M4| si1["QuadTree"]
    sc0["StrokeCache: DecodeAll · M0"] -->|M4| sc1["ChunkWorkingSet"]
    sr0["StrokeRenderer: Naive · M0"] -->|M4| sr1["ChunkMesh → ChunkTexture"]
    cd0["StrokeCodec: Raw · M0"] -->|M4| cd1["Packed"]
    cam["Camera: concrete AffineCamera until second impl"]
```

`Link` sends protocol messages up to 1200 B. Its stream uses a u16 big-endian length prefix outside
the cap; the envelope is the capped unit. Oversize length resets that stream; a malformed envelope
within the cap is counted and dropped while the stream stays open. `PeerId(u64)` is the first eight
bytes, big-endian, of SHA-256(libp2p `PeerId` bytes) for this run.

Dial directly using public-DHT providers or a manual address. Custom bootstrap addresses live
only in a user TOML config; devnet supplies its own. Without custom config, Amino bootstrap and
manual join remain available. Manual join accepts `join <code> [ip:port | multiaddr]`;
`ip:port` maps to `/ip4/<ip>/udp/<port>/quic-v1`. Relay, AutoNAT, and DCUtR are deferred (ADR 0037).

Only same-code DHT providers and explicit manual endpoints qualify for board-protocol sessions
(ADR 0036). Bootstrap/routing peers alone receive no board traffic; `ForeignBoard` filtering is
a separate envelope check.

## Runtime and simulation

```mermaid
flowchart LR
    subgraph process["wb-app"]
        ui["GUI thread"] <-->|"channels"| netthread["net thread · Tokio current_thread"]
        netthread --> swarm["libp2p swarm"]
        netthread --> core["sans-IO protocol: Discovery · BoardSync"]
        swarm -->|"PeerUp / PeerDown and messages"| core
    end
    sim["wb-sim"] --> simcore["same sans-IO protocol"]
    simcore <--> chaos["Sim Link: loss · duplication · reordering · partitions"]
```

GUI and net thread use bounded `tokio::sync::mpsc` channels in both directions. The UI uses
`try_send` and never blocks; board operations the channel cannot accept because it is full wait in
a bounded outbox and are retried until the net thread accepts them (ADR 0033). The UI calls
`try_recv` each frame. Net events wake the UI with egui `request_repaint`.

Tokio owns the swarm and drives timers and `RejectLog::tick`. It supplies `now` to the core; the
core never awaits. The GUI remains on its own thread. Simulation exercises the same protocol
deterministically; the real adapter is integrated in the ADR 0017 devnet for
direct, manual, and LAN paths (ADR 0037).

## Crates

| Crate | Contents | Depends on |
|---|---|---|
| `wb-core` | geometry, board state, ops, pages, codec and spatial index seams | serde, postcard, thiserror, xxhash-rust |
| `wb-net` | sans-IO protocol, `Link` and libp2p adapter, discovery, `BoardSync`, deterministic `Sim`, `wb-sim` | core, libp2p |
| `wb-app` | GUI, tools, threads, save/load, join flow, rendering, PDF export | core, net, eframe/egui |

Contracts live in `docs/contracts/`. Camera, cache, renderer, `LocalBoard`, `Controller`, and
`InboxOperations` use concrete types until a second implementation exists (ADR 0038).
Rule: `wb-core` knows nothing about IO, egui or sockets; sockets and threads live only in `wb-net` drivers and `wb-app`.

## Seams and concrete components

| Component | Layer 0 (simple) | Later layer (fast) |
|---|---|---|
| `SpatialIndex` | `Vec` + linear scan | quadtree |
| StrokeRenderer (concrete) | egui painter, every visible stroke, every frame | cached chunk meshes → chunk textures (wgpu) |
| StrokeCache (concrete) | `DecodeAll`: unpack once on arrival, keep all | `ChunkWorkingSet`: resident chunks + margin, byte budget |
| Camera (concrete) | `AffineCamera`: affine matrix (pan + zoom) | extract trait when another camera exists (ADR 0038) |
| `StrokeCodec` | origin + plain `i32` offsets via postcard | point reduction → delta → bit packing |
| `Link` | libp2p adapter · `Sim` (seeded loss/duplication/reordering/partitions) | — |
| `Discovery` | Kademlia rendezvous; manual join | LAN / virtual network (M4) |
| Broadcast (part of `BoardSync`) | send to connected session peers | gossip (fanout k) |
| `BoardSync` (concrete protocol owner) | best-effort broadcast; full op log on join and reconnect | — |

## Runtime (ADR 0004)

The protocol is a pure state machine: `handle(event, now) → Vec<Outgoing>`. The net thread and the
deterministic sim module are two drivers of the same code.

## Data flow: drawing a stroke

1. Pointer down/move → points collected in screen space → camera inverse → `i64` world space.
2. Pointer up → codec simplifies and encodes into one or more pieces (ADR 0005, 0014; stays
   encoded in memory). For each piece: compute its bounding box → `Board::stamp` reserves the `OpId`
   (ADR 0009) and Lamport timestamp (ADR 0008) → `Op::add` → `Board::apply` → insert into the
   spatial index → broadcast.
3. `BoardSync` retains every op; join and reconnect resend the full log (ADR 0035). Loss can persist until then.
4. Remote op → net → main → `Board::apply` → index + invalidate the affected area.
5. Drawing and erasing read unpacked points only through `StrokeCache` (ADR 0018).

The same flow as a sequence diagram → `docs/design/stroke-lifecycle.md`.
