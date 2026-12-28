//! The local board built from every layer-0 part: tombstones, a linear index, `Raw`, and decode-all.

use wb_core::{
    Aabb, Board, CodecError, EncodedPoints, LinearIndex, Op, PeerId, Raw, Rgba, SpatialIndex,
    StrokeCodec, StrokeId, TombstoneBoard, WorldPos,
};

use super::eraser_utils::stroke_is_within_eraser_reach;
use super::stroke_cache::DecodeAll;
use crate::config::PIECE_BUDGET_BYTES;
use crate::files::BoardFile;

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

/// A borrowed board, index, and cache for one renderer paint.
pub struct BoardView<'a> {
    /// The current board replica.
    pub board: &'a TombstoneBoard,
    /// The index kept in step with the board.
    pub index: &'a LinearIndex,
    /// Decoded stroke points; one stroke id must always come with the same points.
    pub cache: &'a mut DecodeAll<Raw>,
}

/// The board replica with its spatial index and stroke cache. Every change goes through here, so
/// the board, index, and cache stay in step.
#[derive(Debug)]
pub struct SimpleLocalBoard {
    me: PeerId,
    board: TombstoneBoard,
    index: LinearIndex,
    codec: Raw,
    cache: DecodeAll<Raw>,
    changed: Option<Aabb>,
    local_ops: Vec<Op>,
}

impl SimpleLocalBoard {
    /// An empty board whose local ops are authored by `me`.
    #[must_use]
    pub fn new(me: PeerId) -> Self {
        Self {
            me,
            board: TombstoneBoard::new(),
            index: LinearIndex::new(),
            codec: Raw,
            cache: DecodeAll::new(Raw),
            changed: None,
            local_ops: Vec::new(),
        }
    }

    /// The board replica.
    #[must_use]
    pub fn board(&self) -> &TombstoneBoard {
        &self.board
    }

    /// Lends the board and index for reading and the shared decoded-point cache for painting.
    /// One stroke id must always come with the same points while this cache can retain them.
    pub fn view(&mut self) -> BoardView<'_> {
        BoardView {
            board: &self.board,
            index: &self.index,
            cache: &mut self.cache,
        }
    }

    /// Returns the smallest box covering board changes since the previous call, then clears it.
    #[must_use]
    pub fn take_changed_area(&mut self) -> Option<Aabb> {
        self.changed.take()
    }

    fn include_changed(&mut self, area: Aabb) {
        self.changed = Some(match self.changed {
            Some(changed) => Aabb::new(
                WorldPos::new(changed.min.x.min(area.min.x), changed.min.y.min(area.min.y)),
                WorldPos::new(changed.max.x.max(area.max.x), changed.max.y.max(area.max.y)),
            ),
            None => area,
        });
    }

    /// Like `add_stroke`, but adds the stroke only if all its pieces fit in `max_ops` ops; else
    /// adds nothing and says how many it needs. No points add nothing: `Added(0)`.
    ///
    /// # Errors
    ///
    /// The codec's error if the points cannot be encoded; nothing is added then.
    pub fn add_stroke_within(
        &mut self,
        points: &[WorldPos],
        color: Rgba,
        width: u32,
        max_ops: usize,
    ) -> Result<StrokeAdmission, CodecError> {
        if points.is_empty() {
            return Ok(StrokeAdmission::Added(0));
        }
        let pieces = self
            .codec
            .encode(&self.codec.simplify(points), PIECE_BUDGET_BYTES)?;
        let bounds = pieces
            .iter()
            .map(|piece| Ok(Aabb::covering(&self.codec.decode(piece)?, width)))
            .collect::<Result<Vec<_>, CodecError>>()?;
        let needed = pieces.len();
        if needed > max_ops {
            return Ok(StrokeAdmission::NoRoom { needed });
        }
        for (piece, bbox) in pieces.into_iter().zip(bounds) {
            self.add_piece(piece, bbox, color, width);
        }
        Ok(StrokeAdmission::Added(needed))
    }

    /// Adds one encoded piece on top as a new stroke.
    fn add_piece(&mut self, piece: EncodedPoints, bbox: Aabb, color: Rgba, width: u32) {
        let stamp = self.board.stamp(self.me);
        let op = Op::add(stamp, color, width, piece, bbox);
        self.local_ops.push(op.clone());
        self.board.apply(op);
        self.index.insert(stamp.id, bbox);
        self.include_changed(bbox);
    }

    /// Adds the picture from `file` as new local ops, its strokes in order on top.
    pub fn add_file(&mut self, file: BoardFile) {
        for stroke in file.strokes {
            self.add_piece(stroke.points, stroke.bbox, stroke.color, stroke.width);
        }
        self.grow_to(file.pages);
    }

    /// Appends a page below the last one with an `AddPage` op asking for one page more than the
    /// board has, so it syncs like a stroke (ADR 0027). Stays at `u32::MAX` pages.
    pub fn add_page(&mut self) {
        self.grow_to(self.board.page_count().saturating_add(1));
    }

    fn grow_to(&mut self, count: u32) {
        let stamp = self.board.stamp(self.me);
        let op = Op::add_page(stamp, count);
        self.local_ops.push(op.clone());
        self.board.apply(op);
    }

    /// Like `erase_touched`, but erases at most `max_ops` strokes, one erase op each, bottom
    /// first; returns how many. The rest stay for a later pass.
    pub fn erase_touched_within(&mut self, centre: WorldPos, reach: u32, max_ops: usize) -> usize {
        let reach_i64 = i64::from(reach);
        let around_centre = Aabb::new(
            WorldPos::new(
                centre.x.saturating_sub(reach_i64),
                centre.y.saturating_sub(reach_i64),
            ),
            WorldPos::new(
                centre.x.saturating_add(reach_i64),
                centre.y.saturating_add(reach_i64),
            ),
        );
        let mut candidates = Vec::new();
        self.index.query(around_centre, &mut candidates);
        let mut touched: Vec<(StrokeId, Aabb)> = Vec::new();
        for stroke in self.board.visible() {
            if candidates.contains(&stroke.id)
                && let Ok(points) = self.cache.get(stroke)
                && stroke_is_within_eraser_reach(points, stroke.width, centre, reach)
            {
                touched.push((stroke.id, stroke.bbox));
            }
        }
        touched.truncate(max_ops);
        for &(target, bbox) in &touched {
            let stamp = self.board.stamp(self.me);
            let op = Op::erase(stamp, target);
            self.local_ops.push(op.clone());
            self.board.apply(op);
            self.index.remove(target);
            self.cache.forget(target);
            self.include_changed(bbox);
        }
        touched.len()
    }

    /// The ops made on this board since the last call, oldest first, for sending to other peers.
    /// Ops from `apply_remote` are not among them.
    pub fn take_local_ops(&mut self) -> Vec<Op> {
        std::mem::take(&mut self.local_ops)
    }

    /// Applies `op` from another peer and keeps the index, cache and picture in step, as a local
    /// change would. Duplicates and ops in any order are fine (the replica's `apply`).
    pub fn apply_remote(&mut self, op: Op) {
        match &op {
            Op::Add(stroke) => {
                let (id, bbox) = (stroke.id, stroke.bbox);
                if self.board.apply(op) {
                    self.index.insert(id, bbox);
                    self.include_changed(bbox);
                }
            }
            Op::Erase { target, .. } => {
                let target = *target;
                let bbox = self
                    .board
                    .visible()
                    .find(|stroke| stroke.id == target)
                    .map(|stroke| stroke.bbox);
                if self.board.apply(op) {
                    self.index.remove(target);
                    self.cache.forget(target);
                    if let Some(bbox) = bbox {
                        self.include_changed(bbox);
                    }
                }
            }
            Op::AddPage { .. } => {
                self.board.apply(op);
            }
        }
    }

    /// Adds a stroke through `points` in `color`, `width` world units wide. A stroke too big for
    /// one piece becomes several strokes, each starting where the one before ended (ADR 0020).
    /// No points add nothing.
    ///
    /// # Errors
    ///
    /// The codec's error if the points cannot be encoded; nothing is added then.
    pub fn add_stroke(
        &mut self,
        points: &[WorldPos],
        color: Rgba,
        width: u32,
    ) -> Result<(), CodecError> {
        self.add_stroke_within(points, color, width, usize::MAX)
            .map(|_| ())
    }

    /// Erases, whole, every visible stroke that comes within `reach` world units of `centre`
    /// (ADR 0002).
    pub fn erase_touched(&mut self, centre: WorldPos, reach: u32) {
        self.erase_touched_within(centre, reach, usize::MAX);
    }
}
