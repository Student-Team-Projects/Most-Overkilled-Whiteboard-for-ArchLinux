# 0001 — Board state is a CRDT set of immutable strokes with tombstones

Status: accepted · 2026-10-13

Amended by ADR 0042: opening a file starts a new session and does not use union.

- **Context:** no server; peers join late, lose packets, get partitioned; equal op sets must yield equal boards.
- **Decision:** a stroke is immutable once finished; `StrokeId = (PeerId, per-peer counter)`. Erase
  adds the id to a tombstone set. Board = (strokes, tombstones); merge = set union of both.
- **Why:** union is commutative, associative and idempotent — message order and duplicates do not
  matter, so broadcast and full-log catch-up both use union (ADR 0035).
