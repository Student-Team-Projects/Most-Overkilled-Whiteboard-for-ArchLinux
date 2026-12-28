# 0018 — Unpacked points live in a stroke cache

Status: accepted · 2026-10-14 · amended by ADR 0038 (D-052, 2026-12-03), ADR 0039

- **Decision:** packed strokes stay the source of truth (ADR 0014); renderer and eraser obtain
  unpacked points through the cache. Use concrete `DecodeAll` now: decode once, keep all.
  Camera and renderer likewise stay concrete until a second implementation exists (ADR 0038).
- **Later:** `ChunkWorkingSet` (M4) adds resident chunks, margin, and a byte budget. Extract the
  cache trait and compare against `DecodeAll` when it lands, not in advance.
- **API:** get accepts a stroke; the cache owns its codec. Residency takes the visible world area
  plus margin; chunk selection stays inside the cache. `Board` is unchanged.
- **Amended by ADR 0039:** the single cache lives in `wb-backend`, serving both eraser and renderer, without egui; its API is unchanged.
