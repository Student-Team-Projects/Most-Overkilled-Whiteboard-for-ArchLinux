# Contract: `Backend`

Status: accepted · 2026-12-28 · ownership and frame boundary (ADR 0039).

## Operations

- **Open** a board from a session choice and start its network thread. Starting and dropping the
  backend may block. If the thread cannot start, the board remains usable offline and its status
  reports the problem. A choice made from a board file (`file-format.md`) starts a new board with the
  file's picture and hands its operations to the network thread at once, outside the frame's edit room.
- **Save** the visible picture to a board file. Blocks until the file is written.
- **Poll** at the start of a frame. Apply all remote operations handed over by the network thread,
  update session details, flush pending network sends, and measure the frame's edit room.
- **Add stroke** as a whole: every encoded piece is added or none is. A caller that receives `Wait`
  offers the same points after a later poll. A dropped edit has not changed the board.
- **Erase touched strokes** from bottom to top, up to the number of operations available in the
  frame. Return the number erased; remaining touched strokes can be offered again.
- **Add page** when one operation remains in the frame.
- **Publish** local operations at frame end, in their original order. Local operations are not
  visible to the network thread before this call.
- **Read board and status**, tell whether the board changed since it was started, opened or last saved
  (by this peer or another), lend a borrowed view for paint, take the accumulated changed area, and
  ask when another frame is needed to flush or retry.
- **Export PDF** of chosen pages from a borrowed view to a path (`files::write_pdf`). It blocks
  until the file is written. A new file takes the place of an existing one only once it is
  complete, so a failed export leaves the existing file unchanged (ADR 0043).

## Data

- **Backend** owns one `SimpleLocalBoard` and optionally its `NetThread`.
- **EditOutcome** reports a completed edit, an edit that should be offered again, or an edit
  rejected without changing the board.
- **SessionStatus** contains the session code, advertised address, connected peer count, most recent
  problem, and whether the current frame has no operation room.
- **BoardView** lends the board and index and the single decoded-point cache used for painting.

## Guarantees

1. An edit that returned `Done` is on the local board immediately and is handed to the network
   thread by the next `publish`. Accepted operations are retained while the network thread runs
   (ADR 0033).
2. A stroke is added whole or not at all.
3. Local edits are not visible to the network thread before `publish`.
4. At most `NET_OUTBOX_LIMIT` (256) operations are admitted per frame beyond the operations already
   held in the network outbox. This bounds the backend's own outbox, not the 64-command channel
   behind it or the sync log.
5. Calls do not block except opening, opening with explicit settings, saving, dropping the backend,
   and exporting a PDF.
6. After `poll`, the board contains every remote operation handed over by the network thread.
   Duplicates and operation order do not change the resulting board.
7. Without a network thread, every valid edit is accepted and nothing is sent.

## Not guaranteed

- Delivery to peers (ADR 0035).
- A time bound for an edit that returns `Wait`.
- All-or-nothing erasing.
- A quick return from opening the network thread.

## Impls

- Concrete component: `wb-backend::Backend` (ADR 0038).

## Conformance tests

The backend integration suite covers synchronized drawing, erasing and pages; publication timing;
the 256-operation frame budget; whole-stroke admission; retry after room is available; offline
admission; startup failure; and saving, opening and unsaved changes (`file-format.md`). A private test checks that local operation authorship matches the
link peer identity.

## Frontend boundary

The frontend uses `Backend`, `EditOutcome`, `EditError`, `SessionStatus`, `board::{BoardView, DecodeAll}`, `files::write_pdf`, and `session::{StartChoice, StartError, SessionCode, SessionCodeError, JoinCommand, JoinAddress, JoinError}`. Other public backend components support backend tests and headless drivers. The frontend does not use them; review enforces this boundary.
