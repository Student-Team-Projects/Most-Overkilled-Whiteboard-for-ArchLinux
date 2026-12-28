//! The start menu screen: a new board, a join by code, and opening a board file.

use egui::{Button, Key, Response, RichText, TextEdit};

use crate::config::{START_MENU_FIELD_WIDTH_PX, START_MENU_TITLE_SIZE};
use crate::start_menu::StartMenu;

/// Which button the user pressed, or the field they pressed Enter in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuAction {
    /// Create a new board under the typed code.
    Create,
    /// Join the board with the typed code and address.
    Join,
    /// Pick a board file to open.
    OpenFile,
}

/// Shows `menu` centred in `ui` and returns what the user asked for this frame. Edits only the
/// typed text; choosing is left to the caller. While `picking` a file, the open button is off.
pub fn show(ui: &mut egui::Ui, menu: &mut StartMenu, picking: bool) -> Option<MenuAction> {
    let mut action = None;
    ui.vertical_centered(|ui| {
        ui.add_space(ui.available_height() / 4.0);
        ui.label(RichText::new("Most Overkilled Whiteboard").size(START_MENU_TITLE_SIZE));
        ui.add_space(ui.spacing().item_spacing.y * 4.0);

        ui.heading("New board");
        ui.label("Others join with this code; keep it or type your own.");
        let code = text_field(ui, &mut menu.new_code, "session code");
        if ui.button("Create").clicked() || entered(ui, &code) {
            action = Some(MenuAction::Create);
        }
        ui.separator();

        ui.heading("Join a board");
        let code = text_field(ui, &mut menu.join_code, "session code");
        let address = text_field(
            ui,
            &mut menu.join_address,
            "ip:port or multiaddr (optional)",
        );
        if ui.button("Join").clicked() || entered(ui, &code) || entered(ui, &address) {
            action = Some(MenuAction::Join);
        }
        ui.separator();

        ui.heading("Open a file");
        ui.label("A saved board opens as a new board with a new code.");
        if ui
            .add_enabled(!picking, Button::new("Open a file…"))
            .on_disabled_hover_text("Choose the file in the file picker")
            .clicked()
        {
            action = Some(MenuAction::OpenFile);
        }

        if let Some(error) = menu.error() {
            ui.add_space(ui.spacing().item_spacing.y * 2.0);
            ui.colored_label(ui.visuals().error_fg_color, error.to_string());
        }
    });
    action
}

fn text_field(ui: &mut egui::Ui, text: &mut String, hint: &str) -> Response {
    ui.add(
        TextEdit::singleline(text)
            .hint_text(hint)
            .desired_width(START_MENU_FIELD_WIDTH_PX),
    )
}

fn entered(ui: &egui::Ui, field: &Response) -> bool {
    field.lost_focus() && ui.input(|input| input.key_pressed(Key::Enter))
}
