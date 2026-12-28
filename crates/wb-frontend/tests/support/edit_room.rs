//! Frame admission fixtures for UI-owned waiting input.

use std::time::Instant;
use wb_backend::EditOutcome;
use wb_backend::config::NET_OUTBOX_LIMIT;
use wb_core::WorldPos;
use wb_frontend::model::Model;

use super::config::{FACADE_POLL, FACADE_WAIT, LONG_STROKE_POINTS, LONG_STROKE_STEP};

/// Consumes the construction-time budget without polling the backend.
pub fn fill_frame(model: &mut Model) {
    for _ in 0..NET_OUTBOX_LIMIT {
        assert_eq!(model.backend.add_page(), EditOutcome::Done);
    }
    assert!(model.backend.status().edits_paused);
}

/// Finishes a stroke that needs multiple pieces.
pub fn draw_long_stroke(model: &mut Model) {
    for i in 0..LONG_STROKE_POINTS {
        model.extend_stroke_in_progress(WorldPos::new(i * LONG_STROKE_STEP, 0));
    }
    model.finish_stroke_in_progress();
}

/// Publishes the full frame and retries UI input after each poll until it lands.
pub fn finish_when_room(model: &mut Model) {
    model.backend.publish();
    let deadline = Instant::now() + FACADE_WAIT;
    while model.is_stroke_waiting() {
        model.backend.poll();
        model.finish_waiting_stroke();
        assert!(Instant::now() < deadline, "waiting input never landed");
        std::thread::sleep(FACADE_POLL);
    }
}

/// Publishes and polls until at least one operation fits a new frame.
pub fn drain_frame(model: &mut Model) {
    model.backend.publish();
    let deadline = Instant::now() + FACADE_WAIT;
    while model.backend.status().edits_paused {
        model.backend.poll();
        assert!(Instant::now() < deadline, "outbox never made room");
        std::thread::sleep(FACADE_POLL);
    }
}
