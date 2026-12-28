# Feature: save and open a board file

A person saves the picture on a board to a file and opens it later as a new session. Decision →
ADR 0042 · format and guarantees → `docs/contracts/file-format.md` · tasks → T43 #87 (backend),
T58 #165 (UI).

## What the user sees

- Saving asks for a place every time and confirms before replacing a file.
- Opening a file, from the start menu or with `wb open <file>`, shows the saved picture on a new board
  with a new random code. Others join with that code.
- A file that cannot be opened leaves the user in the start menu with the reason.
- Closing the window with unsaved changes, including changes from peers, offers save, discard or cancel.

## Flow

```mermaid
flowchart TD
    save["Save"] --> picture["visible strokes and page count"]
    picture --> temp["write a temporary file next to the target"]
    temp --> replace["replace the target, only when complete"]
    replace --> clean["remember the board's hash: no unsaved changes"]

    open["Open file"] --> check{"right magic and version, every stroke decodes?"}
    check -- no --> menu["start menu with the reason"]
    check -- yes --> session["new session with a random code"]
    session --> ops["strokes and pages become new local ops, in file order"]
    ops --> sync["BoardSync: peers who join get them by full-log catch-up"]
```

The file is checked before the session starts, so a refused file never opens a board.
