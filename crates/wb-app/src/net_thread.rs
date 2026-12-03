//! Dedicated ownership boundary for the concrete network link.

use std::{
    io::{self, Write},
    net::{IpAddr, SocketAddr},
    sync::mpsc,
    thread::{self, JoinHandle, ThreadId},
    time::{Duration, Instant},
};

use thiserror::Error;
use tokio::{
    runtime::{Builder, Runtime},
    sync::{mpsc as tokio_mpsc, oneshot},
};
use wb_core::{BoardId, Op, PeerId, Time};
use wb_net::{Libp2pLink, LinkEvent, SendError, board_sync::BoardSync, join::JoinCommand};

use crate::config::{
    DHT_REJOIN_INTERVAL, NET_COMMAND_QUEUE, NET_EVENT_QUEUE, NET_OUTBOX_LIMIT, NET_TICK_INTERVAL,
};
use crate::net_queues::{EventBacklog, Outbox};

type Link = Libp2pLink<Vec<u8>, Vec<u8>>;

/// What the app asks of the network thread.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NetCommand {
    /// Join the session: dial the address if one is given and look the code up on the DHT.
    Join(JoinCommand),
    /// Send an op made on this peer to every connected peer, and to every peer that connects
    /// later.
    Publish(Op),
}

/// What the network thread tells the app.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NetEvent {
    /// The link listens here.
    Listening {
        /// The bound address; port 0 was replaced by the port the OS chose.
        address: SocketAddr,
        /// The same as a QUIC multiaddr with this peer's libp2p id, for use as a bootstrap node.
        multiaddr: String,
    },
    /// This many peers are connected now.
    Peers(usize),
    /// An op from another peer, not seen before.
    RemoteOp(Op),
    /// A command could not be carried out, and why.
    Failed(String),
}

/// Errors while starting or stopping the network thread.
#[derive(Debug, Error)]
pub enum NetThreadError {
    /// The operating system could not start the network thread or runtime.
    #[error("network thread setup failed: {0}")]
    Setup(#[from] io::Error),
    /// The concrete link could not be constructed.
    #[error("network link setup failed: {0}")]
    Link(String),
    /// The network thread panicked before it stopped normally.
    #[error("network thread panicked")]
    Panicked,
}

/// Monotonic milliseconds elapsed from an injected source, clamped against backward values.
pub struct ElapsedTime {
    source: Box<dyn FnMut() -> u64 + Send>,
    last: u64,
}

impl ElapsedTime {
    /// Creates a clock backed by a source that reports elapsed milliseconds.
    pub fn with_source<F>(source: F) -> Self
    where
        F: FnMut() -> u64 + Send + 'static,
    {
        Self {
            source: Box::new(source),
            last: 0,
        }
    }

    /// Reads the source and returns a value that never moves backward.
    pub fn now(&mut self) -> Time {
        self.last = self.last.max((self.source)());
        Time(self.last)
    }
}

impl ElapsedTime {
    /// Creates a clock measured from this call using the monotonic OS clock.
    #[must_use]
    pub fn new() -> Self {
        let start = Instant::now();
        Self::with_source(move || u64::try_from(start.elapsed().as_millis()).unwrap_or(u64::MAX))
    }
}

impl Default for ElapsedTime {
    fn default() -> Self {
        Self::new()
    }
}

/// How the network thread joins the Kademlia DHT, where peers find a board by its session code.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Dht {
    /// Bootstrap nodes as `/p2p`-qualified QUIC multiaddrs (see `bootstrap::NetConfig`); the
    /// link resolves `/dns4` names itself. An entry it cannot parse stops the link from starting.
    /// Empty: the DHT knows only peers that connect.
    pub bootstrap: Vec<String>,
    /// The IP others reach this peer at. With the listening port it goes into the provider record
    /// a join publishes. `None`: a join without an address fails, since nobody could dial back.
    pub advertise: Option<IpAddr>,
}

/// Owns the dedicated thread that constructs and polls the network link and keeps one board in
/// sync over it (`BoardSync`).
///
/// The app talks to it without blocking, over bounded channels both ways (ADR 0033): `send`
/// queues a command, and commands the thread has no room for wait in an outbox of
/// `NET_OUTBOX_LIMIT` until `flush`; the app makes at most `room` more board edits' worth of ops
/// and calls `flush` again after `retry_after`. `try_recv` takes the next event; events the app
/// has not taken wait on the thread's side (`EventBacklog`), and while `NET_EVENT_QUEUE` of them
/// wait it stops reading the link.
pub struct NetThread {
    stop: Option<oneshot::Sender<()>>,
    join: Option<JoinHandle<()>>,
    thread_id: ThreadId,
    local_peer: PeerId,
    commands: tokio_mpsc::Sender<NetCommand>,
    outbox: Outbox<NetCommand>,
    events: tokio_mpsc::Receiver<NetEvent>,
}

impl NetThread {
    /// Starts a network thread and constructs its link on that thread.
    ///
    /// The returned handle owns shutdown and join. Construction errors are returned to the caller.
    /// Dropping the handle also joins; any join failure is reported to stderr without panicking.
    ///
    /// # Errors
    /// Returns a thread, runtime, or link construction error.
    pub fn start(board: BoardId, listen: SocketAddr) -> Result<Self, NetThreadError> {
        Self::start_for_board(board, listen, Dht::default(), || {})
    }

    /// Starts a network thread for `board` that joins the DHT as `dht` says and calls `wake`
    /// after each event it sends, so a UI can repaint.
    ///
    /// # Errors
    /// Returns a thread, runtime, or link construction error.
    pub fn start_for_board<W>(
        board: BoardId,
        listen: SocketAddr,
        dht: Dht,
        wake: W,
    ) -> Result<Self, NetThreadError>
    where
        W: Fn() + Send + 'static,
    {
        let start = Instant::now();
        Self::spawn(
            board,
            listen,
            move || u64::try_from(start.elapsed().as_millis()).unwrap_or(u64::MAX),
            || Builder::new_current_thread().enable_all().build(),
            Libp2pLink::tick,
            dht,
            wake,
        )
    }

    /// Starts the link with an injected monotonic elapsed-time source.
    ///
    /// The source is sampled on the network thread before startup completes and on every
    /// maintenance tick. It is useful for deterministic driver tests and alternate app clocks.
    ///
    /// # Errors
    /// Returns a thread, runtime, or link construction error.
    pub fn start_with_time_source<F>(
        board: BoardId,
        listen: SocketAddr,
        source: F,
    ) -> Result<Self, NetThreadError>
    where
        F: FnMut() -> u64 + Send + 'static,
    {
        Self::start_with_driver(
            board,
            listen,
            source,
            || Builder::new_current_thread().enable_all().build(),
            Libp2pLink::tick,
        )
    }

    // Keep construction and maintenance operations injectable without exposing link internals.
    fn start_with_driver<F, R, T>(
        board: BoardId,
        listen: SocketAddr,
        source: F,
        build_runtime: R,
        tick: T,
    ) -> Result<Self, NetThreadError>
    where
        F: FnMut() -> u64 + Send + 'static,
        R: FnOnce() -> io::Result<Runtime> + Send + 'static,
        T: FnMut(&mut Link, Time) + Send + 'static,
    {
        Self::spawn(
            board,
            listen,
            source,
            build_runtime,
            tick,
            Dht::default(),
            || {},
        )
    }

    fn spawn<F, R, T, W>(
        board: BoardId,
        listen: SocketAddr,
        source: F,
        build_runtime: R,
        mut tick: T,
        dht: Dht,
        wake: W,
    ) -> Result<Self, NetThreadError>
    where
        F: FnMut() -> u64 + Send + 'static,
        R: FnOnce() -> io::Result<Runtime> + Send + 'static,
        T: FnMut(&mut Link, Time) + Send + 'static,
        W: Fn() + Send + 'static,
    {
        let mut clock = ElapsedTime::with_source(source);
        let (started_tx, started_rx) = mpsc::sync_channel(1);
        let (stop_tx, mut stop_rx) = oneshot::channel();
        let (commands, mut commands_rx) = tokio_mpsc::channel(NET_COMMAND_QUEUE);
        let (events_tx, events) = tokio_mpsc::channel(NET_EVENT_QUEUE);
        let join = thread::Builder::new()
            .name("wb-net".to_owned())
            .spawn(move || {
                let runtime = match build_runtime() {
                    Ok(runtime) => runtime,
                    Err(error) => {
                        let _ = started_tx.send(Err(NetThreadError::Setup(error)));
                        return;
                    }
                };
                log::info!("joining the DHT through {} bootstrap nodes", dht.bootstrap.len());
                let link =
                    runtime.block_on(Link::new_with_bootstrap(board, listen, &dht.bootstrap));
                let mut link = match link {
                    Ok(link) => link,
                    Err(error) => {
                        let _ = started_tx.send(Err(NetThreadError::Link(error.to_string())));
                        return;
                    }
                };
                runtime.block_on(async move {
                    let mut interval = tokio::time::interval(NET_TICK_INTERVAL);
                    interval.tick().await;
                    let now = clock.now();
                    tick(&mut link, now);
                    if started_tx.send(Ok((now, link.local_peer_id()))).is_err() {
                        return;
                    }
                    let mut sync = BoardSync::new(board);
                    log::info!(
                        "listening on port {} as {:?}",
                        link.listen_addr().port(),
                        link.local_peer_id()
                    );
                    advertise(&mut link, dht.advertise);
                    let mut backlog = EventBacklog::new(NET_EVENT_QUEUE);
                    backlog.push(NetEvent::Listening {
                        address: link.listen_addr(),
                        multiaddr: link.listen_multiaddr(),
                    });
                    let mut joined: Option<JoinCommand> = None;
                    let mut rejoin = tokio::time::interval(DHT_REJOIN_INTERVAL);
                    loop {
                        hand_to_ui(&mut backlog, &events_tx, &wake);
                        tokio::select! {
                            _ = &mut stop_rx => break,
                            event = link.next_event(), if !backlog.is_full() => {
                                backlog.extend(sync_link_event(&mut sync, event));
                            }
                            Some(command) = commands_rx.recv() => {
                                backlog.extend(run_command(&mut link, &mut sync, &mut joined, command));
                            }
                            _ = interval.tick() => tick(&mut link, clock.now()),
                            _ = rejoin.tick() => rejoin_while_alone(&mut link, &sync, joined.as_ref()),
                        }
                        send_to_peers(&mut link, &mut sync);
                    }
                });
            })?;
        let thread_id = join.thread().id();
        match started_rx.recv() {
            Ok(Ok((_first_tick, local_peer))) => Ok(Self {
                stop: Some(stop_tx),
                join: Some(join),
                thread_id,
                local_peer,
                commands,
                outbox: Outbox::new(NET_OUTBOX_LIMIT),
                events,
            }),
            Ok(Err(error)) => {
                let _ = join.join();
                Err(error)
            }
            Err(_) => {
                let _ = join.join();
                Err(NetThreadError::Panicked)
            }
        }
    }

    /// This peer's id on the network, from the link's key; ops made here are authored by it.
    #[must_use]
    pub const fn local_peer_id(&self) -> PeerId {
        self.local_peer
    }

    /// Returns the OS thread that owns the runtime and link.
    #[must_use]
    pub const fn thread_id(&self) -> ThreadId {
        self.thread_id
    }

    /// Queues `command` behind any still in the outbox, then `flush`es. Never blocks, never
    /// drops a command while the thread runs.
    pub fn send(&mut self, command: NetCommand) {
        self.outbox.push(command);
        self.flush();
    }

    /// Hands the outbox to the network thread, oldest first, until its queue is full; the rest
    /// waits for the next call. Commands are dropped only once the thread has stopped.
    pub fn flush(&mut self) {
        let commands = &self.commands;
        self.outbox
            .flush(|command| match commands.try_send(command) {
                Ok(()) | Err(tokio_mpsc::error::TrySendError::Closed(_)) => Ok(()),
                Err(tokio_mpsc::error::TrySendError::Full(command)) => Err(command),
            });
    }

    /// How many more commands, one per board op, fit in the outbox now (ADR 0033); 0 means new
    /// edits wait.
    #[must_use]
    pub fn room(&self) -> usize {
        self.outbox.room()
    }

    /// When to `flush` again, with no other reason to: `Some` while commands wait in the outbox.
    #[must_use]
    pub fn retry_after(&self) -> Option<Duration> {
        (!self.outbox.is_empty()).then_some(NET_TICK_INTERVAL)
    }

    /// The next event from the network thread, if one is waiting. Never blocks.
    pub fn try_recv(&mut self) -> Option<NetEvent> {
        self.events.try_recv().ok()
    }

    /// Requests shutdown and joins the network thread.
    ///
    /// # Errors
    /// Returns an error if the network thread panicked before stopping normally.
    pub fn stop(mut self) -> Result<(), NetThreadError> {
        self.request_stop();
        self.join_thread()
    }

    fn request_stop(&mut self) {
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(());
        }
    }

    fn join_thread(&mut self) -> Result<(), NetThreadError> {
        if let Some(join) = self.join.take() {
            join.join().map_err(|_| NetThreadError::Panicked)?;
        }
        Ok(())
    }
}

impl Drop for NetThread {
    fn drop(&mut self) {
        self.request_stop();
        if let Err(error) = self.join_thread() {
            // Drop must not panic, including when stderr is unavailable.
            let _ = writeln!(
                io::stderr().lock(),
                "failed to stop network thread: {error}"
            );
        }
    }
}

/// Hands `backlog` to the UI's bounded channel and wakes the UI if anything went. Events for a UI
/// that has gone are dropped.
fn hand_to_ui(backlog: &mut EventBacklog, events: &tokio_mpsc::Sender<NetEvent>, wake: &impl Fn()) {
    let sent = backlog.flush(|event| match events.try_send(event) {
        Ok(()) | Err(tokio_mpsc::error::TrySendError::Closed(_)) => Ok(()),
        Err(tokio_mpsc::error::TrySendError::Full(event)) => Err(event),
    });
    if sent > 0 {
        wake();
    }
}

/// Hands the sync's unsent packets to the link.
fn send_to_peers(link: &mut Link, sync: &mut BoardSync) {
    sync.flush(|peer, bytes| {
        let sent = link.send(peer, bytes);
        match &sent {
            Ok(()) => log::debug!("sent {} bytes to {peer:?}", bytes.len()),
            Err(SendError::TooBig) => log::warn!("op to {peer:?} dropped: {}", SendError::TooBig),
            Err(error) => log::debug!("send to {peer:?} waits: {error}"),
        }
        sent
    });
}

/// Tells the link that peers reach it at `ip` on its listening port, for DHT provider records.
fn advertise(link: &mut Link, ip: Option<IpAddr>) {
    let Some(ip) = ip else {
        log::info!("no address to advertise: joining by code alone is off");
        return;
    };
    let address = SocketAddr::new(ip, link.listen_addr().port());
    match link.confirm_external_address(address) {
        Ok(()) => log::info!("advertising {address} in the DHT"),
        Err(error) => log::warn!("cannot advertise {address}: {error}"),
    }
}

/// Feeds `event` to the sync; returns the app events it causes: the peer count of this board
/// when it changes, and a new remote op.
fn sync_link_event(sync: &mut BoardSync, event: LinkEvent) -> Vec<NetEvent> {
    let peers_before = sync.peer_count();
    let op = match event {
        LinkEvent::PeerUp(peer) => {
            log::debug!("{peer:?} connected, greeting it");
            sync.peer_up(peer);
            None
        }
        LinkEvent::PeerDown(peer) => {
            log::debug!("{peer:?} disconnected");
            sync.peer_down(peer);
            None
        }
        LinkEvent::Received(peer, bytes) => {
            let op = sync.receive(peer, &bytes);
            match &op {
                Some(op) => log::debug!("new op from {peer:?}: {}", op_kind(op)),
                None => log::debug!("{} bytes from {peer:?}: no new op", bytes.len()),
            }
            op
        }
    };
    let mut events = Vec::new();
    if sync.peer_count() != peers_before {
        log::info!("{} peers of this board", sync.peer_count());
        events.push(NetEvent::Peers(sync.peer_count()));
    }
    events.extend(op.map(NetEvent::RemoteOp));
    events
}

/// Carries out `command`. A join that starts is kept in `joined`, for `rejoin_while_alone`.
fn run_command(
    link: &mut Link,
    sync: &mut BoardSync,
    joined: &mut Option<JoinCommand>,
    command: NetCommand,
) -> Option<NetEvent> {
    let failure = match command {
        NetCommand::Join(join) => {
            match join.address() {
                Some(address) => log::info!("joining: dialing {address:?}, looking the code up"),
                None => log::info!("joining: publishing and looking the code up in the DHT"),
            }
            let failure = link
                .join_session(join.session_code(), join.address())
                .err()
                .map(|error| format!("cannot join: {error}"));
            if failure.is_none() {
                *joined = Some(join);
            }
            failure
        }
        NetCommand::Publish(op) => {
            log::debug!("publishing a local {}", op_kind(&op));
            sync.publish(&op)
                .err()
                .map(|error| format!("op not sent: {error}"))
        }
    };
    if let Some(failure) = &failure {
        log::warn!("{failure}");
    }
    failure.map(NetEvent::Failed)
}

/// Publishes and looks up `joined` again while no peer of the board is connected: the first try
/// usually runs before the DHT has any neighbours, and finds nobody.
fn rejoin_while_alone(link: &mut Link, sync: &BoardSync, joined: Option<&JoinCommand>) {
    let Some(join) = joined.filter(|_| sync.peer_count() == 0) else {
        return;
    };
    log::debug!("no peers yet: publishing and looking the code up again");
    if let Err(error) = link.join_session(join.session_code(), join.address()) {
        log::debug!("rejoin failed: {error}");
    }
}

fn op_kind(op: &Op) -> &'static str {
    match op {
        Op::Add(_) => "stroke",
        Op::Erase { .. } => "erase",
        Op::AddPage { .. } => "page",
    }
}

// R2 exception: construction placement and tick dispatch need the private operation seam.
#[cfg(test)]
#[path = "../tests/net_thread_driver.rs"]
mod tests;
