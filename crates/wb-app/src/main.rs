//! The whiteboard desktop application.

use std::hash::{BuildHasher, RandomState};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, UdpSocket};

use wb_app::board_sync::BoardSync;
use wb_app::config::{
    INITIAL_WINDOW_SIZE, NET_LISTEN_ADDRESS, ROUTE_PROBE, TOOLBAR_WIDTH_PX, TOOLTIP_DELAY_SECONDS,
};
use wb_app::controller::{Controller, PageStackController};
use wb_app::local_board::LocalBoard;
use wb_app::model::Model;
use wb_app::net_thread::{NetCommand, NetEvent, NetThread};
use wb_app::start_menu::{StartChoice, StartMenu};
use wb_app::view;
use wb_app::view::action_bar::SessionStatus;
use wb_app::view::start_menu::MenuAction;
use wb_core::PeerId;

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
        let board = BoardSync::board_id_for(session.session_code());
        let started =
            NetThread::start_for_board(board, NET_LISTEN_ADDRESS, move || ui.request_repaint());
        let (net, problem) = match started {
            Ok(mut net) => {
                if let StartChoice::Join(join) = &session {
                    net.send(NetCommand::Join(join.clone()));
                }
                (Some(net), None)
            }
            Err(error) => (None, Some(error.to_string())),
        };
        Self {
            model: Model::new(random_peer_id()),
            controller: PageStackController::default(),
            session,
            net,
            address: None,
            peers: 0,
            problem,
        }
    }

    fn take_network_events(&mut self) {
        let Some(net) = &self.net else { return };
        while let Some(event) = net.try_recv() {
            match event {
                NetEvent::Listening(address) => self.address = Some(reachable_on_lan(address)),
                NetEvent::Peers(count) => self.peers = count,
                NetEvent::RemoteOp(op) => self.model.board.apply_remote(op),
                NetEvent::Failed(reason) => self.problem = Some(reason),
            }
        }
    }

    fn publish_local_ops(&mut self) {
        let Some(net) = &mut self.net else { return };
        for op in self.model.board.take_local_ops() {
            net.send(NetCommand::Publish(op));
        }
        net.flush();
    }

    /// Shows the board for one frame; returns whether the user asked to go back to the start menu.
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) -> bool {
        self.take_network_events();
        let status = SessionStatus {
            code: self.session.session_code(),
            address: self.address,
            peers: self.peers,
            problem: self.problem.as_deref(),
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
        self.publish_local_ops();
        back_to_menu
    }
}

/// `listening` with a wildcard or loopback IP replaced by this machine's address on the network it
/// routes through, so a peer on the same LAN can dial it; loopback when there is no route. On a
/// wildcard listener the link reports the first interface's address, often loopback, but the
/// port is the same on every interface. Connecting a UDP socket only picks the interface; nothing
/// is sent.
fn reachable_on_lan(listening: SocketAddr) -> SocketAddr {
    if !(listening.ip().is_unspecified() || listening.ip().is_loopback()) {
        return listening;
    }
    let ip = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0))
        .and_then(|socket| {
            socket.connect(ROUTE_PROBE)?;
            socket.local_addr()
        })
        .map_or(IpAddr::V4(Ipv4Addr::LOCALHOST), |address| address.ip());
    SocketAddr::new(ip, listening.port())
}

fn random_peer_id() -> PeerId {
    PeerId(RandomState::new().hash_one(std::process::id()))
}

fn show_tooltips_while_pointer_moves(context: &egui::Context) {
    context.all_styles_mut(|style| {
        style.interaction.show_tooltips_only_when_still = false;
        style.interaction.tooltip_delay = TOOLTIP_DELAY_SECONDS;
    });
}

fn main() -> eframe::Result {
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
