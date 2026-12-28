# 0037 — Defer relay and NAT traversal

Status: superseded by ADR 0044 (2026-12-28) · 2026-12-03 · D-051 · defers ADR 0034;
amends ADR 0017, 0019, 0031, 0032 §11

- **Decision (D-051):** the next milestone requires direct, manual, and LAN connectivity, public-DHT
  rendezvous, and Noise encryption. Circuit Relay v2, AutoNAT, and DCUtR are deferred; connectivity
  across different networks through a relay and NAT-traversal proofs are no longer milestone gates.
- **Why:** finish the smaller direct-connect path first. ADR 0034's relay policy and limits are
  superseded for now; revisiting them needs a later decision, not an implementation placeholder.
