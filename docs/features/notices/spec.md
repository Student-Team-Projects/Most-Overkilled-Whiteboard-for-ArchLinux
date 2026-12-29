# Feature: notices

The board window tells the user what is happening in short messages in its bottom-right corner:
how the session started, peers that connect or leave, problems, and what a PDF export wrote.
Task → T56 #159.

## What the user sees

- Each notice stays until the user closes it (🗙) or it stops being true.
- There is one notice per topic: connection, problem and export. A newer notice on a topic replaces
  the older one, so at most three show at once, oldest on top.
- Connection: "Joining {code}…" or "New board: others join with the code {code}" at the start, then
  each change in the peer count, such as "Connected: 1 peer", "2 peers joined: 3 peers connected"
  or "1 peer left: no peers connected". A join that finds nobody for 20 s says it is still looking,
  once.
- Problem: the backend's problem, in the error colour, once per new problem. It goes away when the
  backend reports no problem, and a problem during a join takes the joining notice's place.
- Export: how many pages a PDF export wrote, and to which file. A failed export stays in the dialog.
- Long text wraps instead of stretching across the window.

## Flow

```mermaid
flowchart TD
    frame["each frame: Backend::status()"] --> peers{"peer count changed?"}
    peers -- yes --> connection["Connection notice: joined, left or connected"]
    frame --> problem{"problem changed?"}
    problem -- "new problem" --> error["Problem notice, error colour"]
    problem -- "cleared" --> gone["Problem notice goes away"]
    frame --> quiet{"joining, no peer and no problem for 20 s?"}
    quiet -- yes --> looking["Connection notice: still looking"]
    export["PDF export written"] --> exported["Export notice: pages and file"]
    close["user clicks 🗙"] --> dismissed["notice goes away until its topic changes"]
```

The notices are worked out from the backend's status alone; the backend does not know about them.
