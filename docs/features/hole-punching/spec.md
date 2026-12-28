# Feature: drawing together from different networks

Two peers behind different NATs join by session code and draw together. Decision → ADR 0044 ·
contract → `docs/contracts/link.md` · task → T55 #158.

## What the user sees

Nothing new: the same session code works at home, on a LAN and across the internet. The first
connection takes longer through a NAT, up to about 18 s when no direct path can be found.

## How two peers meet

```mermaid
sequenceDiagram
    participant A as peer A (NAT)
    participant R as relay (a DHT node)
    participant D as DHT
    participant B as peer B (NAT)
    A->>R: Identify: offers a relay? Reserve a slot
    A->>D: Publish hash(session code) with the relay address
    B->>D: Look up the same key
    D-->>B: A, through R
    B->>R: Connect to A
    R->>A: Relayed connection
    Note over A,B: DCUtR: swap observed addresses, dial each other at the same moment
    alt direct connection opens
        A->>B: Board session on it, relayed connection closed
    else three attempts fail, or 18 s pass
        A->>B: Board session through R
    end
```

## Out of scope

Running our own relay, a relay setting, and showing the connection path in the window.
