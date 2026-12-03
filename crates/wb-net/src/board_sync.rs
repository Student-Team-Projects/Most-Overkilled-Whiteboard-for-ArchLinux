//! `BoardSync`: which board ops each connected peer still has to be sent. No I/O; the net thread
//! feeds it and sends what it hands out.

use std::collections::{BTreeMap, HashSet, VecDeque};

use wb_core::{BoardId, Op, OpId, PeerId};

use crate::{BoardMsg, Body, EncodeError, Packet, SendError};

type BoardPacket = Packet<Vec<u8>, Vec<u8>>;

/// Every op of one board seen in this run, local or received, and for each connected peer the
/// ops it has not been sent yet, in the order they were seen.
///
/// The link connects to any peer of the app, whatever board it has open. So a peer that comes up
/// is first sent a greeting for this board (an empty `Sync` message, until anti-entropy (#86)
/// gives `Sync` its meaning), and it counts as a peer of this board only once anything for this
/// board comes back from it. Only then is it sent ops: every op seen so far, so it catches up on
/// a board it joins late. A received op is passed on to every other peer of this board, so it
/// also reaches peers that are not connected to its author. An op is kept once, by its id:
/// duplicates are neither returned nor sent again.
///
/// Best effort, like the link under it: an op `flush` handed to `send` counts as sent, so one the
/// link accepts and then loses is sent to that peer again only when it reconnects. Nothing heals
/// such a loss in between; that is anti-entropy's job (#86).
///
/// Stand-in until the broadcast and anti-entropy layers (#42, #86): every op is kept for the
/// whole run and sent in full.
#[derive(Debug)]
pub struct BoardSync {
    board: BoardId,
    seen: HashSet<OpId>,
    log: Vec<Vec<u8>>,
    greeting: Vec<u8>,
    peers: BTreeMap<PeerId, Peer>,
}

/// A connected peer: whether it was greeted and answered for this board, and the log entries it
/// still has to be sent once it did.
#[derive(Debug, Default)]
struct Peer {
    greeted: bool,
    of_this_board: bool,
    unsent: VecDeque<usize>,
}

impl BoardSync {
    /// An empty sync for `board` with no peers connected.
    #[must_use]
    pub fn new(board: BoardId) -> Self {
        let greeting = BoardPacket::new(Body::Board {
            board,
            msg: BoardMsg::Sync(Vec::new()),
        })
        .encode()
        .unwrap_or_default();
        Self {
            board,
            seen: HashSet::new(),
            log: Vec::new(),
            greeting,
            peers: BTreeMap::new(),
        }
    }

    /// Queues `op`, made on this peer, for every connected peer. An op already seen is ignored.
    ///
    /// # Errors
    ///
    /// The packet does not encode or is over the 1200-byte limit; nothing is queued then.
    pub fn publish(&mut self, op: &Op) -> Result<(), EncodeError> {
        if self.seen.contains(&id_of(op)) {
            return Ok(());
        }
        let packet = BoardPacket::new(Body::Board {
            board: self.board,
            msg: BoardMsg::Op(op.clone()),
        })
        .encode()?;
        self.remember(id_of(op), packet, None);
        Ok(())
    }

    /// Takes a packet `from` a peer, as the link hands it over: a valid envelope for this board
    /// (the link's inbox drops the rest). It makes a connected peer a peer of this board, with
    /// every op seen so far queued for it. Returns the packet's op if it is one this sync has
    /// not seen, after queueing it for every other peer of this board; `None` for an op already
    /// seen or a greeting.
    pub fn receive(&mut self, from: PeerId, bytes: &[u8]) -> Option<Op> {
        let Body::Board { msg, .. } = BoardPacket::decode(bytes).ok()?.body else {
            return None;
        };
        let known = self.log.len();
        if let Some(peer) = self.peers.get_mut(&from).filter(|peer| !peer.of_this_board) {
            peer.of_this_board = true;
            peer.unsent = (0..known).collect();
        }
        let BoardMsg::Op(op) = msg else {
            return None;
        };
        if self.seen.contains(&id_of(&op)) {
            return None;
        }
        self.remember(id_of(&op), bytes.to_vec(), Some(from));
        Some(op)
    }

    /// Marks `peer` connected and queues a greeting for it; it is not a peer of this board until
    /// it answers. A peer that was already connected starts over.
    pub fn peer_up(&mut self, peer: PeerId) {
        self.peers.insert(peer, Peer::default());
    }

    /// Marks `peer` disconnected and drops what it was still to be sent.
    pub fn peer_down(&mut self, peer: PeerId) {
        self.peers.remove(&peer);
    }

    /// Whether `peer` is connected and has answered for this board.
    #[must_use]
    pub fn is_connected(&self, peer: PeerId) -> bool {
        self.peers.get(&peer).is_some_and(|peer| peer.of_this_board)
    }

    /// How many connected peers have answered for this board.
    #[must_use]
    pub fn peer_count(&self) -> usize {
        self.peers
            .values()
            .filter(|peer| peer.of_this_board)
            .count()
    }

    /// Hands `send` each peer's greeting, if not sent yet, then the packets it is still to be
    /// sent, oldest first. When `send` reports the peer's queue full or the peer disconnected,
    /// the rest wait for the next flush. A packet `send` calls too big is dropped.
    pub fn flush(&mut self, mut send: impl FnMut(PeerId, &[u8]) -> Result<(), SendError>) {
        for (id, peer) in &mut self.peers {
            if !peer.greeted {
                match send(*id, &self.greeting) {
                    Ok(()) | Err(SendError::TooBig) => peer.greeted = true,
                    Err(SendError::Full | SendError::Disconnected) => continue,
                }
            }
            while let Some(&index) = peer.unsent.front() {
                match send(*id, &self.log[index]) {
                    Ok(()) | Err(SendError::TooBig) => {
                        peer.unsent.pop_front();
                    }
                    Err(SendError::Full | SendError::Disconnected) => break,
                }
            }
        }
    }

    fn remember(&mut self, id: OpId, packet: Vec<u8>, from: Option<PeerId>) {
        self.seen.insert(id);
        self.log.push(packet);
        let index = self.log.len() - 1;
        for (peer_id, peer) in &mut self.peers {
            if peer.of_this_board && Some(*peer_id) != from {
                peer.unsent.push_back(index);
            }
        }
    }
}

fn id_of(op: &Op) -> OpId {
    match op {
        Op::Add(stroke) => stroke.id,
        Op::Erase { id, .. } | Op::AddPage { id, .. } => *id,
    }
}
