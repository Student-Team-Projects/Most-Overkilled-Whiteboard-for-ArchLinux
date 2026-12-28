//! Saving the board to a file the user picks, also when they close the window with unsaved
//! changes.

use wb_backend::Backend;

use crate::config::{BOARD_FILE_EXTENSION, FILE_NAME_PREFIX};
use crate::file_picker::PendingPick;

/// How the user answered the question asked when closing the window with unsaved changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CloseAnswer {
    /// Pick a file, save, then close.
    Save,
    /// Close without saving.
    Discard,
    /// Keep the window open.
    Cancel,
}

/// What became of a save once its picker closed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SaveOutcome {
    /// The user closed the picker without choosing a file; nothing changed.
    Cancelled,
    /// The board was written. `close` when the save was the answer to closing the window, which
    /// may now close.
    Saved {
        /// Where the board went, for the user.
        message: String,
        /// Whether the window should close now.
        close: bool,
    },
    /// The file could not be written; the board stays open. Holds the reason, for the user.
    Failed(String),
}

/// The open save picker, and whether the window waits for an answer or may close.
#[derive(Debug, Default)]
pub struct Saving {
    pick: Option<PendingPick>,
    close_after_save: bool,
    asking_to_close: bool,
    may_close: bool,
}

impl Saving {
    /// The file name a save suggests for the board with `code`: a fixed prefix, the code and the
    /// board file extension `.wb`.
    #[must_use]
    pub fn file_name(code: &str) -> String {
        format!("{FILE_NAME_PREFIX}{code}.{BOARD_FILE_EXTENSION}")
    }

    /// Whether a save picker is open; no other save starts until it closes.
    #[must_use]
    pub fn is_picking(&self) -> bool {
        self.pick.is_some()
    }

    /// Opens a picker with `pick` and saves to the file the user chooses there. Ignored while a
    /// picker is open: `pick` is not called.
    pub fn save(&mut self, pick: impl FnOnce() -> PendingPick) {
        self.start(pick, false);
    }

    /// Answers the close question with `answer`: [`Save`](CloseAnswer::Save) saves to the file
    /// `pick` gives and closes after the save succeeds, [`Discard`](CloseAnswer::Discard) lets
    /// the window close now, [`Cancel`](CloseAnswer::Cancel) keeps it open. `pick` is called only
    /// for a save, and not while a picker is open: that picker's save then closes the window.
    pub fn answer(&mut self, answer: CloseAnswer, pick: impl FnOnce() -> PendingPick) {
        self.asking_to_close = false;
        match answer {
            CloseAnswer::Save => self.start(pick, true),
            CloseAnswer::Discard => self.may_close = true,
            CloseAnswer::Cancel => {}
        }
    }

    /// Called when the user closes the window; returns whether it may close now. It may without
    /// `unsaved` changes, or once the user discarded them or saved them on close. With unsaved
    /// changes it stays open, and asks what to do unless a save picker is already open.
    pub fn close_requested(&mut self, unsaved: bool) -> bool {
        if self.may_close || !unsaved {
            return true;
        }
        self.asking_to_close = !self.is_picking();
        false
    }

    /// Whether the window waits for the answer to the close question.
    #[must_use]
    pub fn asks_to_close(&self) -> bool {
        self.asking_to_close
    }

    /// Once the open picker has closed, saves `backend`'s board where the user chose and says
    /// how it went; `None` while the picker is open or when there is none. Blocks until the file
    /// is written.
    pub fn finish(&mut self, backend: &mut Backend) -> Option<SaveOutcome> {
        let chosen = self.pick.as_ref()?.try_take()?;
        self.pick = None;
        let Some(path) = chosen else {
            return Some(SaveOutcome::Cancelled);
        };
        Some(match backend.save(&path) {
            Ok(()) => {
                self.may_close |= self.close_after_save;
                SaveOutcome::Saved {
                    message: format!("Saved to {}", path.display()),
                    close: self.close_after_save,
                }
            }
            Err(error) => {
                SaveOutcome::Failed(format!("Cannot save to {}: {error}", path.display()))
            }
        })
    }

    fn start(&mut self, pick: impl FnOnce() -> PendingPick, close_after_save: bool) {
        if self.pick.is_none() {
            self.pick = Some(pick());
            self.close_after_save = close_after_save;
        } else {
            self.close_after_save |= close_after_save;
        }
    }
}
