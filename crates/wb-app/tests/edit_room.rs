//! Edits wait while the network outbox has no room for their ops (ADR 0033).

use wb_app::controller::{Command, Controller, PageStackController};
use wb_app::local_board::LocalBoard;
use wb_app::model::Model;
use wb_core::{Board, WorldPos};

use crate::support::config::{AUTHOR, LONG_STROKE_POINTS, LONG_STROKE_STEP};

fn draw_long_stroke(model: &mut Model) {
    for i in 0..LONG_STROKE_POINTS {
        model.extend_stroke_in_progress(WorldPos::new(i * LONG_STROKE_STEP, 0));
    }
    model.finish_stroke_in_progress();
}

#[test]
fn with_no_room_a_finished_stroke_waits_and_lands_once_room_frees() {
    let mut model = Model::new(AUTHOR);
    model.edit_room = 0;
    draw_long_stroke(&mut model);
    assert!(model.is_stroke_waiting());
    assert_eq!(model.board.board().visible().count(), 0);
    let waiting = model.stroke_in_progress().len();
    model.extend_stroke_in_progress(WorldPos::new(-5, -5));
    assert_eq!(
        model.stroke_in_progress().len(),
        waiting,
        "a waiting stroke grew"
    );

    model.edit_room = usize::MAX;
    model.finish_waiting_stroke();
    assert!(!model.is_stroke_waiting());
    assert!(model.stroke_in_progress().is_empty());
    assert!(model.board.board().visible().count() > 1);
}

#[test]
fn every_edit_uses_up_room_for_its_ops() {
    let mut model = Model::new(AUTHOR);
    model.edit_room = usize::MAX;
    draw_long_stroke(&mut model);
    let pieces = model.board.take_local_ops().len();
    model.edit_room = pieces + 1;
    draw_long_stroke(&mut model);
    assert_eq!(model.edit_room, 1);
    PageStackController::default().apply(&mut model, Command::AddPage);
    assert_eq!(model.edit_room, 0);
}

#[test]
fn with_no_room_adding_a_page_does_nothing() {
    let mut model = Model::new(AUTHOR);
    model.edit_room = 0;
    let pages = model.board.board().page_count();
    PageStackController::default().apply(&mut model, Command::AddPage);
    assert_eq!(model.board.board().page_count(), pages);
    assert!(model.board.take_local_ops().is_empty());
}
