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
/// Largest board file this build writes or opens. A stroke takes at least nine bytes of file, so
/// this also bounds the memory an opened file needs.
pub const BOARD_FILE_MAX_BYTES: usize = 16 * 1024 * 1024;
/// Most pages a board file holds: far more than anyone draws, few enough to lay out every frame.
pub const BOARD_FILE_MAX_PAGES: u32 = 1_000;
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

/// Board every simulated peer has open.
pub const SIM_BOARD: wb_core::BoardId = wb_core::BoardId([0; 8]);
/// Simulated milliseconds between two random edits.
pub const SIM_EDIT_INTERVAL_MS: u64 = 10;
/// Simulated edits happen in the square from 0 to this many world units on both axes: inside
/// the first page, and small enough that erases often touch a stroke.
pub const SIM_AREA: i64 = 4_000;
/// Random stream of the simulation's edits; the network's faults use stream 0 of the same seed.
pub const SIM_EDIT_STREAM: u64 = 1;
/// The whole that the simulated edit shares below are parts of.
pub const SIM_PERCENT: u32 = 100;
/// Out of 100 simulated edits, this many draw a stroke.
pub const SIM_DRAW_PERCENT: u32 = 70;
/// Out of 100 simulated edits, this many erase around a point; the rest add a page.
pub const SIM_ERASE_PERCENT: u32 = 25;
/// How far a simulated erase reaches from its point, in world units.
pub const SIM_ERASE_REACH: u32 = 400;
/// Width of simulated strokes, in world units.
pub const SIM_STROKE_WIDTH: u32 = 32;
/// Colour of simulated strokes.
pub const SIM_COLOR: wb_core::Rgba = wb_core::Rgba([0, 0, 0, 255]);

/// Seed `wb-sim` uses when none is given.
pub const SIM_DEFAULT_SEED: u64 = 1;
/// Peers `wb-sim` runs when no count is given.
pub const SIM_DEFAULT_PEERS: usize = 3;
/// Edits `wb-sim` makes when no count is given.
pub const SIM_DEFAULT_EDITS: usize = 1_000;
/// Chance that `wb-sim` loses a message when none is given.
pub const SIM_DEFAULT_LOSS: f64 = 0.1;
/// Chance that `wb-sim` delivers a message twice.
pub const SIM_DUPLICATE: f64 = 0.05;
/// Milliseconds every `wb-sim` message takes at least.
pub const SIM_LATENCY_MS: u64 = 20;
/// Most extra milliseconds a `wb-sim` message takes; more than the edit interval, so messages
/// overtake each other.
pub const SIM_JITTER_MS: u64 = 40;
