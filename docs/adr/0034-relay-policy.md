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
- **Relay limits — proposal for the owner, not a team decision:** set `max_circuit_duration` to
  **1 hour**, so a long drawing session does not get cut off by the libp2p-relay 0.21 default of
  2 minutes (the relay crate version libp2p 0.56 depends on); set `max_circuit_bytes` to **64 MiB**,
  enough headroom for sustained board sync over the libp2p-relay 0.21 default of 128 KiB. The relay
  feature is not yet enabled in `Cargo.lock`. Keep the other libp2p-relay 0.21 defaults, including the 1-hour reservation duration, unless the owner
  chooses otherwise. The default 128 KiB byte cap can pass ordinary small whiteboard messages, but
  is too tight to rely on for a whole relayed session; the default 2-minute circuit duration is not
  sufficient for sustained whiteboard use.
- **Consequences:** ADR 0032's connection order and ADR 0017's devnet relay proof are amended;
  `docs/contracts/discovery.md` points here. Relay limits remain an owner proposal until accepted.
