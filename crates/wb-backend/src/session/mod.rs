//! Session configuration and networking.

pub mod board_sync;
mod bootstrap;
pub mod net_queues;
pub mod net_thread;
pub use bootstrap::NetConfig;
