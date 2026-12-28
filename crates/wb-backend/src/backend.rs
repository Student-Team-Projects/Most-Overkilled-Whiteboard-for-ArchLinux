//! Owns one board and the network thread that synchronizes it.

use std::{
    hash::{BuildHasher, RandomState},
    io,
    net::SocketAddr,
    path::Path,
    time::Duration,
};

use thiserror::Error;
use wb_core::{Aabb, Board, CodecError, PeerId, Rgba, TombstoneBoard, WorldPos};
use wb_net::lan;

use crate::{
    board::{
        BoardView,
        local_board::{SimpleLocalBoard, StrokeAdmission},
    },
    config::{NET_LISTEN_ADDRESS, NET_OUTBOX_LIMIT, NET_TICK_INTERVAL},
    files::BoardFile,
    session::{
        JoinCommand, JoinError, NetConfig, SessionCode, StartChoice,
        net_thread::{Dht, NetCommand, NetEvent, NetThread},
    },
};

/// Whether an edit was added, should be offered again after a later poll, or was rejected.
#[derive(Debug, PartialEq, Eq)]
pub enum EditOutcome {
    /// The complete edit is on the board.
    Done,
    /// Nothing was added; offer the same edit after another [`Backend::poll`].
    Wait,
    /// Nothing was added because the input was too large or could not be encoded.
    Dropped(EditError),
}

/// Why an edit was rejected without changing the board.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum EditError {
    /// The stroke needs more operations than the network outbox can hold.
    #[error("{needed} pieces, more than the outbox holds")]
    TooManyPieces {
        /// Operations needed for the complete stroke.
        needed: usize,
    },
    /// The stroke points could not be encoded.
    #[error(transparent)]
    Codec(#[from] CodecError),
}

/// Current connection details and whether edits have room in this frame.
pub struct SessionStatus<'a> {
    /// The board's session code.
    pub code: &'a SessionCode,
    /// An address other peers can use, once the listener reports it.
    pub address: Option<SocketAddr>,
    /// Number of connected session peers.
    pub peers: usize,
    /// The most recent start or network problem.
    pub problem: Option<&'a str>,
    /// Whether this frame has no room for another operation.
    pub edits_paused: bool,
}

/// Owns the editable board and, when available, its network thread.
///
/// Edits apply immediately to this board. `publish` sends local operations only after the frame
/// has finished input and paint. A bounded frame budget prevents one frame from overfilling the
/// network outbox. Opening, saving and dropping the backend may block; its other calls do not.
#[derive(Debug)]
pub struct Backend {
    board: SimpleLocalBoard,
    code: SessionCode,
    net: Option<NetThread>,
    address: Option<SocketAddr>,
    listening: Option<SocketAddr>,
    peers: usize,
    problem: Option<String>,
    frame_room: usize,
    unpublished_ops: usize,
    /// Hash of the board when it was last the same as its file, or empty.
    saved_hash: u128,
}

impl Backend {
    /// Opens the selected board with configured DHT bootstrap nodes and the local advertise IP.
    ///
    /// Starting the network thread blocks until its link is ready. If setup fails, an offline
    /// board is returned with the error available in its status.
    pub fn open<W>(choice: StartChoice, wake: W) -> Self
    where
        W: Fn() + Send + 'static,
    {
        let dht = Dht {
            bootstrap: NetConfig::load().bootstrap,
            advertise: lan::local_ip(),
        };
        Self::open_with(choice, NET_LISTEN_ADDRESS, dht, wake)
    }

    /// Opens a board with an explicit listen address and DHT configuration.
    ///
    /// Does not read the user configuration or public bootstrap list.
    /// Starting the network thread blocks until its link is ready. A network setup failure
    /// returns an offline board; an invalid new-board join command keeps the started listener.
    pub fn open_with<W>(choice: StartChoice, listen: SocketAddr, dht: Dht, wake: W) -> Self
    where
        W: Fn() + Send + 'static,
    {
        let code = choice.session_code().clone();
        let board_id = code.board_id();
        let (join, file) = match choice {
            StartChoice::Join(join) => (Ok(join), None),
            StartChoice::NewBoard(code) => (join_own_board(&code), None),
            StartChoice::OpenFile { code, file } => (join_own_board(&code), Some(file)),
        };
        let mut backend = match NetThread::start_for_board(board_id, listen, dht, wake) {
            Ok(mut net) => {
                let problem = match join {
                    Ok(join) => {
                        net.send(NetCommand::Join(join));
                        None
                    }
                    Err(error) => Some(error.to_string()),
                };
                Self::with_net(code, net, problem)
            }
            Err(error) => {
                let mut backend = Self::offline(code, random_peer_id());
                backend.problem = Some(error.to_string());
                backend
            }
        };
        if let Some(file) = file {
            backend.add_file(file);
        }
        backend
    }

    fn add_file(&mut self, file: BoardFile) {
        self.board.add_file(file);
        let ops = self.board.take_local_ops();
        if let Some(net) = &mut self.net {
            net.send(NetCommand::PublishAll(ops));
        }
        self.saved_hash = self.board().state_hash();
    }

    /// Creates a board that accepts local edits without sending operations to a network.
    #[must_use]
    pub fn offline(code: SessionCode, me: PeerId) -> Self {
        Self {
            board: SimpleLocalBoard::new(me),
            code,
            net: None,
            address: None,
            listening: None,
            peers: 0,
            problem: None,
            frame_room: usize::MAX,
            unpublished_ops: 0,
            saved_hash: TombstoneBoard::new().state_hash(),
        }
    }

    fn with_net(code: SessionCode, net: NetThread, problem: Option<String>) -> Self {
        let frame_room = net.room();
        Self {
            board: SimpleLocalBoard::new(net.local_peer_id()),
            code,
            net: Some(net),
            address: None,
            listening: None,
            peers: 0,
            problem,
            frame_room,
            unpublished_ops: 0,
            saved_hash: TombstoneBoard::new().state_hash(),
        }
    }

    /// Applies queued remote operations, updates connection details, flushes sends and measures
    /// this frame's available operation budget.
    pub fn poll(&mut self) {
        if let Some(net) = &mut self.net {
            while let Some(event) = net.try_recv() {
                match event {
                    NetEvent::Listening { address, .. } => {
                        self.listening = Some(address);
                        self.address =
                            lan::local_ip().map(|ip| SocketAddr::new(ip, address.port()));
                        if self.address.is_none() {
                            self.problem = Some("no local network address found".to_owned());
                        }
                    }
                    NetEvent::Peers(count) => self.peers = count,
                    NetEvent::RemoteOp(op) => self.board.apply_remote(op),
                    NetEvent::Failed(reason) => self.problem = Some(reason),
                }
            }
            net.flush();
            self.frame_room = net.room().saturating_sub(self.unpublished_ops);
        }
    }

    /// Adds every encoded piece of a stroke, or adds none. Empty input completes without an op.
    /// Returns `Wait` when the stroke fits the whole online outbox but not this frame. A stroke
    /// larger than the whole outbox, or one the codec cannot encode, is `Dropped`. Offline, any
    /// number of valid pieces is accepted; codec errors still drop the complete stroke.
    pub fn add_stroke(&mut self, points: &[WorldPos], color: Rgba, width: u32) -> EditOutcome {
        let result = self
            .board
            .add_stroke_within(points, color, width, self.frame_room);
        match result {
            Ok(StrokeAdmission::Added(count)) => {
                self.debit(count);
                EditOutcome::Done
            }
            Ok(StrokeAdmission::NoRoom { needed }) if needed > NET_OUTBOX_LIMIT => {
                EditOutcome::Dropped(EditError::TooManyPieces { needed })
            }
            Ok(StrokeAdmission::NoRoom { .. }) => EditOutcome::Wait,
            Err(error) => EditOutcome::Dropped(EditError::Codec(error)),
        }
    }

    /// Erases up to the remaining room, choosing touched strokes from bottom to top.
    pub fn erase_touched(&mut self, centre: WorldPos, reach: u32) -> usize {
        let erased = self
            .board
            .erase_touched_within(centre, reach, self.frame_room);
        self.debit(erased);
        erased
    }

    /// Adds one page when at least one operation remains in this frame.
    /// With no room, returns `Wait` without queuing a page for later.
    pub fn add_page(&mut self) -> EditOutcome {
        if self.frame_room == 0 {
            return EditOutcome::Wait;
        }
        self.board.add_page();
        self.debit(1);
        EditOutcome::Done
    }

    /// Hands local operations to the network thread in their original order at frame end.
    /// Does nothing offline and does not restore this frame's edit room.
    pub fn publish(&mut self) {
        let Some(net) = &mut self.net else {
            return;
        };
        let ops = self.board.take_local_ops();
        for op in ops {
            net.send(NetCommand::Publish(op));
        }
        self.unpublished_ops = 0;
    }

    /// Returns when another frame is needed to flush queued operations or retry a waiting edit.
    #[must_use]
    pub fn retry_after(&self, edit_waits: bool) -> Option<Duration> {
        self.net
            .as_ref()
            .and_then(NetThread::retry_after)
            .or_else(|| edit_waits.then_some(NET_TICK_INTERVAL))
    }

    /// Reads the current board replica.
    #[must_use]
    pub fn board(&self) -> &TombstoneBoard {
        self.board.board()
    }

    /// Lends the board and its shared decoded-point cache for painting.
    pub fn view(&mut self) -> BoardView<'_> {
        self.board.view()
    }

    /// Takes and clears the smallest box covering local and remote adds and erases since the
    /// previous call. Page additions do not report an area.
    #[must_use]
    pub fn take_changed_area(&mut self) -> Option<Aabb> {
        self.board.take_changed_area()
    }

    /// Reads the session code, connection details, last problem and frame admission state.
    #[must_use]
    pub fn status(&self) -> SessionStatus<'_> {
        SessionStatus {
            code: &self.code,
            address: self.address,
            peers: self.peers,
            problem: self.problem.as_deref(),
            edits_paused: self.frame_room == 0,
        }
    }

    /// Returns the address the operating system assigned to the listener, if it has reported it.
    #[must_use]
    pub fn listening(&self) -> Option<SocketAddr> {
        self.listening
    }

    /// Writes the visible picture to a board file at `path`, replacing any file there. Blocks
    /// until it is written.
    ///
    /// # Errors
    /// The I/O error; a file already at `path` is then unchanged.
    pub fn save(&mut self, path: &Path) -> io::Result<()> {
        BoardFile::write(self.board(), path)?;
        self.saved_hash = self.board().state_hash();
        Ok(())
    }

    /// Whether this peer or another changed the board since it was started, opened from a file or
    /// last saved.
    #[must_use]
    pub fn has_unsaved_changes(&self) -> bool {
        self.board().state_hash() != self.saved_hash
    }

    fn debit(&mut self, count: usize) {
        if self.net.is_some() {
            self.frame_room = self.frame_room.saturating_sub(count);
            self.unpublished_ops = self.unpublished_ops.saturating_add(count);
        }
    }
}

/// The join that makes a board of one's own findable by its code.
fn join_own_board(code: &SessionCode) -> Result<JoinCommand, JoinError> {
    JoinCommand::parse(&format!("join {}", code.as_str()))
}

fn random_peer_id() -> PeerId {
    PeerId(RandomState::new().hash_one(std::process::id()))
}

#[cfg(test)]
mod tests {
    use std::net::{IpAddr, Ipv4Addr, SocketAddr};

    use wb_core::{Board, Rgba, WorldPos};

    use crate::{
        Backend,
        config::NET_LISTEN_ADDRESS,
        session::{StartChoice, net_thread::Dht},
    };

    // This verifies the private net-thread identity is the author assigned to local operations.
    #[test]
    fn local_ops_are_authored_by_the_link_peer_id() {
        let listen = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), NET_LISTEN_ADDRESS.port());
        let mut backend = Backend::open_with(
            StartChoice::new_board("abc-def-123").expect("valid session code"),
            listen,
            Dht::default(),
            || {},
        );
        let peer = backend.net.as_ref().map(super::NetThread::local_peer_id);
        let outcome = backend.add_stroke(&[WorldPos::new(1, 2)], Rgba([1, 2, 3, 255]), 1);
        assert!(matches!(outcome, super::EditOutcome::Done));
        let author = backend
            .board()
            .visible()
            .next()
            .map(|stroke| stroke.id.peer);
        assert_eq!(author, peer);
    }
}
