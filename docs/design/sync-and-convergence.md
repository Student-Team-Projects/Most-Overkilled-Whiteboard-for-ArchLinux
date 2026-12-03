# Design: sync and convergence

How union preserves board state and full-log catch-up repairs missed ops after reconnect.
Overview → `docs/architecture.md` · contracts → `docs/contracts/board.md`, `docs/contracts/board-sync.md`.

## The board is a set — merge is union

```mermaid
flowchart LR
    A["Replica A: strokes a1, b1 · tombstones none"] --> M["merge = union of strokes, union of tombstones"]
    B["Replica B: strokes b1, c1 · tombstones b1"] --> M
    M --> R["strokes a1, b1, c1 · tombstones b1"]
    R --> V["visible = strokes minus tombstones, sorted by lamport, peer → a1, c1"]
```

## Erase wins, whatever the arrival order

```mermaid
sequenceDiagram
    participant A as peer A
    participant B as peer B
    participant C as peer C
    A-)B: Add b1
    B-)C: Erase b1
    Note over C: Erase arrives first: tombstone kept
    A-)C: Add b1, late
    Note over C: b1 stays invisible, same as on A and B
```

## Loss waits for reconnect

```mermaid
sequenceDiagram
    participant A as peer A
    participant B as peer B
    A-xB: Live op lost after Link accepted it
    Note over B: Op may remain missing while connected
    B->>A: Reconnect
    A->>B: Full op log, ordinary op messages
    B->>A: Full op log, ordinary op messages
    Note over A,B: Union if catch-up messages arrive; duplicates harmless
```

## Reading guide

| Rule | Source |
|---|---|
| state = strokes + tombstones; merge = union | ADR 0001, `docs/contracts/board.md` guarantee 1 |
| erase wins | ADR 0001, `docs/contracts/board.md` guarantee 3 |
| draw order `(lamport, peer)` | ADR 0008, `docs/contracts/board.md` guarantee 4 |
| every op has an `OpId` (dedup key) | ADR 0009 |
| broadcast is best-effort | `docs/contracts/broadcast.md` |
| catch-up is best-effort; no periodic repair | ADR 0035, `docs/contracts/board-sync.md` |
