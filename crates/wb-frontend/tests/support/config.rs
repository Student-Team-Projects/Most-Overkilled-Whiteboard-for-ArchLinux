//! Named test parameters.

use wb_core::{PeerId, Rgba};

/// Author of every test stroke.
pub const AUTHOR: PeerId = PeerId(0);
/// Width of test strokes; no cache looks at it.
pub const WIDTH: u32 = 16;

/// The real piece budget in bytes: about one datagram.
pub const BUDGET: usize = 1200;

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

/// Session code of facade-based UI tests.
pub const FACADE_CODE: &str = "test-edit-room";
/// Loopback listener with a port chosen by the OS.
pub const FACADE_LISTEN: std::net::SocketAddr =
    std::net::SocketAddr::new(std::net::IpAddr::V4(std::net::Ipv4Addr::LOCALHOST), 0);
/// Maximum time for the local network thread to release frame room.
pub const FACADE_WAIT: std::time::Duration = std::time::Duration::from_secs(15);
/// Pause between UI test polls.
pub const FACADE_POLL: std::time::Duration = std::time::Duration::from_millis(10);

/// A window time long after any notice was posted, in seconds.
pub const LATER: f64 = 1000.0;
