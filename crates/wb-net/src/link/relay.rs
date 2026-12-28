//! Keeps a reservation on one relay, so peers can reach this one behind its NAT.
use std::collections::VecDeque;

use libp2p::{
    Multiaddr, PeerId, Swarm, core::transport::ListenerId, multiaddr::Protocol,
    swarm::NetworkBehaviour,
};

use crate::config::RELAY_CANDIDATES;

#[derive(Default)]
pub(super) struct Reservation {
    candidates: VecDeque<Multiaddr>,
    listener: Option<ListenerId>,
}

impl Reservation {
    /// Remembers a relay by the address it was dialed at, and uses it if there is none yet.
    pub fn offer<B: NetworkBehaviour>(
        &mut self,
        swarm: &mut Swarm<B>,
        relay: PeerId,
        address: Multiaddr,
    ) {
        let circuit = address
            .with(Protocol::P2p(relay))
            .with(Protocol::P2pCircuit);
        if !self.candidates.contains(&circuit) {
            self.candidates.push_back(circuit);
            if self.candidates.len() > RELAY_CANDIDATES {
                self.candidates.pop_front();
            }
        }
        self.reserve(swarm);
    }

    /// Moves on to the next relay if `listener` was the current reservation.
    pub fn closed<B: NetworkBehaviour>(&mut self, swarm: &mut Swarm<B>, listener: ListenerId) {
        if self.listener == Some(listener) {
            log::info!("relay reservation lost");
            self.listener = None;
            self.reserve(swarm);
        }
    }

    fn reserve<B: NetworkBehaviour>(&mut self, swarm: &mut Swarm<B>) {
        while self.listener.is_none()
            && let Some(circuit) = self.candidates.pop_front()
        {
            match swarm.listen_on(circuit.clone()) {
                Ok(listener) => self.listener = Some(listener),
                Err(error) => log::debug!("cannot listen on {circuit}: {error}"),
            }
        }
    }
}

/// The relay a `/p2p-circuit` address goes through.
pub(super) fn relay_of(address: &Multiaddr) -> Option<PeerId> {
    let mut relay = None;
    for part in address {
        match part {
            Protocol::P2p(peer) => relay = Some(peer),
            Protocol::P2pCircuit => return relay,
            _ => {}
        }
    }
    None
}
