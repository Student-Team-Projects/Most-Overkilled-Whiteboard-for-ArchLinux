# Roadmap

Milestones until the final demo and done-criteria. Status lives on the board. Per-feature specs →
`docs/features/<slug>/` · open items → https://github.com/orgs/Student-Team-Projects/projects/6.

The remaining work runs through the winter break. The MVP is functional first, with layer 0
everywhere; later work hardens the MVP and prepares the demos.

## FINAL RUSH

| Checkpoint | Due | Done when |
|---|---|---|
| **Architecture** | 2027-01-06 | The five-crate migration is complete, the layering is documented, and all workspace checks pass. |
| **MVP** | 2027-01-11 | With green CI and agreed contracts, one window supports coloured drawing, whole-stroke erasing, pan/zoom over A4 pages and adding pages through layer 0; the envelope, `Link`, and `BoardSync` support session-code rendezvous and direct, manual, and LAN connections with Noise encryption, proven by devnet, and the start menu, connect modal and PDF export of non-empty pages work. |
| **Stakeholder demo** | 2027-01-18 | Save/load and full-log catch-up on join and reconnect work; simulation checks convergence after successful catch-up and missing ops under loss; the MVP has passed a bug bash and is ready for stakeholders. |
| **Final demo** | 2027-01-25 | The demo script and report with measured results are ready. |

## Cut line

Relay, AutoNAT, DCUtR, and different-network relay proofs remain deferred (ADR 0037). Keep the
MVP and its hardening ahead of post-MVP performance and distribution work. Open items stay on the
board (ADR 0011); this roadmap records checkpoints, not a task list.
