//! Named test parameters.

use wb_core::BoardId;
use wb_net::Time;

/// Board used by the manual link probe.
pub const BOARD: BoardId = BoardId([1; 8]);
/// How often the manual probe and the NAT test tick their links.
pub const POLL: std::time::Duration = std::time::Duration::from_millis(100);
/// Default manual probe runtime in seconds.
pub const DEFAULT_SECONDS: u64 = 12;
/// Maximum runtime of the manual rendezvous probe in seconds.
pub const RENDEZVOUS_SECONDS: u64 = 60;
/// Delay before sending a valid follow-up after a malformed frame.
pub const FOLLOWUP_DELAY: std::time::Duration = std::time::Duration::from_secs(1);
/// Valid payload size following a malformed manual probe frame.
pub const MALFORMED_GOOD_SIZE: usize = 32;
/// Payload size used to observe raw stream readiness.
pub const RAW_READY_SIZE: usize = 16;
/// Valid payload size sent after an oversize raw frame.
pub const OVERSIZE_GOOD_SIZE: usize = 48;
/// Payload size queued on a stream during the manual reconnect probe.
pub const QUEUED_SIZE: usize = 64;
/// Payload size sent after the manual reconnect probe recovers.
pub const RECOVERED_SIZE: usize = 80;
/// Observation duration after the peer forget deadline.
pub const OBSERVE_FORGET_AFTER_MS: u64 = wb_net::config::PEER_FORGET_MS + 35_000;
/// Maximum wait for a manual probe handshake.
pub const HANDSHAKE_WAIT: std::time::Duration = std::time::Duration::from_secs(15);

/// The board the inbox under test is on.
pub const OURS: BoardId = BoardId([1; 8]);
/// Some other board.
pub const OTHER: BoardId = BoardId([2; 8]);

/// Random inbox runs feed at most this many datagrams.
pub const MAX_DATAGRAMS: usize = 32;

/// Generated stroke points and discovery payloads have at most this many bytes, so every generated
/// packet fits in one datagram.
pub const MAX_PAYLOAD: usize = 64;

/// Random datagrams are up to this many bytes: past `MAX_DATAGRAM`, as a hostile sender may send.
pub const MAX_RANDOM: usize = 2 * wb_net::config::MAX_DATAGRAM;

/// Header and body framing bytes before a discovery payload of 128 to 16383 bytes.
pub const OVERHEAD: usize = wb_net::config::MAGIC.len() + 1 + 1 + 2;

/// Time between reject log lines for the same reason.
pub const EVERY: u64 = wb_net::config::REJECT_LOG_EVERY_MS;

/// Localhost listener with an OS-selected port.
pub const LOCAL_LISTEN: std::net::SocketAddr =
    std::net::SocketAddr::new(std::net::IpAddr::V4(std::net::Ipv4Addr::LOCALHOST), 0);
/// Upper bound for a complete localhost link operation, including Identify after Noise.
pub const LINK_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(30);

/// RFC 8032 section 7.1, test 1 seed (known independently of the adapter).
pub const IDENTITY_SEED: [u8; 32] = [
    0x9d, 0x61, 0xb1, 0x9d, 0xef, 0xfd, 0x5a, 0x60, 0xba, 0x84, 0x4a, 0xf4, 0x92, 0xec, 0x2c, 0xc4,
    0x44, 0x49, 0xc5, 0x69, 0x7b, 0x32, 0x69, 0x19, 0x70, 0x3b, 0xac, 0x03, 0x1c, 0xae, 0x7f, 0x60,
];
/// SHA-256(002408011220 || RFC 8032 test 1 public key) begins 06567cf09231b705.
/// Computed independently with Python hashlib, interpreted big-endian.
pub const MAPPED_IDENTITY: wb_core::PeerId = wb_core::PeerId(0x0656_7cf0_9231_b705);
/// A prefix that claims a frame larger than the permitted envelope.
pub const OVERSIZE_PREFIX: [u8; 2] = [0x04, 0xb1];

/// The first permitted reconnect tick after a disconnect at time zero.
pub const RECONNECT_AT: Time = Time(1_000);
/// A queued message belonging to the connection that is deliberately lost.
pub const DISCARDED: &[u8] = b"old connection";
/// The first message explicitly sent on the recovered connection.
pub const AFTER_RECONNECT: &[u8] = b"new connection";

/// Observation window while driving real localhost networking without an expected event.
pub const LINK_QUIET: std::time::Duration = std::time::Duration::from_millis(100);
/// Longer than the default five-second QUIC handshake timeout, to finish a blackholed dial.
pub const DIAL_SETTLE: std::time::Duration = std::time::Duration::from_secs(6);
/// Fresh contact just before the stale dial's erroneous expiry deadline.
pub const RECOVERED_CONTACT: Time = Time(120_999);
/// Two minutes after the stale dial failed at the first retry tick.
pub const RECOVERED_EXPIRY: Time = Time(121_000);
/// Buffer sufficient to observe any UDP datagram without truncation.
pub const UDP_PROBE_BUFFER: usize = 65_535;
/// Poll interval while Quinn releases the old listener after driver shutdown.
pub const SOCKET_RELEASE_POLL: std::time::Duration = std::time::Duration::from_millis(20);
/// Expected cumulative retry deadlines for 1, 2, 4, 8, 16, 30, 30 second gaps.
pub const ADAPTER_RETRIES: [u64; 7] = [1_000, 3_000, 7_000, 15_000, 31_000, 61_000, 91_000];
/// Late first retry, scheduling its next attempt exactly at the expiry boundary.
pub const RETAINED_RETRY: Time = Time(118_000);
/// A disconnected peer must still be retained at this tick.
pub const BEFORE_FORGET: Time = Time(119_999);
/// Disconnected peers expire at two minutes since their last connection went down.
pub const FORGET_AT: Time = Time(120_000);
/// Even a much later tick must not retry a forgotten peer.
pub const AFTER_FORGET: Time = Time(180_000);

/// A documentation-only address (RFC 5737): a peer advertising it cannot be dialed there, as if
/// it sat behind a NAT.
pub const UNREACHABLE: std::net::SocketAddr = std::net::SocketAddr::new(
    std::net::IpAddr::V4(std::net::Ipv4Addr::new(192, 0, 2, 1)),
    4567,
);

/// QUIC endpoint fixtures for join parsing (documentation-only IP ranges).
pub const JOIN_IPV4_SOCKET: &str = "192.0.2.4:4567";
pub const JOIN_IPV6_SOCKET: &str = "[2001:db8::1]:4567";
pub const JOIN_IPV4_QUIC: &str = "/ip4/192.0.2.4/udp/4567/quic-v1";
pub const JOIN_IPV6_QUIC: &str = "/ip6/2001:db8::1/udp/4567/quic-v1";
pub const JOIN_TCP: &str = "/ip4/192.0.2.4/tcp/4567";
pub const JOIN_ZERO_PORT: &str = "192.0.2.4:0";
pub const JOIN_OVERFLOW_PORT: &str = "192.0.2.4:65536";
/// Invalid peer qualifiers must fail before join has network effects.
pub const JOIN_BAD_PEER_SUFFIXES: [&str; 3] = ["/p2p/garbage", "/p2p/", "/p2p"];
/// DNS protocols are unsupported by the M1 QUIC transport.
pub const JOIN_DNS_ENDPOINTS: [&str; 4] = [
    "/dns/localhost/udp/4567/quic-v1",
    "/dns4/localhost/udp/4567/quic-v1",
    "/dns6/localhost/udp/4567/quic-v1",
    "/dnsaddr/localhost/udp/4567/quic-v1",
];
/// Allow immediate provider publication/lookup queries to finish before a late join.
pub const RENDEZVOUS_SETTLE: std::time::Duration = std::time::Duration::from_millis(300);
/// Bounded observation window for real-network negative rendezvous cases.
pub const RENDEZVOUS_QUIET: std::time::Duration = std::time::Duration::from_secs(1);
/// Maximum attempts to find the required peer-ID ordering; at 1/4 success per attempt,
/// exhausting all 64 attempts has probability (3/4)^64, about 1.01e-8.
pub const IDENTITY_ORDERING_ATTEMPTS: usize = 64;
/// Session values used to distinguish equal-key and different-key lookups.
pub const RENDEZVOUS_CODE: &str = "test-secret-session-71";
pub const OTHER_RENDEZVOUS_CODE: &str = "other-secret-session-71";
/// Syntactically valid Ed25519 peer identity; no running peer is required for parser tests.
pub const JOIN_PEER_ID: &str = "12D3KooWGgcugpCMwtNVsxfqeKgC7LUG4RXfC763xHCB6MidCQnb";
/// Endpoints that cannot be explicitly advertised as dialable unicast addresses.
pub const INVALID_EXTERNAL_ADDRESSES: [&str; 7] = [
    "0.0.0.0:4567",
    "[::]:4567",
    "127.0.0.1:0",
    "224.0.0.1:4567",
    "[ff02::1]:4567",
    "255.255.255.255:4567",
    "[fe80::1%3]:4567",
];
/// A wildcard bind must not count as an externally reachable address.
pub const WILDCARD_LISTEN: std::net::SocketAddr =
    std::net::SocketAddr::new(std::net::IpAddr::V4(std::net::Ipv4Addr::UNSPECIFIED), 0);
/// Covers Kademlia's 500 ms bootstrap throttle, before Link's first one-second retry.
pub const KADEMLIA_RETRY_WINDOW: std::time::Duration = std::time::Duration::from_millis(900);
/// Maximum observation window for the retried bootstrap dial.
pub const BOOTSTRAP_RETRY_OBSERVATION: std::time::Duration = std::time::Duration::from_secs(1);

/// A Wi-Fi interface address on a home LAN.
pub const WIFI: std::net::IpAddr = std::net::IpAddr::V4(std::net::Ipv4Addr::new(192, 168, 83, 209));
/// A Docker bridge address, also up on the machine.
pub const DOCKER: std::net::IpAddr = std::net::IpAddr::V4(std::net::Ipv4Addr::new(172, 17, 0, 1));
/// The loopback address.
pub const LOOPBACK: std::net::IpAddr = std::net::IpAddr::V4(std::net::Ipv4Addr::LOCALHOST);
/// A link-local address, given when DHCP fails.
pub const LINK_LOCAL: std::net::IpAddr =
    std::net::IpAddr::V4(std::net::Ipv4Addr::new(169, 254, 3, 4));
/// A unique local IPv6 address.
pub const IPV6: std::net::IpAddr =
    std::net::IpAddr::V6(std::net::Ipv6Addr::new(0xfd00, 0, 0, 0, 0, 0, 0, 1));

/// The peer whose board sync is under test.
pub const ALICE: wb_core::PeerId = wb_core::PeerId(1);

/// Seed of the simulated-network tests.
pub const SIM_SEED: u64 = 7;
/// A different seed, for a different run.
pub const SIM_OTHER_SEED: u64 = 8;
/// Messages one simulated-network test sends: enough that a chance of one half both hits and
/// misses.
pub const SIM_MANY: usize = 200;
/// Chance of loss or duplication in the tests that need both outcomes.
pub const SIM_HALF: f64 = 0.5;
/// Milliseconds every message takes in the latency tests.
pub const SIM_LATENCY: u64 = 30;
/// Most extra milliseconds a message takes in the reordering tests.
pub const SIM_JITTER: u64 = 50;
