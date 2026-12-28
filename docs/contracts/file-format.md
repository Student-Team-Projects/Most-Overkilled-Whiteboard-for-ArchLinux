# Contract: board file

Status: accepted · 2026-12-28 · What a saved board contains and what opening it does (ADR 0042).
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

A file is at most 16 MiB and holds at most 1000 pages; no stroke reaches below the last of them.

Save leaves out strokes that Open would refuse and pages past the limit (guarantee 4). Strokes
that do not decode come only from a faulty peer and are never drawn. Pages past the limit need 1000
presses of Add page or an add-page op no app sends; what is drawn there is not saved. A picture over 16 MiB is not
saved: Save reports it.

The file name is the board's name; the extension is `.wb`. The version changes with every change to
the body or to the stroke codec. It is independent of the wire version.

## Guarantees

1. Saving and opening gives the same picture: the same page count and the same visible strokes in the
   same order, with equal colour, width, bounding box and points; strokes and pages left out by Save
   excepted.
2. The opened board has a random session code. Its strokes are new local ops of the opening peer, and
   a stroke drawn afterwards is above all of them.
3. Peers who join the opened board receive all of its strokes and pages by full-log catch-up, however
   many there are.
4. Open refuses the whole file on a wrong magic, an unknown version, a size or page count over the
   limit, a body that is not exactly one valid postcard value, or a stroke whose points do not decode,
   exceed the piece budget or reach below the last page. The error tells an unknown version, a file
   that is too large and a damaged file apart. Open never panics, whatever the bytes, and reads at
   most one byte past the size limit.
5. A failed save leaves an existing file at that path unchanged. Through a symlink, Save replaces the
   file the link points to; a link to nothing is refused and kept.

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
| a file one byte over the size limit, one page over the page limit, a stroke one unit below the last page; each passes at the limit | 4 |
| a valid file with any one byte changed (proptest) | 4 |
| open random bytes (proptest) | 4 |
| a board with an undecodable stroke saves and opens without it | 1, 4 |
| a board past the page limit saves what fits; a board over the size limit is not saved | 1, 4 |
| a save never writes into the old file; a save that cannot start, and one that is too large, keep its bytes | 5 |
| saving through a symlink replaces its target; a link to nothing is refused and kept | 5 |
