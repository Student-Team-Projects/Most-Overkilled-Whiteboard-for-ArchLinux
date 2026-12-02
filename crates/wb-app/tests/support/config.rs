//! Named test parameters.

use wb_core::{PeerId, Rgba};

/// Author of every test stroke.
pub const AUTHOR: PeerId = PeerId(0);
/// Colour of test strokes; no cache looks at it.
pub const COLOR: Rgba = Rgba([0, 0, 0, 255]);
/// Width of test strokes; no cache looks at it.
pub const WIDTH: u32 = 16;

/// The real piece budget in bytes: about one datagram.
pub const BUDGET: usize = 1200;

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

/// Zoom of every test camera that does not test zoom.
pub const OPENING_ZOOM: f32 = 1.0;
/// One pixel at zoom 1, in world units.
pub const ONE_WORLD_PIXEL: u32 = 16;
/// Size of the off-screen canvas, in screen pixels.
pub const VIEWPORT: egui::Vec2 = egui::Vec2::new(800.0, 600.0);
/// Size of a viewport where the page height limits the fit, in screen pixels.
pub const HEIGHT_LIMITED_VIEWPORT: egui::Vec2 = egui::Vec2::new(1_200.0, 600.0);
/// A point far outside a `VIEWPORT` centred on the world origin.
pub const FAR_OFF_SCREEN: wb_core::WorldPos = wb_core::WorldPos::new(1_000_000, 0);
/// Two stroke colours told apart in paint order.
pub const RED: Rgba = Rgba([220, 40, 40, 255]);
/// See `RED`.
pub const BLUE: Rgba = Rgba([30, 90, 220, 255]);

/// Eraser reach in world units, divisible by 5 for a 3-4-5 triangle.
pub const REACH: u32 = 100;

/// Points in a stroke too long for one piece of `PIECE_BUDGET_BYTES`.
pub const LONG_STROKE_POINTS: i64 = 2_000;
/// Distance between neighbouring points of the long stroke: a multi-byte varint offset.
pub const LONG_STROKE_STEP: i64 = 1_000;

/// Generated camera centres lie in this range on both axes.
pub const WORLD_CENTRE: std::ops::Range<i64> = -(1 << 40)..(1 << 40);
/// Generated points lie this far from the camera centre, in world units.
pub const OFFSET_FROM_CENTRE: std::ops::Range<i64> = -1_000_000..1_000_000;
/// Generated screen positions lie in this range on both axes.
pub const SCREEN_COORDINATE: std::ops::Range<f32> = 0.0..2_000.0;
/// Generated viewport sides, in screen pixels.
pub const VIEWPORT_SIDE: std::ops::Range<f32> = 1.0..4_000.0;
/// Generated zoom factors, far past both ends of the zoom range.
pub const ZOOM_FACTOR: std::ops::Range<f32> = 0.001..1_000.0;
/// Exclusive upper bound on the zoom steps in one generated case.
pub const MAX_ZOOM_STEPS: usize = 8;
/// How far the world point under the anchor may drift while zooming, in screen pixels.
pub const ANCHOR_TOLERANCE_PX: f32 = 0.1;
/// Maximum wait for an idle network thread to report its next scheduled tick.
pub const NET_TICK_WAIT: std::time::Duration = std::time::Duration::from_secs(2);

/// Board owned by network driver fixtures.
pub const NET_BOARD: wb_core::BoardId = wb_core::BoardId([7; 8]);
/// Loopback listener with an OS-selected port.
pub const NET_LISTEN: std::net::SocketAddr =
    std::net::SocketAddr::new(std::net::IpAddr::V4(std::net::Ipv4Addr::LOCALHOST), 0);
/// Startup time delivered to link maintenance.
pub const NET_CLOCK_FIRST: u64 = 41;
/// Final clock value after testing saturation.
pub const NET_CLOCK_LAST: u64 = u64::MAX;
/// Clock inputs covering backward steps and saturation.
pub const NET_CLOCK_SAMPLES: [u64; 6] = [41, 39, 57, u64::MAX, 0, u64::MAX - 1];
/// Independently specified monotonic output for the clock inputs.
pub const NET_CLOCK_EXPECTED: [wb_core::Time; 6] = [
    wb_core::Time(41),
    wb_core::Time(41),
    wb_core::Time(57),
    wb_core::Time(u64::MAX),
    wb_core::Time(u64::MAX),
    wb_core::Time(u64::MAX),
];
/// Marker used only in the subprocess that tests Drop's stderr report.
pub const NET_DROP_CHILD_ENV: &str = "WB_APP_TEST_NET_DROP_CHILD";
/// Structured join failure reported by fallback cleanup.
pub const NET_DROP_REPORT: &str = "failed to stop network thread: network thread panicked";

/// A session code a user typed instead of the offered one.
pub const TYPED_CODE: &str = "our-maths-class";
/// The session code of the board being joined.
pub const JOIN_CODE: &str = "k7m2-x9qp-4hwd";
/// A manual join address as `ip:port`.
pub const JOIN_IPV4: &str = "10.0.0.7:4000";
/// `JOIN_IPV4` as the QUIC multiaddr the join parser turns it into.
pub const JOIN_IPV4_AS_MULTIADDR: &str = "/ip4/10.0.0.7/udp/4000/quic-v1";
/// A manual join address given as a QUIC multiaddr.
pub const JOIN_MULTIADDR: &str = "/ip6/::1/udp/4001/quic-v1";

/// The peer whose sync is under test.
pub const ALICE: wb_core::PeerId = wb_core::PeerId(1);
/// A remote peer.
pub const BOB: wb_core::PeerId = wb_core::PeerId(2);
/// Another remote peer.
pub const CAROL: wb_core::PeerId = wb_core::PeerId(3);
/// A board other than `NET_BOARD`.
pub const OTHER_BOARD: wb_core::BoardId = wb_core::BoardId([8; 8]);
/// Packets a test send queue takes before it reports full.
pub const SEND_QUEUE: usize = 4;
/// Session code of the localhost sync tests.
pub const SYNC_CODE: &str = "test-sync-code";
/// Longest wait for a QUIC connection and an op to cross it on localhost.
pub const NET_SYNC_WAIT: std::time::Duration = std::time::Duration::from_secs(15);
/// Pause between polls of a net thread's events.
pub const NET_POLL: std::time::Duration = std::time::Duration::from_millis(10);
/// Alice's QUIC port in the discovery tests.
pub const ALICE_PORT: u16 = 41_000;
/// Bob's QUIC port in the discovery tests.
pub const BOB_PORT: u16 = 42_000;
/// Bob's host on the LAN.
pub const BOB_HOST: std::net::IpAddr =
    std::net::IpAddr::V4(std::net::Ipv4Addr::new(192, 168, 1, 20));
/// Source port of a discovery datagram; never the port to dial.
pub const DISCOVERY_SOURCE_PORT: u16 = 47_474;
/// Session code of the LAN discovery test; no other test uses it, since tests share the port.
pub const LAN_CODE: &str = "test-lan-code";
/// Two codes of different boards announced on the same port.
pub const LAN_OTHER_CODE_A: &str = "test-lan-other-a";
/// See `LAN_OTHER_CODE_A`.
pub const LAN_OTHER_CODE_B: &str = "test-lan-other-b";
/// LAN discovery in tests: the loopback broadcast address, so announcements never leave the
/// machine, on a port of its own.
pub const LOOPBACK_BROADCAST: std::net::SocketAddr = std::net::SocketAddr::new(
    std::net::IpAddr::V4(std::net::Ipv4Addr::new(127, 255, 255, 255)),
    47_475,
);
/// How long two peers of different boards announce before the test checks they stayed apart:
/// several announcement intervals.
pub const LAN_QUIET_WAIT: std::time::Duration = std::time::Duration::from_secs(3);
