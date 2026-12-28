//! The simplest renderer: every visible stroke, every frame.

use egui::{Painter, Pos2, Stroke};
use wb_core::{Aabb, Board, Intersects, Rgba, SpatialIndex, StrokeCodec, WorldPos};

use crate::color::to_color32;

use crate::camera::AffineCamera;
use crate::stroke_cache::DecodeAll;

/// Walks `board.visible()` each frame and paints every stroke whose box meets the viewport. Keeps
/// nothing between frames, so `invalidate` has nothing to do. Strokes are painted bottom first,
/// with points obtained only through the stroke cache. The oracle for faster renderers.
///
/// See also: `docs/contracts/stroke-renderer.md`, ADR 0018, ADR 0038.
#[derive(Debug, Default)]
pub struct Naive;

impl Naive {
    /// Paints `points` as a line `width_in_world_units` wide: a segment between each pair of
    /// neighbours and a disc on every point, so ends and joins are round and a lone point is a
    /// dot.
    pub fn paint_round_line(
        painter: &Painter,
        camera: &AffineCamera,
        points: &[WorldPos],
        width_in_world_units: u32,
        color: Rgba,
    ) {
        let width = camera.world_length_to_screen(width_in_world_units);
        let color = to_color32(color);
        let on_screen: Vec<Pos2> = points
            .iter()
            .map(|&point| camera.world_to_screen(point))
            .collect();
        for segment in on_screen.windows(2) {
            painter.line_segment([segment[0], segment[1]], Stroke::new(width, color));
        }
        for &point in &on_screen {
            painter.circle_filled(point, width / 2.0, color);
        }
    }

    /// Marks whatever the renderer kept for `area` as stale, after an add or an erase there. The
    /// next `paint` shows every change inside `area`.
    pub fn invalidate(&mut self, _area: Aabb) {}

    /// Paints the strokes of `board` that reach into the viewport, `painter`'s clip rectangle.
    /// Strokes whose points do not decode are skipped.
    pub fn paint(
        &mut self,
        painter: &Painter,
        camera: &AffineCamera,
        board: &impl Board,
        _index: &impl SpatialIndex,
        cache: &mut DecodeAll<impl StrokeCodec>,
    ) {
        let clip = painter.clip_rect();
        let visible_area = Aabb::new(
            camera.screen_to_world(clip.min),
            camera.screen_to_world(clip.max),
        );
        cache.set_resident(visible_area);
        for stroke in board.visible() {
            if !stroke.bbox.intersects(&visible_area) {
                continue;
            }
            if let Ok(points) = cache.get(stroke) {
                Self::paint_round_line(
                    painter,
                    camera,
                    &Vec::from(points),
                    stroke.width,
                    stroke.color,
                );
            }
        }
    }
}
