# 0044 — Hole punching through any relay in the DHT

Status: proposed · 2026-12-28 · replaces ADR 0037 and ADR 0034; amends ADR 0017, 0031, 0032, 0036

- **Context:** two peers behind different NATs cannot dial each other. DCUtR punches a direct path,
  but needs a relay to coordinate it, so ADR 0037's deferral of relays ends.
- **Decision:**
  1. **Relay:** any DHT node we dialed that offers Circuit Relay v2 is a candidate. `Link` keeps a
     reservation on one and moves to the next when it is refused or lost. There is no relay setting:
     a homelab relay is a bootstrap node in the user's TOML; without one, public Amino nodes serve.
  2. **Publication:** every address found reachable after joining, by a reservation or by AutoNAT v2,
     is published under the session code at once. AutoNAT does not delay the reservation.
  3. **Session:** a peer reached through a relay gets its board session once DCUtR has a direct
     connection. If DCUtR fails, or after 18 s, the session opens on the relay.
  4. **Outcome:** the log says whether the upgrade succeeded and which path the session runs on.
- **Why:** no server of ours has to exist for two homes to draw together, and there is nothing new
  to configure.
- **Consequences:**
  - A relay sees both peers' addresses and that they talk; Noise hides the content.
  - A public relay cuts a session off after about 2 minutes or 128 KiB, and may close it earlier.
    `Link` reconnects and `BoardSync` sends the full log again, so a board whose log exceeds the
    limit may never catch up. This hits only peers whose NATs defeat DCUtR (symmetric NATs); they
    need a relay with higher limits, as ADR 0034 set (1 hour, 64 MiB), listed as a bootstrap node.
  - ADR 0036 still holds: a relay never gets a board session.
- **Proof:** `scripts/devnet-hole-punch-test.sh`: port-restricted NATs end on a direct connection,
  symmetric NATs on the relay.
