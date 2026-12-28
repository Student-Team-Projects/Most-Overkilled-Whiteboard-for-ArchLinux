//! The whiteboard frontend: the window, camera, tools, rendering and views.

mod app;
pub mod camera;
mod color;
pub mod config;
pub mod controller;
pub mod export_dialog;
pub mod file_picker;
pub mod model;
pub mod notices;
pub mod saving;
pub mod start_menu;
pub mod stroke_renderer;
pub mod tool;
pub mod view;

pub use app::{RunError, run};
