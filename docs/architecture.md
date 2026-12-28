# Architecture

Crates, seams, and runtime structure. Intent → `docs/README.md` · decisions → `docs/adr/` · words →
`GLOSSARY.md` · contracts → `docs/contracts/` · complex flows → `docs/design/`.

## Crates and dependencies

```mermaid
flowchart TD
    app["wb-app · launcher: main, --logs"] --> fe["wb-frontend: window, tools, camera, renderer"]
    fe --> be["wb-backend: board · session · files"]
    fe --> core["wb-core: types, CRDT board, codec, index"]
    be --> net["wb-net: wire format, transports, discovery, Time"]
    be --> core
    net --> core
    fe --> gui["eframe / egui"]
    net --> p2p["libp2p"]
```

An arrow means “imports”. `wb-core` imports none of our crates; `wb-frontend` never imports
`wb-net`; nothing below the frontend imports egui.

## Runtime ownership

```mermaid
flowchart LR
    subgraph win["window thread"]
        tools["wb-frontend: tools + controller"]
        paint["wb-frontend: canvas + renderer"]
        facade["wb-backend: Backend"]
        board["board: CRDT + index + point cache"]
        outbox["outbox ≤ 256 ops"]
    end
    subgraph nett["net thread · owned by wb-backend"]
        sync["BoardSync: full op log"]
        link["wb-net: Libp2pLink"]
    end
    peers(("peers"))
    tools -->|"1 edit, world units"| facade
    facade -->|"2 stamp + apply"| board
    board -->|"3 borrowed view"| paint
    facade -->|"4 publish, end of frame"| outbox
    outbox -->|"5 bounded channel"| sync
    sync -->|"6 packet ≤ 1200 B"| link
    link <-->|"7 QUIC"| peers
    link -->|"8 LinkEvent"| sync
    sync -->|"9 remote Op + wake"| facade
    facade -.->|"status · Wait · changed area"| tools
```

Steps 1–2 apply a local edit; 3 paints it in the same frame; 4–7 send it after paint. Steps 7–9
carry a remote op, which the next `poll` applies to the board. On join and reconnect `BoardSync`
resends its whole log through 6–7 (ADR 0035).

## Crates

| Crate | Contents | Direct dependencies of ours |
|---|---|---|
| `wb-core` | shared geometry, board state, ops, pages, codec and spatial index | none |
| `wb-net` | wire format, `Libp2pLink` adapter, concrete `Sim`, discovery and injected `Time` | core |
| `wb-backend` | board editing, index and shared point cache; session start, net thread, queues and `BoardSync`; files module for save/load and PDF; simulation and `wb-sim` | core, net |
| `wb-frontend` | window, tools, camera, renderer and views | core, backend |
| `wb-app` | `wb` launcher and `--logs` setup | frontend |

`wb-core` knows no IO, GUI, or sockets. Network adapters belong to `wb-net`; the backend owns the
board and session thread. Save/load and PDF belong in the backend when implemented; the frontend
shows dialogs. Only the frontend depends on eframe/egui. The launcher starts its library entry.

The layering rule is direct: core imports none of our crates; net imports core; backend imports
core and net; frontend imports core and backend, never net; launcher imports frontend. Nothing below
the frontend imports egui. Contracts live in `docs/contracts/`. Backend, camera, cache, renderer,
`LocalBoard`, `Controller`, and `InboxOperations` use concrete types until a second implementation
exists (ADR 0038, 0039).

## Network seams

`Libp2pLink` sends protocol messages up to 1200 B. Its stream uses a u16 big-endian length prefix
outside the cap; the envelope is the capped unit. Oversize length resets that stream; a malformed
envelope within the cap is counted and dropped while the stream stays open. `PeerId(u64)` is the
first eight bytes, big-endian, of SHA-256(libp2p `PeerId` bytes) for this run.

Dial directly using public-DHT providers or a manual address. Custom bootstrap addresses live
only in a user TOML config; devnet supplies its own. Without custom config, Amino bootstrap and
manual join remain available. Manual join accepts `join <code> [ip:port | multiaddr]`;
`ip:port` maps to `/ip4/<ip>/udp/<port>/quic-v1`. Peers
behind NATs meet through a relay and hole punching (ADR 0044).

Only same-code DHT providers and explicit manual endpoints qualify for board-protocol sessions
(ADR 0036). Bootstrap/routing peers alone receive no board traffic; `ForeignBoard` filtering is a
separate envelope check.

## Runtime and simulation

The window thread holds the frontend model and its backend. The backend owns the board, index and
one decoded-point cache, shared by erasing and painting. The frontend reads the board through a
borrowed view and keeps its renderer, camera and unfinished stroke.

The backend's net thread owns a Tokio current-thread runtime, `BoardSync`, and the
`Libp2pLink` adapter with its libp2p swarm. Bounded channels carry 64 commands and 256 events; a backend outbox holds up
to 256 operations beyond the command channel (ADR 0033). Accepted local operations wait for
`publish`, then wait in the outbox until the thread accepts them. The full sync log is not bounded
by the outbox limit. Network events invoke a wake callback; the frontend supplies egui repaint.

The net driver supplies injected `Time` to network maintenance. `Sim` in `wb-net` is a concrete
in-memory transport with seeded loss, duplication, reordering, partitions and peer up/down events.
It does not implement a shared `Link` trait with `Libp2pLink`; no shared conformance suite exists
(ADR 0041). The backend's simulation runs several peers, each with its own `SimpleLocalBoard` and
`BoardSync`, over `Sim` on one thread with one clock; the same seed repeats the run. `wb-sim` runs
random edits under faults, reports the ops each peer misses, then reconnects without faults and
checks that the boards are equal and no operations are missing. This simulation does not exercise
`Backend`, bounded queues, or the net thread. The real adapter is integrated in the ADR 0017 devnet
for direct, manual, LAN (ADR 0037) and NAT paths (ADR 0044).

## Seams and concrete components

| Component | Layer 0 (simple) | Later layer (fast) |
|---|---|---|
| `SpatialIndex` | `Vec` + linear scan | quadtree |
| StrokeRenderer (concrete) | egui painter, every visible stroke, every frame | cached chunk meshes → chunk textures (wgpu) |
| StrokeCache (concrete) | `DecodeAll`: unpack once on arrival, keep all | `ChunkWorkingSet`: resident chunks + margin, byte budget |
| Camera (concrete) | `AffineCamera`: affine matrix (pan + zoom) | extract trait when another camera exists (ADR 0038) |
| `StrokeCodec` | origin + plain `i32` offsets via postcard | point reduction → delta → bit packing |
| Network transport | `Libp2pLink` adapter | concrete `Sim` (seeded faults), for protocol simulation; no trait or shared suite (ADR 0041) |
| `Discovery` | Kademlia rendezvous; manual join | LAN / virtual network |
| Broadcast (part of `BoardSync`) | send to connected session peers | gossip (fanout k) |
| `BoardSync` (concrete protocol owner) | best-effort broadcast; full op log on join and reconnect | — |

## Runtime (ADR 0004)

Each frame calls backend `poll`, retries a waiting frontend stroke, reads status, handles toolbar
and canvas input, paints from the borrowed view, and finally calls `publish`. The backend reports
when another frame is needed to retry sends or waiting input. Opening and dropping its network
thread and saving a file are blocking; other facade calls do not block (ADR 0039).

## Data flow: drawing a stroke

1. `poll` applies queued remote ops, updates status, flushes sends and measures this frame's edit
   room; the frontend then retries any finished stroke that was waiting for room.
2. Pointer down/move → points collected in screen space → camera inverse → `i64` world space.
3. Pointer up → backend edit → codec simplifies and encodes into pieces (ADR 0005, 0014). All
   pieces fit the frame budget or none are added. Each accepted piece gets its bounding box,
   reserved op id and Lamport stamp (ADR 0008, 0009), then is applied to the board and index.
4. Paint takes the backend's changed area to invalidate the frontend renderer, then borrows the
   board, index and shared point cache. Drawing and erasing decode only through that cache.
5. End-of-frame `publish` hands local ops to the net thread. `BoardSync` broadcasts and retains
   every op; join and reconnect resend the full log (ADR 0035). Loss can persist until then.
6. Remote op → transport → `BoardSync` → backend event and wake → next `poll` applies it to the board,
   index and cache and reports the changed area.

The same flow as a sequence diagram → `docs/design/stroke-lifecycle.md`.
