# 0036 — Session-scoped peer discovery

Status: accepted · 2026-12-03 · D-050 · amends ADR 0032 · amended by ADR 0044 (relays never get a session)

- **Decision (D-050):** keep public Amino-DHT rendezvous by session code and manual address join.
  `Link` opens board-protocol sessions only to peers returned as providers for the current session
  code or explicitly given by manual join. It accepts inbound sessions from any peer; the session
  code is not admission control (ADR 0032 §7). Bootstrap, routing, and incidental connections
  alone never make `Link` open a session.
- **Why:** sharing a bootstrap must not leak sessions across codes. This is discovery scoping,
  not cryptographic authorization; anyone who knows the code can still join.
- **Contract:** `docs/contracts/link.md` guarantee 5 and its conformance cases restrict outbound
  sessions; `ForeignBoard` envelope filtering remains a separate check.
