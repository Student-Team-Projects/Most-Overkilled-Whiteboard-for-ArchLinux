//! A real DHT record holder, driven explicitly alongside the public adapter.
// Fixture setup failures are test assertions.
#![allow(clippy::unwrap_used)]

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
    config::{LINK_TIMEOUT, LOCAL_LISTEN, OURS, RENDEZVOUS_QUIET, RENDEZVOUS_SETTLE},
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
    noise: noise::Config,
    incoming: libp2p_stream::IncomingStreams,
    handshakes: FuturesUnordered<BoxFuture<'static, super::raw_link::Wire>>,
    wires: Vec<super::raw_link::Wire>,
}

impl Holder {
    pub async fn new() -> Self {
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
        let incoming = behaviour
            .streams
            .new_control()
            .accept(StreamProtocol::new(LINK_PROTOCOL))
            .unwrap();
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
            noise,
            incoming,
            handshakes: FuturesUnordered::new(),
            wires: Vec::new(),
        }
    }

    pub async fn step(&mut self) {
        let event = tokio::select! {
            event = self.swarm.select_next_some() => event,
            Some((_, stream)) = self.incoming.next() => {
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

    pub fn contains(&mut self, peer: PeerId) -> bool {
        self.swarm.behaviour_mut().kad.kbuckets().any(|bucket| {
            bucket
                .iter()
                .any(|entry| entry.node.key.preimage() == &peer)
        })
    }

    pub fn take_lookup_keys(&mut self) -> Vec<kad::RecordKey> {
        self.swarm
            .behaviour_mut()
            .kad
            .store_mut()
            .take_lookup_keys()
    }
}

pub async fn participant(holder: &Holder, code: Option<&SessionCode>) -> TestLink {
    let mut link =
        TestLink::new_with_bootstrap(OURS, LOCAL_LISTEN, std::slice::from_ref(&holder.address))
            .await
            .unwrap();
    link.confirm_external_address(link.listen_addr()).unwrap();
    if let Some(code) = code {
        link.join_session(code, None).unwrap();
    }
    link
}

pub fn multiaddr(command: &JoinCommand) -> Option<&str> {
    match command.address()? {
        JoinAddress::Multiaddr(address) => Some(address.as_str()),
    }
}
