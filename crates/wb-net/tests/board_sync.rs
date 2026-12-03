//! Board sync without a network: what each peer is sent, when, and what comes back out.

use wb_core::{Board, BoardId, Op, PeerId, TombstoneBoard};
use wb_net::board_sync::BoardSync;
use wb_net::{BoardMsg, Body, Packet, SendError};

use crate::support::config::{ALICE, BOB, CAROL, OURS as NET_BOARD, SEND_QUEUE};

fn ops(count: u32) -> Vec<Op> {
    let mut board = TombstoneBoard::new();
    (1..=count)
        .map(|n| Op::add_page(board.stamp(ALICE), n))
        .collect()
}

fn packet(board: BoardId, op: &Op) -> Vec<u8> {
    Packet::<Vec<u8>, Vec<u8>>::new(Body::Board {
        board,
        msg: BoardMsg::Op(op.clone()),
    })
    .encode()
    .unwrap_or_default()
}

fn hello(board: BoardId) -> Vec<u8> {
    Packet::<Vec<u8>, Vec<u8>>::new(Body::Board {
        board,
        msg: BoardMsg::Sync(Vec::new()),
    })
    .encode()
    .unwrap_or_default()
}

/// `peer` comes up and greets back for `NET_BOARD`.
fn connect(sync: &mut BoardSync, peer: PeerId) {
    sync.peer_up(peer);
    let _ = sync.receive(peer, &hello(NET_BOARD));
}

/// What `flush` sends, as `(peer, op)`, without greetings; `None` for a packet that is neither.
fn sent_ops(sync: &mut BoardSync) -> Vec<(PeerId, Option<Op>)> {
    let mut sent = Vec::new();
    sync.flush(|peer, bytes| {
        match Packet::<Vec<u8>, Vec<u8>>::decode(bytes).map(|packet| packet.body) {
            Ok(Body::Board {
                msg: BoardMsg::Op(op),
                ..
            }) => sent.push((peer, Some(op))),
            Ok(Body::Board {
                msg: BoardMsg::Sync(_),
                ..
            }) => {}
            _ => sent.push((peer, None)),
        }
        Ok(())
    });
    sent
}

/// Every packet `flush` sends, as `(peer, bytes)`.
fn sent_packets(sync: &mut BoardSync) -> Vec<(PeerId, Vec<u8>)> {
    let mut sent = Vec::new();
    sync.flush(|peer, bytes| {
        sent.push((peer, bytes.to_vec()));
        Ok(())
    });
    sent
}

#[test]
fn a_peer_is_greeted_and_counted_and_sent_ops_only_once_it_answers_for_this_board() {
    let op = &ops(1)[0];
    let mut sync = BoardSync::new(NET_BOARD);
    sync.publish(op).expect("fits");
    sync.peer_up(BOB);
    assert_eq!(sent_packets(&mut sync), vec![(BOB, hello(NET_BOARD))]);
    assert_eq!(sync.peer_count(), 0);
    assert!(!sync.is_connected(BOB));
    assert_eq!(sync.receive(BOB, &hello(NET_BOARD)), None);
    assert_eq!(sync.peer_count(), 1);
    assert!(sync.is_connected(BOB));
    assert_eq!(sent_ops(&mut sync), vec![(BOB, Some(op.clone()))]);
}

#[test]
fn a_published_op_goes_to_every_connected_peer_once() {
    let op = &ops(1)[0];
    let mut sync = BoardSync::new(NET_BOARD);
    connect(&mut sync, BOB);
    connect(&mut sync, CAROL);
    sync.publish(op).expect("fits");
    let sent = sent_ops(&mut sync);
    assert_eq!(
        sent,
        vec![(BOB, Some(op.clone())), (CAROL, Some(op.clone()))]
    );
    assert!(sent_ops(&mut sync).is_empty(), "sent twice");
}

#[test]
fn a_peer_that_connects_later_gets_every_earlier_op_in_order() {
    let ops = ops(3);
    let mut sync = BoardSync::new(NET_BOARD);
    sync.publish(&ops[0]).expect("fits");
    connect(&mut sync, CAROL);
    sync.publish(&ops[1]).expect("fits");
    assert!(sync.receive(CAROL, &packet(NET_BOARD, &ops[2])).is_some());
    let _ = sent_ops(&mut sync);
    connect(&mut sync, BOB);
    let to_bob: Vec<Option<Op>> = sent_ops(&mut sync).into_iter().map(|(_, op)| op).collect();
    assert_eq!(to_bob, ops.into_iter().map(Some).collect::<Vec<_>>());
}

#[test]
fn a_received_op_comes_out_once_and_its_duplicates_are_ignored() {
    let op = &ops(1)[0];
    let mut sync = BoardSync::new(NET_BOARD);
    connect(&mut sync, BOB);
    assert_eq!(sync.receive(BOB, &packet(NET_BOARD, op)), Some(op.clone()));
    assert_eq!(sync.receive(BOB, &packet(NET_BOARD, op)), None);
    sync.publish(op).expect("fits");
    assert!(sent_ops(&mut sync).is_empty(), "a known op went out again");
}

#[test]
fn a_received_op_is_passed_on_to_the_other_peers_but_not_back() {
    let op = &ops(1)[0];
    let mut sync = BoardSync::new(NET_BOARD);
    connect(&mut sync, BOB);
    connect(&mut sync, CAROL);
    assert!(sync.receive(BOB, &packet(NET_BOARD, op)).is_some());
    assert_eq!(sent_ops(&mut sync), vec![(CAROL, Some(op.clone()))]);
}

#[test]
fn a_full_send_queue_holds_the_rest_for_the_next_flush() {
    let ops = ops(u32::try_from(SEND_QUEUE * 2 + 1).expect("small"));
    let mut sync = BoardSync::new(NET_BOARD);
    for op in &ops {
        sync.publish(op).expect("fits");
    }
    connect(&mut sync, BOB);
    let mut greeted = false;
    sync.flush(|_, _| {
        if greeted {
            return Err(SendError::Full);
        }
        greeted = true;
        Ok(())
    });
    let mut delivered = Vec::new();
    while delivered.len() < ops.len() {
        let mut room = SEND_QUEUE;
        let before = delivered.len();
        sync.flush(|_, bytes| {
            if room == 0 {
                return Err(SendError::Full);
            }
            room -= 1;
            delivered.push(bytes.to_vec());
            Ok(())
        });
        assert_eq!(delivered.len() - before, SEND_QUEUE.min(ops.len() - before));
    }
    let expected: Vec<Vec<u8>> = ops.iter().map(|op| packet(NET_BOARD, op)).collect();
    assert_eq!(delivered, expected);
}

#[test]
fn a_peer_that_went_down_is_sent_nothing_and_not_counted() {
    let mut sync = BoardSync::new(NET_BOARD);
    connect(&mut sync, BOB);
    connect(&mut sync, CAROL);
    assert_eq!(sync.peer_count(), 2);
    sync.publish(&ops(1)[0]).expect("fits");
    sync.peer_down(BOB);
    assert_eq!(sync.peer_count(), 1);
    assert!(sent_ops(&mut sync).iter().all(|(peer, _)| *peer == CAROL));
}
