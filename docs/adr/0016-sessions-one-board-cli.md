# 0016 — One board per instance; named boards; CLI to start

Status: accepted · 2026-10-14 · closes G05

Amended by ADR 0032 (2026-11-16): join syntax is `join <code> [ip:port | multiaddr]`.

Amended 2026-12-03 (#146): a board shared over the network has the `BoardId` every peer computes
from its session code, the first eight bytes of the code's rendezvous key (ADR 0032 §7); a joiner
knows only the code, and the link drops envelopes for other boards. A board of its own stays
random.

Amended by ADR 0042: a file opens as a new session with a random code; the board's name is its file
name.

- **Decision:**
  - One board per app instance; another board = another instance.
  - A board has a random `BoardId` and a human name; `list` shows name · short id · peer count;
    `join` matches a name or an id prefix among boards this machine knows; a DHT join needs the
    full code.
  - CLI: `wb new <name>` · `wb join <name|id>` · `wb open <file>` · `wb list`. Ctrl+S saves. MVP `join` takes a code, optionally with `ip:port` (ADR 0025).
  - Join merges by union (ADR 0035). An in-app session browser is optional (M4).
- **Why:** smallest UX that covers create / join / reopen.
