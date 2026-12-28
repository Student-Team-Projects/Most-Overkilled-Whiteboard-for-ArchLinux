//! The top bar: back to the start menu, file actions and how others join this board.

use egui::RichText;
use wb_backend::SessionStatus;

use crate::config::ACTION_ICON_SIZE;

/// A top bar button the user pressed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BarAction {
    /// Close this board and go back to the start menu.
    BackToMenu,
    /// Open the PDF export dialog.
    ExportPdf,
}

/// Shows the back-to-menu button; the save and open buttons, which do nothing yet (each tooltip
/// names the task that wires it up); the PDF export button; and on the right the session code and
/// address, each with a copy button, the peer count and the last network problem. Returns the
/// button the user pressed, if any.
pub fn show(ui: &mut egui::Ui, status: &SessionStatus) -> Option<BarAction> {
    let icons_and_descriptions = [
        ("💾", "Save the board to a file (T43 #87)"),
        ("📂", "Open a board file (T43 #87)"),
    ];
    ui.horizontal(|ui| {
        let mut action = None;
        let home = RichText::new("🏠").size(ACTION_ICON_SIZE);
        if ui
            .button(home)
            .on_hover_text("Back to the start menu; this board is closed and its strokes are lost")
            .clicked()
        {
            action = Some(BarAction::BackToMenu);
        }
        ui.separator();
        for (icon, description) in icons_and_descriptions {
            let icon = RichText::new(icon).size(ACTION_ICON_SIZE);
            ui.button(icon).on_hover_text(description);
        }
        let pdf = RichText::new("📄").size(ACTION_ICON_SIZE);
        if ui
            .button(pdf)
            .on_hover_text("Export pages to PDF")
            .clicked()
        {
            action = Some(BarAction::ExportPdf);
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if let Some(address) = status.address {
                copyable(ui, "Address:", &address.to_string(), "Copy the address");
            }
            copyable(ui, "Code:", status.code.as_str(), "Copy the session code");
            ui.label(format!("Peers: {}", status.peers));
            if status.edits_paused {
                ui.colored_label(ui.visuals().warn_fg_color, "Sending… new edits wait");
            }
            if let Some(problem) = status.problem {
                ui.colored_label(ui.visuals().error_fg_color, problem);
            }
        });
        action
    })
    .inner
}

/// In a right-to-left layout: `label`, `text`, then a button that copies `text`.
fn copyable(ui: &mut egui::Ui, label: &str, text: &str, tooltip: &str) {
    let copy = RichText::new("📋").size(ACTION_ICON_SIZE);
    if ui.button(copy).on_hover_text(tooltip).clicked() {
        ui.ctx().copy_text(text.to_owned());
    }
    ui.monospace(text);
    ui.label(label);
    ui.separator();
}
