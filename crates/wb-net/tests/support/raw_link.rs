//! A real QUIC peer that can send deliberately invalid wire framing to the opaque adapter.
// Fixture setup failures should stop the test immediately.
#![allow(clippy::unwrap_used, clippy::panic)]
use std::net::SocketAddr;

use super::config::{
    IDENTITY_SEED, LINK_TIMEOUT, LOCAL_LISTEN, RAW_COMMAND_CAPACITY, RAW_STREAM_CAPACITY,
    UDP_PROBE_BUFFER,
};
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
        Self::start(None).await
    }

    pub async fn dialing(remote: SocketAddr) -> Self {
        Self::start(Some(remote)).await
    }

    async fn start(remote: Option<SocketAddr>) -> Self {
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
                    .with(Protocol::Udp(LOCAL_LISTEN.port()))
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
        if let Some(remote) = remote {
            swarm
                .dial(
                    libp2p::Multiaddr::from(remote.ip())
                        .with(Protocol::Udp(remote.port()))
                        .with(Protocol::QuicV1),
                )
                .unwrap();
        }
        let (sender, incoming) = mpsc::channel(RAW_STREAM_CAPACITY);
        let (close, mut closing) = mpsc::channel(RAW_COMMAND_CAPACITY);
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

    pub async fn shutdown(&mut self) {
        self.driver.abort();
        assert!((&mut self.driver).await.unwrap_err().is_cancelled());
    }
}

impl Drop for RawPeer {
    fn drop(&mut self) {
        self.driver.abort();
    }
}

/// Occupies the old listener and observes real outbound QUIC attempts without answering.
pub struct DialProbe(tokio::net::UdpSocket);

impl DialProbe {
    pub async fn new(addr: SocketAddr) -> Self {
        let socket = tokio::time::timeout(LINK_TIMEOUT, async {
            loop {
                match std::net::UdpSocket::bind(addr) {
                    Ok(socket) => break socket,
                    Err(error) if error.kind() == std::io::ErrorKind::AddrInUse => {
                        tokio::time::sleep(super::config::SOCKET_RELEASE_POLL).await;
                    }
                    Err(error) => panic!("cannot bind dial probe: {error}"),
                }
            }
        })
        .await
        .unwrap();
        socket.set_nonblocking(true).unwrap();
        Self(tokio::net::UdpSocket::from_std(socket).unwrap())
    }

    pub async fn attempt(&self, link: &mut TestLink) {
        let mut buffer = vec![0; UDP_PROBE_BUFFER];
        tokio::time::timeout(LINK_TIMEOUT, async {
            tokio::select! {
                packet = self.0.recv_from(&mut buffer) => { packet.unwrap(); }
                event = link.next_event() => panic!("unexpected lifecycle event: {event:?}"),
            }
        })
        .await
        .unwrap();
    }

    pub async fn quiet(&self, link: &mut TestLink) {
        let mut buffer = vec![0; UDP_PROBE_BUFFER];
        assert!(
            tokio::time::timeout(super::config::LINK_QUIET, async {
                tokio::select! {
                    packet = self.0.recv_from(&mut buffer) => panic!("unexpected dial: {packet:?}"),
                    event = link.next_event() => panic!("unexpected lifecycle event: {event:?}"),
                }
            })
            .await
            .is_err()
        );
    }

    pub async fn finish_attempt(&self, link: &mut TestLink) {
        assert!(
            tokio::time::timeout(super::config::DIAL_SETTLE, link.next_event())
                .await
                .is_err()
        );
        let mut buffer = vec![0; UDP_PROBE_BUFFER];
        while self.0.try_recv_from(&mut buffer).is_ok() {}
    }
}
