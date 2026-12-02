//! Dedicated ownership boundary for the concrete network link.

use std::{
    collections::{HashMap, VecDeque},
    io::{self, Write},
    net::SocketAddr,
    sync::mpsc,
    thread::{self, JoinHandle, ThreadId},
    time::Instant,
};

use thiserror::Error;
use tokio::{
    runtime::{Builder, Runtime},
    sync::{mpsc as tokio_mpsc, oneshot},
};
use wb_core::{BoardId, Op, Time};
use wb_net::{Libp2pLink, LinkEvent, SendError, join::JoinCommand};

use crate::board_sync::BoardSync;
use crate::config::{
    LAN_ANNOUNCE_INTERVAL, LAN_DATAGRAM_BUFFER, LAN_REDIAL_AFTER, NET_COMMAND_QUEUE,
    NET_TICK_INTERVAL,
};
use crate::lan_discovery::LanDiscovery;

type Link = Libp2pLink<Vec<u8>, Vec<u8>>;

/// What the app asks of the network thread.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NetCommand {
    /// Join the session: dial the address and look the code up on the DHT if an address is
    /// given; with the code alone, rely on LAN discovery.
    Join(JoinCommand),
    /// Send an op made on this peer to every connected peer, and to every peer that connects
    /// later.
    Publish(Op),
}

/// What the network thread tells the app.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NetEvent {
    /// The link listens on this address; port 0 was replaced by the port the OS chose.
    Listening(SocketAddr),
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

/// Owns the dedicated thread that constructs and polls the network link and keeps one board in
/// sync over it (`BoardSync`).
///
/// The app talks to it without blocking: `send` queues a command, and commands the thread has no
/// room for wait in an outbox here until `flush`; `try_recv` takes the next event.
pub struct NetThread {
    stop: Option<oneshot::Sender<()>>,
    join: Option<JoinHandle<()>>,
    thread_id: ThreadId,
    commands: tokio_mpsc::Sender<NetCommand>,
    outbox: VecDeque<NetCommand>,
    events: mpsc::Receiver<NetEvent>,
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
        Self::start_for_board(board, listen, None, || {})
    }

    /// Starts a network thread for `board` that calls `wake` after each event it sends, so a
    /// UI can repaint.
    ///
    /// With `lan_broadcast`, it also finds the board's peers on the local network: every
    /// `LAN_ANNOUNCE_INTERVAL` it sends an announcement to that address and listens on its port
    /// (shared with other instances on the machine), and dials what `LanDiscovery` answers. If
    /// the port cannot be opened, it logs why and goes on without.
    ///
    /// # Errors
    /// Returns a thread, runtime, or link construction error.
    pub fn start_for_board<W>(
        board: BoardId,
        listen: SocketAddr,
        lan_broadcast: Option<SocketAddr>,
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
            lan_broadcast,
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
        Self::spawn(board, listen, source, build_runtime, tick, None, || {})
    }

    fn spawn<F, R, T, W>(
        board: BoardId,
        listen: SocketAddr,
        source: F,
        build_runtime: R,
        mut tick: T,
        lan_broadcast: Option<SocketAddr>,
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
        let (events_tx, events) = mpsc::channel();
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
                let link = runtime.block_on(Link::new(board, listen));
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
                    if started_tx.send(Ok(now)).is_err() {
                        return;
                    }
                    let mut session = Session::new(link, board, lan_broadcast, events_tx, wake);
                    let mut announce = tokio::time::interval(LAN_ANNOUNCE_INTERVAL);
                    let mut datagram = [0u8; LAN_DATAGRAM_BUFFER];
                    loop {
                        tokio::select! {
                            _ = &mut stop_rx => break,
                            event = session.link.next_event() => {
                                let event = sync_link_event(&mut session.sync, event);
                                session.report(event);
                            }
                            Some(command) = commands_rx.recv() => {
                                let event = run_command(&mut session.link, &mut session.sync, command);
                                session.report(event);
                            }
                            _ = interval.tick() => tick(&mut session.link, clock.now()),
                            _ = announce.tick() => session.announce().await,
                            heard = receive_on_lan(session.lan.as_ref(), &mut datagram) => {
                                if let Ok((len, from)) = heard {
                                    session.on_heard(from, &datagram[..len]);
                                }
                            }
                        }
                        session.flush();
                    }
                });
            })?;
        let thread_id = join.thread().id();
        match started_rx.recv() {
            Ok(Ok(_first_tick)) => Ok(Self {
                stop: Some(stop_tx),
                join: Some(join),
                thread_id,
                commands,
                outbox: VecDeque::new(),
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

    /// Returns the OS thread that owns the runtime and link.
    #[must_use]
    pub const fn thread_id(&self) -> ThreadId {
        self.thread_id
    }

    /// Queues `command` behind any still in the outbox, then `flush`es. Never blocks.
    pub fn send(&mut self, command: NetCommand) {
        self.outbox.push_back(command);
        self.flush();
    }

    /// Hands the outbox to the network thread, oldest first, until its queue is full; the rest
    /// waits for the next call. Call it every frame. Commands are dropped only once the thread
    /// has stopped.
    pub fn flush(&mut self) {
        while let Some(command) = self.outbox.pop_front() {
            match self.commands.try_send(command) {
                Ok(()) => {}
                Err(tokio_mpsc::error::TrySendError::Full(command)) => {
                    self.outbox.push_front(command);
                    break;
                }
                Err(tokio_mpsc::error::TrySendError::Closed(_)) => self.outbox.clear(),
            }
        }
    }

    /// The next event from the network thread, if one is waiting. Never blocks.
    #[must_use]
    pub fn try_recv(&self) -> Option<NetEvent> {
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

fn sync_link_event(sync: &mut BoardSync, event: LinkEvent) -> Option<NetEvent> {
    match event {
        LinkEvent::PeerUp(peer) => {
            sync.peer_up(peer);
            log::info!("{peer:?} connected; {} peers", sync.peer_count());
            Some(NetEvent::Peers(sync.peer_count()))
        }
        LinkEvent::PeerDown(peer) => {
            sync.peer_down(peer);
            log::info!("{peer:?} disconnected; {} peers", sync.peer_count());
            Some(NetEvent::Peers(sync.peer_count()))
        }
        LinkEvent::Received(peer, bytes) => {
            let op = sync.receive(peer, &bytes);
            match &op {
                Some(op) => log::debug!("new op from {peer:?}: {}", op_kind(op)),
                None => log::debug!("{} bytes from {peer:?}: known op or not one", bytes.len()),
            }
            op.map(NetEvent::RemoteOp)
        }
    }
}

fn run_command(link: &mut Link, sync: &mut BoardSync, command: NetCommand) -> Option<NetEvent> {
    let failure = match command {
        NetCommand::Join(join) if join.address().is_none() => {
            log::info!("joining by code alone: waiting for LAN discovery");
            None
        }
        NetCommand::Join(join) => {
            log::info!("joining a session, dialing {:?}", join.address());
            link.join_session(join.session_code(), join.address())
                .err()
                .map(|error| format!("cannot join: {error}"))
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

/// A UDP socket on every interface at `port`, shared with other sockets on the machine
/// (`SO_REUSEADDR`, so each one gets every broadcast), allowed to send broadcasts.
fn open_lan_socket(port: u16) -> io::Result<tokio::net::UdpSocket> {
    use socket2::{Domain, Protocol, Socket, Type};
    let socket = Socket::new(Domain::IPV4, Type::DGRAM, Some(Protocol::UDP))?;
    socket.set_reuse_address(true)?;
    socket.set_broadcast(true)?;
    socket.set_nonblocking(true)?;
    socket.bind(&SocketAddr::from((std::net::Ipv4Addr::UNSPECIFIED, port)).into())?;
    tokio::net::UdpSocket::from_std(socket.into())
}

/// The next datagram on the LAN socket; never ready without one.
async fn receive_on_lan(lan: Option<&Lan>, buffer: &mut [u8]) -> io::Result<(usize, SocketAddr)> {
    match lan {
        Some(lan) => lan.socket.recv_from(buffer).await,
        None => std::future::pending().await,
    }
}

/// What the network thread keeps once its link is up: the link, the board's sync, the way back
/// to the app and, when it could be opened, LAN discovery.
struct Session<W> {
    link: Link,
    sync: BoardSync,
    events: mpsc::Sender<NetEvent>,
    wake: W,
    lan: Option<Lan>,
}

/// LAN discovery's socket, where it broadcasts, and when it last dialed each address it heard.
struct Lan {
    socket: tokio::net::UdpSocket,
    broadcast: SocketAddr,
    discovery: LanDiscovery,
    last_dial: HashMap<SocketAddr, Instant>,
}

impl<W: Fn()> Session<W> {
    /// Reports the listening address to the app and opens LAN discovery on `lan_broadcast`'s
    /// port; without it, or if the port cannot be opened, there is no LAN discovery.
    fn new(
        link: Link,
        board: BoardId,
        lan_broadcast: Option<SocketAddr>,
        events: mpsc::Sender<NetEvent>,
        wake: W,
    ) -> Self {
        let listening = link.listen_addr();
        log::info!(
            "listening on port {} as {:?}",
            listening.port(),
            link.local_peer_id()
        );
        let discovery = LanDiscovery::new(board, link.local_peer_id(), listening.port());
        let lan = lan_broadcast.and_then(|broadcast| match open_lan_socket(broadcast.port()) {
            Ok(socket) => {
                log::info!("looking for the board on the LAN through {broadcast}");
                Some(Lan {
                    socket,
                    broadcast,
                    discovery,
                    last_dial: HashMap::new(),
                })
            }
            Err(error) => {
                log::warn!("no LAN discovery: {error}");
                None
            }
        });
        let session = Self {
            link,
            sync: BoardSync::new(board),
            events,
            wake,
            lan,
        };
        session.report(Some(NetEvent::Listening(listening)));
        session
    }

    /// Sends `event` to the app and wakes it; nothing without an event.
    fn report(&self, event: Option<NetEvent>) {
        if let Some(event) = event {
            let _ = self.events.send(event);
            (self.wake)();
        }
    }

    /// Broadcasts this peer's announcement on the LAN.
    async fn announce(&self) {
        let Some(lan) = &self.lan else { return };
        let announcement = lan.discovery.announcement();
        if let Err(error) = lan.socket.send_to(&announcement, lan.broadcast).await {
            log::debug!("LAN announcement not sent: {error}");
        }
    }

    /// Dials the peer a LAN datagram announces, if discovery says to, unless that address was
    /// dialed less than `LAN_REDIAL_AFTER` ago.
    fn on_heard(&mut self, from: SocketAddr, bytes: &[u8]) {
        let Some(lan) = &mut self.lan else { return };
        let sync = &self.sync;
        let Some(address) = lan
            .discovery
            .on_datagram(from, bytes, |peer| sync.is_connected(peer))
        else {
            return;
        };
        if lan
            .last_dial
            .get(&address)
            .is_some_and(|at| at.elapsed() < LAN_REDIAL_AFTER)
        {
            return;
        }
        lan.last_dial.insert(address, Instant::now());
        log::info!("found a peer of this board at {address}, dialing");
        if let Err(error) = self.link.connect(address) {
            log::warn!("cannot dial {address}: {error}");
        }
    }

    /// Hands the sync's unsent packets to the link.
    fn flush(&mut self) {
        let link = &mut self.link;
        self.sync.flush(|peer, bytes| {
            let sent = link.send(peer, bytes);
            match &sent {
                Ok(()) => log::debug!("sent {} bytes to {peer:?}", bytes.len()),
                Err(SendError::TooBig) => {
                    log::warn!("op to {peer:?} dropped: {}", SendError::TooBig);
                }
                Err(error) => log::debug!("send to {peer:?} waits: {error}"),
            }
            sent
        });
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
