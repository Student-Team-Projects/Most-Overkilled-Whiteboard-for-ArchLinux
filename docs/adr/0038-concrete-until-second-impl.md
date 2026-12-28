# 0038 — Concrete types until a second implementation exists

Status: accepted · 2026-12-03 · D-052 · amends ADR 0018; supersedes ADR 0029

- **Decision (D-052):** `LocalBoard`, `Controller`, `InboxOperations`, `Camera`, `StrokeCache`,
  and `StrokeRenderer` use concrete types until a second implementation exists. Keep their
  behaviour contracts and tests; extract a trait and shared suite when that second impl lands.
- **Rules:** R3 permits obvious test literals; meaningful test parameters still get names.
  R4 permits private free conversion functions, including conversions of foreign types;
  extension traits are not required. Public constructors remain associated functions.
- **Why:** one implementation does not need an interface layer or a speculative generic suite.
  `Board`, `SpatialIndex`, `StrokeCodec`, and `Link` are outside this decision.
