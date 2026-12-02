# 0033 — Keep board operations in a bounded UI→net outbox

Status: accepted · 2026-12-01 · closes G21 (#21) · amends ADR 0032

- **Decision:** GUI and net thread keep bounded `tokio::sync::mpsc` channels in both directions.
  The UI never blocks: it uses `try_send`; board operations the channel cannot accept because it
  is full wait in a bounded outbox and are retried until the net thread accepts them. The UI uses
  `try_recv` each frame. Net events wake the UI with egui `request_repaint`.
- **Proposal for owner confirmation in PR #135:** cap the outbox at 256 board operations; when
  full, reject the newest operation and show an error in the UI. The count cap bounds memory, and
  rejecting the newest operation preserves the FIFO work already queued.
