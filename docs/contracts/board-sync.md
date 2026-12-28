# Contract: `BoardSync`

Status: accepted · 2026-12-03 · ADR 0035 (D-049). Sans-IO protocol owner in
`crates/wb-backend/src/session/board_sync.rs`; replaces the anti-entropy contract.

## Operations

| Operation | Effect |
|---|---|
| Publish | Retain a local op and queue it for connected session peers; report encoding or size errors |
| Receive | Retain an unseen op, return it for local application, and queue it for other session peers |
| Peer up / down | Start full-log catch-up on join or reconnect; remove pending sends on disconnect |
| Flush | Attempt queued sends; keep sends delayed by queue pressure or disconnection pending |

## Guarantees

1. Retain the full op log for the open board: adds, erases, and add-page ops, once per `OpId`.
2. Joining and reconnecting peers are sent the full log as ordinary op messages, each within the
   1200 B envelope limit. Received ops are applied by union; no join classification or choice gate.
3. Live broadcast is best-effort. Duplicate ops are neither applied nor forwarded again; never
   send to self. A new received op is forwarded to the other connected session peers.
4. Local queue pressure delays sending. Once `Link` accepts a message, it counts as sent;
   a lost message is attempted again only through full-log catch-up on reconnect.

## Limits

No periodic anti-entropy, FullSet paging, comparison-only join, digests, or range comparisons.
No convergence guarantee under continuing loss: a successful full-log exchange unites the ops
held by its participants; a lost live op can remain missing until reconnect.

## Conformance tests

| Guarantee | Coverage |
|---|---|
| 1, 2 | Late join and reconnect receive all op kinds, including erase-before-add and empty pages |
| 2 | Large logs use ordinary op messages within 1200 B; joining unions local and remote ops |
| 3 | Duplicate and reordered ops do not repeat application or forwarding; no sends to self |
| 4 | A full local queue retries on flush; an accepted but lost op stays missing until reconnect |
| Limits | Advancing time alone starts no repair rounds or state comparisons |
