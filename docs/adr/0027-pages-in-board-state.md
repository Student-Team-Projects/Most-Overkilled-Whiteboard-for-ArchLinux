# 0027 — Pages are board state; strokes stay on one page; vector PDF export

Status: accepted · 2026-11-12 (all 3, after the M0 demo) · closes G25 · first draft by Filip

Amended by ADR 0042: the board file stores neither the mode nor a name; file version 1 is always
`Stacked`.

- **Context:** the MVP is a vertical stack of A4 pages with PDF export of the pages that have
  something drawn (ADR 0019). Pages must replicate: joiners need the pages holding received
  strokes, including empty pages added remotely. T30 needs idempotent add-page across peers;
  infinite canvas (M4) must use the same board format.
- **Decision — pages:**
  - New op `Op::AddPage { id: OpId, count: u32 }` meaning "at least `count` pages exist". Adding a
    page at the end sends `count = page_count + 1`; two peers adding at once send the same `count`
    and get one new page, not two.
  - `Board::page_count()` = the maximum of 1, of every applied `AddPage.count`, and of one past the
    page holding the lowest bounding-box point of every added stroke (erased ones too), saturating
    at `u32::MAX`. The stroke term keeps a stroke whose `Add` overtakes its `AddPage` on an
    existing page. Only `Board` holds these ops; views and export also need the count.
  - Page `n` spans world `x` from 0 to 842 × 16 and `y` from `n` × (595 + 16) × 16 for 595 × 16
    units: landscape A4 at 72 dpi, one point = 16 world units (ADR 0014), and a 16 pt gap between
    vertically stacked pages. Its printable area is inset by 14 × 16 units.
  - `AddPage` ops are retained and resent like erase ops; `state_hash` covers `page_count()`.
  - The board mode, `Stacked` or `Infinite`, is board metadata fixed at creation, next to
    `BoardId` and the name. It is not in the board file (ADR 0042). `Board` does not
    enforce it. The MVP has only `Stacked`; in `Infinite` mode `page_count()` is unused.
- **Decision — strokes on pages (`Stacked` mode):**
  - The author's input accepts points only inside a printable area. When the pointer leaves it,
    the stroke ends as if the pen were lifted; coming back onto a page starts a new stroke. So every
    stroke lies on one page and none crosses the gap.
  - The renderer and the PDF clip each page to its bounds, for the part of a line's width that
    overhangs the printable area.
- **Decision — PDF export:**
  - Vector, written with the `pdf-writer` crate: one landscape PDF page of 842 × 595 pt per exported page;
    each visible stroke is a path in `visible()` order, its width in points = world width / 16,
    with round caps and joins, clipped to the page.
  - The export dialog lists every page with a checkbox; pages with something drawn are checked by
    default. A page has something drawn when a visible stroke's bounding box intersects it.
    Checked pages are written top to bottom.
- **Why:** a maximum over growing sets is a CRDT for free, so pages need no new merge machinery
  and survive join, reopen and reordering. A fixed mode needs no CRDT at all; switching modes
  later would need a last-writer-wins register, which v1 does not need.

  Ending strokes at page edges prevents lines across gaps. Vector PDF stays sharp and maps to world
  units with round caps and joins; `pdf-writer` is small, dependency-free, and maintained by typst.
- **Consequences:** protocol version bump (ADR 0015); full-log catch-up includes `AddPage` (ADR 0035).
  Pages are never removed. Concurrent page adds get one page, so
  strokes can overlap; this is accepted. AddPage delivery is best-effort, and missed ops are
  resent during full-log catch-up on join or reconnect (ADR 0035). T27 splits
  strokes at page edges; T32 gains page checkboxes.
