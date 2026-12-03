# 0036 — Session-scoped peer discovery

Status: accepted · 2026-12-03 · D-050 · amends ADR 0032

- **Decision (D-050):** keep public Amino-DHT rendezvous by session code and manual address join.
  `Link` opens board-protocol sessions only with peers discovered under the current session code
  or explicitly given by manual join. Bootstrap, routing, and incidental connections grant no access.
- **Why:** sharing a bootstrap must not leak sessions across codes. This is discovery scoping,
  not cryptographic authorization; anyone who knows the code can still join.
- **Contract:** `docs/contracts/link.md` guarantee 5 and its conformance cases bind both incoming
  and outgoing sessions; `ForeignBoard` envelope filtering remains a separate check.
