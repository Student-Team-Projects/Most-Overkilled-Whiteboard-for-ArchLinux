//! Everything the tests share that is not a test: generators and named parameters.

pub mod board_sync;
#[allow(dead_code)] // Some parameters are shared with the manual example but unused by test cases.
pub mod config;
pub mod envelope;
pub mod inbox;
pub mod link;
pub mod log_capture;
pub mod provider_store;
pub mod raw_link;
pub mod reject_log;
pub mod rendezvous;
