//! The PDF export dialog over the board: a checkbox per page, the file path and the buttons.

use egui::{Button, Id, Modal, ScrollArea, TextEdit};

use crate::config::{EXPORT_DIALOG_FIELD_WIDTH_PX, EXPORT_DIALOG_LIST_HEIGHT_PX};
use crate::export_dialog::ExportDialog;

/// What the user asked of the dialog this frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExportAction {
    /// Write the checked pages to the typed path.
    Export,
    /// Close the dialog without writing; also Escape or a click beside the dialog.
    Cancel,
}

/// Shows `dialog` as a modal window over everything else and returns what the user asked for.
/// Edits only the checkboxes and the path; exporting is left to the caller.
pub fn show(context: &egui::Context, dialog: &mut ExportDialog) -> Option<ExportAction> {
    let modal = Modal::new(Id::new("export_pdf")).show(context, |ui| {
        ui.heading("Export to PDF");
        ui.label("Pages with something drawn start checked.");
        ScrollArea::vertical()
            .max_height(EXPORT_DIALOG_LIST_HEIGHT_PX)
            .show(ui, |ui| {
                for (number, checked) in (1..).zip(dialog.checked.iter_mut()) {
                    ui.checkbox(checked, format!("Page {number}"));
                }
            });
        ui.horizontal(|ui| {
            ui.label("File:");
            ui.add(
                TextEdit::singleline(&mut dialog.path).desired_width(EXPORT_DIALOG_FIELD_WIDTH_PX),
            );
        });
        if let Some(problem) = dialog.problem() {
            ui.colored_label(ui.visuals().error_fg_color, problem);
        }
        ui.horizontal(|ui| {
            let any_checked = dialog.checked.contains(&true);
            if ui.add_enabled(any_checked, Button::new("Export")).clicked() {
                Some(ExportAction::Export)
            } else if ui.button("Cancel").clicked() {
                Some(ExportAction::Cancel)
            } else {
                None
            }
        })
        .inner
    });
    modal
        .inner
        .or_else(|| modal.should_close().then_some(ExportAction::Cancel))
}
