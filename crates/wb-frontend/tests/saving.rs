//! Saving to a picked file, and closing the window with unsaved changes.

use std::cell::Cell;

use wb_backend::files::BoardFile;
use wb_frontend::saving::{CloseAnswer, SaveOutcome, Saving};

use crate::support::config::FACADE_CODE;
use crate::support::saving::{answered, backend_with_a_stroke, open_picker};

#[allow(clippy::expect_used)] // no scratch folder means the test cannot run
fn scratch() -> tempfile::TempDir {
    tempfile::tempdir().expect("a scratch folder")
}

#[test]
fn the_suggested_name_has_the_code_and_ends_in_wb() {
    let name = Saving::file_name(FACADE_CODE);
    assert!(name.contains(FACADE_CODE));
    assert_eq!(
        std::path::Path::new(&name).extension(),
        Some(std::ffi::OsStr::new("wb"))
    );
}

#[test]
fn a_save_writes_the_board_where_the_user_picked() {
    let folder = scratch();
    let path = folder.path().join("board.wb");
    let mut backend = backend_with_a_stroke();
    let mut saving = Saving::default();
    saving.save(|| answered(Some(path.clone())));

    match saving.finish(&mut backend) {
        Some(SaveOutcome::Saved { message, close }) => {
            assert!(message.contains(&path.display().to_string()));
            assert!(!close);
        }
        other => panic!("expected a save, got {other:?}"),
    }
    assert_eq!(BoardFile::read(&path).map(|file| file.strokes.len()), Ok(1));
    assert!(!backend.has_unsaved_changes());
    assert!(!saving.is_picking());
}

#[test]
fn a_cancelled_picker_changes_nothing() {
    let mut backend = backend_with_a_stroke();
    let mut saving = Saving::default();
    saving.save(|| answered(None));

    assert_eq!(saving.finish(&mut backend), Some(SaveOutcome::Cancelled));
    assert!(backend.has_unsaved_changes());
    assert!(!saving.is_picking());
}

#[test]
fn while_the_picker_is_open_frames_go_on_and_nothing_is_saved() {
    let mut backend = backend_with_a_stroke();
    let mut saving = Saving::default();
    let (_answer, pick) = open_picker();
    saving.save(|| pick);

    assert_eq!(saving.finish(&mut backend), None);
    assert!(saving.is_picking());
    assert!(backend.has_unsaved_changes());
}

#[test]
fn a_second_save_while_the_picker_is_open_opens_no_other_picker() {
    let mut saving = Saving::default();
    let (_answer, pick) = open_picker();
    saving.save(|| pick);
    let opened = Cell::new(false);
    saving.save(|| {
        opened.set(true);
        answered(None)
    });
    assert!(!opened.get());
}

#[test]
fn a_failed_save_says_why_and_the_changes_stay_unsaved() {
    let folder = scratch();
    let path = folder.path().join("missing folder").join("board.wb");
    let mut backend = backend_with_a_stroke();
    let mut saving = Saving::default();
    saving.save(|| answered(Some(path.clone())));

    match saving.finish(&mut backend) {
        Some(SaveOutcome::Failed(reason)) => {
            assert!(reason.contains(&path.display().to_string()));
        }
        other => panic!("expected a failure, got {other:?}"),
    }
    assert!(backend.has_unsaved_changes());
}

#[test]
fn without_unsaved_changes_the_window_closes_at_once() {
    let mut saving = Saving::default();
    assert!(saving.close_requested(false));
    assert!(!saving.asks_to_close());
}

#[test]
fn with_unsaved_changes_closing_asks_first() {
    let mut saving = Saving::default();
    assert!(!saving.close_requested(true));
    assert!(saving.asks_to_close());
}

#[test]
fn cancel_keeps_the_window_open_and_the_next_close_asks_again() {
    let mut saving = Saving::default();
    assert!(!saving.close_requested(true));
    saving.answer(CloseAnswer::Cancel, || answered(None));
    assert!(!saving.asks_to_close());
    assert!(!saving.is_picking());

    assert!(!saving.close_requested(true));
    assert!(saving.asks_to_close());
}

#[test]
fn discard_lets_the_window_close() {
    let mut saving = Saving::default();
    assert!(!saving.close_requested(true));
    saving.answer(CloseAnswer::Discard, || answered(None));
    assert!(!saving.is_picking());
    assert!(saving.close_requested(true));
}

#[test]
fn save_on_close_closes_once_saved_even_if_peers_changed_the_board_since() {
    let folder = scratch();
    let path = folder.path().join("board.wb");
    let mut backend = backend_with_a_stroke();
    let mut saving = Saving::default();
    assert!(!saving.close_requested(true));
    saving.answer(CloseAnswer::Save, || answered(Some(path.clone())));

    assert!(matches!(
        saving.finish(&mut backend),
        Some(SaveOutcome::Saved { close: true, .. })
    ));
    assert!(path.exists());
    assert!(saving.close_requested(true));
}

#[test]
fn save_on_close_cancelled_in_the_picker_keeps_the_window_open() {
    let mut backend = backend_with_a_stroke();
    let mut saving = Saving::default();
    assert!(!saving.close_requested(true));
    saving.answer(CloseAnswer::Save, || answered(None));

    assert_eq!(saving.finish(&mut backend), Some(SaveOutcome::Cancelled));
    assert!(!saving.close_requested(true));
}

#[test]
fn a_failed_save_on_close_keeps_the_window_open() {
    let folder = scratch();
    let path = folder.path().join("missing folder").join("board.wb");
    let mut backend = backend_with_a_stroke();
    let mut saving = Saving::default();
    assert!(!saving.close_requested(true));
    saving.answer(CloseAnswer::Save, || answered(Some(path)));

    assert!(matches!(
        saving.finish(&mut backend),
        Some(SaveOutcome::Failed(_))
    ));
    assert!(!saving.close_requested(true));
}

#[test]
fn closing_while_the_save_picker_is_open_waits_for_it_without_asking() {
    let mut saving = Saving::default();
    let (_answer, pick) = open_picker();
    saving.save(|| pick);
    assert!(!saving.close_requested(true));
    assert!(!saving.asks_to_close());
}

#[test]
fn save_on_close_while_a_save_picker_is_open_closes_after_that_save() {
    let folder = scratch();
    let path = folder.path().join("board.wb");
    let mut backend = backend_with_a_stroke();
    let mut saving = Saving::default();
    assert!(!saving.close_requested(true));
    let (answer, pick) = open_picker();
    saving.save(|| pick);
    saving.answer(CloseAnswer::Save, || answered(None));

    assert!(answer.send(Some(path)).is_ok());
    assert!(matches!(
        saving.finish(&mut backend),
        Some(SaveOutcome::Saved { close: true, .. })
    ));
    assert!(saving.close_requested(true));
}
