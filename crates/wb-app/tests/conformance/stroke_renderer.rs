//! Direct tests of the guarantees in `docs/contracts/stroke-renderer.md`.

use egui::Color32;
use wb_app::stroke_renderer::Naive;
use wb_core::WorldPos;

use crate::support::config::{BLUE, FAR_OFF_SCREEN, RED};
use crate::support::stroke_renderer::Scene;

#[test]
fn paints_only_strokes_in_view_bottom_first() {
    let mut renderer = Naive;
    let mut scene = Scene::new();
    scene
        .add(&[WorldPos::new(0, 0), WorldPos::new(160, 0)], RED)
        .unwrap();
    scene.add(&[FAR_OFF_SCREEN], RED).unwrap();
    scene.add(&[WorldPos::new(0, 160)], BLUE).unwrap();
    assert_eq!(
        scene.painted_dots(&mut renderer),
        [Color32::from(RED), Color32::from(RED), Color32::from(BLUE)]
    );
}

#[test]
fn invalidate_then_paint_shows_add_and_erase() {
    let mut renderer = Naive;
    let mut scene = Scene::new();
    assert!(scene.painted_dots(&mut renderer).is_empty());
    let (id, bbox) = scene.add(&[WorldPos::new(0, 0)], BLUE).unwrap();
    renderer.invalidate(bbox);
    assert_eq!(scene.painted_dots(&mut renderer), [Color32::from(BLUE)]);
    scene.erase(id);
    renderer.invalidate(bbox);
    assert!(scene.painted_dots(&mut renderer).is_empty());
}
