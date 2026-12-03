//! A real DHT record holder, driven explicitly alongside the public adapter.
// Fixture setup failures are test assertions, including exhaustion of randomized setup attempts.
#![allow(clippy::panic, clippy::unwrap_used)]

use std::cmp::Ordering;

use futures::{StreamExt, future::BoxFuture, stream::FuturesUnordered};
use libp2p::{
    Multiaddr, PeerId, StreamProtocol, Swarm, SwarmBuilder,
    core::upgrade::InboundConnectionUpgrade,
    identify, identity,
    kad::{self, store::RecordStore},
    multiaddr::Protocol,
    noise,
    swarm::{NetworkBehaviour, SwarmEvent},
};
use wb_net::{
    LinkEvent,
    config::{LINK_IDENTIFY, LINK_PROTOCOL},
    join::{JoinAddress, JoinCommand},
    rendezvous::SessionCode,
};

use super::{
    config::{
        IDENTITY_ORDERING_ATTEMPTS, LINK_TIMEOUT, LOCAL_LISTEN, OURS, RENDEZVOUS_QUIET,
        RENDEZVOUS_SETTLE,
    },
    link::TestLink,
    provider_store::ProviderStore,
};

#[derive(NetworkBehaviour)]
struct Behaviour {
    identify: identify::Behaviour,
    kad: kad::Behaviour<ProviderStore>,
    streams: libp2p_stream::Behaviour,
}

pub struct Holder {
    swarm: Swarm<Behaviour>,
    pub address: String,
    pub announcements: Vec<kad::ProviderRecord>,
    pub lookups: usize,
    pub provider_responses: usize,
    pub identified: Vec<identify::Info>,
    pub outbound_connections: usize,
    pub closed_connections: usize,
    noise: noise::Config,
    incoming: Option<libp2p_stream::IncomingStreams>,
    handshakes: FuturesUnordered<BoxFuture<'static, noise::Output<libp2p::Stream>>>,
    wires: Vec<noise::Output<libp2p::Stream>>,
}

/// Constructors for participants that join a rendezvous session.
pub struct Participant;

impl Holder {
    pub async fn new() -> Self {
        Self::with_whiteboard_protocol(true).await
    }

    /// Builds a participant bootstrapped to this holder and optionally joined to `code`.
    /// The holder must already be listening; setup failures panic as test failures.
    pub async fn participant(&self, code: Option<&SessionCode>) -> TestLink {
        let mut link =
            TestLink::new_with_bootstrap(OURS, LOCAL_LISTEN, std::slice::from_ref(&self.address))
                .await
                .unwrap();
        link.confirm_external_address(link.listen_addr()).unwrap();
        if let Some(code) = code {
            link.join_session(code, None).unwrap();
        }
        link
    }

    async fn with_whiteboard_protocol(whiteboard: bool) -> Self {
        let key = identity::Keypair::generate_ed25519();
        let peer = key.public().to_peer_id();
        let noise = noise::Config::new(&key).unwrap();
        let mut config = kad::Config::default();
        config.set_record_filtering(kad::StoreInserts::FilterBoth);
        let mut kad = kad::Behaviour::with_config(peer, ProviderStore::new(peer), config);
        kad.set_mode(Some(kad::Mode::Server));
        let behaviour = Behaviour {
            identify: identify::Behaviour::new(identify::Config::new(
                LINK_IDENTIFY.to_owned(),
                key.public(),
            )),
            kad,
            streams: libp2p_stream::Behaviour::new(),
        };
        let incoming = whiteboard.then(|| {
            behaviour
                .streams
                .new_control()
                .accept(StreamProtocol::new(LINK_PROTOCOL))
                .unwrap()
        });
        let mut swarm = SwarmBuilder::with_existing_identity(key)
            .with_tokio()
            .with_quic()
            .with_behaviour(|_| behaviour)
            .unwrap()
            .build();
        swarm
            .listen_on(
                Multiaddr::from(LOCAL_LISTEN.ip())
                    .with(Protocol::Udp(LOCAL_LISTEN.port()))
                    .with(Protocol::QuicV1),
            )
            .unwrap();
        let address = loop {
            if let SwarmEvent::NewListenAddr { address, .. } = swarm.select_next_some().await {
                break address.with(Protocol::P2p(peer)).to_string();
            }
        };
        Self {
            swarm,
            address,
            announcements: Vec::new(),
            lookups: 0,
            provider_responses: 0,
            identified: Vec::new(),
            outbound_connections: 0,
            closed_connections: 0,
            noise,
            incoming,
            handshakes: FuturesUnordered::new(),
            wires: Vec::new(),
        }
    }

    pub async fn step(&mut self) {
        let event = tokio::select! {
            event = self.swarm.select_next_some() => event,
            Some((_, stream)) = async {
                self.incoming.as_mut().unwrap().next().await
            }, if self.incoming.is_some() => {
                let noise = self.noise.clone();
                self.handshakes.push(Box::pin(async move {
                    noise.upgrade_inbound(stream, "/noise").await.unwrap().1
                }));
                return;
            }
            Some(wire) = self.handshakes.next(), if !self.handshakes.is_empty() => {
                self.wires.push(wire);
                return;
            }
        };
        match event {
            SwarmEvent::ConnectionEstablished { endpoint, .. } => {
                if endpoint.is_dialer() {
                    self.outbound_connections += 1;
                }
            }
            SwarmEvent::ConnectionClosed { .. } => self.closed_connections += 1,
            SwarmEvent::Behaviour(BehaviourEvent::Kad(kad::Event::InboundRequest {
                request,
                ..
            })) => match request {
                kad::InboundRequest::AddProvider {
                    record: Some(record),
                } => {
                    self.swarm
                        .behaviour_mut()
                        .kad
                        .store_mut()
                        .add_provider(record.clone())
                        .unwrap();
                    self.announcements.push(record);
                }
                kad::InboundRequest::GetProvider {
                    num_provider_peers, ..
                } => {
                    self.lookups += 1;
                    self.provider_responses += num_provider_peers;
                }
                _ => {}
            },
            SwarmEvent::Behaviour(BehaviourEvent::Identify(identify::Event::Received {
                peer_id,
                info,
                ..
            })) => {
                for address in &info.listen_addrs {
                    self.swarm
                        .behaviour_mut()
                        .kad
                        .add_address(&peer_id, address.clone());
                }
                self.identified.push(info);
            }
            _ => {}
        }
    }

    /// Builds two participants with the requested peer-ID ordering against a fresh holder that
    /// does not register whiteboard streams. The holder and both links are regenerated together
    /// until they match; setup failures panic as test failures.
    pub async fn ordered_kademlia_participants(
        code: &SessionCode,
        ordering: Ordering,
    ) -> (Self, TestLink, TestLink) {
        Self::ordered_participants_with_protocol(code, ordering, false).await
    }

    async fn ordered_participants_with_protocol(
        code: &SessionCode,
        ordering: Ordering,
        whiteboard: bool,
    ) -> (Self, TestLink, TestLink) {
        for _ in 0..IDENTITY_ORDERING_ATTEMPTS {
            let holder = Self::with_whiteboard_protocol(whiteboard).await;
            let mut first = holder.participant(None).await;
            let mut second = holder.participant(None).await;
            let matches = [&first, &second].into_iter().all(|link| {
                let address: Multiaddr = link.listen_multiaddr().parse().unwrap();
                let Some(Protocol::P2p(peer)) = address.iter().last() else {
                    unreachable!("adapter address is peer-qualified");
                };
                peer.cmp(holder.swarm.local_peer_id()) == ordering
            });
            if matches {
                first.join_session(code, None).unwrap();
                second.join_session(code, None).unwrap();
                return (holder, first, second);
            }
        }
        panic!(
            "could not generate two participants with the requested peer-ID ordering after {IDENTITY_ORDERING_ATTEMPTS} attempts"
        );
    }

    /// Waits until a provider announcement and identify info are recorded, then returns the
    /// first announcement in this holder (which may predate `provider`). Times out at
    /// `LINK_TIMEOUT`; the holder and provider must already be running.
    pub async fn published(&mut self, provider: &mut TestLink) -> kad::ProviderRecord {
        tokio::time::timeout(LINK_TIMEOUT, async {
            while self.announcements.is_empty() || self.identified.is_empty() {
                tokio::select! {
                    () = self.step() => {}
                    _ = provider.next_event() => {}
                }
            }
        })
        .await
        .unwrap();
        self.announcements[0].clone()
    }

    /// Drives the holder and provider for `RENDEZVOUS_SETTLE`, ignoring their events.
    /// Both must already be running; expiration of this observation window is expected.
    pub async fn settle(&mut self, provider: &mut TestLink) {
        let _ = tokio::time::timeout(RENDEZVOUS_SETTLE, async {
            loop {
                tokio::select! {
                    () = self.step() => {}
                    _ = provider.next_event() => {}
                }
            }
        })
        .await;
    }

    /// Drives the holder and both links until each observes the other, or panics at
    /// `LINK_TIMEOUT`. Both participants must already have joined the same session.
    pub async fn connect(&mut self, provider: &mut TestLink, consumer: &mut TestLink) {
        tokio::time::timeout(LINK_TIMEOUT, async {
            let (mut provider_up, mut consumer_up) = (false, false);
            while !provider_up || !consumer_up {
                tokio::select! {
                    () = self.step() => {}
                    event = provider.next_event() => provider_up |= event == LinkEvent::PeerUp(consumer.local_peer_id()),
                    event = consumer.next_event() => consumer_up |= event == LinkEvent::PeerUp(provider.local_peer_id()),
                }
            }
        }).await.unwrap();
    }

    /// Drives both participants for `RENDEZVOUS_QUIET` and asserts neither sees the other.
    /// Both links must already be running; any matching `PeerUp` event fails the test.
    pub async fn remain_separate(&mut self, provider: &mut TestLink, consumer: &mut TestLink) {
        let _ = tokio::time::timeout(RENDEZVOUS_QUIET, async {
            loop {
                tokio::select! {
                    () = self.step() => {}
                    event = provider.next_event() => assert_ne!(event, LinkEvent::PeerUp(consumer.local_peer_id())),
                    event = consumer.next_event() => assert_ne!(event, LinkEvent::PeerUp(provider.local_peer_id())),
                }
            }
        }).await;
    }

    /// Keep the record but remove every routing address for this provider.
    pub fn evict(&mut self, record: &kad::ProviderRecord) {
        assert!(
            self.swarm
                .behaviour_mut()
                .kad
                .remove_peer(&record.provider)
                .is_some()
        );
        assert!(!self.contains(record.provider));
        assert_eq!(
            self.swarm
                .behaviour_mut()
                .kad
                .store_mut()
                .providers(&record.key),
            vec![record.clone()]
        );
    }

    /// Returns whether `peer` is currently present in this holder's Kademlia routing table.
    pub fn contains(&mut self, peer: PeerId) -> bool {
        self.swarm.behaviour_mut().kad.kbuckets().any(|bucket| {
            bucket
                .iter()
                .any(|entry| entry.node.key.preimage() == &peer)
        })
    }

    /// Removes and returns all provider lookup keys recorded by this holder.
    pub fn take_lookup_keys(&mut self) -> Vec<kad::RecordKey> {
        self.swarm
            .behaviour_mut()
            .kad
            .store_mut()
            .take_lookup_keys()
    }

    /// Select the adapter as stream opener: the holder only accepts whiteboard streams.
    pub async fn manual_peer() -> (Self, TestLink) {
        loop {
            let holder = Self::new().await;
            let link = TestLink::new(OURS, LOCAL_LISTEN).await.unwrap();
            let adapter: Multiaddr = link.listen_multiaddr().parse().unwrap();
            if let Some(Protocol::P2p(peer)) = adapter.iter().last()
                && peer < *holder.swarm.local_peer_id()
            {
                return (holder, link);
            }
        }
    }

    pub fn listen_addr(&self) -> std::net::SocketAddr {
        let address: Multiaddr = self.address.parse().unwrap();
        let mut parts = address.iter();
        let Some(Protocol::Ip4(ip)) = parts.next() else {
            unreachable!("holder listens on IPv4 localhost");
        };
        let Some(Protocol::Udp(port)) = parts.next() else {
            unreachable!("holder listens on QUIC");
        };
        (ip, port).into()
    }

    /// Remove routing knowledge before cutting transport, so only the adapter can redial.
    pub fn cut(&mut self, adapter: &TestLink) {
        let address: Multiaddr = adapter.listen_multiaddr().parse().unwrap();
        let Some(Protocol::P2p(peer)) = address.iter().last() else {
            unreachable!("adapter address is peer-qualified");
        };
        self.swarm.behaviour_mut().kad.remove_peer(&peer);
        self.swarm.disconnect_peer_id(peer).unwrap();
    }
}

pub fn multiaddr(command: &JoinCommand) -> Option<&str> {
    match command.address()? {
        JoinAddress::Multiaddr(address) => Some(address.as_str()),
    }
}

/// Drives both links until each observes the other, or panics at `LINK_TIMEOUT`.
/// Both links must already be running and configured to discover one another.
pub async fn connected(left: &mut TestLink, right: &mut TestLink) {
    tokio::time::timeout(LINK_TIMEOUT, async {
        let (mut left_up, mut right_up) = (false, false);
        while !left_up || !right_up {
            tokio::select! {
                event = left.next_event() => left_up |= event == LinkEvent::PeerUp(right.local_peer_id()),
                event = right.next_event() => right_up |= event == LinkEvent::PeerUp(left.local_peer_id()),
            }
        }
    }).await.unwrap();
}

/// Drives both links for `RENDEZVOUS_SETTLE`, ignoring their events.
/// Both links must already be running; expiration of this observation window is expected.
pub async fn settle_links(left: &mut TestLink, right: &mut TestLink) {
    let _ = tokio::time::timeout(RENDEZVOUS_SETTLE, async {
        loop {
            tokio::select! {
                _ = left.next_event() => {}
                _ = right.next_event() => {}
            }
        }
    })
    .await;
}

/// Drives both links and a seed until the links observe each other, or panics at `LINK_TIMEOUT`.
/// The links must already be running and able to discover each other through `seed`.
pub async fn connect_through(left: &mut TestLink, seed: &mut TestLink, right: &mut TestLink) {
    tokio::time::timeout(LINK_TIMEOUT, async {
        let (mut left_up, mut right_up) = (false, false);
        while !left_up || !right_up {
            tokio::select! {
                event = left.next_event() => left_up |= event == LinkEvent::PeerUp(right.local_peer_id()),
                _ = seed.next_event() => {}
                event = right.next_event() => right_up |= event == LinkEvent::PeerUp(left.local_peer_id()),
            }
        }
    }).await.unwrap();
}

impl Participant {
    /// Builds a participant using the supplied bootstrap multiaddresses and joins `code`.
    /// Bootstrap entries must be valid; setup failures panic as test failures.
    pub async fn session(bootstrap: &[String], code: &SessionCode) -> TestLink {
        let mut link = TestLink::new_with_bootstrap(OURS, LOCAL_LISTEN, bootstrap)
            .await
            .unwrap();
        link.confirm_external_address(link.listen_addr()).unwrap();
        link.join_session(code, None).unwrap();
        link
    }

    /// Creates a provider and a manually joined seed, optionally confirming the seed's address.
    /// The links must bind successfully; connection setup failures panic as test failures.
    pub async fn manually_joined(confirmed: bool) -> (TestLink, TestLink, SessionCode) {
        let code = SessionCode::new(super::config::RENDEZVOUS_CODE).unwrap();
        let mut provider = Self::session(&[], &code).await;
        let mut seed = TestLink::new(OURS, LOCAL_LISTEN).await.unwrap();
        if confirmed {
            seed.confirm_external_address(seed.listen_addr()).unwrap();
        }
        let command = JoinCommand::parse(&format!(
            "join {} {}",
            code.as_str(),
            provider.listen_addr()
        ))
        .unwrap();
        seed.join_session(command.session_code(), command.address())
            .unwrap();
        connected(&mut provider, &mut seed).await;
        settle_links(&mut provider, &mut seed).await;
        (provider, seed, code)
    }
}
