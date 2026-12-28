//! Best-effort live broadcast and full-log catch-up for one board, without I/O.

use std::collections::{BTreeMap, HashSet, VecDeque};

use wb_core::{BoardId, Op, OpId, PeerId};

use wb_net::{BoardMsg, Body, EncodeError, LinkEvent, Packet, SendError};

type BoardPacket = Packet<Vec<u8>>;

/// Owns the full op log and pending sends for one open board.
///
/// Each local or received op is retained once by `OpId`. New ops go to every connected session
/// peer except their sender. Joining and reconnecting peers get the full log as ordinary op
/// messages, without a greeting or board-choice gate. Self is never a destination.
///
/// Delivery is best-effort: queue pressure delays sends until another `flush`, but acceptance
/// by the link counts as sent. Lost messages are retried only on reconnect. There are no timers,
/// repair rounds, comparisons or paging. See also `docs/contracts/board-sync.md` and ADR 0035.
#[derive(Debug)]
pub struct BoardSync {
    board: BoardId,
    me: PeerId,
    seen: HashSet<OpId>,
    log: Vec<Vec<u8>>,
    peers: BTreeMap<PeerId, VecDeque<usize>>,
}

impl BoardSync {
    /// An empty log for `board`, owned by `me`, with no peers connected.
    #[must_use]
    pub fn new(board: BoardId, me: PeerId) -> Self {
        Self {
            board,
            me,
            seen: HashSet::new(),
            log: Vec::new(),
            peers: BTreeMap::new(),
        }
    }

    /// Retains `op` and queues it for every connected peer. An op already seen is ignored.
    ///
    /// # Errors
    ///
    /// The packet does not encode or is over the 1200-byte limit; nothing is retained or queued.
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

    /// Starts full-log catch-up on `PeerUp`, drops pending sends on `PeerDown`, and retains and
    /// forwards unseen received ops. Returns a new received op for local application.
    ///
    /// Self events, duplicate ops and packets outside this board are ignored. The link must
    /// supply validated envelopes within the size limit. Repeated `PeerUp` starts catch-up again.
    pub fn on_link_event(&mut self, event: LinkEvent) -> Option<Op> {
        match event {
            LinkEvent::PeerUp(peer) if peer != self.me => {
                self.peers.insert(peer, (0..self.log.len()).collect());
            }
            LinkEvent::PeerDown(peer) => {
                self.peers.remove(&peer);
            }
            LinkEvent::Received(from, bytes) if from != self.me => {
                let Body::Board {
                    board,
                    msg: BoardMsg::Op(op),
                } = BoardPacket::decode(&bytes).ok()?.body
                else {
                    return None;
                };
                if board == self.board && !self.seen.contains(&id_of(&op)) {
                    self.remember(id_of(&op), bytes, Some(from));
                    return Some(op);
                }
            }
            _ => {}
        }
        None
    }

    /// How many session peers are connected, excluding self.
    #[must_use]
    pub fn peer_count(&self) -> usize {
        self.peers.len()
    }

    /// Attempts each peer's pending packets, oldest first. Queue pressure or disconnection
    /// leaves the remaining packets for the next flush; a packet reported too big is dropped.
    pub fn flush(&mut self, mut send: impl FnMut(PeerId, &[u8]) -> Result<(), SendError>) {
        for (peer, unsent) in &mut self.peers {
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
        for (peer, unsent) in &mut self.peers {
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
