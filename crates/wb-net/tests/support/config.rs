//! Named test parameters.

use wb_core::BoardId;

/// The board the inbox under test is on.
pub const OURS: BoardId = BoardId([1; 8]);
/// Some other board.
pub const OTHER: BoardId = BoardId([2; 8]);

/// Random inbox runs feed at most this many datagrams.
pub const MAX_DATAGRAMS: usize = 32;

/// Generated stroke points and sync payloads have at most this many bytes, so every generated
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
/// Upper bound for real localhost handshakes, without sleeps in tests.
pub const LINK_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(10);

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
pub const RECONNECT_AT: wb_core::Time = wb_core::Time(1_000);
/// A queued message belonging to the connection that is deliberately lost.
pub const DISCARDED: &[u8] = b"old connection";
/// The first message explicitly sent on the recovered connection.
pub const AFTER_RECONNECT: &[u8] = b"new connection";

/// Big-endian framing prefix for the seven-byte empty discovery envelope.
pub const EMPTY_ENVELOPE_PREFIX: [u8; 2] = [0, 7];
