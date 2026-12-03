//! Opaque QUIC adapter. libp2p identities, protocols, and swarm types stay inside this module.
mod dial_gate;
mod retry;
mod session;

use std::{
    collections::{HashMap, HashSet, VecDeque},
    marker::PhantomData,
    net::SocketAddr,
    str::FromStr,
};

use futures::{StreamExt, stream::FuturesUnordered};
use libp2p::{
    Multiaddr, PeerId as LibPeer, StreamProtocol, Swarm, SwarmBuilder,
    core::ConnectedPoint,
    identify, identity,
    kad::{self, store::MemoryStore},
    multiaddr::Protocol,
    noise,
    swarm::{NetworkBehaviour, SwarmEvent, dial_opts::DialOpts},
};
use serde::de::DeserializeOwned;
use sha2::{Digest, Sha256};
use thiserror::Error;
use tokio::sync::mpsc;
use wb_core::{BoardId, PeerId, Time};

use crate::{
    Inbox, InboxOperations, Reason,
    config::{LINK_IDENTIFY, LINK_PROTOCOL, LINK_QUEUE, MAX_DATAGRAM},
    join::JoinAddress,
    rendezvous::{ProviderKey, SessionCode},
};
use retry::Retry;
use session::{Job, Session};

/// Complete incoming envelopes and the adapter's current peer lifecycle view.
///
/// Delivery, ordering and duplicate suppression are not guaranteed.
#[derive(Debug, PartialEq, Eq)]
pub enum LinkEvent {
    /// An identified peer has an authenticated whiteboard stream ready for sending.
    PeerUp(PeerId),
    /// The peer's whiteboard stream or last transport connection has gone away.
    PeerDown(PeerId),
    /// One complete, validated ADR 0021 envelope from this peer.
    Received(PeerId, Vec<u8>),
}

/// A send failed locally; success only means acceptance into the current stream's queue.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum SendError {
    /// The envelope exceeds 1200 bytes, excluding the stream prefix.
    #[error("envelope exceeds {MAX_DATAGRAM} bytes")]
    TooBig,
    /// The destination has no ready whiteboard stream.
    #[error("peer is disconnected")]
    Disconnected,
    /// The current stream's bounded send queue is full.
    #[error("peer send queue is full")]
    Full,
}

/// Local setup or direct dialing failed before a connection attempt could be accepted.
#[derive(Debug, Error)]
pub enum LinkError {
    /// Noise key creation failed.
    #[error("Noise setup: {0}")]
    Noise(String),
    /// The whiteboard protocol could not be registered.
    #[error("stream registration: {0}")]
    Protocol(String),
    /// The requested listener could not be opened.
    #[error("QUIC listen: {0}")]
    Listen(String),
    /// A direct dial could not be started.
    #[error("QUIC dial: {0}")]
    Dial(String),
    /// Rendezvous could not publish a session provider record.
    #[error("Kademlia provider announce: {0}")]
    Rendezvous(String),
    /// A DHT-only join requires a caller-confirmed reachable address for publication.
    #[error("confirm a reachable QUIC address before joining a session")]
    NoExternalAddress,
    /// An advertised address must have a concrete unicast IP, nonzero port and no scope ID.
    #[error("external QUIC address requires a concrete unicast IP, nonzero port and no scope ID")]
    InvalidExternalAddress,
    /// A supplied bootstrap address is not a qualified `/p2p` multiaddr.
    #[error("invalid bootstrap multiaddr: {0}")]
    Bootstrap(String),
}

#[derive(NetworkBehaviour)]
struct Behaviour {
    dial_gate: dial_gate::DialGate,
    identify: identify::Behaviour,
    streams: libp2p_stream::Behaviour,
    kad: kad::Behaviour<MemoryStore>,
}

struct Peer {
    addresses: Vec<Multiaddr>,
    retry: Retry,
    supports_link: Option<bool>,
    manual: bool,
    provider: bool,
    session: Option<Session>,
}
impl Peer {
    fn new() -> Self {
        Self {
            addresses: Vec::new(),
            retry: Retry::new(),
            supports_link: None,
            manual: false,
            provider: false,
            session: None,
        }
    }
}
/// Best-effort messages over one Noise-authenticated stream protocol on QUIC.
///
/// The swarm and libp2p types are private. `D` and `S` are the envelope discovery and sync wire
/// types used by `Inbox` to reject malformed or foreign-board envelopes before emitting
/// `Received`. Identity is ephemeral for each constructor call. No pending messages survive a
/// lost stream. The future driver can implement its Link trait as a thin wrapper around
/// `send` and `next_event`.
///
/// Construct and poll this adapter inside a Tokio runtime. Keep polling `next_event` to drive
/// all networking, and call `tick` with monotonic elapsed milliseconds to drive reconnects,
/// peer expiry and rejection logging. No tasks or net thread are spawned by this adapter.
pub struct Libp2pLink<D, S> {
    swarm: Swarm<Behaviour>,
    noise: noise::Config,
    incoming: libp2p_stream::IncomingStreams,
    jobs: FuturesUnordered<Job>,
    notices: mpsc::Receiver<session::Notice>,
    notice_tx: mpsc::Sender<session::Notice>,
    peers: HashMap<LibPeer, Peer>,
    events: VecDeque<LinkEvent>,
    manual_addresses: HashSet<Multiaddr>,
    provider_key: Option<kad::RecordKey>,
    inbox: Inbox,
    now: Time,
    generation: u64,
    listen_addr: SocketAddr,
    wire: PhantomData<fn() -> (D, S)>,
}

impl<D: DeserializeOwned, S: DeserializeOwned> Libp2pLink<D, S> {
    /// Creates a fresh ephemeral identity and binds QUIC to `listen` (port zero is allowed).
    ///
    /// # Errors
    /// Returns a local setup or listener error. A Tokio runtime must be active.
    pub async fn new(board: BoardId, listen: SocketAddr) -> Result<Self, LinkError> {
        Self::new_with_bootstrap(board, listen, &[]).await
    }

    /// Creates a fresh adapter and adds the supplied `/p2p` bootstrap multiaddrs to Kademlia.
    ///
    /// Bootstrap addresses are caller configuration and are never persisted by the adapter.
    ///
    /// # Errors
    /// Returns a setup, listener, or bootstrap-address error. A Tokio runtime must be active.
    pub async fn new_with_bootstrap(
        board: BoardId,
        listen: SocketAddr,
        bootstrap: &[String],
    ) -> Result<Self, LinkError> {
        let key = identity::Keypair::generate_ed25519();
        let local_peer = LibPeer::from_public_key(&key.public());
        let noise = noise::Config::new(&key).map_err(|e| LinkError::Noise(e.to_string()))?;
        let mut kad = kad::Behaviour::new(local_peer, MemoryStore::new(local_peer));
        kad.set_mode(Some(kad::Mode::Server));
        let bootstrap_peers = bootstrap
            .iter()
            .map(|address| parse_bootstrap(address))
            .collect::<Result<Vec<_>, _>>()?;
        for (peer, address) in &bootstrap_peers {
            kad.add_address(peer, address.clone());
        }
        let behaviour = Behaviour {
            dial_gate: dial_gate::DialGate::default(),
            identify: identify::Behaviour::new(identify::Config::new(
                LINK_IDENTIFY.to_owned(),
                key.public(),
            )),
            streams: libp2p_stream::Behaviour::new(),
            kad,
        };
        let incoming = behaviour
            .streams
            .new_control()
            .accept(StreamProtocol::new(LINK_PROTOCOL))
            .map_err(|e| LinkError::Protocol(e.to_string()))?;
        let mut swarm = SwarmBuilder::with_existing_identity(key)
            .with_tokio()
            .with_quic()
            .with_dns()
            .map_err(|e| LinkError::Listen(format!("DNS resolver: {e}")))?
            .with_behaviour(|_| behaviour)
            .map_err(|e| LinkError::Listen(e.to_string()))?
            .build();
        swarm
            .listen_on(Multiaddr::from_socket(listen))
            .map_err(|e| LinkError::Listen(e.to_string()))?;
        let listen_addr = loop {
            match swarm.select_next_some().await {
                SwarmEvent::NewListenAddr { address, .. } => {
                    if let Some(addr) = SocketAddr::from_quic_address(&address) {
                        break addr;
                    }
                }
                SwarmEvent::ListenerError { error, .. }
                | SwarmEvent::ListenerClosed {
                    reason: Err(error), ..
                } => return Err(LinkError::Listen(error.to_string())),
                _ => {}
            }
        };
        if !bootstrap_peers.is_empty() {
            let _ = swarm.behaviour_mut().kad.bootstrap();
        }
        let mut peers = HashMap::new();
        for (id, address) in bootstrap_peers {
            peers
                .entry(id)
                .or_insert_with(Peer::new)
                .addresses
                .push(address);
        }
        let (notice_tx, notices) = mpsc::channel(LINK_QUEUE);
        Ok(Self {
            swarm,
            noise,
            incoming,
            jobs: FuturesUnordered::new(),
            notices,
            notice_tx,
            peers,
            events: VecDeque::new(),
            manual_addresses: HashSet::new(),
            provider_key: None,
            inbox: Inbox::new(board),
            now: Time(0),
            generation: 0,
            listen_addr,
            wire: PhantomData,
        })
    }

    /// This run's identity: the first eight bytes of SHA-256(libp2p `PeerId` bytes), big-endian.
    #[must_use]
    pub fn local_peer_id(&self) -> PeerId {
        PeerId::from_libp2p(*self.swarm.local_peer_id())
    }

    /// The bound QUIC socket address, including the OS-selected port when requested.
    #[must_use]
    pub const fn listen_addr(&self) -> SocketAddr {
        self.listen_addr
    }

    /// The bound QUIC multiaddr qualified with this swarm's peer identity.
    #[must_use]
    pub fn listen_multiaddr(&self) -> String {
        Multiaddr::from_socket(self.listen_addr)
            .with(Protocol::P2p(*self.swarm.local_peer_id()))
            .to_string()
    }

    /// Confirms a QUIC address as reachable by the intended rendezvous peers.
    ///
    /// The caller must establish reachability, including any NAT mapping, before calling.
    /// A bound listener or an Identify observation alone is not confirmation. The address
    /// is included in provider announcements; loopback is suitable only for local peers.
    /// Call before `join_session`. Wildcard listeners are never advertised automatically.
    ///
    /// # Errors
    /// Returns `InvalidExternalAddress` for an unspecified, broadcast or multicast IP,
    /// a zero port, or an IPv6 scope ID that a QUIC multiaddr cannot preserve.
    pub fn confirm_external_address(&mut self, address: SocketAddr) -> Result<(), LinkError> {
        let unsupported_ip = match address {
            SocketAddr::V4(addr) => addr.ip().is_broadcast(),
            SocketAddr::V6(addr) => addr.scope_id() != 0,
        };
        if address.ip().is_unspecified()
            || address.ip().is_multicast()
            || address.port() == 0
            || unsupported_ip
        {
            return Err(LinkError::InvalidExternalAddress);
        }
        self.swarm
            .add_external_address(Multiaddr::from_socket(address));
        Ok(())
    }

    /// Qualifies a manual endpoint for an outbound board session and starts a QUIC dial.
    ///
    /// # Errors
    /// Returns `Dial` if the local swarm cannot start the attempt. Remote failure is asynchronous.
    pub fn connect(&mut self, remote: SocketAddr) -> Result<(), LinkError> {
        let address = Multiaddr::from_socket(remote);
        self.manual_addresses.insert(address.clone());
        dial(&mut self.swarm, address.into()).map_err(|e| LinkError::Dial(e.to_string()))
    }

    /// Announces this peer and searches the DHT for peers using the session code.
    ///
    /// Only the derived hash is placed in Kademlia requests. An optional manual endpoint is
    /// dialed immediately using the existing QUIC connection path; the code remains local.
    /// First call `confirm_external_address` with an address reachable by the intended peers
    /// for provider publication. With only a manual endpoint, lookup and direct dialing work
    /// without confirmation, but this peer does not publish an address-free provider record.
    ///
    /// # Errors
    /// Returns `NoExternalAddress` before any network effects if neither a reachable address
    /// nor a manual endpoint is available, or an error if publication or dialing cannot start.
    pub fn join_session(
        &mut self,
        code: &SessionCode,
        address: Option<&JoinAddress>,
    ) -> Result<(), LinkError> {
        let key = kad::RecordKey::new(ProviderKey::derive(code).as_bytes());
        if self.swarm.external_addresses().next().is_some() {
            self.swarm
                .behaviour_mut()
                .kad
                .start_providing(key.clone())
                .map_err(|error| LinkError::Rendezvous(error.to_string()))?;
        } else if address.is_none() {
            return Err(LinkError::NoExternalAddress);
        }
        if self.provider_key.as_ref() != Some(&key) {
            for peer in self.peers.values_mut() {
                peer.provider = false;
            }
        }
        self.provider_key = Some(key.clone());
        self.swarm.behaviour_mut().kad.get_providers(key);
        if let Some(JoinAddress::Multiaddr(address)) = address {
            let mut address = Multiaddr::from_str(address.as_str())
                .map_err(|error| LinkError::Dial(error.to_string()))?;
            let manual_peer = if let Some(Protocol::P2p(peer)) = address.iter().last() {
                let _ = address.pop();
                self.swarm
                    .behaviour_mut()
                    .kad
                    .add_address(&peer, address.clone());
                let state = self.peers.entry(peer).or_insert_with(Peer::new);
                state.manual = true;
                if !state.addresses.contains(&address) {
                    state.addresses.push(address.clone());
                }
                if self.swarm.is_connected(&peer) {
                    self.open_qualified(peer);
                    return Ok(());
                }
                address = address.with(Protocol::P2p(peer));
                Some(peer)
            } else {
                None
            };
            let mut endpoint = address.clone();
            if matches!(endpoint.iter().last(), Some(Protocol::P2p(_))) {
                endpoint.pop();
            }
            self.manual_addresses.insert(endpoint);
            if let Err(error) = dial(&mut self.swarm, address.into()) {
                if let Some(peer) = manual_peer
                    && !matches!(&error, libp2p::swarm::DialError::DialPeerConditionFalse(_))
                {
                    self.down(peer);
                }
                return Err(LinkError::Dial(error.to_string()));
            }
        }
        Ok(())
    }

    /// Accepts one envelope for the peer's current stream; success does not confirm delivery.
    ///
    /// # Errors
    /// Returns `TooBig`, `Disconnected`, or `Full`. Lost-stream queues are discarded, never replayed.
    pub fn send(&mut self, peer: PeerId, bytes: &[u8]) -> Result<(), SendError> {
        if bytes.len() > MAX_DATAGRAM {
            return Err(SendError::TooBig);
        }
        let session = self
            .peers
            .iter_mut()
            .find_map(|(id, peer_state)| {
                (PeerId::from_libp2p(*id) == peer)
                    .then_some(peer_state.session.as_mut())
                    .flatten()
            })
            .filter(|session| session.announced)
            .ok_or(SendError::Disconnected)?;
        session
            .outgoing
            .try_send(bytes.to_vec())
            .map_err(|e| match e {
                mpsc::error::TrySendError::Full(_) => SendError::Full,
                mpsc::error::TrySendError::Closed(_) => SendError::Disconnected,
            })
    }

    /// How many incoming envelopes were rejected for this T26 reason during this run.
    #[must_use]
    pub fn dropped(&self, reason: Reason) -> u64 {
        self.inbox.dropped(reason)
    }

    /// Drives reconnect backoff (1–30 seconds), two-minute disconnected-peer expiry and logs.
    ///
    /// Supply monotonic elapsed milliseconds. Backwards inputs are clamped to the last tick.
    /// Call regularly even while waiting for incoming events. Live streams are never expired.
    pub fn tick(&mut self, now: Time) {
        self.now = self.now.max(now);
        self.inbox.tick(self.now);
        self.peers.retain(|id, peer| {
            if peer.session.is_some() || !peer.retry.expired(self.now) {
                return true;
            }
            // Forget DHT routing too, so its maintenance cannot resurrect an expired Link peer.
            self.swarm.behaviour_mut().kad.remove_peer(id);
            self.swarm.behaviour_mut().dial_gate.unblock(*id);
            false
        });
        self.reconnect_due();
    }

    fn reconnect_due(&mut self) {
        let mut open = Vec::new();
        for (id, peer) in &mut self.peers {
            let connected = self.swarm.is_connected(id);
            // Do not consume a due retry while an old transport is still closing.
            if (connected && (peer.supports_link.is_none() || peer.session.is_some()))
                || !peer.retry.due(self.now)
            {
                continue;
            }
            if connected {
                open.push(*id);
            } else {
                let dial = DialOpts::peer_id(*id)
                    .addresses(peer.addresses.clone())
                    .extend_addresses_through_behaviour()
                    .build();
                let _ = self::dial(&mut self.swarm, dial);
            }
        }
        for peer in open {
            self.open_qualified(peer);
        }
    }

    /// Drives the swarm until a lifecycle event or validated complete envelope is available.
    ///
    /// Cancellation is safe: partially read frames and pending sends stay in their stream jobs.
    /// Poll again after cancellation to continue. Identify and Noise must complete before `PeerUp`.
    pub async fn next_event(&mut self) -> LinkEvent {
        loop {
            if let Some(event) = self.events.pop_front() {
                return event;
            }
            tokio::select! {
                event = self.swarm.select_next_some() => self.swarm_event(event),
                Some((peer, stream)) = self.incoming.next() => self.start_session(peer, Some(stream)),
                Some(notice) = self.notices.recv() => self.notice(notice),
                Some((peer, generation, finished)) = self.jobs.next(), if !self.jobs.is_empty() => {
                    if finished && let Some(state) = self.peers.get_mut(&peer)
                        && state.session.as_ref().is_some_and(|s| s.generation == generation) {
                        if state.session.as_ref().is_some_and(|s| !s.announced) {
                            // A competing outbound stream can be reset before the preferred
                            // inbound stream arrives. Keep the transport and Identify state.
                            state.session = None;
                            state.retry.down(self.now);
                        } else {
                            self.down(peer);
                            let _ = self.swarm.disconnect_peer_id(peer);
                        }
                    }
                }
            }
        }
    }

    fn swarm_event(&mut self, event: SwarmEvent<BehaviourEvent>) {
        match event {
            SwarmEvent::ConnectionEstablished {
                peer_id: id,
                endpoint,
                ..
            } => {
                self.swarm.behaviour_mut().dial_gate.unblock(id);
                let peer = self.peers.entry(id).or_insert_with(Peer::new);
                // A successful authenticated QUIC connection is contact, even while its
                // whiteboard stream is still negotiating.
                peer.retry.up();
                if let ConnectedPoint::Dialer { mut address, .. } = endpoint {
                    if matches!(address.iter().last(), Some(Protocol::P2p(_))) {
                        address.pop();
                    }
                    peer.manual |= self.manual_addresses.contains(&address);
                    if !peer.addresses.contains(&address) {
                        peer.addresses.push(address);
                    }
                }
            }
            SwarmEvent::ConnectionClosed {
                peer_id: id,
                num_established: 0,
                ..
            } => {
                self.down(id);
                // A tick can arrive after stream loss but before the swarm reports transport
                // closure. Keep that deadline due and dial as soon as closure is processed.
                self.reconnect_due();
            }
            SwarmEvent::OutgoingConnectionError {
                peer_id: Some(id), ..
            } => {
                // An older outbound attempt can fail after this identity recovers inbound.
                if !self.swarm.is_connected(&id)
                    && let Some(peer) = self.peers.get_mut(&id)
                {
                    self.swarm.behaviour_mut().dial_gate.block(id);
                    peer.retry.down(self.now);
                }
            }
            SwarmEvent::Behaviour(BehaviourEvent::Identify(identify::Event::Received {
                peer_id: id,
                info,
                ..
            })) => {
                let Some(peer) = self.peers.get_mut(&id) else {
                    return;
                };
                if !self.swarm.is_connected(&id) {
                    return;
                }
                peer.supports_link = Some(
                    info.protocols
                        .iter()
                        .any(|protocol| protocol == &StreamProtocol::new(LINK_PROTOCOL)),
                );
                for addr in info.listen_addrs {
                    if !peer.addresses.contains(&addr) {
                        peer.addresses.push(addr.clone());
                    }
                }
                self.open_qualified(id);
                self.announce(id);
            }
            SwarmEvent::Behaviour(BehaviourEvent::Kad(event)) => self.kad_event(event),
            _ => {}
        }
    }

    fn kad_event(&mut self, event: kad::Event) {
        if let kad::Event::OutboundQueryProgressed { result, .. } = event {
            match result {
                kad::QueryResult::StartProviding(Ok(announced)) => {
                    log::debug!("provider announcement completed");
                    // The first lookup may finish before this provider reaches the DHT.
                    if self.provider_key.as_ref() == Some(&announced.key) {
                        self.swarm.behaviour_mut().kad.get_providers(announced.key);
                    }
                }
                kad::QueryResult::GetProviders(Ok(kad::GetProvidersOk::FoundProviders {
                    key,
                    providers,
                })) if self.provider_key.as_ref() == Some(&key) => {
                    for peer in providers {
                        if peer == *self.swarm.local_peer_id() {
                            continue;
                        }
                        let dial = DialOpts::peer_id(peer).build();
                        // Like bootstrap peers, retain the first route before dialing. Query
                        // addresses may disappear from Kademlia before a failed dial is retried.
                        let addresses = self
                            .swarm
                            .behaviour_mut()
                            .kad
                            .handle_pending_outbound_connection(
                                dial.connection_id(),
                                Some(peer),
                                &[],
                                libp2p::core::Endpoint::Dialer,
                            )
                            .unwrap_or_default();
                        let state = self.peers.entry(peer).or_insert_with(Peer::new);
                        let was_provider = state.provider;
                        state.provider = true;
                        for address in addresses {
                            if !state.addresses.contains(&address) {
                                state.addresses.push(address);
                            }
                        }
                        if self.swarm.is_connected(&peer) {
                            self.open_qualified(peer);
                            continue;
                        }
                        if was_provider {
                            continue;
                        }
                        if let Err(error) = self.swarm.dial(dial)
                            // A pending Kademlia dial can finish normally; only failure starts backoff.
                            && !matches!(error, libp2p::swarm::DialError::DialPeerConditionFalse(_))
                        {
                            // Synchronous failures do not produce OutgoingConnectionError.
                            self.down(peer);
                        }
                    }
                }
                kad::QueryResult::GetProviders(Ok(
                    kad::GetProvidersOk::FinishedWithNoAdditionalRecord { .. },
                )) => {
                    log::debug!("provider lookup completed");
                }
                _ => {}
            }
        }
    }

    fn open_qualified(&mut self, peer: LibPeer) {
        if self.peers.get(&peer).is_some_and(|state| {
            (state.manual || state.provider) && state.supports_link == Some(true)
        }) {
            self.start_session(peer, None);
        }
    }

    fn start_session(&mut self, peer: LibPeer, inbound: Option<libp2p::Stream>) {
        let Some(state) = self.peers.get_mut(&peer) else {
            return;
        };
        if let Some(session) = &state.session {
            // Either qualified side may open. If both do, retain the lower peer's
            // outbound stream, regardless of which stream finished negotiating first.
            if inbound.is_none() || !session.outbound || self.swarm.local_peer_id() < &peer {
                return;
            }
            session.abort.abort();
        }
        self.generation = self.generation.wrapping_add(1);
        let generation = self.generation;
        let (session, job) = Session::new(
            peer,
            generation,
            inbound,
            self.noise.clone(),
            self.swarm.behaviour().streams.new_control(),
            self.notice_tx.clone(),
        );
        state.session = Some(session);
        self.jobs.push(job);
    }

    fn announce(&mut self, id: LibPeer) {
        let Some(peer) = self.peers.get_mut(&id) else {
            return;
        };
        if let Some(session) = peer
            .session
            .as_mut()
            .filter(|s| s.ready && !s.announced && peer.supports_link.is_some())
        {
            session.announced = true;
            peer.retry.up();
            self.events
                .push_back(LinkEvent::PeerUp(PeerId::from_libp2p(id)));
        }
    }

    fn notice(&mut self, notice: session::Notice) {
        let Some(session) = self
            .peers
            .get_mut(&notice.peer)
            .and_then(|p| p.session.as_mut())
            .filter(|s| s.generation == notice.generation)
        else {
            return;
        };
        match notice.event {
            session::Event::Ready => {
                session.ready = true;
                self.announce(notice.peer);
            }
            session::Event::Frame(bytes) => {
                if self.inbox.accept::<D, S>(&bytes).is_ok() && session.announced {
                    self.events
                        .push_back(LinkEvent::Received(PeerId::from_libp2p(notice.peer), bytes));
                }
            }
        }
    }

    fn down(&mut self, id: LibPeer) {
        if let Some(peer) = self.peers.get_mut(&id) {
            self.swarm.behaviour_mut().dial_gate.block(id);
            if let Some(session) = peer.session.take() {
                session.abort.abort();
                if session.announced {
                    self.events
                        .push_back(LinkEvent::PeerDown(PeerId::from_libp2p(id)));
                }
            }
            peer.supports_link = None;
            peer.retry.down(self.now);
        }
    }
}

// Explicit joins and due retries may dial; background behaviours must respect backoff.
fn dial(swarm: &mut Swarm<Behaviour>, dial: DialOpts) -> Result<(), libp2p::swarm::DialError> {
    swarm
        .behaviour_mut()
        .dial_gate
        .allow_dial(dial.connection_id());
    swarm.dial(dial)
}

// Private extension constructors keep backend-specific conversions out of wb-core's public API.
trait FromLibp2p {
    fn from_libp2p(peer: LibPeer) -> Self;
}

impl FromLibp2p for PeerId {
    fn from_libp2p(peer: LibPeer) -> Self {
        let digest = Sha256::digest(peer.to_bytes());
        let mut prefix = [0; size_of::<u64>()];
        prefix.copy_from_slice(&digest[..size_of::<u64>()]);
        Self(u64::from_be_bytes(prefix))
    }
}

trait FromSocket {
    fn from_socket(socket: SocketAddr) -> Self;
}

impl FromSocket for Multiaddr {
    fn from_socket(socket: SocketAddr) -> Self {
        Self::from(socket.ip())
            .with(Protocol::Udp(socket.port()))
            .with(Protocol::QuicV1)
    }
}

fn parse_bootstrap(value: &str) -> Result<(LibPeer, Multiaddr), LinkError> {
    let mut address =
        Multiaddr::from_str(value).map_err(|error| LinkError::Bootstrap(error.to_string()))?;
    let Some(Protocol::P2p(peer)) = address.pop() else {
        return Err(LinkError::Bootstrap(value.to_owned()));
    };
    Ok((peer, address))
}

trait FromQuicAddress: Sized {
    fn from_quic_address(addr: &Multiaddr) -> Option<Self>;
}

impl FromQuicAddress for SocketAddr {
    fn from_quic_address(addr: &Multiaddr) -> Option<Self> {
        let mut parts = addr.iter();
        let ip = match parts.next()? {
            Protocol::Ip4(ip) => ip.into(),
            Protocol::Ip6(ip) => ip.into(),
            _ => return None,
        };
        let Protocol::Udp(port) = parts.next()? else {
            return None;
        };
        Some(Self::new(ip, port))
    }
}

// R2 exception: injected retry deadlines are private policy; public wire tests cover their integration.
#[cfg(test)]
#[path = "../../tests/link_retry.rs"]
mod tests;
