# Design: joining or reopening a board

Join and reconnect exchange full op logs and merge by union (ADR 0035).
Overview → `docs/architecture.md` · contract → `docs/contracts/board-sync.md`.

```mermaid
flowchart TD
    start["join code with optional address · open file"] --> local["keep any local ops"]
    local --> live{"session peer found?"}
    live -- no --> wait["open local state alone, or report no peers if joining without state"]
    live -- yes --> sync["BoardSync: exchange full op logs"]
    sync --> union["apply unseen ops by union; continue live best-effort broadcast"]
    union --> reconnect["on reconnect: send full log again"]
```

One board per instance (ADR 0016); per-run identity prevents reopened files reusing op ids
(ADR 0032). Joining never discards local ops or waits for a relation/choice dialog.
Save-file contents remain open (G07).
