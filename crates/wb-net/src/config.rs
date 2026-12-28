//! Protocol constants: every peer must use the same values.

/// First 4 bytes of every datagram; a datagram starting with anything else is not ours.
pub const MAGIC: [u8; 4] = *b"WBRD";

/// The one wire version this build sends and accepts. Every wire change bumps it, the stroke
/// codec included; peers on different versions drop each other's packets.
pub const VERSION: u8 = 2;

/// Largest datagram any transport sends, in bytes: small enough to cross the internet without
/// IP fragmentation.
pub const MAX_DATAGRAM: usize = 1200;

/// A reason gets at most one log line about dropped datagrams per this many milliseconds.
pub const REJECT_LOG_EVERY_MS: u64 = 10_000;

/// The sole whiteboard stream protocol; its payload begins with a Noise XX handshake.
pub const LINK_PROTOCOL: &str = "/whiteboard/link/1";
/// Protocol version advertised by identify.
pub const LINK_IDENTIFY: &str = "/whiteboard/1";
/// Maximum locally queued messages per peer and pending received frames.
pub const LINK_QUEUE: usize = 32;
/// First reconnect delay, in injected milliseconds.
pub const RECONNECT_MIN_MS: u64 = 1_000;
/// Reconnect delay ceiling, in injected milliseconds.
pub const RECONNECT_MAX_MS: u64 = 30_000;
/// Forget a disconnected peer after this many injected milliseconds.
pub const PEER_FORGET_MS: u64 = 120_000;
/// Maximum time to negotiate a whiteboard stream and authenticate Noise.
pub const LINK_HANDSHAKE_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(10);
/// How long a peer reached through a relay may take to get a direct connection before its session
/// opens on the relay, in injected milliseconds. Covers three QUIC dials of five seconds each,
/// and ends before libp2p closes the idle relayed connection at about 20 s.
pub const DIRECT_UPGRADE_WAIT_MS: u64 = 18_000;
/// Most relays remembered as replacements for the one in use.
pub const RELAY_CANDIDATES: usize = 16;

/// Domain prefix mixed into rendezvous provider-key hashes.
pub(crate) const PROVIDER_KEY_DOMAIN: &[u8] = b"wb-rendezvous-v1";

/// An address in TEST-NET-1 (RFC 5737), never routed to a real host. A UDP socket connected to it
/// shows which local address the machine would send from; no packet leaves.
pub const ROUTE_PROBE: std::net::SocketAddr = std::net::SocketAddr::new(
    std::net::IpAddr::V4(std::net::Ipv4Addr::new(192, 0, 2, 1)),
    9,
);
