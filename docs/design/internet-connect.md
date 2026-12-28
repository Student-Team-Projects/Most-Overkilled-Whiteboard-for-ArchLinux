# Design: direct peer connection

Public-DHT rendezvous and manual address join both lead to direct connections (ADR 0032, 0037).
Overview → `docs/architecture.md` · contracts → `docs/contracts/link.md`, `docs/contracts/discovery.md`.

```mermaid
sequenceDiagram
    participant A as peer A
    participant D as Public Amino DHT
    participant B as peer B
    A->>D: Provide / find hash(session code)
    B->>D: Provide / find same key
    D-->>A: Providers for this key
    Note over A,B: Only same-code providers or explicit manual endpoints qualify
    A->>B: Direct QUIC dial, framed board stream with Noise
    B-->>A: PeerUp
    Note over A,B: BoardSync exchanges full op logs, then live ops
```

Manual join is `join <code> [ip:port | multiaddr]`; `ip:port` maps to
`/ip4/<ip>/udp/<port>/quic-v1`. A direct path must be reachable, for example on one LAN or through
an already forwarded port. Custom bootstrap addresses come only from user TOML or devnet config.

| Boundary | Rule |
|---|---|
| Session isolation | Only same-code providers or explicit manual peers get board sessions, incoming or outgoing (ADR 0036) |
| DHT routing | Bootstrap and routing peers alone never qualify; sharing a bootstrap does not share a board session |
| Envelope | `ForeignBoard` drops and counts messages for another board; it is separate from session scoping |
| Authorization | Anyone knowing the code can join; discovery scoping is not cryptographic authorization |
| Deferred | Relay, AutoNAT, DCUtR, and different-network relay proof (ADR 0037) |
