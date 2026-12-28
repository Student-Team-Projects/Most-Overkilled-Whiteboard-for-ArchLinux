//! Saving fixtures: a board with unsaved changes and file pickers answered by the test.

use std::path::PathBuf;
use std::sync::mpsc::{self, Sender};

use wb_backend::{Backend, EditOutcome};
use wb_core::WorldPos;
use wb_frontend::file_picker::PendingPick;

use super::config::{RED, WIDTH};
use super::export_dialog::backend_with_pages;

/// A backend with no network and one stroke: it has unsaved changes.
pub fn backend_with_a_stroke() -> Backend {
    let mut backend = backend_with_pages(1);
    let outcome = backend.add_stroke(&[WorldPos::new(0, 0), WorldPos::new(10, 10)], RED, WIDTH);
    assert_eq!(outcome, EditOutcome::Done);
    backend
}

/// A picker the user already closed: on `path`, or cancelled with `None`.
pub fn answered(path: Option<PathBuf>) -> PendingPick {
    let (answer, pick) = open_picker();
    assert!(answer.send(path).is_ok());
    pick
}

/// A picker still open; it closes when the test sends on the sender.
pub fn open_picker() -> (Sender<Option<PathBuf>>, PendingPick) {
    let (answer, receiver) = mpsc::channel();
    (answer, PendingPick::new(receiver))
}
