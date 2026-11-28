//! Manual probe timings and payload sizes; production protocol limits come from wb-net.
use std::time::Duration;

pub const BOARD: wb_core::BoardId = wb_core::BoardId([1; 8]);
pub const POLL: Duration = Duration::from_millis(100);
pub const DEFAULT_SECONDS: u64 = 12;
pub const RENDEZVOUS_SECONDS: u64 = 60;
pub const FOLLOWUP_DELAY: Duration = Duration::from_secs(1);
pub const MALFORMED_GOOD_SIZE: usize = 32;
pub const RAW_READY_SIZE: usize = 16;
pub const OVERSIZE_GOOD_SIZE: usize = 48;
pub const QUEUED_SIZE: usize = 64;
pub const RECOVERED_SIZE: usize = 80;
pub const OBSERVE_FORGET_AFTER_MS: u64 = wb_net::config::PEER_FORGET_MS + 35_000;
pub const HANDSHAKE_WAIT: Duration = Duration::from_secs(15);
