//! The `LocalBoard` trait and its boards.

mod simple;

pub use simple::SimpleLocalBoard;

use egui::Painter;
use wb_core::{Board, CodecError, Op, Rgba, WorldPos};

use crate::camera::Camera;

/// Whether a stroke went onto the board within the ops it was allowed to make.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StrokeAdmission {
    /// The stroke was added as this many ops (pieces).
    Added(usize),
    /// Nothing was added: the stroke needs this many ops, more than allowed.
    NoRoom {
        /// Ops (pieces) the whole stroke needs.
        needed: usize,
    },
}

/// This peer's board replica plus everything kept in step with it: whatever finds, caches and
/// paints strokes. Every change goes through here, so the parts never disagree: an added stroke
/// is found and shown, an erased one is gone from all of them.
pub trait LocalBoard {
    /// The replica the strokes live in.
    type Replica: Board;

    /// The board replica.
    fn board(&self) -> &Self::Replica;

    /// Adds a stroke through `points` in `color`, `width` world units wide. A stroke too big for
    /// one piece becomes several strokes, each starting where the one before ended (ADR 0020).
    /// No points add nothing.
    ///
    /// # Errors
    ///
    /// The codec's error if the points cannot be encoded; nothing is added then.
    fn add_stroke(
        &mut self,
        points: &[WorldPos],
        color: Rgba,
        width: u32,
    ) -> Result<(), CodecError> {
        self.add_stroke_within(points, color, width, usize::MAX)
            .map(|_| ())
    }

    /// Like `add_stroke`, but adds the stroke only if all its pieces fit in `max_ops` ops; else
    /// adds nothing and says how many it needs. No points add nothing: `Added(0)`.
    ///
    /// # Errors
    ///
    /// The codec's error if the points cannot be encoded; nothing is added then.
    fn add_stroke_within(
        &mut self,
        points: &[WorldPos],
        color: Rgba,
        width: u32,
        max_ops: usize,
    ) -> Result<StrokeAdmission, CodecError>;

    /// Appends a page below the last one with an `AddPage` op asking for one page more than the
    /// board has, so it syncs like a stroke (ADR 0027). Stays at `u32::MAX` pages.
    fn add_page(&mut self);

    /// Erases, whole, every visible stroke that comes within `reach` world units of `centre`
    /// (ADR 0002).
    fn erase_touched(&mut self, centre: WorldPos, reach: u32) {
        self.erase_touched_within(centre, reach, usize::MAX);
    }

    /// Like `erase_touched`, but erases at most `max_ops` strokes, one erase op each, bottom
    /// first; returns how many. The rest stay for a later pass.
    fn erase_touched_within(&mut self, centre: WorldPos, reach: u32, max_ops: usize) -> usize;

    /// The ops made on this board since the last call, oldest first, for sending to other peers.
    /// Ops from `apply_remote` are not among them.
    fn take_local_ops(&mut self) -> Vec<Op>;

    /// Applies `op` from another peer and keeps the index, cache and picture in step, as a local
    /// change would. Duplicates and ops in any order are fine (the replica's `apply`).
    fn apply_remote(&mut self, op: Op);

    /// Paints the board into `painter` as `camera` shows it.
    fn paint(&mut self, painter: &Painter, camera: &impl Camera);
}
