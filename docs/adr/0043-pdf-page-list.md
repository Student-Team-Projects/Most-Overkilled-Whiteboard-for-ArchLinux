# 0043 — PDF export takes a typed page list, every page by default

Status: proposed · 2026-12-28 · T32 (#69) · amends ADR 0027 (export dialog)

- **Context:** ADR 0027 gave the export dialog a checkbox per page, with pages that have something
  drawn checked. A long board makes a long list of checkboxes.
- **Decision:** the dialog has one text field of pages to export, counted from 1: page numbers and
  ranges `a-b` that include both ends, separated by commas, with spaces allowed (`1, 3-5`). Blank
  means every page, and the field starts blank. Pages are written top to bottom, each once,
  whatever the typed order or overlap. A page outside 1 to the page count, a range that runs
  backwards or an item that is not a number or range blocks the export with a message.
- **Why:** one short field fits any board length, and the familiar print-dialog syntax needs no
  explanation. Exporting everything by default is what a user usually wants.
- **Consequences:** "has something drawn" no longer decides anything; ADR 0027's rendering rules
  for the PDF stay as they are.
- **Writing the file:** the dialog asks once before it replaces an existing file, and the PDF is
  written to a new file in the same folder that replaces the old one only when complete, so a
  failed export never loses the old file. The export runs on the window thread: a 20 000-stroke
  board builds in about 0.14 s in a release build. The frontend reaches it through
  `files::write_pdf`, now on the backend contract's frontend boundary.
- **`wb-core` API:** `Page::UNITS_PER_POINT` (16) is public, so the PDF takes each page's size in
  points from `Page::bounds` instead of repeating 842 × 595; page geometry has one source.
