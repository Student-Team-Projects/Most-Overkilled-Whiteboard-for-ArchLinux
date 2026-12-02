//! The top bar: back to the start menu, file actions and the board's session code.

use egui::RichText;
use wb_net::rendezvous::SessionCode;

use crate::config::ACTION_ICON_SIZE;

/// Shows the back-to-menu button; the save, open and PDF buttons, which do nothing yet (each
/// tooltip names the task that wires it up); and on the right the session code with a button that
/// copies it. Returns whether the user asked to go back to the start menu.
pub fn show(ui: &mut egui::Ui, session_code: &SessionCode) -> bool {
    let icons_and_descriptions = [
        ("💾", "Save the board to a file (T43 #87)"),
        ("📂", "Open a board file (T43 #87)"),
        ("📄", "Export pages to PDF (T32 #69)"),
    ];
    ui.horizontal(|ui| {
        let home = RichText::new("🏠").size(ACTION_ICON_SIZE);
        let back_to_menu = ui
            .button(home)
            .on_hover_text("Back to the start menu; this board is closed and its strokes are lost")
            .clicked();
        ui.separator();
        for (icon, description) in icons_and_descriptions {
            let icon = RichText::new(icon).size(ACTION_ICON_SIZE);
            ui.button(icon).on_hover_text(description);
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let copy = RichText::new("📋").size(ACTION_ICON_SIZE);
            if ui.button(copy).on_hover_text("Copy the session code").clicked() {
                ui.ctx().copy_text(session_code.as_str().to_owned());
            }
            ui.monospace(session_code.as_str());
            ui.label("Session code:").on_hover_text(
                "Others join this board with this code. Not connected to the network yet (T52 #134).",
            );
        });
        back_to_menu
    })
    .inner
}
