//! The PDF export dialog over the board: the pages to export, the file path and the buttons.

use egui::{Grid, Id, Modal, TextEdit};

use crate::config::{EXPORT_DIALOG_FIELD_WIDTH_PX, EXPORT_DIALOG_WIDTH_PX};
use crate::export_dialog::ExportDialog;

/// What the user asked of the dialog this frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExportAction {
    /// Write the listed pages to the typed path; the same button confirms replacing a file there.
    Export,
    /// Close the dialog without writing; also Escape or a click beside the dialog.
    Cancel,
}

/// Shows `dialog` as a modal window over everything else and returns what the user asked for.
/// Edits only the page list and the path; exporting is left to the caller.
pub fn show(context: &egui::Context, dialog: &mut ExportDialog) -> Option<ExportAction> {
    let modal = Modal::new(Id::new("export_pdf")).show(context, |ui| {
        ui.set_width(EXPORT_DIALOG_WIDTH_PX);
        ui.heading("Export to PDF");
        ui.label("Pages: numbers and ranges a-b, separated by commas. Blank exports every page.");
        Grid::new("export_pdf_fields")
            .num_columns(2)
            .show(ui, |ui| {
                ui.label("Pages:");
                ui.add(
                    TextEdit::singleline(&mut dialog.pages)
                        .hint_text("all; or e.g. 1, 3-5")
                        .desired_width(EXPORT_DIALOG_FIELD_WIDTH_PX),
                );
                ui.end_row();
                ui.label("File:");
                ui.add(
                    TextEdit::singleline(&mut dialog.path)
                        .desired_width(EXPORT_DIALOG_FIELD_WIDTH_PX),
                );
                ui.end_row();
            });
        if let Some(problem) = dialog.problem() {
            ui.colored_label(ui.visuals().error_fg_color, problem);
        }
        if let Some(question) = dialog.replace_question() {
            ui.colored_label(ui.visuals().warn_fg_color, question);
        }
        let export = if dialog.asks_to_replace() {
            "Replace"
        } else {
            "Export"
        };
        ui.horizontal(|ui| {
            if ui.button(export).clicked() {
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
