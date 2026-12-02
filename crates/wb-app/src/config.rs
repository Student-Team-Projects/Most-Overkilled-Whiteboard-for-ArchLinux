//! Every runtime tunable of the app: world scale, zoom, tools, encoding and window styling.

use egui::{Color32, Stroke, Vec2};
use wb_core::Rgba;

/// Where the network thread listens: every interface, on a port the OS picks (ADR 0032 §9).
pub const NET_LISTEN_ADDRESS: std::net::SocketAddr =
    std::net::SocketAddr::new(std::net::IpAddr::V4(std::net::Ipv4Addr::UNSPECIFIED), 0);
/// An address in TEST-NET-1 (RFC 5737), never routed to a real host. A UDP socket connected to it
/// shows which local address the machine would send from; no packet leaves.
pub const ROUTE_PROBE: std::net::SocketAddr = std::net::SocketAddr::new(
    std::net::IpAddr::V4(std::net::Ipv4Addr::new(192, 0, 2, 1)),
    9,
);

/// What `--logs` prints when `RUST_LOG` is not set: info level and up, our net thread at debug,
/// without the graphics backend's start-up probing (wgpu reports every missing Vulkan driver as
/// an error before it falls back).
pub const DEFAULT_LOG_FILTER: &str = "info,wb_app=debug,wgpu_hal=off,wgpu_core=warn";

/// Where LAN discovery announces a board and on which port it listens for announcements: the
/// limited broadcast address, which reaches every host on the local network.
pub const LAN_BROADCAST: std::net::SocketAddr =
    std::net::SocketAddr::new(std::net::IpAddr::V4(std::net::Ipv4Addr::BROADCAST), 47_474);
/// How often LAN discovery announces the board.
pub const LAN_ANNOUNCE_INTERVAL: std::time::Duration = std::time::Duration::from_secs(1);
/// How long LAN discovery waits before dialing an address it dialed already, so a connection
/// still being set up is not dialed again on every announcement.
pub const LAN_REDIAL_AFTER: std::time::Duration = std::time::Duration::from_secs(5);
/// Bytes read per datagram on the LAN socket; an announcement is a few dozen.
pub const LAN_DATAGRAM_BUFFER: usize = 1500;

/// Commands the network thread queues before the app keeps the rest in its outbox.
pub const NET_COMMAND_QUEUE: usize = 64;

/// Maximum delay between network maintenance ticks while no link event arrives.
pub const NET_TICK_INTERVAL: std::time::Duration = std::time::Duration::from_millis(50);

/// Prefix hashed with a session code into the board id every peer of the session shares.
pub const BOARD_ID_DOMAIN: &[u8] = b"wb-board-v1";

/// Groups of characters in a random session code, joined by `-`.
pub const SESSION_CODE_GROUPS: usize = 3;
/// Characters in each group of a random session code.
pub const SESSION_CODE_GROUP_LEN: usize = 4;
/// Characters of a random session code: 32 lowercase letters and digits without `i`, `l`, `o`
/// and `u`, which are easy to misread. A power of two, so each random byte maps to one character
/// without bias.
pub const SESSION_CODE_ALPHABET: &[u8; 32] = b"0123456789abcdefghjkmnpqrstvwxyz";

/// World units in one screen pixel at zoom 1 (ADR 0014).
pub const WORLD_UNITS_PER_PIXEL: u16 = 16;

/// Space kept between the fitted page and the canvas edges, in screen pixels.
pub const SPACE_AROUND_PAGE_PX: f32 = 16.0;

/// Smallest zoom the camera allows (ADR 0013).
pub const MIN_ZOOM: f32 = 0.5;
/// Largest zoom the camera allows (ADR 0013).
pub const MAX_ZOOM: f32 = 2.0;

/// Largest encoded piece of a stroke, in bytes. Below the 1200-byte datagram so an Add packet
/// with its metadata still fits; the exact budget comes with the packet format (T26 #50).
pub const PIECE_BUDGET_BYTES: usize = 1000;

/// Eraser radius in screen pixels, the same at every zoom (ADR 0013).
pub const ERASER_RADIUS_ON_SCREEN_PX: f32 = 8.0;

/// Stroke width at start-up, in pixels at zoom 1.
pub const DEFAULT_STROKE_WIDTH_PX: u16 = 4;
/// Widths offered as one-click buttons, in pixels at zoom 1.
pub const PRESET_STROKE_WIDTHS_PX: [u16; 3] = [2, 4, 8];
/// Narrowest width the toolbar accepts, in pixels at zoom 1.
pub const MIN_STROKE_WIDTH_PX: u16 = 1;
/// Widest width the toolbar accepts, in pixels at zoom 1.
pub const MAX_STROKE_WIDTH_PX: u16 = 32;
/// Stroke colour at start-up: opaque black.
pub const DEFAULT_STROKE_COLOR: Rgba = Rgba([0, 0, 0, 255]);
/// Colours offered as one-click buttons, with their tooltip names.
pub const NAMED_PRESET_COLORS: [(Rgba, &str); 4] = [
    (DEFAULT_STROKE_COLOR, "Black"),
    (Rgba([220, 40, 40, 255]), "Red"),
    (Rgba([30, 90, 220, 255]), "Blue"),
    (Rgba([30, 150, 60, 255]), "Green"),
];

/// Window size at start-up, in screen pixels.
pub const INITIAL_WINDOW_SIZE: [f32; 2] = [1280.0, 800.0];
/// Width of the left toolbar, in screen pixels.
pub const TOOLBAR_WIDTH_PX: f32 = 56.0;
/// Delay before a tooltip appears.
pub const TOOLTIP_DELAY_SECONDS: f32 = 0.2;

/// Canvas colour around the page.
pub const BACKGROUND_BEHIND_PAGE: Color32 = Color32::from_gray(40);
/// Colour of the page.
pub const PAGE_COLOR: Color32 = Color32::WHITE;
/// Line around the printable part of the page, outside it, in the margin.
pub const PRINTABLE_AREA_OUTLINE: Stroke = Stroke {
    width: 1.0,
    color: Color32::from_gray(220),
};
/// Circle showing the eraser's reach under the pointer.
pub const ERASER_OUTLINE: Stroke = Stroke {
    width: 1.0,
    color: Color32::GRAY,
};

/// Font size of the start menu's title.
pub const START_MENU_TITLE_SIZE: f32 = 32.0;
/// Width of each text field in the start menu, in screen pixels.
pub const START_MENU_FIELD_WIDTH_PX: f32 = 320.0;

/// Font size of the save, open, copy and PDF icons in the top bar.
pub const ACTION_ICON_SIZE: f32 = 20.0;
/// Font size of the Draw and Erase icons in the toolbar.
pub const TOOL_ICON_SIZE: f32 = 24.0;
/// Size of each colour and width preset button, in screen pixels.
pub const PRESET_BUTTON_SIZE: Vec2 = Vec2::new(40.0, 28.0);
/// Radius of the colour dot on a colour preset button, in screen pixels.
pub const COLOR_SWATCH_RADIUS_PX: f32 = 9.0;
/// Outline of the colour dot, so white and light colours stay visible.
pub const COLOR_SWATCH_OUTLINE: Stroke = Stroke {
    width: 1.0,
    color: Color32::GRAY,
};
/// Space left and right of the line drawn on a width preset button, in screen pixels.
pub const STROKE_WIDTH_PREVIEW_INSET_PX: f32 = 8.0;
