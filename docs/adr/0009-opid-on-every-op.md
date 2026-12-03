# 0009 — Every op (add and erase) has an OpId = (PeerId, seq)

Status: accepted · 2026-10-13

- **Context:** broadcast and catch-up must deduplicate erases too.
- **Decision:** each author numbers all its ops 0, 1, 2…; a stroke's id is its `Add` op's id.
- **Why:** one dedup key for everything, including full-log catch-up (ADR 0035).
