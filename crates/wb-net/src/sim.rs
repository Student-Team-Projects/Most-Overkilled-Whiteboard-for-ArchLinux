//! The simulated link: an in-memory network with seeded faults, for deterministic protocol runs.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use rand::{Rng, SeedableRng};
use rand_chacha::ChaCha8Rng;
use wb_core::PeerId;

use crate::{LinkEvent, SendError, Time, config::MAX_DATAGRAM};

/// How the simulated network mistreats messages. The default is a perfect network.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Chaos {
    /// Chance that an accepted message is lost, from 0 to 1.
    pub loss: f64,
    /// Chance that a message that is not lost arrives twice, from 0 to 1.
    pub duplicate: f64,
    /// Milliseconds every message takes at least.
    pub latency: u64,
    /// Most extra milliseconds a message takes, drawn uniformly per copy; this reorders messages.
    pub jitter: u64,
}

/// An in-memory network for one deterministic run; clones are handles to the same network.
///
/// Every peer that joined is connected to every other peer on its side of the partition. Time
/// moves only by `advance_to`, and all randomness comes from the seed, so the same seed, chaos
/// and calls give the same events on every machine.
#[derive(Debug, Clone)]
pub struct SimNet(Rc<RefCell<Network>>);

/// One peer's link on a `SimNet`, with the `send` and events of the real link.
///
/// A message is delivered whole or not at all; it may be lost, repeated or overtaken by a later
/// one. The send queue is never full. Dropping the handle unregisters this peer, discards pending
/// messages to and from it, and queues one `PeerDown` for each connected neighbour.
#[derive(Debug)]
pub struct Sim {
    net: SimNet,
    me: PeerId,
}

/// Events on their way to one peer, by due time and then by the order they were queued in.
type Inbox = BTreeMap<(Time, u64), LinkEvent>;

#[derive(Debug)]
struct Network {
    rng: ChaCha8Rng,
    chaos: Chaos,
    now: Time,
    /// Events queued so far; numbers each event to keep equal due times in queue order.
    queued: u64,
    /// Highest peer id allocated; departures never make an id available again.
    last_peer: u64,
    inboxes: BTreeMap<PeerId, Inbox>,
    /// One side of the partition; empty when the network is whole.
    cut_off: BTreeSet<PeerId>,
}

impl SimNet {
    /// A whole network at time 0 with no peers, whose faults are drawn from `seed`.
    #[must_use]
    pub fn new(seed: u64, chaos: Chaos) -> Self {
        Self(Rc::new(RefCell::new(Network {
            rng: ChaCha8Rng::seed_from_u64(seed),
            chaos,
            now: Time(0),
            queued: 0,
            last_peer: 0,
            inboxes: BTreeMap::new(),
            cut_off: BTreeSet::new(),
        })))
    }

    /// Adds a peer with a fresh id, outside the cut-off side of a partition. It and every peer
    /// it is connected to get a `PeerUp` for each other.
    #[must_use]
    pub fn join(&self) -> Sim {
        Sim {
            net: self.clone(),
            me: self.0.borrow_mut().join(),
        }
    }

    /// The current time.
    #[must_use]
    pub fn now(&self) -> Time {
        self.0.borrow().now
    }

    /// Moves the clock to `now`; it never moves back.
    pub fn advance_to(&self, now: Time) {
        let mut net = self.0.borrow_mut();
        net.now = net.now.max(now);
    }

    /// When the earliest event no peer has taken yet is due, or `None` if nothing is on its way.
    #[must_use]
    pub fn next_arrival(&self) -> Option<Time> {
        let net = self.0.borrow();
        let first_due = |inbox: &Inbox| inbox.keys().next().map(|(due, _)| *due);
        net.inboxes.values().filter_map(first_due).min()
    }

    /// Changes the faults for messages sent from now on.
    pub fn set_chaos(&self, chaos: Chaos) {
        self.0.borrow_mut().chaos = chaos;
    }

    /// Splits the network in two: `side` and everyone else. Replaces any earlier partition; ids
    /// that never joined are ignored.
    ///
    /// Two peers that end up on different sides get a `PeerDown` for each other, messages still
    /// on their way between them are lost, and sending fails with `Disconnected`. Two peers that
    /// end up together again get a `PeerUp` for each other.
    pub fn partition(&self, side: &[PeerId]) {
        self.0
            .borrow_mut()
            .partition(side.iter().copied().collect());
    }

    /// Joins the network back together; peers that were apart get a `PeerUp` for each other.
    pub fn heal(&self) {
        self.partition(&[]);
    }
}

impl Sim {
    /// This peer's id on its network.
    #[must_use]
    pub fn local_peer_id(&self) -> PeerId {
        self.me
    }

    /// Accepts one message for `peer`; success does not mean it arrives.
    ///
    /// # Errors
    ///
    /// `TooBig` for more than 1200 bytes; `Disconnected` if `peer` is this peer, departed, never joined or
    /// is on the other side of the partition.
    pub fn send(&mut self, peer: PeerId, bytes: &[u8]) -> Result<(), SendError> {
        self.net.0.borrow_mut().send(self.me, peer, bytes)
    }

    /// When this peer’s earliest unconsumed event is due, or `None` if its inbox is empty.
    #[must_use]
    pub fn next_arrival(&self) -> Option<Time> {
        self.net
            .0
            .borrow()
            .inboxes
            .get(&self.me)?
            .keys()
            .next()
            .map(|(due, _)| *due)
    }

    /// Takes the next event that is due, or `None`; never waits, since time moves only by
    /// `SimNet::advance_to`.
    pub fn poll_event(&mut self) -> Option<LinkEvent> {
        let mut net = self.net.0.borrow_mut();
        let now = net.now;
        let first = net.inboxes.get_mut(&self.me)?.first_entry()?;
        (first.key().0 <= now).then(|| first.remove())
    }
}

impl Drop for Sim {
    fn drop(&mut self) {
        self.net.0.borrow_mut().depart(self.me);
    }
}

impl Network {
    fn depart(&mut self, peer: PeerId) {
        let neighbours: Vec<_> = self
            .inboxes
            .keys()
            .copied()
            .filter(|other| self.connected(peer, *other))
            .collect();
        self.inboxes.remove(&peer);
        self.cut_off.remove(&peer);
        for inbox in self.inboxes.values_mut() {
            inbox
                .retain(|_, event| !matches!(event, LinkEvent::Received(from, _) if *from == peer));
        }
        for neighbour in neighbours {
            self.queue(neighbour, self.now, LinkEvent::PeerDown(peer));
        }
    }

    fn join(&mut self) -> PeerId {
        self.last_peer += 1;
        let me = PeerId(self.last_peer);
        let others: Vec<PeerId> = self.inboxes.keys().copied().collect();
        self.inboxes.insert(me, Inbox::new());
        for other in others {
            if self.connected(me, other) {
                self.queue(other, self.now, LinkEvent::PeerUp(me));
                self.queue(me, self.now, LinkEvent::PeerUp(other));
            }
        }
        me
    }

    fn connected(&self, a: PeerId, b: PeerId) -> bool {
        a != b
            && self.inboxes.contains_key(&a)
            && self.inboxes.contains_key(&b)
            && self.cut_off.contains(&a) == self.cut_off.contains(&b)
    }

    fn queue(&mut self, to: PeerId, due: Time, event: LinkEvent) {
        self.queued += 1;
        if let Some(inbox) = self.inboxes.get_mut(&to) {
            inbox.insert((due, self.queued), event);
        }
    }

    fn partition(&mut self, mut side: BTreeSet<PeerId>) {
        side.retain(|peer| self.inboxes.contains_key(peer));
        let before = std::mem::replace(&mut self.cut_off, side);
        let peers: Vec<PeerId> = self.inboxes.keys().copied().collect();
        for &a in &peers {
            for &b in peers.iter().filter(|b| **b != a) {
                let was = before.contains(&a) == before.contains(&b);
                let is = self.cut_off.contains(&a) == self.cut_off.contains(&b);
                if was && !is {
                    if let Some(inbox) = self.inboxes.get_mut(&a) {
                        inbox.retain(
                            |_, event| !matches!(event, LinkEvent::Received(from, _) if *from == b),
                        );
                    }
                    self.queue(a, self.now, LinkEvent::PeerDown(b));
                } else if !was && is {
                    self.queue(a, self.now, LinkEvent::PeerUp(b));
                }
            }
        }
    }

    fn send(&mut self, from: PeerId, to: PeerId, bytes: &[u8]) -> Result<(), SendError> {
        if bytes.len() > MAX_DATAGRAM {
            return Err(SendError::TooBig);
        }
        if !self.connected(from, to) {
            return Err(SendError::Disconnected);
        }
        if self.chance(self.chaos.loss) {
            return Ok(());
        }
        let copies = if self.chance(self.chaos.duplicate) {
            2
        } else {
            1
        };
        for _ in 0..copies {
            let jitter = self.rng.random_range(0..=self.chaos.jitter);
            let delay = self.chaos.latency.saturating_add(jitter);
            let due = Time(self.now.0.saturating_add(delay));
            self.queue(to, due, LinkEvent::Received(from, bytes.to_vec()));
        }
        Ok(())
    }

    /// True with probability `p`; a `p` outside 0..=1 acts as 0 or 1.
    fn chance(&mut self, p: f64) -> bool {
        self.rng.random::<f64>() < p
    }
}
