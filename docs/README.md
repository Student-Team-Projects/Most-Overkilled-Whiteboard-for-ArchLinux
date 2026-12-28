# Most Overkilled Whiteboard

## Intent
<!-- In the user's own words. Do not polish. -->
- **Problem:** we want a P2P whiteboard — one GUI window, lightweight, aiming for Arch Linux. Very
  performant, lightweight and bulletproof.
- **Goal:** very simple spec — you can draw lines in different colors and delete them with an eraser
  on an infinite canvas. Squeezed to maximum: quadtrees, chunk rendering, matrix for movement on the
  board, distributed algorithm for connecting and discovery, gossip protocol for broadcast.
- **Constraints:**
  - Rust. Team of 3.
  - Another team builds the Arch Linux virtual network — we assume all devices are connected and we
    can send to them like in a local network. MVP uses libp2p to connect peers; our protocol runs over the `Link` seam (ADR 0032).
  - Layered plan: first everything as simple as possible but with good engineering practices, so the
    structure is final. Later reimplement components to be more performant, each testable in
    isolation (e.g. quadtree starts as a vector with linear search).
  - Deadline: end of semester (~3 months, ~mid-January 2027).
- **Out of scope:** security / auth (trust everyone on the virtual network) · non-Linux platforms.
  Shapes, text, images — "kind of in scope, nice as an extension, but we aim for drawing".
- **Done means (final demo):** all of —
  - 3+ peers draw live; successful full-log catch-up unites their ops (ADR 0035).
  - Survives chaos + benchmarks: "simulation of the states so we simulate chaos on multiple machines
    simulating lets say 100 users drawing some lines deleting, causing a lot of events, and we test
    and benchmark".
  - Huge board stays smooth — on prepared generated examples.
  - Save to disk: "we want to be able to save it to the disk".
- **Rejected / deferred:** pixel eraser (ADR 0002) · app-owned connection transport (0003) ·
  tombstone GC in v1.
- **Open questions:** what a save file contains → G07 (reopen behaviour: ADR 0016, ADR 0035).
- **Re-scope 2026-10-15 (stakeholder, ADR 0019):** MVP for the grade = a page version (A4 pages, PDF
  export of pages with something drawn), connecting peers through libp2p and Kademlia rendezvous (ADR 0032) with a connect modal, and a
  visual interface, not CLI only — "we want both cli and visual as we prefer cli"; the egui menu is Kacper's call since egui is already a dependency. "if it works shitty but works we pass" — optimising
  (infinite canvas, quadtree, chunks, gossip) comes after the MVP.

## Where things are

| Looking for | Where |
|---|---|
| milestones | `docs/roadmap.md` |
| team workflow | `docs/team.md` |
| board | https://github.com/orgs/Student-Team-Projects/projects/6 |

Full map → `AGENTS.md`.

Install on Arch Linux: `cd packaging/arch && makepkg -si`; remove with
`pacman -R overkilled-whiteboard` (ADR 0040).

Licence: MIT — `LICENSE`.
