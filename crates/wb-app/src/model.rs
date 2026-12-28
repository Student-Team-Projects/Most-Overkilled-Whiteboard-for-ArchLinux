//! Everything the window shows.

use egui::Rect;
use wb_core::{Page, PeerId, WorldPos};

use crate::camera::AffineCamera;
use crate::config::SPACE_AROUND_PAGE_PX;
use crate::stroke_renderer::Naive;
use crate::tool::ToolState;
use wb_backend::board::local_board::{SimpleLocalBoard, StrokeAdmission};
use wb_backend::config::NET_OUTBOX_LIMIT;

/// Everything the window shows: the pen settings, the camera, the board with its pages and the
/// stroke being drawn. Views only read it; a controller is its only writer.
#[derive(Debug)]
pub struct Model {
    /// The pen settings; any combination is valid.
    pub tools: ToolState,
    /// The view onto the board; any camera is valid.
    pub camera: AffineCamera,
    /// The strokes and everything kept in step with them.
    pub board: SimpleLocalBoard,
    /// The renderer that paints the board's borrowed view.
    pub renderer: Naive,
    /// How many more board ops edits may make before the network outbox has room again
    /// (ADR 0033); every edit uses up room for its ops, and one that does not fit waits.
    /// `usize::MAX` when nothing limits it.
    pub edit_room: usize,
    stroke_in_progress: Vec<WorldPos>,
    stroke_waiting: bool,
}

impl Model {
    /// An empty board of one page authored by `me`, with the default pen. The camera is fitted to the canvas
    /// on the first frame.
    #[must_use]
    pub fn new(me: PeerId) -> Self {
        Self {
            tools: ToolState::default(),
            camera: AffineCamera::fitting(Page(0).bounds(), Rect::ZERO, SPACE_AROUND_PAGE_PX),
            board: SimpleLocalBoard::new(me),
            renderer: Naive,
            edit_room: usize::MAX,
            stroke_in_progress: Vec::new(),
            stroke_waiting: false,
        }
    }

    /// Points of the stroke being drawn, not on the board yet; empty between strokes.
    #[must_use]
    pub fn stroke_in_progress(&self) -> &[WorldPos] {
        &self.stroke_in_progress
    }

    /// Whether a finished stroke waits for `edit_room`; it stays in `stroke_in_progress`.
    #[must_use]
    pub const fn is_stroke_waiting(&self) -> bool {
        self.stroke_waiting
    }

    /// Adds `point` to the stroke being drawn, unless it repeats the last point or the stroke
    /// is finished and waiting.
    pub fn extend_stroke_in_progress(&mut self, point: WorldPos) {
        if !self.stroke_waiting && self.stroke_in_progress.last() != Some(&point) {
            self.stroke_in_progress.push(point);
        }
    }

    /// Moves the stroke being drawn onto the board with the current colour and width, if
    /// `edit_room` has room for all its ops; otherwise it waits (`finish_waiting_stroke`). Does
    /// nothing when no stroke is in progress. A stroke the codec cannot encode, or that needs
    /// more ops than the whole outbox holds, is dropped and reported on stderr.
    pub fn finish_stroke_in_progress(&mut self) {
        if self.stroke_in_progress.is_empty() {
            return;
        }
        let width = self.tools.stroke_width_in_world_units();
        let added = self.board.add_stroke_within(
            &self.stroke_in_progress,
            self.tools.color,
            width,
            self.edit_room,
        );
        self.stroke_waiting = false;
        match added {
            Ok(StrokeAdmission::Added(ops)) => self.edit_room = self.edit_room.saturating_sub(ops),
            Ok(StrokeAdmission::NoRoom { needed }) if needed <= NET_OUTBOX_LIMIT => {
                self.stroke_waiting = true;
                return;
            }
            Ok(StrokeAdmission::NoRoom { needed }) => {
                eprintln!("stroke dropped: {needed} pieces, more than the outbox holds");
            }
            Err(error) => eprintln!("stroke dropped: {error}"),
        }
        self.stroke_in_progress.clear();
    }

    /// Tries again to finish a waiting stroke; call it once `edit_room` may have grown.
    pub fn finish_waiting_stroke(&mut self) {
        if self.stroke_waiting {
            self.finish_stroke_in_progress();
        }
    }

    /// Erases strokes within `reach` of `centre`, as many as `edit_room` allows.
    pub fn erase_touched(&mut self, centre: WorldPos, reach: u32) {
        let erased = self
            .board
            .erase_touched_within(centre, reach, self.edit_room);
        self.edit_room = self.edit_room.saturating_sub(erased);
    }

    /// Appends a page, if `edit_room` has room for its op.
    pub fn add_page(&mut self) {
        if self.edit_room > 0 {
            self.board.add_page();
            self.edit_room -= 1;
        }
    }
}
