//! Keep behaviour-initiated outbound dials behind the Link retry policy.
use std::{
    collections::HashSet,
    convert::Infallible,
    task::{Context, Poll},
};

use libp2p::{
    Multiaddr, PeerId,
    core::{Endpoint, transport::PortUse},
    swarm::{
        ConnectionDenied, ConnectionId, FromSwarm, NetworkBehaviour, THandler, THandlerInEvent,
        THandlerOutEvent, ToSwarm, dummy,
    },
};
use thiserror::Error;

#[derive(Debug, Error)]
#[error("peer is waiting for a Link retry")]
struct WaitingForRetry;

#[derive(Default)]
pub(super) struct DialGate {
    blocked: HashSet<PeerId>,
    allowed: HashSet<ConnectionId>,
}

impl DialGate {
    pub fn block(&mut self, peer: PeerId) {
        self.blocked.insert(peer);
    }

    pub fn unblock(&mut self, peer: PeerId) {
        self.blocked.remove(&peer);
    }

    pub fn allow_dial(&mut self, connection: ConnectionId) {
        self.allowed.insert(connection);
    }
}

impl NetworkBehaviour for DialGate {
    type ConnectionHandler = dummy::ConnectionHandler;
    type ToSwarm = Infallible;

    fn handle_pending_outbound_connection(
        &mut self,
        connection: ConnectionId,
        peer: Option<PeerId>,
        _: &[Multiaddr],
        _: Endpoint,
    ) -> Result<Vec<Multiaddr>, ConnectionDenied> {
        if peer.is_some_and(|peer| self.blocked.contains(&peer))
            && !self.allowed.contains(&connection)
        {
            return Err(ConnectionDenied::new(WaitingForRetry));
        }
        Ok(Vec::new())
    }

    fn handle_established_inbound_connection(
        &mut self,
        _: ConnectionId,
        _: PeerId,
        _: &Multiaddr,
        _: &Multiaddr,
    ) -> Result<THandler<Self>, ConnectionDenied> {
        Ok(dummy::ConnectionHandler)
    }

    fn handle_established_outbound_connection(
        &mut self,
        connection: ConnectionId,
        peer: PeerId,
        _: &Multiaddr,
        _: Endpoint,
        _: PortUse,
    ) -> Result<THandler<Self>, ConnectionDenied> {
        // Also catch a dial that was already in flight when the stream went down.
        let allowed = self.allowed.remove(&connection);
        if self.blocked.contains(&peer) && !allowed {
            return Err(ConnectionDenied::new(WaitingForRetry));
        }
        Ok(dummy::ConnectionHandler)
    }

    fn on_swarm_event(&mut self, event: FromSwarm) {
        if let FromSwarm::DialFailure(failure) = event {
            self.allowed.remove(&failure.connection_id);
        }
    }

    fn on_connection_handler_event(
        &mut self,
        _: PeerId,
        _: ConnectionId,
        event: THandlerOutEvent<Self>,
    ) {
        match event {}
    }

    fn poll(&mut self, _: &mut Context<'_>) -> Poll<ToSwarm<Infallible, THandlerInEvent<Self>>> {
        Poll::Pending
    }
}
