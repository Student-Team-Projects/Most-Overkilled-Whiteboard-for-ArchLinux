//! The whiteboard desktop application.

//!
//! `--logs` prints logs to stderr, filtered by `RUST_LOG` (default: `DEFAULT_LOG_FILTER`).

use std::hash::{BuildHasher, RandomState};
use std::net::SocketAddr;

use tracing_subscriber::EnvFilter;
use wb_app::bootstrap::NetConfig;
use wb_app::config::{
    DEFAULT_LOG_FILTER, INITIAL_WINDOW_SIZE, NET_LISTEN_ADDRESS, NET_TICK_INTERVAL,
    TOOLBAR_WIDTH_PX, TOOLTIP_DELAY_SECONDS,
};
use wb_app::controller::{Controller, PageStackController};
use wb_app::local_board::LocalBoard;
use wb_app::model::Model;
use wb_app::net_thread::{Dht, NetCommand, NetEvent, NetThread};
use wb_app::start_menu::{StartChoice, StartMenu};
use wb_app::view;
use wb_app::view::action_bar::SessionStatus;
use wb_app::view::start_menu::MenuAction;
use wb_core::PeerId;
use wb_net::join::JoinCommand;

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
    session: StartChoice,
    net: Option<NetThread>,
    address: Option<SocketAddr>,
    peers: usize,
    problem: Option<String>,
}

impl BoardScreen {
    /// Opens the board and starts its network thread, which repaints `ui` on every event. A
    /// join starts right away.
    fn new(session: StartChoice, ui: egui::Context) -> Self {
        let board = session.session_code().board_id();
        let dht = Dht {
            bootstrap: NetConfig::load().bootstrap,
            advertise: wb_net::lan::local_ip(),
        };
        let started = NetThread::start_for_board(board, NET_LISTEN_ADDRESS, dht, move || {
            ui.request_repaint();
        });
        let me = started
            .as_ref()
            .map_or_else(|_| random_peer_id(), NetThread::local_peer_id);
        let join = match &session {
            StartChoice::Join(join) => Ok(join.clone()),
            StartChoice::NewBoard(code) => JoinCommand::parse(&format!("join {}", code.as_str())),
        };
        let (net, problem) = match (started, join) {
            (Ok(mut net), Ok(join)) => {
                net.send(NetCommand::Join(join));
                (Some(net), None)
            }
            (Ok(net), Err(error)) => (Some(net), Some(error.to_string())),
            (Err(error), _) => (None, Some(error.to_string())),
        };
        Self {
            model: Model::new(me),
            controller: PageStackController::default(),
            session,
            net,
            address: None,
            peers: 0,
            problem,
        }
    }

    fn take_network_events(&mut self) {
        let Some(net) = &mut self.net else { return };
        while let Some(event) = net.try_recv() {
            match event {
                NetEvent::Listening {
                    address: listening, ..
                } => {
                    self.address =
                        wb_net::lan::local_ip().map(|ip| SocketAddr::new(ip, listening.port()));
                    if self.address.is_none() {
                        self.problem = Some("no local network address found".to_owned());
                    }
                }
                NetEvent::Peers(count) => self.peers = count,
                NetEvent::RemoteOp(op) => self.model.board.apply_remote(op),
                NetEvent::Failed(reason) => self.problem = Some(reason),
            }
        }
    }

    /// Lets edits use the room the outbox has now, and finishes a stroke that waited for it.
    fn admit_edits(&mut self) {
        if let Some(net) = &mut self.net {
            net.flush();
            self.model.edit_room = net.room();
        }
        self.model.finish_waiting_stroke();
    }

    /// Hands this frame's ops to the network thread; while anything waits, asks for another
    /// frame, so the rest goes out with no further input.
    fn publish_local_ops(&mut self, ui: &egui::Context) {
        let Some(net) = &mut self.net else { return };
        for op in self.model.board.take_local_ops() {
            net.send(NetCommand::Publish(op));
        }
        let waiting = net
            .retry_after()
            .or_else(|| self.model.is_stroke_waiting().then_some(NET_TICK_INTERVAL));
        if let Some(after) = waiting {
            ui.request_repaint_after(after);
        }
    }

    /// Shows the board for one frame; returns whether the user asked to go back to the start menu.
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) -> bool {
        self.take_network_events();
        self.admit_edits();
        let status = SessionStatus {
            code: self.session.session_code(),
            address: self.address,
            peers: self.peers,
            problem: self.problem.as_deref(),
            edits_paused: self.model.edit_room == 0 || self.model.is_stroke_waiting(),
        };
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
        self.publish_local_ops(ui.ctx());
        back_to_menu
    }
}

/// An id for ops made while the network thread could not start, so there is no link key.
fn random_peer_id() -> PeerId {
    PeerId(RandomState::new().hash_one(std::process::id()))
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
