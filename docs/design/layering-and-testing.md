# Design: layering and testing

The layering rule as a pipeline: when a fast impl may replace the layer-0 oracle. `wb-core` owns
shared types and pure algorithms; `wb-net` owns wire and link code; `wb-backend` owns the board and
session; `wb-frontend` owns the window and renderer; `wb-app` launches the frontend.
Rule text → `docs/architecture.md` · contracts → `docs/contracts/README.md` · team rules → `docs/team.md`.
Source for oracle and fast mappings: each contract's Impls table. Camera, cache, and renderer
start concrete; extract a trait and share their suite when a second impl exists (ADR 0038).

```mermaid
flowchart LR
    contract["component contract"] --> trait["seam trait"]
    trait --> suite["shared conformance suite, generic over the trait"]
    suite --> oracle["layer 0: oracle impl"]
    suite --> fast["fast impl"]
    oracle --> cmp["oracle comparison: same answers on random inputs"]
    fast --> cmp
    cmp --> bench["benchmark: fast vs oracle"]
    bench --> gate{"suite + comparison pass and a measured win?"}
    gate -- yes --> def["fast impl becomes the default"]
    gate -- no --> keep["oracle stays the default"]
```

## Reading guide

| Seam | Oracle | Fast | Suite task |
|---|---|---|---|
| `SpatialIndex` | `LinearIndex` | `QuadTree` (M4) | T10 |
| `StrokeCodec` | `Raw` | `Packed` (M4) | T12 |
| StrokeCache (concrete until second impl) | `DecodeAll` | `ChunkWorkingSet` (M4) | T25 |
| StrokeRenderer (concrete until second impl) | `Naive` | `ChunkMesh` → `ChunkTexture` (M4) | T13 |
| Broadcast (part of `BoardSync`) | send to connected peers | gossip | — |
| `Discovery` | candidates from manual `ip:port` (+ `Localhost` for tests) | public Kademlia and direct join (M1); LAN / virtual network discovery (M4) | T17 |

`BoardSync` is the concrete broadcast/catch-up protocol owner (ADR 0035), not an oracle/fast seam.

| Rule | Source |
|---|---|
| contract states the weakest guarantee both impls keep | `docs/contracts/README.md` |
| oracle stays forever | `docs/architecture.md` |
| benchmark method | open (G20) |
