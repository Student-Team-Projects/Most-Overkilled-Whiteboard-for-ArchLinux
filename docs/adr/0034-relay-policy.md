# 0034 — Configured relay policy for M1

Status: accepted · 2026-12-02 · closes G30 (#75)

- **Context:** ADR 0032 left relay reservation conditional on AutoNAT reporting `Private`, and devnet
  still needs a repeatable way to prove whether traffic used a direct or relayed path.
- **Decision:** Stay on rust-libp2p 0.56 (D-027). If a relay address is configured, reserve it
  immediately; AutoNAT does not delay reservation. Then attempt DCUtR and keep using the relay if
  the upgrade fails (D-028). `poneciak57` owns the homelab relay; its address comes only from the
  user's TOML config, while devnet supplies a separate config file (D-029). Devnet proves direct
  versus `/p2p-circuit` using a private `LinkPath` debug/test signal in the adapter, with no
  `wb-core` API (D-031). Without a configured relay, use the existing Amino and manual-join paths.
- **Relay limits (owner, 2026-12-02):** `max_circuit_duration` = **1 hour** and
  `max_circuit_bytes` = **64 MiB**. The libp2p-relay 0.21 defaults (the version libp2p 0.56 uses),
  2 minutes and 128 KiB, would cut off a drawing session. All other relay settings keep their
  defaults, including the 1-hour reservation. The relay feature is not yet enabled in `Cargo.lock`.
- **Consequences:** ADR 0032's connection order and ADR 0017's devnet relay proof are amended;
  `docs/contracts/discovery.md` points here.
