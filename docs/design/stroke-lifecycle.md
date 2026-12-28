# Design: stroke lifecycle

One stroke from pointer to pixels on every peer, as a sequence diagram.
Overview → `docs/architecture.md` · convergence details → `sync-and-convergence.md` (this folder).

```mermaid
sequenceDiagram
    actor User
    participant Front as wb-frontend tools
    participant Backend as wb-backend
    participant Cam as Camera
    participant Codec as StrokeCodec
    participant Board as backend board
    participant Index as SpatialIndex
    participant Net as net thread
    participant Peer as remote peer
    participant Cache as StrokeCache
    participant Rend as StrokeRenderer

    User->>Front: pointer down / move, screen px
    Front->>Cam: screen_to_world
    Cam-->>Front: WorldPos, i64
    User->>Front: pointer up
    Front->>Backend: add finished stroke
    Backend->>Codec: simplify + encode, once, author only
    Codec-->>Backend: one or more encoded pieces
    loop each piece
        Backend->>Board: stamp(me)
        Board-->>Backend: fresh OpId + Lamport
        Backend->>Board: apply(Op::add(stamp, color, width, piece, bbox))
        Backend->>Index: insert(id, bbox)
    end
    Backend-->>Front: edit accepted
    Backend-->>Front: borrowed BoardView
    Front->>Rend: paint(frame)
    Rend->>Cache: get(id)
    Cache->>Codec: decode, only on first get
    Rend-->>User: frame
    Front->>Backend: publish at end of frame
    Backend->>Net: op via channel
    Net-)Peer: Broadcast over best-effort `Link` messages
    Note over Net,Peer: lost? Full log is sent again on reconnect (ADR 0035)
    Peer-)Net: remote op
    Net->>Backend: remote op on next poll
    Backend->>Board: apply(op), index insert, changed area
```

## Reading guide

| Step | Rule | Source |
|---|---|---|
| screen → world | all coordinates `i64`, 1 unit = 1/16 px | ADR 0014, `docs/contracts/camera.md` |
| simplify + encode | lossy, once, at the author; every peer stores identical bytes | ADR 0005, `docs/contracts/stroke-codec.md` |
| `Board::stamp` + `apply` | reserves `OpId` and Lamport; one write path; strokes stay encoded | ADR 0008, 0009, `docs/contracts/board.md` |
| Broadcast | best-effort; no delivery promise | ADR 0003, `docs/contracts/broadcast.md` |
| remote apply | idempotent, any order | ADR 0001, `docs/contracts/board.md` |
| `StrokeCache::get` | unpacked points only through the cache | ADR 0018, `docs/contracts/stroke-cache.md` |
| strokes appear on pen-up only | no live ink in v1 | ADR 0012 |
| oversized strokes split into independently ordered pieces | ADR 0020 | `docs/contracts/stroke-codec.md` |
