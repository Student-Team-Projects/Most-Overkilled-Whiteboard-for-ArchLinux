//! Runtime tunables for the backend.

/// Where the network thread listens: every interface, on a port the OS picks (ADR 0032 §9).
pub const NET_LISTEN_ADDRESS: std::net::SocketAddr =
    std::net::SocketAddr::new(std::net::IpAddr::V4(std::net::Ipv4Addr::UNSPECIFIED), 0);

/// Board ops the backend keeps for the network thread at most (ADR 0033); when they are all
/// taken, new edits wait until it has room.
pub const NET_OUTBOX_LIMIT: usize = 256;
/// Events the network thread queues for the backend at most; past that it stops reading the link
/// until the backend catches up.
pub const NET_EVENT_QUEUE: usize = 256;
/// While a joined board has no peers, how often the network thread publishes it in the DHT and
/// looks it up again: the first try usually runs before the DHT has any neighbours.
pub const DHT_REJOIN_INTERVAL: std::time::Duration = std::time::Duration::from_secs(5);
/// Commands the network thread queues before the backend keeps the rest in its outbox.
pub const NET_COMMAND_QUEUE: usize = 64;
/// Maximum delay between network maintenance ticks while no link event arrives.
pub const NET_TICK_INTERVAL: std::time::Duration = std::time::Duration::from_millis(50);

/// Largest encoded piece of a stroke, in bytes. Below the 1200-byte datagram so an Add packet
/// with its metadata still fits; the exact budget comes with the packet format (T26 #50).
pub const PIECE_BUDGET_BYTES: usize = 1000;

/// First bytes of every board file.
pub const BOARD_FILE_MAGIC: [u8; 4] = *b"WBFL";
/// The one board file version this build reads and writes. Changing the file's layout or the stroke
/// codec changes it.
pub const BOARD_FILE_VERSION: u8 = 1;
/// Permissions of a new file before the user's umask, as for any program's files.
pub const NEW_FILE_MODE: u32 = 0o666;

/// Groups of characters in a random session code, joined by `-`.
pub const SESSION_CODE_GROUPS: usize = 3;
/// Characters in each group of a random session code.
pub const SESSION_CODE_GROUP_LEN: usize = 4;
/// Characters of a random session code: 32 lowercase letters and digits without `i`, `l`, `o`
/// and `u`, which are easy to misread. A power of two, so each random byte maps to one character
/// without bias.
pub const SESSION_CODE_ALPHABET: &[u8; 32] = b"0123456789abcdefghjkmnpqrstvwxyz";
