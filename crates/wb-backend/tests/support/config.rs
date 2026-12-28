//! Named backend test parameters.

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
