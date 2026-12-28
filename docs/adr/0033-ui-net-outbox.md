# 0033 — Keep board operations in a bounded UI→net outbox

Status: accepted · 2026-12-01 · closes G21 (#21) · amends ADR 0032 · amended by ADR 0039

- **Decision:** GUI and net thread keep bounded `tokio::sync::mpsc` channels in both directions.
  The UI never blocks: it uses `try_send`; board operations the channel cannot accept because it
  is full wait in a bounded outbox and are retried until the net thread accepts them. The UI uses
  `try_recv` each frame. Net events wake the UI with egui `request_repaint`.
- **Outbox limit (owner, 2026-12-02):** at most 256 board operations. When the outbox is full the
  UI stops accepting new board edits until it drains; nothing queued is dropped.
- **Amended by ADR 0039:** the backend owns the channels, outbox, and net thread; limits and behaviour are unchanged.
