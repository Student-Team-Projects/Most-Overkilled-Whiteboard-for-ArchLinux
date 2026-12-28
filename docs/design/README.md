# Design diagrams

Mermaid diagrams for complex topics; each file = 1–3 diagrams + a reading guide pointing at the ADRs.
Overview diagrams (crates, seams, runtime) → `docs/architecture.md` · decisions → `docs/adr/`.

| File | Shows |
|---|---|
| `stroke-lifecycle.md` | one stroke from pointer to every peer's screen |
| `sync-and-convergence.md` | board as a set, erase wins, full-log catch-up |
| `join-flow.md` | join: full-log union; open file: new session |
| `rendering.md` | M0 naive frame vs M4 chunk path |
| `internet-connect.md` | direct libp2p connection and session scoping |
| `devnet.md` | namespace dev network topology and lifecycle |
| `layering-and-testing.md` | when a fast impl may replace the oracle |

Rules: diagrams follow the docs, never lead them — an undecided part is drawn as "open (Gnn)".
Every feature spec in `docs/features/<slug>/spec.md` carries at least one diagram (`docs/team.md`).
