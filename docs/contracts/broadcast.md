# Contract: broadcast

Status: amended · 2026-12-03 · ADR 0035. Broadcast is part of `BoardSync`, not a separate
implementation project. Combined contract → `docs/contracts/board-sync.md`.

| Guarantee | Conformance coverage |
|---|---|
| Attempt each new local op for every connected session peer; forward new received ops to the other peers | Connected peers receive local and forwarded ops without loss |
| Deduplicate by `OpId`; never send to self | Repeated ops cause no repeated application or forwarding; no sends to self |
| Best-effort delivery, without order or latency bounds | A message lost after acceptance stays missing until reconnect catch-up |

Full-log catch-up on join and reconnect is also best-effort. Gossip remains a later optimisation;
it does not add periodic repair or a stronger delivery guarantee.
