# 0031 — libp2p connects peers; our protocol runs on top

Status: accepted · 2026-11-16 · amends ADR 0003, 0004, 0025

- **Decision:** libp2p connects peers behind a private adapter in `wb-net`; no libp2p type leaves
  it. Our ADR 0021 envelope travels over framed streams, with Noise encryption. The net thread
  runs Tokio; the sans-IO protocol and simulation remain deterministic.
- **Refinements:** ADR 0032 owns framing, identity, rendezvous, manual join, and runtime.
  ADR 0035 replaces periodic repair with full-log catch-up; ADR 0036 scopes board sessions.
  Relay, AutoNAT, and DCUtR are deferred by ADR 0037, superseding ADR 0034 for now.
- **Why:** use a maintained connection stack while keeping board logic independent of transport.
