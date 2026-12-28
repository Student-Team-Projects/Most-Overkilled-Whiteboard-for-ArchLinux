//! The question asked when the window closes with unsaved changes.

use egui::{Id, Modal};

use crate::saving::CloseAnswer;

/// Shows the question over the board and returns the user's answer, if they gave one this frame.
/// Escape or a click outside the question cancels.
#[must_use]
pub fn show(context: &egui::Context) -> Option<CloseAnswer> {
    let modal = Modal::new(Id::new("close question")).show(context, |ui| {
        ui.heading("Save the board before closing?");
        ui.label("It has changes, yours or from peers, that are not in a file.");
        ui.horizontal(|ui| {
            let answers = [
                (ui.button("Save…"), CloseAnswer::Save),
                (ui.button("Discard"), CloseAnswer::Discard),
                (ui.button("Cancel"), CloseAnswer::Cancel),
            ];
            answers
                .into_iter()
                .find_map(|(button, answer)| button.clicked().then_some(answer))
        })
        .inner
    });
    let dismissed = modal.should_close().then_some(CloseAnswer::Cancel);
    modal.inner.or(dismissed)
}
