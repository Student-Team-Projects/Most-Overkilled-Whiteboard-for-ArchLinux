//! Raw QUIC/Noise endpoint shared by integration fixtures and the manual probe.
use std::{error::Error, net::SocketAddr};

use super::config::{RAW_COMMAND_CAPACITY, RAW_STREAM_CAPACITY};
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
use wb_net::config::{LINK_HANDSHAKE_TIMEOUT, LINK_IDENTIFY, LINK_PROTOCOL};

type Failure = Box<dyn Error + Send + Sync>;
/// Noise-authenticated bytes above the negotiated whiteboard stream.
pub type Wire = noise::Output<Stream>;

#[derive(NetworkBehaviour)]
struct Behaviour {
    identify: identify::Behaviour,
    streams: libp2p_stream::Behaviour,
}

/// Owns a raw swarm driver until shutdown or drop; ready streams arrive through `incoming`.
pub struct RawEndpoint {
    /// The bound socket, with its selected port.
    pub addr: SocketAddr,
    /// New authenticated streams, including streams opened after a reconnect.
    pub incoming: mpsc::Receiver<Wire>,
    close: mpsc::Sender<()>,
    driver: JoinHandle<Result<(), Failure>>,
}

impl RawEndpoint {
    /// Binds QUIC and optionally dials a remote, using the supplied identity across reconnects.
    /// `open_session` opens a board stream after transport connection; otherwise it only accepts
    /// streams. Returns setup/listen/dial errors; handshake failures close the incoming channel.
    pub async fn new(
        key: identity::Keypair,
        listen: SocketAddr,
        remote: Option<SocketAddr>,
        open_session: bool,
    ) -> Result<Self, Failure> {
        let noise = noise::Config::new(&key)?;
        let behaviour = Behaviour {
            identify: identify::Behaviour::new(identify::Config::new(
                LINK_IDENTIFY.to_owned(),
                key.public(),
            )),
            streams: libp2p_stream::Behaviour::new(),
        };
        let mut control = behaviour.streams.new_control();
        let mut inbound = control.accept(StreamProtocol::new(LINK_PROTOCOL))?;
        let mut swarm = SwarmBuilder::with_existing_identity(key)
            .with_tokio()
            .with_quic()
            .with_behaviour(|_| behaviour)?
            .build();
        let address = |socket: SocketAddr| {
            libp2p::Multiaddr::from(socket.ip())
                .with(Protocol::Udp(socket.port()))
                .with(Protocol::QuicV1)
        };
        swarm.listen_on(address(listen))?;
        let addr = loop {
            if let SwarmEvent::NewListenAddr { address, .. } = swarm.select_next_some().await
                && let Some(port) = address.iter().find_map(|part| match part {
                    Protocol::Udp(port) => Some(port),
                    _ => None,
                })
            {
                break SocketAddr::new(listen.ip(), port);
            }
        };
        if let Some(remote) = remote {
            swarm.dial(address(remote))?;
        }
        // One ready stream and one explicit disconnect command suffice for the serial scenarios.
        let (sender, incoming) = mpsc::channel(RAW_STREAM_CAPACITY);
        let (close, mut closing) = mpsc::channel(RAW_COMMAND_CAPACITY);
        let driver = tokio::spawn(async move {
            let mut connected = None;
            let mut handshakes = JoinSet::<Result<(), Failure>>::new();
            loop {
                tokio::select! {
                    event = swarm.select_next_some() => {
                        if let SwarmEvent::ConnectionEstablished { peer_id, .. } = event {
                            connected = Some(peer_id);
                            if open_session {
                                let mut control = control.clone();
                                let noise = noise.clone();
                                let sender = sender.clone();
                                handshakes.spawn(async move {
                                    let (_, stream) = tokio::time::timeout(LINK_HANDSHAKE_TIMEOUT, async {
                                        let stream = control.open_stream(peer_id, StreamProtocol::new(LINK_PROTOCOL)).await?;
                                        Ok::<_, Failure>(noise.upgrade_outbound(stream, "/noise").await?)
                                    }).await??;
                                    sender.send(stream).await.map_err(|_| std::io::Error::from(std::io::ErrorKind::BrokenPipe))?;
                                    Ok(())
                                });
                            }
                        }
                    }
                    Some((_, stream)) = inbound.next() => {
                        let noise = noise.clone();
                        let sender = sender.clone();
                        handshakes.spawn(async move {
                            let (_, stream) = tokio::time::timeout(LINK_HANDSHAKE_TIMEOUT, noise.upgrade_inbound(stream, "/noise")).await??;
                            sender.send(stream).await.map_err(|_| std::io::Error::from(std::io::ErrorKind::BrokenPipe))?;
                            Ok(())
                        });
                    }
                    Some(result) = handshakes.join_next(), if !handshakes.is_empty() => { result??; }
                    command = closing.recv() => {
                        if command.is_none() { return Ok(()); }
                        if let Some(peer) = connected.take() { let _ = swarm.disconnect_peer_id(peer); }
                    }
                }
            }
        });
        Ok(Self {
            addr,
            incoming,
            close,
            driver,
        })
    }

    /// Asks the driver to disconnect its current peer, retaining this endpoint and identity.
    /// Returns an error if the driver has already stopped.
    pub async fn disconnect(&self) -> Result<(), Failure> {
        self.close.send(()).await?;
        Ok(())
    }

    /// Aborts and joins the owned driver, reporting any error that ended it first.
    pub async fn shutdown(&mut self) -> Result<(), Failure> {
        self.driver.abort();
        match (&mut self.driver).await {
            Err(error) if error.is_cancelled() => Ok(()),
            Err(error) => Err(error.into()),
            Ok(result) => result,
        }
    }
}

impl Drop for RawEndpoint {
    fn drop(&mut self) {
        self.driver.abort();
    }
}
