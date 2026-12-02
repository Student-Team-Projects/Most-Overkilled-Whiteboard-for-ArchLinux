//! `BoardSync`: which board ops each connected peer still has to be sent. No I/O; the net thread
//! feeds it and sends what it hands out.

use std::collections::{BTreeMap, HashSet, VecDeque};

use sha2::{Digest, Sha256};
use wb_core::{BoardId, Op, OpId, PeerId};
use wb_net::rendezvous::SessionCode;
use wb_net::{BoardMsg, Body, EncodeError, Packet, SendError};

use crate::config::BOARD_ID_DOMAIN;

type BoardPacket = Packet<Vec<u8>, Vec<u8>>;

/// Every op of one board seen in this run, local or received, and for each connected peer the
/// ops it has not been sent yet, in the order they were seen.
///
/// A peer that connects is sent every op seen so far, so it catches up on a board it joins
/// late. A received op is passed on to every other connected peer, so peers that are not
/// connected to each other directly still converge. An op is kept once, by its id: duplicates
/// are neither returned nor sent again.
///
/// Stand-in until the broadcast and anti-entropy layers (#42, #86): every op is kept for the
/// whole run and sent in full.
#[derive(Debug)]
pub struct BoardSync {
    board: BoardId,
    seen: HashSet<OpId>,
    log: Vec<Vec<u8>>,
    unsent: BTreeMap<PeerId, VecDeque<usize>>,
}

impl BoardSync {
    /// An empty sync for `board` with no peers connected.
    #[must_use]
    pub fn new(board: BoardId) -> Self {
        Self {
            board,
            seen: HashSet::new(),
            log: Vec::new(),
            unsent: BTreeMap::new(),
        }
    }

    /// The board every peer using `code` agrees on: the first eight bytes of
    /// SHA-256(`BOARD_ID_DOMAIN` || code). A joiner knows only the code, and the link drops
    /// packets for any other board.
    #[must_use]
    pub fn board_id_for(code: &SessionCode) -> BoardId {
        let mut hasher = Sha256::new();
        hasher.update(BOARD_ID_DOMAIN);
        hasher.update(code.as_str().as_bytes());
        let mut id = [0; 8];
        id.copy_from_slice(&hasher.finalize()[..8]);
        BoardId(id)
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

    /// Takes a packet `from` a peer. Returns its op if it is one this sync has not seen, after
    /// queueing it for every other connected peer. Returns `None` for an op already seen, a
    /// packet for another board, a non-op message or bytes that are not a packet.
    pub fn receive(&mut self, from: PeerId, bytes: &[u8]) -> Option<Op> {
        let Body::Board {
            board,
            msg: BoardMsg::Op(op),
        } = BoardPacket::decode(bytes).ok()?.body
        else {
            return None;
        };
        if board != self.board || self.seen.contains(&id_of(&op)) {
            return None;
        }
        self.remember(id_of(&op), bytes.to_vec(), Some(from));
        Some(op)
    }

    /// Marks `peer` connected and queues every op seen so far for it, oldest first. A peer that
    /// was already connected starts over.
    pub fn peer_up(&mut self, peer: PeerId) {
        self.unsent.insert(peer, (0..self.log.len()).collect());
    }

    /// Marks `peer` disconnected and drops what it was still to be sent.
    pub fn peer_down(&mut self, peer: PeerId) {
        self.unsent.remove(&peer);
    }

    /// Whether `peer` is connected.
    #[must_use]
    pub fn is_connected(&self, peer: PeerId) -> bool {
        self.unsent.contains_key(&peer)
    }

    /// How many peers are connected.
    #[must_use]
    pub fn peer_count(&self) -> usize {
        self.unsent.len()
    }

    /// Hands each peer's unsent packets to `send`, oldest first. When `send` reports the peer's
    /// queue full or the peer disconnected, the rest wait for the next flush. A packet `send`
    /// calls too big is dropped.
    pub fn flush(&mut self, mut send: impl FnMut(PeerId, &[u8]) -> Result<(), SendError>) {
        for (peer, unsent) in &mut self.unsent {
            while let Some(&index) = unsent.front() {
                match send(*peer, &self.log[index]) {
                    Ok(()) | Err(SendError::TooBig) => {
                        unsent.pop_front();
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
        for (peer, unsent) in &mut self.unsent {
            if Some(*peer) != from {
                unsent.push_back(index);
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
