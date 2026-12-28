# 0039 — Five crates, backend owns the board and runtime

Status: accepted · 2026-12-28 · supersedes ADR 0024 · amends ADR 0004, 0018, 0019, 0033, 0035

- **Decision:** the workspace has five crates. `wb-core` holds shared types, conversions between
  them, and pure algorithms; it imports no project crate or GUI crate. `wb-net` holds wire format,
  `Link`, discovery, and `Time`, and imports core. `wb-backend` has board, session, and files
  modules: board editing, spatial index, the shared decoded-point cache and eraser hit test;
  session startup, net thread, queues, and `BoardSync`; save/load and PDF when they land. It imports
  core and net and has no egui dependency. `wb-frontend` owns the window, tools, camera, and
  renderer; it imports core and backend, never net. The `wb-app` launcher starts the frontend.
- **Allowed imports:** `wb-core` imports none of our crates; `wb-net` imports core; `wb-backend`
  imports core and net; `wb-frontend` imports core and backend; `wb-app` imports frontend.
- **Runtime:** the board lives on the window thread inside the backend, and the frontend reads it
  by borrow. The backend owns the net thread, `Link`, and `BoardSync`. Existing channels, limits,
  wake-up behaviour, blocking start and stop, and end-of-frame publication remain unchanged.
- **Core API:** `Outgoing` is deleted, `Time` moves to `wb-net`, and the `ecolor` feature and both
  `From` conversions between `Rgba` and `Color32` are removed. This repeals the 2026-11-11
  exception recorded in ADR 0024.
- **Cache:** one `DecodeAll` cache in the backend serves both eraser and renderer.
- **Save and PDF:** run in the backend; the frontend presents dialogs. The file format remains
  open under G07 (#7).
- **Concrete types:** `Backend` is a struct, following ADR 0038.
- **Binaries:** `wb` belongs to launcher `wb-app`; `wb-sim` belongs to `wb-backend`.
- **Delivery:** one PR with many small commits, an explicit exception to the PR size norm in
  `docs/team.md`; the whole team reads it.
- **Not decided:** file format, full launcher scope beyond starting the program (including icon),
  and non-blocking network-thread startup or shutdown.
