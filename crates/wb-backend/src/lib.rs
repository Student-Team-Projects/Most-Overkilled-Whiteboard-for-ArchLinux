//! The whiteboard backend: board ownership, networking, and files.

mod backend;
pub mod board;
pub mod config;
pub mod files;
pub mod session;

pub use backend::{Backend, EditError, EditOutcome, SessionStatus};
