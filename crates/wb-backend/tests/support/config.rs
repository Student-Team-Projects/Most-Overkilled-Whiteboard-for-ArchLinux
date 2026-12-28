//! Named backend test parameters.

use wb_core::{PeerId, Rgba};

/// A bootstrap node a user adds in their config file.
pub const USER_BOOTSTRAP: &str =
    "/ip4/203.0.113.5/udp/4001/quic-v1/p2p/QmNnooDu7bfjPFoTZYxMNLWUQJyrVwtbZg5gBMjTezGAJN";

/// Maximum wait for an idle network thread to report its next scheduled tick.
pub const NET_TICK_WAIT: std::time::Duration = std::time::Duration::from_secs(2);
/// Startup time delivered to link maintenance.
pub const NET_CLOCK_FIRST: u64 = 41;
/// Clock inputs covering backward steps and saturation.
pub const NET_CLOCK_SAMPLES: [u64; 6] = [41, 39, 57, u64::MAX, 0, u64::MAX - 1];
/// Independently specified monotonic output for the clock inputs.
pub const NET_CLOCK_EXPECTED: [wb_net::Time; 6] = [
    wb_net::Time(41),
    wb_net::Time(41),
    wb_net::Time(57),
    wb_net::Time(u64::MAX),
    wb_net::Time(u64::MAX),
    wb_net::Time(u64::MAX),
];
/// Marker used only in the subprocess that tests Drop's stderr report.
pub const NET_DROP_CHILD_ENV: &str = "WB_APP_TEST_NET_DROP_CHILD";
/// Structured join failure reported by fallback cleanup.
pub const NET_DROP_REPORT: &str = "failed to stop network thread: network thread panicked";
/// Limit of the queues under test: room for a few items.
pub const QUEUE_LIMIT: usize = 8;

/// Board owned by network driver fixtures.
pub const NET_BOARD: wb_core::BoardId = wb_core::BoardId([7; 8]);
/// Loopback listener with an OS-selected port.
pub const NET_LISTEN: std::net::SocketAddr =
    std::net::SocketAddr::new(std::net::IpAddr::V4(std::net::Ipv4Addr::LOCALHOST), 0);
/// The peer whose sync is under test.
pub const ALICE: wb_core::PeerId = wb_core::PeerId(1);

/// A remote peer in board-sync tests.
pub const BOB: wb_core::PeerId = wb_core::PeerId(2);
/// Another remote peer in board-sync tests.
pub const CAROL: wb_core::PeerId = wb_core::PeerId(3);
/// Packets a test send queue takes before it reports full.
pub const SEND_QUEUE: usize = 4;
/// Large enough to require many ordinary op envelopes for full-log catch-up.
pub const LARGE_LOG_OPS: u32 = 256;
/// Even a much later tick must not retry a forgotten peer.
pub const AFTER_FORGET: wb_net::Time = wb_net::Time(180_000);
/// Some other board.
pub const OTHER: wb_core::BoardId = wb_core::BoardId([2; 8]);

/// Author of every test stroke.
pub const AUTHOR: PeerId = PeerId(0);
/// Width of test strokes; no cache looks at it.
pub const WIDTH: u32 = 16;
/// The real piece budget in bytes: about one datagram.
pub const BUDGET: usize = 1200;
/// Colour of test strokes; no cache looks at it.
pub const COLOR: Rgba = Rgba([0, 0, 0, 255]);
/// At most this many strokes in a generated board, so gets often hit the same stroke.
pub const POOL: usize = 16;
/// At most this many points in a generated stroke, few enough for one piece.
pub const MAX_POINTS: usize = 32;
/// Generated coordinates lie in `-SPAN..=SPAN`.
pub const SPAN: i64 = 1000;
/// Exclusive upper bound on the length of a generated malformed piece.
pub const JUNK_LEN: usize = 32;
/// At most this many steps in one generated session.
pub const MAX_STEPS: usize = 128;
/// Two stroke colours told apart in paint order.
pub const RED: Rgba = Rgba([220, 40, 40, 255]);
/// Eraser reach in world units, divisible by 5 for a 3-4-5 triangle.
pub const REACH: u32 = 100;
/// Points in a stroke too long for one piece of `PIECE_BUDGET_BYTES`.
pub const LONG_STROKE_POINTS: i64 = 2_000;
/// Distance between neighbouring points of the long stroke: a multi-byte varint offset.
pub const LONG_STROKE_STEP: i64 = 1_000;
/// Session code of the localhost sync tests.
pub const SYNC_CODE: &str = "test-sync-code";
/// Longest wait for a QUIC connection and an op to cross it on localhost.
pub const NET_SYNC_WAIT: std::time::Duration = std::time::Duration::from_secs(15);
/// Pause between polls of a net thread's events.
pub const NET_POLL: std::time::Duration = std::time::Duration::from_millis(10);
/// Board of the node that only bootstraps the DHT in the rendezvous test.
pub const DHT_BOOT_CODE: &str = "test-dht-bootstrap";
/// Session code two peers find each other by through the DHT.
pub const DHT_CODE: &str = "test-dht-code";
/// A third peer's code, of another board, in the same DHT.
pub const DHT_OTHER_CODE: &str = "test-dht-other";

/// Time to observe the absence of an unpublished operation on a joined peer.
pub const FACADE_UNPUBLISHED_WAIT: std::time::Duration = std::time::Duration::from_millis(200);

/// A board file with two pages and one `RED` dot, `WIDTH` wide, at the origin, written out by hand
/// from `docs/contracts/file-format.md`.
pub const DOT_FILE: [u8; 18] = [
    b'W', b'B', b'F', b'L', // magic
    1,    // version
    2,    // pages
    1,    // one stroke
    220, 40, 40, 255, // colour
    16,  // width
    5, 0, 0, 1, 0, 0, // five bytes of points: the origin, then one offset
];
/// The point test dots are drawn at.
pub const ORIGIN: wb_core::WorldPos = wb_core::WorldPos::new(0, 0);
/// Where the version byte is in a board file.
pub const FILE_VERSION_AT: usize = 4;
/// Where the length of the points is in `DOT_FILE`.
pub const DOT_POINTS_AT: usize = 12;
/// Strokes in a board file far too big for the network thread's queue and outbox together.
pub const LARGE_FILE_STROKES: i64 = 1_000;

/// Colour of the first stroke in PDF export tests.
pub const PDF_RED: Rgba = Rgba([255, 0, 51, 255]);
/// Colour of the second stroke in PDF export tests.
pub const PDF_BLUE: Rgba = Rgba([0, 102, 255, 255]);
/// Stroke width in PDF export tests: 2 pt, since one point is 16 world units.
pub const PDF_STROKE_WIDTH: u32 = 32;
/// Eraser reach in PDF export tests: touches a dot drawn exactly under it, in world units.
pub const PDF_ERASER_REACH: u32 = 16;
/// Largest difference between a written and an expected PDF number.
pub const PDF_TOLERANCE: f32 = 0.001;
/// Seed of the simulation tests.
pub const SIM_SEED: u64 = 7;
/// A different seed, for a different run.
pub const SIM_OTHER_SEED: u64 = 8;
/// Peers in a simulation test: enough for forwarding and a two-against-one partition.
pub const SIM_PEERS: usize = 3;
/// Random edits one simulation test makes: enough for draws, erases and page adds.
pub const SIM_EDITS: usize = 300;
/// Chance of loss high enough that some op misses a peer despite forwarding.
pub const SIM_LOSS: f64 = 0.3;
/// Duplicates and delays that reorder messages without losing any.
pub const SIM_SHUFFLE: wb_net::Chaos = wb_net::Chaos {
    loss: 0.0,
    duplicate: 0.5,
    latency: 5,
    jitter: 100,
};
