//! Networking protocol and transport seams for whiteboard peers.

pub mod config;
mod envelope;
mod inbox;
/// Parsing and normalization for manual session joins.
pub mod join;
mod reject_log;
/// Session codes and deterministic rendezvous provider keys.
pub mod rendezvous;
/// Deterministic in-process simulation of whiteboard peers.
pub mod sim;

pub use envelope::{BoardMsg, Body, EncodeError, Packet, Reason, Reject};
pub use inbox::{Inbox, InboxOperations};
pub use reject_log::RejectLog;

mod link;
pub use link::{Libp2pLink, LinkError, LinkEvent, SendError};
