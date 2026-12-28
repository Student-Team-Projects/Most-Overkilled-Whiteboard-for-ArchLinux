//! Everything the window shows.

use egui::Rect;
use wb_backend::{Backend, EditOutcome};
use wb_core::{Page, WorldPos};

use crate::camera::AffineCamera;
use crate::config::SPACE_AROUND_PAGE_PX;
use crate::stroke_renderer::Naive;
use crate::tool::ToolState;

/// The window's tools, camera, renderer and unfinished stroke, with its board owned by the backend.
#[derive(Debug)]
pub struct Model {
    /// The pen settings; any combination is valid.
    pub tools: ToolState,
    /// The view onto the board; any camera is valid.
    pub camera: AffineCamera,
    /// The editable board and its replication session.
    pub backend: Backend,
    /// The renderer that paints the board's borrowed view.
    pub renderer: Naive,
    stroke_in_progress: Vec<WorldPos>,
    stroke_waiting: bool,
}

impl Model {
    /// Shows `backend` with the default pen. The camera fits the canvas on the first frame.
    #[must_use]
    pub fn new(backend: Backend) -> Self {
        Self {
            tools: ToolState::default(),
            camera: AffineCamera::fitting(Page(0).bounds(), Rect::ZERO, SPACE_AROUND_PAGE_PX),
            backend,
            renderer: Naive,
            stroke_in_progress: Vec::new(),
            stroke_waiting: false,
        }
    }

    /// Points of the stroke being drawn, not on the board yet; empty between strokes.
    #[must_use]
    pub fn stroke_in_progress(&self) -> &[WorldPos] {
        &self.stroke_in_progress
    }

    /// Whether a finished stroke waits for backend room; its points remain in this model.
    #[must_use]
    pub const fn is_stroke_waiting(&self) -> bool {
        self.stroke_waiting
    }

    /// Adds `point` unless it repeats the last point or the stroke is finished and waiting.
    pub fn extend_stroke_in_progress(&mut self, point: WorldPos) {
        if !self.stroke_waiting && self.stroke_in_progress.last() != Some(&point) {
            self.stroke_in_progress.push(point);
        }
    }

    /// Offers the unfinished stroke as a whole. A waiting stroke keeps its points; a completed
    /// or dropped stroke clears them. Dropped input is reported on stderr. Empty input does nothing.
    pub fn finish_stroke_in_progress(&mut self) {
        if self.stroke_in_progress.is_empty() {
            return;
        }
        let width = self.tools.stroke_width_in_world_units();
        let added = self
            .backend
            .add_stroke(&self.stroke_in_progress, self.tools.color, width);
        self.stroke_waiting = false;
        match added {
            EditOutcome::Done => {}
            EditOutcome::Wait => {
                self.stroke_waiting = true;
                return;
            }
            EditOutcome::Dropped(error) => eprintln!("stroke dropped: {error}"),
        }
        self.stroke_in_progress.clear();
    }

    /// Tries again to finish a waiting stroke; call after the backend has polled for room.
    pub fn finish_waiting_stroke(&mut self) {
        if self.stroke_waiting {
            self.finish_stroke_in_progress();
        }
    }

    /// Erases whole strokes within `reach` world units, as many as the backend has room for.
    pub fn erase_touched(&mut self, centre: WorldPos, reach: u32) {
        self.backend.erase_touched(centre, reach);
    }

    /// Offers one page; if the backend has no room, nothing is queued for later.
    pub fn add_page(&mut self) {
        let _ = self.backend.add_page();
    }
}
