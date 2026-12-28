# Design: joining a board or opening a file

Join and reconnect exchange full op logs and merge by union (ADR 0035). Opening a file starts a new
session (ADR 0042).
Overview → `docs/architecture.md` · contract → `docs/contracts/board-sync.md`.

```mermaid
flowchart TD
    file["open file"] --> fresh["new session with a random code; file strokes become new local ops"]
    fresh --> local["keep any local ops"]
    start["join code with optional address"] --> local
    local --> live{"session peer found?"}
    live -- no --> wait["open local state alone, or report no peers if joining without state"]
    live -- yes --> sync["BoardSync: exchange full op logs"]
    sync --> union["apply unseen ops by union; continue live best-effort broadcast"]
    union --> reconnect["on reconnect: send full log again"]
```

One board per instance (ADR 0016). Joining never discards local ops or waits for a relation/choice dialog.
File contents → `docs/contracts/file-format.md`.
