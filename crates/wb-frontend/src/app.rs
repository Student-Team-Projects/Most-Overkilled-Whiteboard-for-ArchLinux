//! The desktop window and its board screens.

use std::path::PathBuf;

use crate::config::{
    APP_ID, INITIAL_WINDOW_SIZE, PDF_FILE_NAME_PREFIX, TOOLBAR_WIDTH_PX, TOOLTIP_DELAY_SECONDS,
};
use crate::controller::PageStackController;
use crate::export_dialog::ExportDialog;
use crate::model::Model;
use crate::notices::{NoticeKind, Notices, Topic};
use crate::start_menu::StartMenu;
use crate::view;
use crate::view::action_bar::BarAction;
use crate::view::export_dialog::ExportAction;
use crate::view::start_menu::MenuAction;
use wb_backend::{Backend, session::StartChoice};

enum App {
    Menu(StartMenu),
    Board(Box<BoardScreen>),
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        match self {
            Self::Menu(menu) => {
                let action = egui::CentralPanel::default()
                    .show(ui, |ui| view::start_menu::show(ui, menu))
                    .inner;
                let choice = match action {
                    Some(MenuAction::Create) => menu.create(),
                    Some(MenuAction::Join) => menu.join(),
                    None => None,
                };
                if let Some(choice) = choice {
                    let wake = ui.ctx().clone();
                    *self = Self::Board(Box::new(BoardScreen::new(choice, wake)));
                }
            }
            Self::Board(board) => {
                if board.ui(ui, frame) {
                    *self = Self::Menu(StartMenu::new());
                }
            }
        }
    }
}

struct BoardScreen {
    model: Model,
    controller: PageStackController,
    export: Option<ExportDialog>,
    notices: Notices,
}

impl BoardScreen {
    /// Opens the backend and repaints the window whenever its network thread has an event.
    fn new(session: StartChoice, ui: egui::Context) -> Self {
        let notices = Notices::for_session(
            session.session_code().as_str(),
            matches!(session, StartChoice::Join(_)),
            ui.input(|input| input.time),
        );
        Self {
            model: Model::new(Backend::open(session, move || ui.request_repaint())),
            controller: PageStackController::default(),
            export: None,
            notices,
        }
    }

    /// Shows the board for one frame; returns whether the user asked to go back to the start menu.
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) -> bool {
        self.model.backend.poll();
        self.model.finish_waiting_stroke();
        let now = ui.input(|input| input.time);
        let mut status = self.model.backend.status();
        status.edits_paused |= self.model.is_stroke_waiting();
        self.notices.observe(status.peers, status.problem, now);
        let bar_action = egui::Panel::top("actions")
            .show(ui, |ui| view::action_bar::show(ui, &status))
            .inner;
        if bar_action == Some(BarAction::ExportPdf) {
            self.open_export_dialog();
        }
        let toolbar_commands = egui::Panel::left("toolbar")
            .resizable(false)
            .exact_size(TOOLBAR_WIDTH_PX)
            .show(ui, |ui| {
                egui::ScrollArea::vertical()
                    .show(ui, |ui| {
                        view::toolbar::Toolbar::new(&self.model.tools).show(ui)
                    })
                    .inner
            })
            .inner;
        for command in toolbar_commands {
            self.controller.apply(&mut self.model, command);
        }
        egui::CentralPanel::no_frame().show(ui, |ui| {
            let (input, canvas) = view::canvas::AllocatedCanvas::new(ui);
            self.controller.handle_canvas_input(&mut self.model, &input);
            canvas.paint(&mut self.model);
        });
        self.show_export_dialog(ui.ctx());
        if let Some(topic) = view::notices::show(ui.ctx(), self.notices.showing()) {
            self.notices.dismiss(topic);
        }
        self.model.backend.publish();
        let retry = self
            .model
            .backend
            .retry_after(self.model.is_stroke_waiting());
        for after in [retry, self.notices.still_looking_in(now)]
            .into_iter()
            .flatten()
        {
            ui.ctx().request_repaint_after(after);
        }
        bar_action == Some(BarAction::BackToMenu)
    }

    fn open_export_dialog(&mut self) {
        let file = format!(
            "{PDF_FILE_NAME_PREFIX}{}.pdf",
            self.model.backend.status().code.as_str()
        );
        let path = std::env::var_os("HOME").map_or_else(
            || PathBuf::from(&file),
            |home| PathBuf::from(home).join(&file),
        );
        self.export = Some(ExportDialog::new(path.display().to_string()));
    }

    /// Shows the export dialog if it is open; closes it after a cancel or a successful export,
    /// which also posts a notice saying where the pages went.
    fn show_export_dialog(&mut self, context: &egui::Context) {
        let Some(dialog) = &mut self.export else {
            return;
        };
        let close = match view::export_dialog::show(context, dialog) {
            Some(ExportAction::Export) => match dialog.export(self.model.backend.view()) {
                Some(exported) => {
                    self.notices.post(Topic::Export, NoticeKind::Info, exported);
                    true
                }
                None => false,
            },
            Some(ExportAction::Cancel) => true,
            None => false,
        };
        if close {
            self.export = None;
        }
    }
}

fn show_tooltips_while_pointer_moves(context: &egui::Context) {
    context.all_styles_mut(|style| {
        style.interaction.show_tooltips_only_when_still = false;
        style.interaction.tooltip_delay = TOOLTIP_DELAY_SECONDS;
    });
}

/// The error reported by the desktop window runner.
pub type RunError = eframe::Error;

/// Opens the desktop window and runs it until it closes.
///
/// # Errors
///
/// Returns the window runner's error if it cannot start or run the GUI.
pub fn run() -> Result<(), RunError> {
    eframe::run_native(
        "Most Overkilled Whiteboard",
        eframe::NativeOptions {
            viewport: egui::ViewportBuilder::default()
                .with_app_id(APP_ID)
                .with_inner_size(INITIAL_WINDOW_SIZE),
            ..Default::default()
        },
        Box::new(|creation_context| {
            show_tooltips_while_pointer_moves(&creation_context.egui_ctx);
            Ok(Box::new(App::Menu(StartMenu::new())))
        }),
    )
}
