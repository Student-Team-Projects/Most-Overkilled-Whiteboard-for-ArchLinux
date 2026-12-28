# Contracts

Behaviour guarantees for seams and concrete components, agreed **before** implementation.
Seam list and layers → `docs/architecture.md` · decisions → `docs/adr/`.
Write effects in prose; signatures live in code, documented per `RULES.md` R1.

## Rules

- The contract states the **weakest** guarantee all planned impls keep (layer 0 *and* the fast one).
  Code above the seam may rely only on what is written here.
- Every clause maps to a conformance test. Concrete components keep direct suites; extract a trait
  and share the suite when a second impl exists (ADR 0038).
- Changing a contract = an ADR line, called out in the PR; approving the PR is agreeing (`docs/team.md`).

`Backend`, `LocalBoard`, `Controller`, and `InboxOperations` also use their existing concrete implementations
until a second exists (ADR 0038); they add no seam traits.

## Shared types (`wb-core`)

- `PeerId` — first eight bytes of a hash of the ephemeral libp2p `PeerId`, per run (ADR 0032).
- `BoardId` — board identifier: 8 bytes, random for a board of its own; for a board shared over
  the network, the first 8 bytes of its session code's rendezvous key (ADR 0016; ADR 0032 §7).
- `OpId` — operation identifier composed of a peer and its sequence number (ADR 0009); `StrokeId` aliases it and identifies the Add operation for a stroke.
- `Lamport` — logical timestamp used for draw order (ADR 0008).
- `WorldPos` — x/y coordinates in signed 64-bit units; one unit is 1/16 px at zoom 1 (ADR 0014).
- `Aabb` — minimum and maximum `WorldPos` bounds.
- `EncodedPoints` — opaque codec bytes containing an i64 origin and packed deltas.
- `StrokePoints` — decoded origin and signed 32-bit offsets, materialized on demand.
- `Stroke` — id, Lamport timestamp, color, width in world units (ADR 0013), bounding box, and encoded points.
- `Op` — `Add(Stroke)`, `Erase { id, target }`, or `AddPage { id, count }` (ADR 0027); new variants may be added (ADR 0015).

Wire types (`wb-net`, discovery payloads are generic):

- `Time` — injected millisecond time; drivers provide it and it is never read from the OS.
- `Packet` — wire magic, version, and body.
- `Body` — either a discovery message or a board id paired with a `BoardMsg`.
- `BoardMsg` — one operation, for live broadcast or full-log catch-up (ADR 0035).

Wire packets use postcard enums. The `WBRD` magic and version are checked before postcard decodes
the rest; version 1 is the initial format and every wire change, including the stroke codec, bumps
it. Only one version is supported at a time, with no negotiation (ADR 0021).

The envelope conformance suite uses injected time to verify separate exact invalid-envelope
counters for `WrongMagic`, `UnknownVersion`, `Undecodable`, and `ForeignBoard`; immediate first
logs per reason; per-reason 10-second throttling and correct “+N more” counts over several intervals;
and version-mismatch logs that include both versions (ADR 0021).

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

| Component | File | Status |
|---|---|---|
| `Board` | `board.md` | agreed |
| `StrokeCodec` | `stroke-codec.md` | agreed |
| `SpatialIndex` | `spatial-index.md` | agreed |
| Camera (concrete `AffineCamera`) | `camera.md` | accepted · ADR 0038 |
| StrokeRenderer (concrete `Naive`) | `stroke-renderer.md` | accepted · ADR 0038 |
| StrokeCache (concrete `DecodeAll`) | `stroke-cache.md` | accepted · ADR 0038 |
| `Link` | `link.md` | accepted · ADR 0032, 0036, 0037 |
| `Discovery` | `discovery.md` | accepted · ADR 0032 |
| Broadcast (part of `BoardSync`) | `broadcast.md` | accepted · ADR 0035 |
| `BoardSync` (protocol owner) | `board-sync.md` | accepted · ADR 0035 |
| `Backend` (concrete component) | `backend.md` | accepted · ADR 0039 |
| Board file (concrete component) | `file-format.md` | accepted · ADR 0042 |

Statuses include the amendments above. Contract changes go through an ADR line and a PR;
approving the PR is agreement to that change.
