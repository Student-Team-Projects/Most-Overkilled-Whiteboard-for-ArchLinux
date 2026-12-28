# 0035 — Best-effort broadcast and full-log catch-up

Status: accepted · 2026-12-03 · D-049 · supersedes ADR 0006, 0022, 0023; · amended by ADR 0039
amends ADR 0003, 0031, 0032

- **Decision (D-049):** `BoardSync` owns live best-effort broadcast and sends the full op log on
  join and reconnect. Received ops merge by union, without comparison-only join or a choice gate.
  Periodic anti-entropy, FullSet paging, and digest/range protocols are removed to keep sync simple.
- **Consequences:** loss may persist until reconnect; catch-up also remains best-effort. The
  contract is `docs/contracts/board-sync.md`. Issues #42 and #86 are obsolete; no GitHub change here.
- **Amended by ADR 0039:** `BoardSync` lives in `wb-backend`; sync guarantees are unchanged.
