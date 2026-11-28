//! A real QUIC peer that can send deliberately invalid wire framing to the opaque adapter.
// Fixture setup failures should stop the test immediately.
#![allow(clippy::unwrap_used)]
use std::net::SocketAddr;

use super::config::{IDENTITY_SEED, LINK_TIMEOUT, LOCAL_LISTEN};
use super::link::TestLink;
use futures::StreamExt;
use libp2p::{
    Stream, StreamProtocol, SwarmBuilder,
    core::upgrade::{InboundConnectionUpgrade, OutboundConnectionUpgrade},
    identify, identity,
    multiaddr::Protocol,
    noise,
    swarm::{NetworkBehaviour, SwarmEvent},
};
use tokio::{
    sync::mpsc,
    task::{JoinHandle, JoinSet},
};
use wb_net::{
    LinkEvent,
    config::{LINK_IDENTIFY, LINK_PROTOCOL},
};

#[derive(NetworkBehaviour)]
struct Behaviour {
    identify: identify::Behaviour,
    streams: libp2p_stream::Behaviour,
}

pub type Wire = noise::Output<Stream>;

pub struct RawPeer {
    pub addr: SocketAddr,
    incoming: mpsc::Receiver<Wire>,
    close: mpsc::Sender<()>,
    driver: JoinHandle<()>,
}

impl RawPeer {
    pub async fn new() -> Self {
        let key = identity::Keypair::ed25519_from_bytes(IDENTITY_SEED).unwrap();
        let peer = key.public().to_peer_id();
        let noise = noise::Config::new(&key).unwrap();
        let behaviour = Behaviour {
            identify: identify::Behaviour::new(identify::Config::new(
                LINK_IDENTIFY.to_owned(),
                key.public(),
            )),
            streams: libp2p_stream::Behaviour::new(),
        };
        let mut control = behaviour.streams.new_control();
        let mut inbound = control.accept(StreamProtocol::new(LINK_PROTOCOL)).unwrap();
        let mut swarm = SwarmBuilder::with_existing_identity(key)
            .with_tokio()
            .with_quic()
            .with_behaviour(|_| behaviour)
            .unwrap()
            .build();
        swarm
            .listen_on(
                libp2p::Multiaddr::from(LOCAL_LISTEN.ip())
                    .with(Protocol::Udp(0))
                    .with(Protocol::QuicV1),
            )
            .unwrap();
        let addr = loop {
            if let SwarmEvent::NewListenAddr { address, .. } = swarm.select_next_some().await {
                let port = address
                    .iter()
                    .find_map(|p| {
                        if let Protocol::Udp(n) = p {
                            Some(n)
                        } else {
                            None
                        }
                    })
                    .unwrap();
                break SocketAddr::new(LOCAL_LISTEN.ip(), port);
            }
        };
        let (sender, incoming) = mpsc::channel(1);
        let (close, mut closing) = mpsc::channel(1);
        let driver = tokio::spawn(async move {
            let mut connected = None;
            let mut handshakes = JoinSet::new();
            loop {
                tokio::select! {
                    event = swarm.select_next_some() => {
                        if let SwarmEvent::ConnectionEstablished { peer_id, .. } = event {
                            connected = Some(peer_id);
                            if peer < peer_id {
                                let mut control = control.clone();
                                let noise = noise.clone();
                                let sender = sender.clone();
                                handshakes.spawn(async move {
                                    let stream = control.open_stream(peer_id, StreamProtocol::new(LINK_PROTOCOL)).await.unwrap();
                                    let (_, stream) = noise.upgrade_outbound(stream, "/noise").await.unwrap();
                                    let _ = sender.send(stream).await;
                                });
                            }
                        }
                    }
                    Some((_, stream)) = inbound.next() => {
                        let noise = noise.clone();
                        let sender = sender.clone();
                        handshakes.spawn(async move {
                            let (_, stream) = noise.upgrade_inbound(stream, "/noise").await.unwrap();
                            let _ = sender.send(stream).await;
                        });
                    }
                    Some(result) = handshakes.join_next(), if !handshakes.is_empty() => { result.unwrap(); }
                    Some(()) = closing.recv() => {
                        if let Some(peer) = connected.take() { let _ = swarm.disconnect_peer_id(peer); }
                    }
                }
            }
        });
        Self {
            addr,
            incoming,
            close,
            driver,
        }
    }

    pub async fn connected(&mut self, link: &mut TestLink) -> Wire {
        tokio::time::timeout(LINK_TIMEOUT, async {
            let mut stream = None;
            let mut up = false;
            while !up || stream.is_none() {
                tokio::select! {
                    next = self.incoming.recv(), if stream.is_none() => stream = next,
                    event = link.next_event(), if !up => { assert!(matches!(event, LinkEvent::PeerUp(_)), "{event:?}"); up = true; }
                }
            }
            stream.unwrap()
        }).await.unwrap()
    }

    pub async fn disconnect(&self) {
        self.close.send(()).await.unwrap();
    }
}

impl Drop for RawPeer {
    fn drop(&mut self) {
        self.driver.abort();
    }
}
