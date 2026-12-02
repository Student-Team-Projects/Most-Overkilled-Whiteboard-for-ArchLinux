//! Board sync without a network: what each peer is sent, when, and what comes back out.

use wb_app::board_sync::BoardSync;
use wb_app::local_board::{LocalBoard, SimpleLocalBoard};
use wb_core::{Board, BoardId, Op, PeerId, TombstoneBoard, WorldPos};
use wb_net::{BoardMsg, Body, Packet, SendError};

use crate::support::config::{
    ALICE, BOB, CAROL, LONG_STROKE_POINTS, LONG_STROKE_STEP, NET_BOARD, OTHER_BOARD, RED,
    SEND_QUEUE, WIDTH,
};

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

/// What `flush` sends, as `(peer, op)`; `None` for a packet that is not a board op.
fn sent_ops(sync: &mut BoardSync) -> Vec<(PeerId, Option<Op>)> {
    let mut sent = Vec::new();
    sync.flush(|peer, bytes| {
        let op = match Packet::<Vec<u8>, Vec<u8>>::decode(bytes).map(|packet| packet.body) {
            Ok(Body::Board {
                msg: BoardMsg::Op(op),
                ..
            }) => Some(op),
            _ => None,
        };
        sent.push((peer, op));
        Ok(())
    });
    sent
}

#[test]
fn a_published_op_goes_to_every_connected_peer_once() {
    let op = &ops(1)[0];
    let mut sync = BoardSync::new(NET_BOARD);
    sync.peer_up(BOB);
    sync.peer_up(CAROL);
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
    sync.peer_up(CAROL);
    sync.publish(&ops[1]).expect("fits");
    assert!(sync.receive(CAROL, &packet(NET_BOARD, &ops[2])).is_some());
    let _ = sent_ops(&mut sync);
    sync.peer_up(BOB);
    let to_bob: Vec<Option<Op>> = sent_ops(&mut sync).into_iter().map(|(_, op)| op).collect();
    assert_eq!(to_bob, ops.into_iter().map(Some).collect::<Vec<_>>());
}

#[test]
fn a_received_op_comes_out_once_and_its_duplicates_are_ignored() {
    let op = &ops(1)[0];
    let mut sync = BoardSync::new(NET_BOARD);
    sync.peer_up(BOB);
    assert_eq!(sync.receive(BOB, &packet(NET_BOARD, op)), Some(op.clone()));
    assert_eq!(sync.receive(BOB, &packet(NET_BOARD, op)), None);
    sync.publish(op).expect("fits");
    assert!(sent_ops(&mut sync).is_empty(), "a known op went out again");
}

#[test]
fn a_received_op_is_passed_on_to_the_other_peers_but_not_back() {
    let op = &ops(1)[0];
    let mut sync = BoardSync::new(NET_BOARD);
    sync.peer_up(BOB);
    sync.peer_up(CAROL);
    assert!(sync.receive(BOB, &packet(NET_BOARD, op)).is_some());
    assert_eq!(sent_ops(&mut sync), vec![(CAROL, Some(op.clone()))]);
}

#[test]
fn packets_for_another_board_and_garbage_are_ignored() {
    let op = &ops(1)[0];
    let mut sync = BoardSync::new(NET_BOARD);
    sync.peer_up(BOB);
    assert_eq!(sync.receive(BOB, &packet(OTHER_BOARD, op)), None);
    assert_eq!(sync.receive(BOB, b"not a packet"), None);
    sync.peer_up(CAROL);
    assert!(sent_ops(&mut sync).is_empty());
    assert_eq!(sync.receive(BOB, &packet(NET_BOARD, op)), Some(op.clone()));
}

#[test]
fn a_full_send_queue_holds_the_rest_for_the_next_flush() {
    let ops = ops(u32::try_from(SEND_QUEUE * 2 + 1).expect("small"));
    let mut sync = BoardSync::new(NET_BOARD);
    for op in &ops {
        sync.publish(op).expect("fits");
    }
    sync.peer_up(BOB);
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
    sync.peer_up(BOB);
    sync.peer_up(CAROL);
    assert_eq!(sync.peer_count(), 2);
    sync.publish(&ops(1)[0]).expect("fits");
    sync.peer_down(BOB);
    assert_eq!(sync.peer_count(), 1);
    assert!(sent_ops(&mut sync).iter().all(|(peer, _)| *peer == CAROL));
}

#[test]
fn peers_on_the_same_code_share_a_board_id_and_other_codes_do_not() {
    let code = |text: &str| wb_net::rendezvous::SessionCode::new(text).expect("valid code");
    assert_eq!(
        BoardSync::board_id_for(&code("k7m2-x9qp-4hwd")),
        BoardSync::board_id_for(&code("k7m2-x9qp-4hwd"))
    );
    assert_ne!(
        BoardSync::board_id_for(&code("k7m2-x9qp-4hwd")),
        BoardSync::board_id_for(&code("k7m2-x9qp-4hwe"))
    );
}

#[test]
fn every_piece_of_a_long_stroke_fits_in_one_packet() {
    let mut board = SimpleLocalBoard::new(ALICE);
    let points: Vec<WorldPos> = (0..LONG_STROKE_POINTS)
        .map(|i| WorldPos::new(i * LONG_STROKE_STEP, i * LONG_STROKE_STEP))
        .collect();
    board.add_stroke(&points, RED, WIDTH).unwrap();
    let pieces = board.take_local_ops();
    assert!(pieces.len() > 1, "the stroke did not need several pieces");
    let mut sync = BoardSync::new(NET_BOARD);
    for piece in &pieces {
        assert_eq!(sync.publish(piece), Ok(()));
    }
}
