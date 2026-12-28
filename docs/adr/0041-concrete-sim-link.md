# 0041 — Keep the deterministic simulation transport concrete

Status: accepted · 2026-12-28 · applies to PR #108

- **Decision:** `Sim` remains a concrete in-memory transport API. It does not implement a shared
  `Link` trait with `Libp2pLink`, and the project does not claim a shared transport conformance
  suite. The simulation runs `SimpleLocalBoard` and `BoardSync` over `Sim`.
- **Why:** the deterministic harness is useful for seeded protocol-level loss, duplication,
  reordering, partition and reconnect scenarios. Its synchronous poll model and single-threaded
  clock do not exercise the backend facade or the real net-thread runtime. Adding a trait alone
  would not make those layers part of the simulation or give the two implementations a shared
  runtime contract.
- **Peer lifecycle:** dropping a `Sim` unregisters it, removes queued messages to and from it,
  and emits one `PeerDown` to each currently connected neighbour. New joins never reuse ids.
  `Simulation` settles only arrivals for peers it drives; external handles keep their own inboxes.
- **Consequences:** `wb-sim` does not test `Backend`, bounded queues, or the net thread. Backend
  behavior and the real adapter continue to require their own tests and devnet integration. A
  future shared driver or transport contract needs a separate design decision.
- **Relation to earlier decisions:** ADR 0038 explicitly excludes `Link`; it is not the approval
  for this decision.
