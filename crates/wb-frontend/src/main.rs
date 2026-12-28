//! The whiteboard desktop application.

//!
//! `--logs` prints logs to stderr, filtered by `RUST_LOG` (default: `DEFAULT_LOG_FILTER`).

use tracing_subscriber::EnvFilter;
use wb_backend::{Backend, session::StartChoice};
use wb_frontend::config::{
    DEFAULT_LOG_FILTER, INITIAL_WINDOW_SIZE, TOOLBAR_WIDTH_PX, TOOLTIP_DELAY_SECONDS,
};
use wb_frontend::controller::PageStackController;
use wb_frontend::model::Model;
use wb_frontend::start_menu::StartMenu;
use wb_frontend::view;
use wb_frontend::view::start_menu::MenuAction;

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
}

impl BoardScreen {
    /// Opens the backend and repaints the window whenever its network thread has an event.
    fn new(session: StartChoice, ui: egui::Context) -> Self {
        Self {
            model: Model::new(Backend::open(session, move || ui.request_repaint())),
            controller: PageStackController::default(),
        }
    }

    /// Shows the board for one frame; returns whether the user asked to go back to the start menu.
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) -> bool {
        self.model.backend.poll();
        self.model.finish_waiting_stroke();
        let mut status = self.model.backend.status();
        status.edits_paused |= self.model.is_stroke_waiting();
        let back_to_menu = egui::Panel::top("actions")
            .show(ui, |ui| view::action_bar::show(ui, &status))
            .inner;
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
        self.model.backend.publish();
        if let Some(after) = self
            .model
            .backend
            .retry_after(self.model.is_stroke_waiting())
        {
            ui.ctx().request_repaint_after(after);
        }
        back_to_menu
    }
}

fn show_tooltips_while_pointer_moves(context: &egui::Context) {
    context.all_styles_mut(|style| {
        style.interaction.show_tooltips_only_when_still = false;
        style.interaction.tooltip_delay = TOOLTIP_DELAY_SECONDS;
    });
}

/// With `--logs` among the arguments, prints the logs of every crate, libp2p's too, to stderr.
fn print_logs_if_asked() {
    if !std::env::args()
        .skip(1)
        .any(|argument| argument == "--logs")
    {
        return;
    }
    let filter =
        EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new(DEFAULT_LOG_FILTER));
    if let Err(error) = tracing_subscriber::fmt().with_env_filter(filter).try_init() {
        eprintln!("logs not available: {error}");
    }
}

fn main() -> eframe::Result {
    print_logs_if_asked();
    eframe::run_native(
        "Most Overkilled Whiteboard",
        eframe::NativeOptions {
            viewport: egui::ViewportBuilder::default().with_inner_size(INITIAL_WINDOW_SIZE),
            ..Default::default()
        },
        Box::new(|creation_context| {
            show_tooltips_while_pointer_moves(&creation_context.egui_ctx);
            Ok(Box::new(App::Menu(StartMenu::new())))
        }),
    )
}
