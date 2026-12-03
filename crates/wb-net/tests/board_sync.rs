//! Full-log catch-up and best-effort live broadcast through the protocol owner's public API.

use wb_core::{Board, Op, OpId, TombstoneBoard};
use wb_net::{EncodeError, LinkEvent, SendError, board_sync::BoardSync, config::MAX_DATAGRAM};

use crate::support::board_sync::{all_kinds, ops, packet, receive, sent_ops, sent_packets};
use crate::support::config::{ALICE, BOB, CAROL, LARGE_LOG_OPS, OURS as NET_BOARD, SEND_QUEUE};

#[test]
fn peer_up_immediately_starts_full_log_catch_up_without_a_reply() {
    let op = &ops(1)[0];
    let mut sync = BoardSync::new(NET_BOARD, ALICE);
    sync.publish(op).expect("fits");
    sync.on_link_event(LinkEvent::PeerUp(BOB));
    assert_eq!(sync.peer_count(), 1);
    assert_eq!(sent_packets(&mut sync), vec![(BOB, packet(op))]);
}

#[test]
fn a_published_op_goes_to_every_connected_peer_once() {
    let mut sync = BoardSync::new(NET_BOARD, ALICE);
    sync.on_link_event(LinkEvent::PeerUp(BOB));
    sync.on_link_event(LinkEvent::PeerUp(CAROL));
    for op in all_kinds(ALICE) {
        sync.publish(&op).expect("fits");
        assert_eq!(sent_ops(&mut sync), vec![(BOB, op.clone()), (CAROL, op)]);
    }
    assert!(sent_ops(&mut sync).is_empty(), "sent twice");
}

#[test]
fn late_join_and_reconnect_union_full_logs_of_all_op_kinds() {
    let mut alice = BoardSync::new(NET_BOARD, ALICE);
    let mut bob = BoardSync::new(NET_BOARD, BOB);
    let mut alice_board = TombstoneBoard::new();
    let mut bob_board = TombstoneBoard::new();
    let alice_ops = all_kinds(ALICE);
    let bob_ops = all_kinds(BOB);
    for (sync, board, ops) in [
        (&mut alice, &mut alice_board, &alice_ops),
        (&mut bob, &mut bob_board, &bob_ops),
    ] {
        for op in ops {
            sync.publish(op).expect("fits");
            board.apply(op.clone());
        }
    }
    // Both sides retain their own ops and immediately apply the other's, including tombstones.
    alice.on_link_event(LinkEvent::PeerUp(BOB));
    bob.on_link_event(LinkEvent::PeerUp(ALICE));
    let to_bob = sent_ops(&mut alice);
    let to_alice = sent_ops(&mut bob);
    assert_eq!(to_bob.len(), alice_ops.len());
    assert_eq!(to_alice.len(), bob_ops.len());
    for (_, op) in to_bob {
        bob_board.apply(receive(&mut bob, ALICE, &op).expect("new op"));
    }
    for (_, op) in to_alice {
        alice_board.apply(receive(&mut alice, BOB, &op).expect("new op"));
    }
    assert_eq!(alice_board.state_hash(), bob_board.state_hash());
    assert_eq!(alice_board.page_count(), 3);
    assert_eq!(bob_board.visible().count(), 0, "erase-before-add survives");
    assert!(sent_ops(&mut alice).is_empty());
    assert!(sent_ops(&mut bob).is_empty());
    // Disconnect drops sends; the retained log survives and includes edits made offline.
    alice.on_link_event(LinkEvent::PeerDown(BOB));
    bob.on_link_event(LinkEvent::PeerDown(ALICE));
    let offline = Op::AddPage {
        id: OpId::new(ALICE, 4),
        count: 4,
    };
    alice.publish(&offline).expect("fits");
    alice.on_link_event(LinkEvent::PeerUp(BOB));
    bob.on_link_event(LinkEvent::PeerUp(ALICE));
    let catch_up = sent_ops(&mut alice);
    let expected: Vec<_> = alice_ops
        .iter()
        .chain(&bob_ops)
        .chain([&offline])
        .cloned()
        .map(|op| (BOB, op))
        .collect();
    assert_eq!(
        catch_up, expected,
        "reconnect sends the full union, not only new ops"
    );
    let mut new_ops = Vec::new();
    for (_, op) in catch_up {
        new_ops.extend(receive(&mut bob, ALICE, &op));
    }
    assert_eq!(new_ops, vec![offline]);
    assert_eq!(sent_ops(&mut bob).len(), alice_ops.len() + bob_ops.len());
}

#[test]
fn a_received_op_comes_out_once_and_its_duplicates_are_not_forwarded() {
    let mut sync = BoardSync::new(NET_BOARD, CAROL);
    sync.on_link_event(LinkEvent::PeerUp(ALICE));
    sync.on_link_event(LinkEvent::PeerUp(BOB));
    let ops = all_kinds(ALICE);
    for op in ops.iter().rev() {
        assert_eq!(receive(&mut sync, ALICE, op), Some(op.clone()));
        assert_eq!(sent_ops(&mut sync), vec![(BOB, op.clone())]);
    }
    for op in &ops {
        assert_eq!(receive(&mut sync, ALICE, op), None);
        sync.publish(op).expect("known op");
        assert!(sent_ops(&mut sync).is_empty());
    }
}

#[test]
fn local_queue_errors_leave_the_full_log_pending_for_flush() {
    for disconnected in [false, true] {
        let ops = ops(u32::try_from(SEND_QUEUE * 2 + 1).expect("small"));
        let mut sync = BoardSync::new(NET_BOARD, ALICE);
        for op in &ops {
            sync.publish(op).expect("fits");
        }
        sync.on_link_event(LinkEvent::PeerUp(BOB));
        sync.flush(|_, _| {
            Err(if disconnected {
                SendError::Disconnected
            } else {
                SendError::Full
            })
        });
        let mut delivered = Vec::new();
        while delivered.len() < ops.len() {
            let before = delivered.len();
            sync.flush(|_, bytes| {
                if delivered.len() - before == SEND_QUEUE {
                    return Err(SendError::Full);
                }
                delivered.push(bytes.to_vec());
                Ok(())
            });
            assert_eq!(delivered.len() - before, SEND_QUEUE.min(ops.len() - before));
        }
        assert_eq!(delivered, ops.iter().map(packet).collect::<Vec<_>>());
    }
}

#[test]
fn a_peer_that_went_down_is_sent_nothing_and_not_counted() {
    let mut sync = BoardSync::new(NET_BOARD, ALICE);
    sync.on_link_event(LinkEvent::PeerUp(BOB));
    sync.on_link_event(LinkEvent::PeerUp(CAROL));
    assert_eq!(sync.peer_count(), 2);
    sync.publish(&ops(1)[0]).expect("fits");
    sync.on_link_event(LinkEvent::PeerDown(BOB));
    assert_eq!(sync.peer_count(), 1);
    assert_eq!(sent_ops(&mut sync), vec![(CAROL, ops(1).remove(0))]);
}

#[test]
fn self_is_never_counted_applied_or_sent_to() {
    let mut sync = BoardSync::new(NET_BOARD, ALICE);
    sync.on_link_event(LinkEvent::PeerUp(ALICE));
    assert_eq!(sync.peer_count(), 0);
    let op = &ops(1)[0];
    assert_eq!(receive(&mut sync, ALICE, op), None);
    sync.publish(op).expect("fits");
    assert!(sent_packets(&mut sync).is_empty());
    sync.on_link_event(LinkEvent::PeerUp(BOB));
    assert_eq!(sent_ops(&mut sync), vec![(BOB, op.clone())]);
}

#[test]
fn large_logs_use_only_ordinary_ops_within_the_envelope_limit() {
    let mut sync = BoardSync::new(NET_BOARD, ALICE);
    let ops = ops(LARGE_LOG_OPS);
    for op in &ops {
        sync.publish(op).expect("fits");
    }
    sync.on_link_event(LinkEvent::PeerUp(BOB));
    let packets = sent_packets(&mut sync);
    assert!(packets.iter().map(|(_, bytes)| bytes.len()).sum::<usize>() > MAX_DATAGRAM);
    assert!(
        packets
            .iter()
            .all(|(peer, bytes)| *peer == BOB && bytes.len() <= MAX_DATAGRAM)
    );
    assert_eq!(
        packets
            .into_iter()
            .map(|(_, bytes)| bytes)
            .collect::<Vec<_>>(),
        ops.iter().map(packet).collect::<Vec<_>>()
    );
}

#[tokio::test]
async fn an_accepted_lost_op_stays_missing_despite_time_until_reconnect() {
    use crate::support::config::AFTER_FORGET;
    use crate::support::config::LOCAL_LISTEN;
    use crate::support::link::TestLink;
    use wb_core::Time;

    let mut link = TestLink::new(NET_BOARD, LOCAL_LISTEN).await.expect("link");
    let mut alice = BoardSync::new(NET_BOARD, ALICE);
    let mut bob = BoardSync::new(NET_BOARD, BOB);
    let op = &ops(1)[0];
    bob.on_link_event(LinkEvent::PeerUp(ALICE));
    alice.on_link_event(LinkEvent::PeerUp(BOB));
    alice.publish(op).expect("fits");
    assert_eq!(sent_packets(&mut alice).len(), 1); // accepted, then lost
    for now in [Time(0), AFTER_FORGET, Time(u64::MAX)] {
        link.tick(now);
        assert!(
            sent_packets(&mut alice).is_empty(),
            "time cannot start repair"
        );
    }
    alice.on_link_event(LinkEvent::PeerDown(BOB));
    alice.on_link_event(LinkEvent::PeerUp(BOB));
    for (_, op) in sent_ops(&mut alice) {
        assert_eq!(receive(&mut bob, ALICE, &op), Some(op));
    }
}

#[test]
fn an_oversize_local_op_is_not_retained_and_can_be_retried_with_the_same_id() {
    let mut sync = BoardSync::new(NET_BOARD, ALICE);
    let Op::Add(mut stroke) = all_kinds(ALICE).remove(1) else {
        panic!("stroke")
    };
    stroke.points.0 = vec![0; MAX_DATAGRAM];
    assert!(matches!(
        sync.publish(&Op::Add(stroke.clone())),
        Err(EncodeError::TooBig { .. })
    ));
    sync.on_link_event(LinkEvent::PeerUp(BOB));
    assert!(sent_packets(&mut sync).is_empty());
    stroke.points.0.clear();
    let op = Op::Add(stroke);
    sync.publish(&op).expect("fits");
    assert_eq!(sent_ops(&mut sync), vec![(BOB, op)]);
}

#[test]
fn non_board_and_invalid_packets_never_enter_the_log() {
    use crate::support::config::OTHER;
    use crate::support::envelope::{board_datagram, discovery_datagram};

    let mut sync = BoardSync::new(NET_BOARD, ALICE);
    for bytes in [board_datagram(OTHER), discovery_datagram(), vec![]] {
        assert_eq!(sync.on_link_event(LinkEvent::Received(BOB, bytes)), None);
    }
    assert_eq!(sync.peer_count(), 0);
    sync.on_link_event(LinkEvent::PeerUp(BOB));
    assert!(sent_packets(&mut sync).is_empty());
}
