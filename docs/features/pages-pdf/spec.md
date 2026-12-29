# Feature: pages and PDF export

A board is a vertical stack of A4 pages that every peer shares; you draw only on pages, add pages
at the end, and export the pages you pick to a vector PDF. Decision → ADR 0027 · board laws →
`docs/contracts/board.md` · tasks → T30 #66 (pages in `wb-core`), T32 #69 (PDF export).

## What the user sees

- The board opens with page 0. "Add page" appends one page below the last; if two peers press it
  at once, they get one new page, not two, and whatever both draw on it overlaps.
- The pen draws only inside a page's printable area. Leaving the page ends the stroke; coming back
  starts a new one, so no line crosses the gap between pages.
- "Export PDF" opens a dialog with a field of pages to export, such as `1, 3-5` (ranges include
  both ends); blank means every page. The PDF holds those pages, top to bottom, as sharp vector
  strokes. Exporting over an existing file asks once before replacing it.
  A notice says how many pages went to which file; a failure stays in the dialog with its reason.

## Pages on the board

```mermaid
flowchart LR
    add["Add page pressed"] --> stamp["Board::stamp"]
    stamp --> op["Op::AddPage { count: page_count + 1 }"]
    op --> apply["Board::apply"]
    apply --> count["page_count = max(1, every AddPage.count, page of every stroke + 1)"]
    op --> bc["BoardSync broadcast; full-log catch-up includes AddPage ops"]
    bc --> peer["peer: Board::apply → same page_count"]
```

## Export

PDF export runs in `wb-backend` without egui; the frontend presents the page-selection dialog.

```mermaid
flowchart TD
    dialog["Export dialog: page list, blank = every page"] --> pick["user confirms: numbers and ranges a-b, 1 to page_count"]
    pick --> page["for each chosen page, top to bottom, once"]
    page --> vis["visible strokes, in visible() order, whose bbox intersects the page"]
    vis --> get["StrokeCache::get → points"]
    get --> path["pdf-writer: path, width / 16 pt, round caps and joins, clipped to the page"]
    path --> file["PDF page of Page::bounds / UNITS_PER_POINT: 842 × 595 pt"]
```

## Reading guide

| Rule | Source |
|---|---|
| pages are shared board state: `AddPage` + `page_count` as a maximum | ADR 0027 · `board.md` guarantees 7–8 |
| page `n` geometry: landscape A4, 842 × 595 pt, 1 pt = 16 world units, 16 pt gap, 14 pt printable inset | ADR 0027 · ADR 0014 |
| strokes end at the page edge; renderer and PDF clip to the page | ADR 0027 |
| vector PDF via `pdf-writer` | ADR 0027 |
| page list `1, 3-5`, blank = every page | ADR 0043 |
| board mode `Stacked` / `Infinite` fixed at creation; MVP only `Stacked` | ADR 0027 · not stored in the board file (ADR 0042) |
| colours in the PDF | `Stroke` colour; opacity open (ADR 0028, proposed) |
