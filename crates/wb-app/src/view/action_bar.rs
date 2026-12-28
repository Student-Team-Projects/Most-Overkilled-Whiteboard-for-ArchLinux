//! The top bar: back to the start menu, file actions and how others join this board.

use std::net::SocketAddr;

use egui::RichText;
use wb_backend::session::SessionCode;

use crate::config::ACTION_ICON_SIZE;

/// What the top bar shows about the network session.
pub struct SessionStatus<'a> {
    /// The board's session code.
    pub code: &'a SessionCode,
    /// The address others type next to the code to join; `None` until the network thread listens.
    pub address: Option<SocketAddr>,
    /// How many peers are connected.
    pub peers: usize,
    /// The last network problem, if any.
    pub problem: Option<&'a str>,
    /// Whether new edits wait for the network to take what is queued (ADR 0033).
    pub edits_paused: bool,
}

/// Shows the back-to-menu button; the save, open and PDF buttons, which do nothing yet (each
/// tooltip names the task that wires it up); and on the right the session code and address, each
/// with a copy button, the peer count and the last network problem. Returns whether the user asked
/// to go back to the start menu.
pub fn show(ui: &mut egui::Ui, status: &SessionStatus) -> bool {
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
            if let Some(address) = status.address {
                copyable(ui, "Address:", &address.to_string(), "Copy the address");
            }
            copyable(ui, "Code:", status.code.as_str(), "Copy the session code");
            ui.label(format!("Peers: {}", status.peers));
            if status.edits_paused {
                ui.label("Sending… new edits wait");
            }
            if let Some(problem) = status.problem {
                ui.colored_label(ui.visuals().error_fg_color, problem);
            }
        });
        back_to_menu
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
