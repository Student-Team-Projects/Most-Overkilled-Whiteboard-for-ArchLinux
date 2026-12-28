//! Networking protocol and transport seams for whiteboard peers.

/// Best-effort live broadcast and full-log catch-up for one board.
pub mod board_sync;
pub mod config;
mod envelope;
mod inbox;
/// Parsing and normalization for manual session joins.
pub mod join;
/// This machine's address on the local network.
pub mod lan;
mod reject_log;
/// Session codes and deterministic rendezvous provider keys.
pub mod rendezvous;
/// Deterministic in-process simulation of whiteboard peers.
pub mod sim;
mod time;

pub use envelope::{BoardMsg, Body, EncodeError, Packet, Reason, Reject};
pub use inbox::Inbox;
pub use reject_log::RejectLog;
pub use time::Time;

mod link;
pub use link::{Libp2pLink, LinkError, LinkEvent, SendError};
