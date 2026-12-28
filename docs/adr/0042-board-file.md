# 0042 — A board file is a picture that opens as a new session

Status: accepted · 2026-12-28 · closes G07 (#7) · amends ADR 0001, 0016, 0027, 0033, 0039

- **Context:** users save a board to disk and open it later. `BoardId` is a hash of the session code
  (ADR 0016), and a session ignores messages for any other board. A board opened under a new code
  therefore never meets ops of its old session.
- **Decision — contents:** a file holds the page count and the visible strokes, bottom first. It has
  no session code, ids, Lamport timestamps, erased strokes, tombstones, board mode or name. The
  format is `docs/contracts/file-format.md`.
- **Decision — opening:**
  - Opening always starts a new session with a random code; the user cannot choose the code.
  - Every stroke is added again as a new local op, in file order. Ids and Lamport timestamps are
    fresh, so new strokes land on top and nothing has to be restored.
  - A file opens from the start menu or with `wb open <file>`. A damaged file is refused as a whole.
- **Decision — saving:**
  - Ctrl+S opens the system file picker every time. Replacing an existing file needs confirmation.
  - A save replaces the file only once the new one is completely written.
  - Closing the window with unsaved changes, including changes from peers, offers save, discard or
    cancel.
- **Decision — file picker (T58):** `rfd` through the XDG desktop portal, in a thread of its own so
  the board keeps drawing and syncing while it is open. The portal asks before replacing a file, so
  the app does not ask again. The Arch package depends on `dbus`, `xdg-desktop-portal` and
  `xdg-desktop-portal-gtk`.
- **Decision — versions:** the file has its own version byte, separate from the wire version. The app
  reads only the current version; whoever changes the format decides whether to migrate old files.
- **Decision — limits (T43 review):** a file is at most 16 MiB and 1000 pages. Open refuses more,
  reading at most one byte past the size limit; Save leaves out pages and strokes past the page limit
  and reports a picture that is too large.
- **Decision — runtime (T43 review):** saving blocks the caller until the file is written (ADR 0039
  listed only opening and dropping as blocking). The ops of an opened file go to the network thread as
  one command at open, outside the per-frame edit limit of ADR 0033, so they do not hold up drawing.
- **Why:** old ops can never arrive in the new session, so tombstones and ids would be dead weight.
  Without the code, sharing a file does not share access to a live session.
- **Rejected:**
  - All ops plus the session code: reopening could rejoin the old session, but the file would grow
    with every erased stroke and carry the code in plain text.
  - Keeping the old stroke ids: more to store and validate, with no session left to match them.
  - A checksum, and saving what can be read from a damaged file: more code for rare cases.
- **Consequences:**
  - Two people who open copies of one file get two separate boards. To continue together, one opens
    the file and the others join by the new code.
  - Erased strokes cannot be recovered from a file, and authorship is lost.
  - A flipped bit that still decodes goes unnoticed.
  - An infinite canvas would need a new file version.
