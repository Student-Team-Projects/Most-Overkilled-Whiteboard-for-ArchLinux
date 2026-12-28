//! Helpers for deterministic `wb-sim` integration tests.

#![allow(clippy::expect_used)] // Fixture operations must fit their test packets.

use wb_backend::{
    board::local_board::SimpleLocalBoard, session::board_sync::BoardSync, sim::Simulation,
};
use wb_core::{Board, BoardId, Op};
use wb_net::{Sim, SimNet};

/// Hashes of the simulation's boards in peer order.
pub fn hashes(sim: &Simulation) -> Vec<u128> {
    sim.boards().map(Board::state_hash).collect()
}

/// A board replica and sync session on a simulated network.
pub struct SyncPeer {
    /// The simulated transport handle.
    pub link: Sim,
    /// The sync protocol state for the board.
    pub sync: BoardSync,
    /// The local board and its index/cache.
    pub board: SimpleLocalBoard,
    /// Number of previously unseen operations this replica accepted.
    pub accepted_ops: usize,
}

impl SyncPeer {
    /// Joins `net` with an empty board replica.
    pub fn join(net: &SimNet, board_id: BoardId) -> Self {
        let link = net.join();
        let me = link.local_peer_id();
        Self {
            link,
            sync: BoardSync::new(board_id, me),
            board: SimpleLocalBoard::new(me),
            accepted_ops: 0,
        }
    }

    /// Applies every currently due event and updates the board for each new op.
    pub fn poll(&mut self) {
        while let Some(event) = self.link.poll_event() {
            if let Some(op) = self.sync.on_link_event(event) {
                self.board.apply_remote(op);
                self.accepted_ops += 1;
            }
        }
    }

    /// Publishes local board ops, preserving their order in the sync log.
    pub fn publish(&mut self, ops: impl IntoIterator<Item = Op>) {
        for op in ops {
            self.sync.publish(&op).expect("test op fits");
        }
    }

    /// Sends the packets currently queued for connected peers.
    pub fn flush(&mut self) {
        self.sync.flush(|peer, bytes| self.link.send(peer, bytes));
    }

    /// Accepts the next due event as a new op and applies it to the board.
    pub fn receive_next(&mut self) -> Op {
        let event = self.link.poll_event().expect("queued op arrives");
        let op = self.sync.on_link_event(event).expect("new op accepted");
        self.board.apply_remote(op.clone());
        self.accepted_ops += 1;
        op
    }
}

/// Delivers every event among `peers` until all currently queued messages are consumed.
pub fn settle(net: &SimNet, peers: &mut [&mut SyncPeer]) {
    loop {
        for peer in peers.iter_mut() {
            peer.poll();
            peer.flush();
        }
        let Some(due) = net.next_arrival() else {
            break;
        };
        net.advance_to(due);
    }
}
