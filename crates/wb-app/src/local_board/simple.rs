//! The local board built from every layer-0 part: tombstones, a linear index, `Raw`, decode-all
//! and the naive renderer.

use egui::Painter;
use wb_core::{
    Aabb, Board, CodecError, LinearIndex, Op, PeerId, Raw, Rgba, SpatialIndex, StrokeCodec,
    StrokeId, TombstoneBoard, WorldPos,
};

use super::{LocalBoard, StrokeAdmission};
use crate::camera::Camera;
use crate::config::PIECE_BUDGET_BYTES;
use crate::eraser_utils::stroke_is_within_eraser_reach;
use crate::stroke_cache::{DecodeAll, StrokeCache};
use crate::stroke_renderer::{Naive, StrokeRenderer};

/// The board replica with its spatial index, stroke cache and renderer. Every change goes
/// through here, so the four never disagree: an added stroke is indexed and shown, an erased one
/// leaves the index and the cache.
#[derive(Debug)]
pub struct SimpleLocalBoard {
    me: PeerId,
    board: TombstoneBoard,
    index: LinearIndex,
    codec: Raw,
    cache: DecodeAll<Raw>,
    renderer: Naive,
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
            renderer: Naive,
            local_ops: Vec::new(),
        }
    }
}

impl LocalBoard for SimpleLocalBoard {
    type Replica = TombstoneBoard;

    fn board(&self) -> &Self::Replica {
        &self.board
    }

    fn add_stroke_within(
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
            let stamp = self.board.stamp(self.me);
            let op = Op::add(stamp, color, width, piece, bbox);
            self.local_ops.push(op.clone());
            self.board.apply(op);
            self.index.insert(stamp.id, bbox);
            self.renderer.invalidate(bbox);
        }
        Ok(StrokeAdmission::Added(needed))
    }

    fn add_page(&mut self) {
        let stamp = self.board.stamp(self.me);
        let count = self.board.page_count().saturating_add(1);
        let op = Op::add_page(stamp, count);
        self.local_ops.push(op.clone());
        self.board.apply(op);
    }

    fn erase_touched_within(&mut self, centre: WorldPos, reach: u32, max_ops: usize) -> usize {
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
            self.renderer.invalidate(bbox);
        }
        touched.len()
    }

    fn take_local_ops(&mut self) -> Vec<Op> {
        std::mem::take(&mut self.local_ops)
    }

    fn apply_remote(&mut self, op: Op) {
        match &op {
            Op::Add(stroke) => {
                let (id, bbox) = (stroke.id, stroke.bbox);
                if self.board.apply(op) {
                    self.index.insert(id, bbox);
                    self.renderer.invalidate(bbox);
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
                        self.renderer.invalidate(bbox);
                    }
                }
            }
            Op::AddPage { .. } => {
                self.board.apply(op);
            }
        }
    }

    fn paint(&mut self, painter: &Painter, camera: &impl Camera) {
        self.renderer
            .paint(painter, camera, &self.board, &self.index, &mut self.cache);
    }
}
