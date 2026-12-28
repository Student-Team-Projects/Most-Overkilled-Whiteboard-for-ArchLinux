//! The desktop window and its board screens.

use std::path::PathBuf;

use egui::ViewportCommand;

use crate::config::{
    APP_ID, FILE_NAME_PREFIX, INITIAL_WINDOW_SIZE, SAVE_SHORTCUT, TOOLBAR_WIDTH_PX,
    TOOLTIP_DELAY_SECONDS,
};
use crate::controller::PageStackController;
use crate::export_dialog::ExportDialog;
use crate::file_picker::PendingPick;
use crate::model::Model;
use crate::notices::{NoticeKind, Notices};
use crate::saving::{CloseAnswer, SaveOutcome, Saving};
use crate::start_menu::StartMenu;
use crate::view;
use crate::view::action_bar::BarAction;
use crate::view::export_dialog::ExportAction;
use crate::view::start_menu::MenuAction;
use wb_backend::{Backend, session::StartChoice};

enum App {
    Menu(MenuScreen),
    Board(Box<BoardScreen>),
}

impl App {
    /// The start menu, or the board from the file at `open` if it opens; a file that does not
    /// open leaves the start menu showing why.
    fn start(open: Option<PathBuf>, window: &egui::Context) -> Self {
        let mut menu = StartMenu::new();
        match open.and_then(|path| menu.open_file(&path)) {
            Some(choice) => Self::Board(Box::new(BoardScreen::new(choice, window.clone()))),
            None => Self::Menu(MenuScreen { menu, pick: None }),
        }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        match self {
            Self::Menu(menu) => {
                if let Some(choice) = menu.ui(ui) {
                    let wake = ui.ctx().clone();
                    *self = Self::Board(Box::new(BoardScreen::new(choice, wake)));
                }
            }
            Self::Board(board) => {
                if board.ui(ui, frame) {
                    *self = Self::Menu(MenuScreen {
                        menu: StartMenu::new(),
                        pick: None,
                    });
                }
            }
        }
    }
}

struct MenuScreen {
    menu: StartMenu,
    pick: Option<PendingPick>,
}

impl MenuScreen {
    /// Shows the start menu for one frame; returns how the user chose to start, if they did.
    fn ui(&mut self, ui: &mut egui::Ui) -> Option<StartChoice> {
        let action = egui::CentralPanel::default()
            .show(ui, |ui| {
                view::start_menu::show(ui, &mut self.menu, self.pick.is_some())
            })
            .inner;
        let picked = self.pick.as_ref().and_then(PendingPick::try_take);
        if picked.is_some() {
            self.pick = None;
        }
        if let Some(path) = picked.flatten() {
            return self.menu.open_file(&path);
        }
        match action {
            Some(MenuAction::Create) => self.menu.create(),
            Some(MenuAction::Join) => self.menu.join(),
            Some(MenuAction::OpenFile) => {
                self.pick
                    .get_or_insert_with(|| PendingPick::open_board(ui.ctx().clone()));
                None
            }
            None => None,
        }
    }
}

struct BoardScreen {
    model: Model,
    controller: PageStackController,
    export: Option<ExportDialog>,
    notices: Notices,
    saving: Saving,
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
            saving: Saving::default(),
        }
    }

    /// Shows the board for one frame; returns whether the user asked to go back to the start menu
    /// while no save picker is open.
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
        let save_pressed = ui.input_mut(|input| input.consume_shortcut(&SAVE_SHORTCUT));
        if save_pressed || bar_action == Some(BarAction::Save) {
            self.saving.save(self.save_picker(ui.ctx()));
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
        self.show_export_dialog(ui.ctx(), now);
        self.handle_close(ui.ctx(), now);
        view::notices::show(ui.ctx(), self.notices.showing(now));
        self.model.backend.publish();
        let retry = self
            .model
            .backend
            .retry_after(self.model.is_stroke_waiting());
        for after in [retry, self.notices.next_change_in(now)]
            .into_iter()
            .flatten()
        {
            ui.ctx().request_repaint_after(after);
        }
        bar_action == Some(BarAction::BackToMenu) && !self.saving.is_picking()
    }

    /// Keeps the window open while it has unsaved changes and asks what to do with them; saves
    /// when the save picker closes and closes the window when that save was the answer.
    fn handle_close(&mut self, context: &egui::Context, now: f64) {
        let unsaved = self.model.backend.has_unsaved_changes();
        if context.input(|input| input.viewport().close_requested())
            && !self.saving.close_requested(unsaved)
        {
            context.send_viewport_cmd(ViewportCommand::CancelClose);
        }
        if self.saving.asks_to_close()
            && let Some(answer) = view::close_question::show(context)
        {
            if answer == CloseAnswer::Discard {
                context.send_viewport_cmd(ViewportCommand::Close);
            }
            self.saving.answer(answer, self.save_picker(context));
        }
        match self.saving.finish(&mut self.model.backend) {
            Some(SaveOutcome::Saved { message, close }) => {
                self.notices.post(NoticeKind::Info, message, now);
                if close {
                    context.send_viewport_cmd(ViewportCommand::Close);
                }
            }
            Some(SaveOutcome::Failed(reason)) => self.notices.post(NoticeKind::Error, reason, now),
            Some(SaveOutcome::Cancelled) | None => {}
        }
    }

    /// Opens, when called, a save picker suggesting a file named after this board's code.
    fn save_picker(&self, context: &egui::Context) -> impl FnOnce() -> PendingPick + use<> {
        let file_name = Saving::file_name(self.model.backend.status().code.as_str());
        let context = context.clone();
        move || PendingPick::save_board(file_name, context)
    }

    fn open_export_dialog(&mut self) {
        let file = format!(
            "{FILE_NAME_PREFIX}{}.pdf",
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
    fn show_export_dialog(&mut self, context: &egui::Context, now: f64) {
        let Some(dialog) = &mut self.export else {
            return;
        };
        let close = match view::export_dialog::show(context, dialog) {
            Some(ExportAction::Export) => match dialog.export(self.model.backend.view()) {
                Some(exported) => {
                    self.notices.post(NoticeKind::Info, exported, now);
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

/// Opens the desktop window and runs it until it closes. With `open`, starts on a new board with
/// the picture in that board file, or in the start menu saying why the file does not open.
///
/// # Errors
///
/// Returns the window runner's error if it cannot start or run the GUI.
pub fn run(open: Option<PathBuf>) -> Result<(), RunError> {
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
            Ok(Box::new(App::start(open, &creation_context.egui_ctx)))
        }),
    )
}
