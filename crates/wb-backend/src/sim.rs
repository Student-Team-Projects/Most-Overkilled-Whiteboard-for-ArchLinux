//! Deterministic in-process simulation: several peers edit one board over a simulated network.

use rand::{Rng, SeedableRng};
use rand_chacha::ChaCha8Rng;
use thiserror::Error;
use wb_core::{Board, CodecError, PeerId, TombstoneBoard, WorldPos};
use wb_net::{Chaos, EncodeError, Sim, SimNet, Time};

use crate::board::local_board::SimpleLocalBoard;
use crate::config::{
    SIM_AREA, SIM_BOARD, SIM_COLOR, SIM_DRAW_PERCENT, SIM_EDIT_INTERVAL_MS, SIM_EDIT_STREAM,
    SIM_ERASE_PERCENT, SIM_ERASE_REACH, SIM_PERCENT, SIM_STROKE_WIDTH,
};
use crate::session::board_sync::BoardSync;

/// A random edit could not be made or published.
#[derive(Debug, Error)]
pub enum SimError {
    /// A drawn stroke did not encode.
    #[error("stroke did not encode: {0}")]
    Codec(#[from] CodecError),
    /// An op did not fit a packet.
    #[error("op did not fit a packet: {0}")]
    Encode(#[from] EncodeError),
}

/// Peers on one simulated network, each with its own board replica and `BoardSync`, driven on
/// one thread with one clock.
///
/// Peers draw, erase and add pages at random; ops travel through the real sync protocol over
/// `Sim` links with seeded faults. The same seed, peer count, chaos and calls give the same
/// boards on every machine.
#[derive(Debug)]
pub struct Simulation {
    net: SimNet,
    rng: ChaCha8Rng,
    peers: Vec<Peer>,
    ops_made: usize,
}

#[derive(Debug)]
struct Peer {
    link: Sim,
    sync: BoardSync,
    board: SimpleLocalBoard,
    /// Ops on this peer's board: its own and each one received for the first time.
    ops_held: usize,
}

impl Simulation {
    /// `peers` connected peers with empty boards; the network's faults and the edits both come
    /// from `seed`.
    #[must_use]
    pub fn new(seed: u64, peers: usize, chaos: Chaos) -> Self {
        let net = SimNet::new(seed, chaos);
        let peers = (0..peers)
            .map(|_| {
                let link = net.join();
                let me = link.local_peer_id();
                Peer {
                    link,
                    sync: BoardSync::new(SIM_BOARD, me),
                    board: SimpleLocalBoard::new(me),
                    ops_held: 0,
                }
            })
            .collect();
        // Another stream of the same seed, so edits are not tied to the network's fault draws.
        let mut rng = ChaCha8Rng::seed_from_u64(seed);
        rng.set_stream(SIM_EDIT_STREAM);
        Self {
            net,
            rng,
            peers,
            ops_made: 0,
        }
    }

    /// The network, for changing its faults and partitioning it; call `settle` afterwards to
    /// let the peers react. A handle joined externally is driven by its caller, not by this
    /// simulation; `settle` leaves its inbox alone.
    #[must_use]
    pub fn net(&self) -> &SimNet {
        &self.net
    }

    /// The peers' ids, in the order of `boards`.
    #[must_use]
    pub fn peers(&self) -> Vec<PeerId> {
        let ids = self.peers.iter().map(|peer| peer.link.local_peer_id());
        ids.collect()
    }

    /// Every peer's board replica.
    pub fn boards(&self) -> impl Iterator<Item = &TombstoneBoard> {
        self.peers.iter().map(|peer| peer.board.board())
    }

    /// How many ops the peers have made so far, all together.
    #[must_use]
    pub fn ops_made(&self) -> usize {
        self.ops_made
    }

    /// For each peer, how many of the ops made so far its board does not have.
    #[must_use]
    pub fn ops_missing(&self) -> Vec<usize> {
        let missing = |peer: &Peer| self.ops_made.saturating_sub(peer.ops_held);
        self.peers.iter().map(missing).collect()
    }

    /// Whether every peer's board has the same state.
    #[must_use]
    pub fn converged(&self) -> bool {
        let mut hashes = self.boards().map(Board::state_hash);
        hashes
            .next()
            .is_none_or(|first| hashes.all(|hash| hash == first))
    }

    /// Makes `edits` random edits, one every `SIM_EDIT_INTERVAL_MS`, each by a random peer, and
    /// delivers what is due in between. Messages still on their way stay there.
    ///
    /// # Errors
    ///
    /// An edit could not be made or published; the run stops there.
    pub fn run(&mut self, edits: usize) -> Result<(), SimError> {
        for _ in 0..edits {
            self.edit()?;
            let now = self.net.now().0.saturating_add(SIM_EDIT_INTERVAL_MS);
            self.net.advance_to(Time(now));
            self.exchange();
        }
        Ok(())
    }

    /// Moves the clock from arrival to arrival until the managed peers have no events or
    /// sends left. Arrivals for external handles are left for their owners to consume and
    /// cannot keep this method running.
    pub fn settle(&mut self) {
        self.exchange();
        while let Some(due) = self
            .peers
            .iter()
            .filter_map(|peer| peer.link.next_arrival())
            .min()
        {
            self.net.advance_to(due);
            self.exchange();
        }
    }

    /// Drops and restores every connection, so every pair of peers starts full-log catch-up.
    /// Call `settle` afterwards to let it finish.
    pub fn reconnect(&mut self) {
        for peer in self.peers() {
            self.net.partition(&[peer]);
        }
        self.net.heal();
    }

    /// One random peer draws a stroke, erases around a point or adds a page, and publishes the
    /// ops that made.
    fn edit(&mut self) -> Result<(), SimError> {
        if self.peers.is_empty() {
            return Ok(());
        }
        let author = self.rng.random_range(0..self.peers.len());
        let peer = &mut self.peers[author];
        let mut point = || {
            WorldPos::new(
                self.rng.random_range(0..SIM_AREA),
                self.rng.random_range(0..SIM_AREA),
            )
        };
        let (from, to) = (point(), point());
        let kind = self.rng.random_range(0..SIM_PERCENT);
        if kind < SIM_DRAW_PERCENT {
            peer.board
                .add_stroke(&[from, to], SIM_COLOR, SIM_STROKE_WIDTH)?;
        } else if kind < SIM_DRAW_PERCENT + SIM_ERASE_PERCENT {
            peer.board.erase_touched(from, SIM_ERASE_REACH);
        } else {
            peer.board.add_page();
        }
        for op in peer.board.take_local_ops() {
            peer.sync.publish(&op)?;
            peer.ops_held += 1;
            self.ops_made += 1;
        }
        Ok(())
    }

    /// Every peer takes the events that are due, applies the new ops and sends what it has
    /// pending.
    fn exchange(&mut self) {
        for peer in &mut self.peers {
            while let Some(event) = peer.link.poll_event() {
                if let Some(op) = peer.sync.on_link_event(event) {
                    peer.board.apply_remote(op);
                    peer.ops_held += 1;
                }
            }
            let link = &mut peer.link;
            peer.sync.flush(|to, bytes| link.send(to, bytes));
        }
    }
}
