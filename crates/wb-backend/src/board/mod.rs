//! Board editing, indexing, erasing, and decoded stroke points.

pub mod eraser_utils;
pub mod local_board;
mod stroke_cache;

pub use local_board::BoardView;
pub use stroke_cache::DecodeAll;
