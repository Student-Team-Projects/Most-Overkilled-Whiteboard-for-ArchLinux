//! How a peer is reached: directly, through a relay, or still trying to get off the relay.
use std::collections::HashSet;

use libp2p::swarm::ConnectionId;

use crate::{Time, config::DIRECT_UPGRADE_WAIT_MS};

#[derive(Default)]
pub(super) struct Paths {
    /// Direct connections that Identify has crossed, so the remote side has them open too.
    direct: HashSet<ConnectionId>,
    relayed: HashSet<ConnectionId>,
    upgrade_deadline: Option<Time>,
}

impl Paths {
    /// Records a relayed connection; the first one starts the wait for a direct path.
    pub fn relay_opened(&mut self, connection: ConnectionId, now: Time) {
        if self.direct.is_empty() && self.relayed.is_empty() {
            self.upgrade_deadline = Some(Time(now.0.saturating_add(DIRECT_UPGRADE_WAIT_MS)));
        }
        self.relayed.insert(connection);
    }

    pub fn identified(&mut self, connection: ConnectionId) {
        if !self.relayed.contains(&connection) {
            self.direct.insert(connection);
            self.upgrade_deadline = None;
        }
    }

    pub fn closed(&mut self, connection: ConnectionId) {
        self.direct.remove(&connection);
        self.relayed.remove(&connection);
        if self.relayed.is_empty() {
            self.upgrade_deadline = None;
        }
    }

    /// Settles for the relay. Returns whether a direct path was still awaited.
    pub fn give_up_upgrade(&mut self) -> bool {
        self.upgrade_deadline.take().is_some()
    }

    pub fn upgrade_expired(&self, now: Time) -> bool {
        self.upgrade_deadline
            .is_some_and(|deadline| now >= deadline)
    }

    /// Relayed connections a direct one has replaced.
    pub fn redundant(&self) -> Vec<ConnectionId> {
        if self.direct.is_empty() {
            return Vec::new();
        }
        self.relayed.iter().copied().collect()
    }

    /// Whether a new stream is sure to take the best path: `libp2p-stream` opens it on a random
    /// connection to the peer.
    pub fn settled(&self) -> bool {
        self.upgrade_deadline.is_none() && (self.direct.is_empty() || self.relayed.is_empty())
    }

    pub fn is_direct(&self) -> bool {
        !self.direct.is_empty()
    }
}
