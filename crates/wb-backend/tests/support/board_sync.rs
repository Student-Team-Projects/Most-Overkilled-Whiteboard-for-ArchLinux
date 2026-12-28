//! `BoardSync` fixtures and observable wire messages.

// Invalid fixture packets must fail the test immediately.
#![allow(clippy::expect_used, clippy::panic)]

use wb_backend::session::board_sync::BoardSync;
use wb_core::{
    Aabb, Board, BoardId, EncodedPoints, Lamport, Op, OpId, PeerId, Rgba, Stroke, TombstoneBoard,
    WorldPos,
};
use wb_net::{BoardMsg, Body, LinkEvent, Packet};

use super::config::{ALICE, NET_BOARD};

pub fn ops(count: u32) -> Vec<Op> {
    let mut board = TombstoneBoard::new();
    (1..=count)
        .map(|n| Op::add_page(board.stamp(ALICE), n))
        .collect()
}

/// Erase-before-add, plus an explicitly added empty page.
pub fn all_kinds(peer: PeerId) -> Vec<Op> {
    let id = OpId::new(peer, 1);
    vec![
        Op::Erase {
            id: OpId::new(peer, 2),
            target: id,
        },
        Op::Add(Stroke {
            id,
            lamport: Lamport(1),
            color: Rgba([255, 0, 0, 255]),
            width: 16,
            bbox: Aabb::new(WorldPos::new(0, 0), WorldPos::new(16, 16)),
            points: EncodedPoints(vec![]),
        }),
        Op::AddPage {
            id: OpId::new(peer, 3),
            count: 3,
        },
    ]
}

pub fn packet(op: &Op) -> Vec<u8> {
    Packet::<Vec<u8>>::new(Body::Board {
        board: NET_BOARD,
        msg: BoardMsg::Op(op.clone()),
    })
    .encode()
    .expect("fits")
}

pub fn board_datagram(board: BoardId) -> Vec<u8> {
    Packet::<Vec<u8>>::new(Body::Board {
        board,
        msg: BoardMsg::Op(Op::AddPage {
            id: OpId::new(ALICE, 1),
            count: 2,
        }),
    })
    .encode()
    .expect("fits")
}

pub fn discovery_datagram() -> Vec<u8> {
    Packet::<Vec<u8>>::new(Body::Discovery(vec![4, 5]))
        .encode()
        .expect("fits")
}

pub fn receive(sync: &mut BoardSync, from: PeerId, op: &Op) -> Option<Op> {
    sync.on_link_event(LinkEvent::Received(from, packet(op)))
}

pub fn sent_packets(sync: &mut BoardSync) -> Vec<(PeerId, Vec<u8>)> {
    let mut sent = Vec::new();
    sync.flush(|peer, bytes| {
        sent.push((peer, bytes.to_vec()));
        Ok(())
    });
    sent
}

pub fn sent_ops(sync: &mut BoardSync) -> Vec<(PeerId, Op)> {
    sent_packets(sync)
        .into_iter()
        .map(|(peer, bytes)| {
            let Body::Board {
                board,
                msg: BoardMsg::Op(op),
            } = Packet::<Vec<u8>>::decode(&bytes).expect("valid").body
            else {
                panic!("expected a board op")
            };
            assert_eq!(board, NET_BOARD);
            (peer, op)
        })
        .collect()
}
