# Seam contracts

One file per seam: the effect every implementation must have. Written and agreed **before** any impl.
Seam list and layers → `docs/architecture.md` · decisions → `docs/adr/`.
Write each contract in prose; the trait in code is the signature, documented per `RULES.md` R1.

## Rules

- The contract states the **weakest** guarantee all planned impls keep (layer 0 *and* the fast one).
  Code above the seam may rely only on what is written here.
- Every clause maps to a test in the seam's shared **conformance suite**; each impl runs it.
- Changing a contract = an ADR line, called out in the PR; approving the PR is agreeing (`docs/team.md`).

## Shared types (`wb-core`)

- `PeerId` — first eight bytes of a hash of the ephemeral libp2p `PeerId`, per run (ADR 0032).
- `BoardId` — board identifier: 8 bytes, random for a board of its own; for a board shared over
  the network, the first 8 bytes of its session code's rendezvous key (ADR 0016, amended; ADR 0025
  encodes it).
- `OpId` — operation identifier composed of a peer and its sequence number (ADR 0009); `StrokeId` aliases it and identifies the Add operation for a stroke.
- `Lamport` — logical timestamp used for draw order (ADR 0008).
- `WorldPos` — x/y coordinates in signed 64-bit units; one unit is 1/16 px at zoom 1 (ADR 0014).
- `Aabb` — minimum and maximum `WorldPos` bounds.
- `EncodedPoints` — opaque codec bytes containing an i64 origin and packed deltas.
- `StrokePoints` — decoded origin and signed 32-bit offsets, materialized on demand.
- `Stroke` — id, Lamport timestamp, color, width in world units (ADR 0013), bounding box, and encoded points.
- `Op` — `Add(Stroke)`, `Erase { id, target }`, or `AddPage { id, count }` (ADR 0027); new variants may be added (ADR 0015).
- `Time` — injected millisecond time; drivers provide it and it is never read from the OS.
- `Outgoing` — sans-IO destination peer and message.

Wire types (`wb-net`, they hold its `SyncMsg` and `DiscoveryMsg`):

- `Packet` — wire magic, version, and body.
- `Body` — either a discovery message or a board id paired with a `BoardMsg`.
- `BoardMsg` — either an operation or a sync message.

Wire packets use postcard enums. The `WBRD` magic and version are checked before postcard decodes
the rest; version 1 is the initial format and every wire change, including the stroke codec, bumps
it. Only one version is supported at a time, with no negotiation (ADR 0021).

The envelope conformance suite uses injected time to verify separate exact invalid-envelope
counters for `WrongMagic`, `UnknownVersion`, `Undecodable`, and `ForeignBoard`; log lines only on
tick, the first on the first tick after a drop; per-reason 10-second throttling with correct
“+N more” counts over several intervals; and version-mismatch logs that include both versions (ADR 0021).

Coordinate rule: every coordinate computation is `i64`; `i32` exists only as decoded offsets.

## File shape

| Section | Contents |
|---|---|
| Operations | named operation, inputs, outputs, and error conditions |
| Data | named shared type and its meaning |
| Guarantees | what callers may rely on |
| Not guaranteed | what callers must not rely on (as important as guarantees) |
| Impls | layer 0 · later layers |
| Conformance tests | one line per test, mapped to a guarantee |

## Status

| Seam | File | Status |
|---|---|---|
| `Board` | `board.md` | agreed |
| `StrokeCodec` | `stroke-codec.md` | agreed |
| `SpatialIndex` | `spatial-index.md` | agreed |
| `Camera` (type) | `camera.md` | agreed |
| `StrokeRenderer` | `stroke-renderer.md` | agreed |
| `StrokeCache` | `stroke-cache.md` | agreed |
| `Link` | `link.md` | accepted · ADR 0032 |
| `Discovery` | `discovery.md` | accepted · ADR 0032 |
| `Broadcast` | `broadcast.md` | agreed |
| `AntiEntropy` | `anti-entropy.md` | agreed |

Network contract accepted in ADR 0032 (2026-11-16); other contracts retain their recorded status. Later contract changes go through an ADR line and a PR; approving the PR is agreement to that change.
