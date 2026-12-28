//! A public node as the internet has them: DHT server, circuit relay and `AutoNAT` server.
use std::{error::Error, net::SocketAddr};

use futures::StreamExt;
use libp2p::{
    Multiaddr, Swarm, SwarmBuilder, autonat, identify, identity,
    kad::{self, store::MemoryStore},
    multiaddr::Protocol,
    relay,
    swarm::{NetworkBehaviour, SwarmEvent, behaviour::toggle::Toggle},
};
use wb_net::config::LINK_IDENTIFY;

type Failure = Box<dyn Error + Send + Sync>;

#[derive(NetworkBehaviour)]
struct Behaviour {
    identify: identify::Behaviour,
    kad: kad::Behaviour<MemoryStore>,
    relay: relay::Behaviour,
    autonat: Toggle<autonat::v2::server::Behaviour>,
}

pub struct RelayNode {
    swarm: Swarm<Behaviour>,
    /// Where peers reach this node, as a bootstrap multiaddr.
    pub address: String,
}

impl RelayNode {
    /// Listens on `listen`, which must be the address peers use: it goes into reservations.
    pub async fn new(listen: SocketAddr, autonat: bool) -> Result<Self, Failure> {
        let key = identity::Keypair::generate_ed25519();
        let peer = key.public().to_peer_id();
        let mut kad = kad::Behaviour::new(peer, MemoryStore::new(peer));
        kad.set_mode(Some(kad::Mode::Server));
        let behaviour = Behaviour {
            identify: identify::Behaviour::new(identify::Config::new(
                LINK_IDENTIFY.to_owned(),
                key.public(),
            )),
            kad,
            relay: relay::Behaviour::new(peer, relay::Config::default()),
            autonat: autonat.then(autonat::v2::server::Behaviour::default).into(),
        };
        let mut swarm = SwarmBuilder::with_existing_identity(key)
            .with_tokio()
            .with_quic()
            .with_behaviour(|_| behaviour)?
            .build();
        swarm.listen_on(
            Multiaddr::from(listen.ip())
                .with(Protocol::Udp(listen.port()))
                .with(Protocol::QuicV1),
        )?;
        let address = loop {
            if let SwarmEvent::NewListenAddr { address, .. } = swarm.select_next_some().await {
                break address;
            }
        };
        swarm.add_external_address(address.clone());
        Ok(Self {
            swarm,
            address: address.with(Protocol::P2p(peer)).to_string(),
        })
    }

    /// Serves peers until dropped.
    pub async fn run(&mut self) {
        loop {
            self.swarm.select_next_some().await;
        }
    }
}
