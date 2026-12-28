//! Session configuration and networking.

pub mod board_sync;
mod bootstrap;
pub mod net_queues;
pub mod net_thread;
pub use bootstrap::NetConfig;

mod start;
pub use start::{StartChoice, StartError};
pub use wb_net::join::{JoinAddress, JoinCommand, JoinError};
pub use wb_net::rendezvous::{SessionCode, SessionCodeError};
