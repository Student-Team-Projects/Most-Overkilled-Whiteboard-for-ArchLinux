//! The UI keeps waiting strokes, clears rejected ones, and never queues a refused page.

use wb_backend::Backend;
use wb_backend::session::StartChoice;
use wb_backend::session::net_thread::Dht;
use wb_core::{Board, WorldPos};
use wb_frontend::controller::{Command, PageStackController};
use wb_frontend::model::Model;

use crate::support::config::{FACADE_CODE, FACADE_LISTEN};
use crate::support::edit_room::{drain_frame, draw_long_stroke, fill_frame, finish_when_room};

#[test]
fn with_no_room_a_finished_stroke_waits_and_lands_once_room_frees() {
    let mut model = Model::new(Backend::open_with(
        StartChoice::new_board(FACADE_CODE).unwrap(),
        FACADE_LISTEN,
        Dht::default(),
        || {},
    ));
    fill_frame(&mut model);
    draw_long_stroke(&mut model);
    assert!(model.is_stroke_waiting());
    assert_eq!(model.backend.board().visible().count(), 0);
    let waiting = model.stroke_in_progress().len();
    model.extend_stroke_in_progress(WorldPos::new(-5, -5));
    assert_eq!(
        model.stroke_in_progress().len(),
        waiting,
        "a waiting stroke grew"
    );
    finish_when_room(&mut model);
    assert!(!model.is_stroke_waiting());
    assert!(model.stroke_in_progress().is_empty());
    let pieces = model.backend.board().visible().count();
    assert!(pieces > 1);
    model.finish_waiting_stroke();
    model.backend.poll();
    model.finish_waiting_stroke();
    assert_eq!(
        model.backend.board().visible().count(),
        pieces,
        "waiting stroke landed more than once"
    );
}

#[test]
fn with_no_room_adding_a_page_does_nothing() {
    let mut model = Model::new(Backend::open_with(
        StartChoice::new_board(FACADE_CODE).unwrap(),
        FACADE_LISTEN,
        Dht::default(),
        || {},
    ));
    fill_frame(&mut model);
    let pages = model.backend.board().page_count();
    PageStackController::default().apply(&mut model, Command::AddPage);
    assert_eq!(model.backend.board().page_count(), pages);
    drain_frame(&mut model);
    assert_eq!(model.backend.board().page_count(), pages);
}

#[test]
fn a_dropped_stroke_is_cleared() {
    let mut model = Model::new(Backend::open_with(
        StartChoice::new_board(FACADE_CODE).unwrap(),
        FACADE_LISTEN,
        Dht::default(),
        || {},
    ));
    fill_frame(&mut model);
    model.extend_stroke_in_progress(WorldPos::new(0, 0));
    model.extend_stroke_in_progress(WorldPos::new(i64::MAX, 0));
    model.finish_stroke_in_progress();
    assert!(model.stroke_in_progress().is_empty());
    assert!(!model.is_stroke_waiting());
    assert_eq!(model.backend.board().visible().count(), 0);
}
