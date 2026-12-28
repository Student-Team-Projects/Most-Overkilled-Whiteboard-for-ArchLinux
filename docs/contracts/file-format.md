# Contract: board file

Status: proposed · 2026-12-28 · What a saved board contains and what opening it does (ADR 0042).
Format → `README.md` here.

## Operations

- **Save** — accepts a board and a path; writes the board file or reports why it could not.
- **Open** — accepts a path; returns a board in a new session, or reports why the file was refused.

## Data

A file is, in this order, with nothing after it:

| Part | Contents |
|---|---|
| magic | the four ASCII bytes `WBFL` |
| version | one byte, currently 1 |
| body | postcard: page count (`u32`), then the list of strokes, bottom first |

A stroke in the file is its colour (`Rgba`), width in world units (`u32`) and `EncodedPoints`, in this
order. Pieces of a split stroke (ADR 0020) are separate strokes. The bounding box is not stored; it is
computed from the points.

Save leaves out strokes that Open would refuse (guarantee 4). Only a faulty peer can send them, and
undecodable ones are never drawn anyway.

The file name is the board's name; the extension is `.wb`. The version changes with every change to
the body or to the stroke codec. It is independent of the wire version.

## Guarantees

1. Saving and opening gives the same picture: the same page count and the same visible strokes in the
   same order, with equal colour, width, bounding box and points; strokes left out by Save excepted.
2. The opened board has a random session code. Its strokes are new local ops of the opening peer, and
   a stroke drawn afterwards is above all of them.
3. Peers who join the opened board receive all of its strokes and pages by full-log catch-up, however
   many there are.
4. Open refuses the whole file on a wrong magic, an unknown version, a body that is not exactly one
   valid postcard value, or a stroke whose points do not decode or exceed the piece budget. The error
   tells an unknown version from a damaged file. Open never panics, whatever the bytes.
5. A failed save leaves an existing file at that path unchanged.

## Not guaranteed

- Rejoining the old session, stroke ids, authorship or erased strokes.
- Reading any version other than the current one.
- Detecting damage that still decodes: there is no checksum.
- Secrecy: anyone with the file can see the drawing.

## Impls

- Concrete component in the files module of `wb-backend` (ADR 0038, ADR 0039).

## Conformance tests

| Test | Checks |
|---|---|
| save and open random boards, with erased strokes and empty pages (proptest) | 1 |
| a stroke drawn after opening is on top; two opens give different codes | 2 |
| a peer joins an opened board larger than the network outbox and gets the same picture | 3 |
| wrong magic, unknown version, truncated file, trailing bytes, undecodable and oversize points | 4 |
| open random bytes (proptest) | 4 |
| a board with an undecodable stroke saves and opens without it | 1, 4 |
| a failed save keeps the previous file | 5 |
