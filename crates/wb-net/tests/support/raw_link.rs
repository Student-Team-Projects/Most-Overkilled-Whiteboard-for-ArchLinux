//! Adapter-facing fixtures around the shared raw QUIC/Noise endpoint.
// Fixture setup failures should stop the test immediately.
#![allow(clippy::unwrap_used, clippy::panic)]
use std::net::SocketAddr;

use futures::{AsyncReadExt, AsyncWriteExt};

use super::config::{self, IDENTITY_SEED, LINK_TIMEOUT, LOCAL_LISTEN, UDP_PROBE_BUFFER};
use super::link::TestLink;
#[path = "raw_endpoint.rs"]
mod raw_endpoint;
use raw_endpoint::{RawEndpoint, Wire};
use wb_net::LinkEvent;

pub struct RawPeer {
    pub addr: SocketAddr,
    endpoint: RawEndpoint,
}

impl RawPeer {
    pub async fn new() -> Self {
        Self::start(None).await
    }
    pub async fn dialing(remote: SocketAddr) -> Self {
        Self::start(Some(remote)).await
    }
    async fn start(remote: Option<SocketAddr>) -> Self {
        let key = libp2p::identity::Keypair::ed25519_from_bytes(IDENTITY_SEED).unwrap();
        let endpoint = RawEndpoint::new(key, LOCAL_LISTEN, remote, false)
            .await
            .unwrap();
        Self {
            addr: endpoint.addr,
            endpoint,
        }
    }
    pub async fn connected(&mut self, link: &mut TestLink) -> Wire {
        tokio::time::timeout(LINK_TIMEOUT, async {
            let mut stream = None;
            let mut up = false;
            while !up || stream.is_none() {
                tokio::select! {
                    next = self.endpoint.incoming.recv(), if stream.is_none() => stream = next,
                    event = link.next_event(), if !up => { assert!(matches!(event, LinkEvent::PeerUp(_)), "{event:?}"); up = true; }
                }
            }
            stream.unwrap()
        }).await.unwrap()
    }
    pub async fn disconnect(&self) {
        self.endpoint.disconnect().await.unwrap();
    }
    pub async fn shutdown(&mut self) {
        self.endpoint.shutdown().await.unwrap();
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

/// Reads a raw frame independently of the production codec; the caller owns its timeout.
pub async fn read_frame(stream: &mut Wire) -> Vec<u8> {
    let mut prefix = [0; size_of::<u16>()];
    stream.read_exact(&mut prefix).await.unwrap();
    let mut bytes = vec![0; usize::from(u16::from_be_bytes(prefix))];
    stream.read_exact(&mut bytes).await.unwrap();
    bytes
}

/// Writes and flushes an independent raw frame; the caller owns its timeout.
pub async fn write_frame(stream: &mut Wire, bytes: &[u8]) {
    stream
        .write_all(&u16::try_from(bytes.len()).unwrap().to_be_bytes())
        .await
        .unwrap();
    stream.write_all(bytes).await.unwrap();
    stream.flush().await.unwrap();
}
