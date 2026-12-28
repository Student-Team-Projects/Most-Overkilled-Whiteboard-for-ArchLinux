//! The system file picker, open in a thread of its own so the window keeps drawing and syncing.

use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::thread;

use crate::config::{BOARD_FILE_EXTENSION, BOARD_FILE_FILTER_NAME};

/// A file picker the user has not closed yet.
#[derive(Debug)]
pub struct PendingPick(Receiver<Option<PathBuf>>);

impl PendingPick {
    /// Asks where to save a board file, suggesting `file_name`. The picker asks the user before
    /// replacing an existing file, so a chosen path may be written over. Repaints `window` once
    /// the user is done.
    #[must_use]
    pub fn save_board(file_name: String, window: egui::Context) -> Self {
        Self::spawn(window, move || {
            board_files().set_file_name(file_name).save_file()
        })
    }

    /// Asks which board file to open. Repaints `window` once the user is done.
    #[must_use]
    pub fn open_board(window: egui::Context) -> Self {
        Self::spawn(window, || board_files().pick_file())
    }

    /// A pick answered through `answer`: a path, or `None` when the user cancels. A sender
    /// dropped without an answer counts as a cancel.
    #[must_use]
    pub fn new(answer: Receiver<Option<PathBuf>>) -> Self {
        Self(answer)
    }

    /// `None` while the picker is open; then `Some` of the chosen path, or `Some(None)` when the
    /// user cancelled. Never blocks.
    #[must_use]
    pub fn try_take(&self) -> Option<Option<PathBuf>> {
        match self.0.try_recv() {
            Ok(path) => Some(path),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some(None),
        }
    }

    /// Runs `pick` in a new thread. If no thread can be started, the pick reads as cancelled.
    fn spawn(
        window: egui::Context,
        pick: impl FnOnce() -> Option<PathBuf> + Send + 'static,
    ) -> Self {
        let (answer, receiver) = mpsc::channel();
        let picker = thread::Builder::new().name("file picker".to_owned());
        let _detached = picker.spawn(move || {
            if answer.send(pick()).is_ok() {
                window.request_repaint();
            }
        });
        Self(receiver)
    }
}

fn board_files() -> rfd::FileDialog {
    rfd::FileDialog::new().add_filter(BOARD_FILE_FILTER_NAME, &[BOARD_FILE_EXTENSION])
}
