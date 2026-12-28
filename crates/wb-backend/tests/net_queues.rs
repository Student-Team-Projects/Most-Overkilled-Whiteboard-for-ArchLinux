//! The queues on each side of the UI ↔ network boundary (ADR 0033), without threads.

use wb_backend::session::net_queues::{EventBacklog, Outbox};
use wb_backend::session::net_thread::NetEvent;
use wb_core::{Board, Op, TombstoneBoard};

use crate::support::config::{ALICE, QUEUE_LIMIT};

fn ops(count: u32) -> Vec<Op> {
    let mut board = TombstoneBoard::new();
    (1..=count)
        .map(|n| Op::add_page(board.stamp(ALICE), n))
        .collect()
}

/// A receiver that takes `room` items, then reports itself full.
fn taking(room: usize, taken: &mut Vec<u32>) -> impl FnMut(u32) -> Result<(), u32> + '_ {
    let mut room = room;
    move |item| {
        if room == 0 {
            return Err(item);
        }
        room -= 1;
        taken.push(item);
        Ok(())
    }
}

#[test]
fn the_outbox_room_is_its_limit_minus_what_waits() {
    let mut outbox = Outbox::new(QUEUE_LIMIT);
    assert_eq!(outbox.room(), QUEUE_LIMIT);
    outbox.push(1);
    outbox.push(2);
    assert_eq!(outbox.room(), QUEUE_LIMIT - 2);
    outbox.flush(|_| Ok(()));
    assert_eq!(outbox.room(), QUEUE_LIMIT);
    assert!(outbox.is_empty());
}

#[test]
fn a_full_receiver_keeps_the_rest_in_order_and_drops_nothing() {
    let mut outbox = Outbox::new(QUEUE_LIMIT);
    for item in 0..5 {
        outbox.push(item);
    }
    let mut taken = Vec::new();
    outbox.flush(taking(2, &mut taken));
    assert_eq!(taken, [0, 1]);
    assert!(!outbox.is_empty());
    outbox.flush(taking(10, &mut taken));
    assert_eq!(taken, [0, 1, 2, 3, 4]);
    assert!(outbox.is_empty());
}

#[test]
fn state_events_keep_only_their_latest_value() {
    let mut backlog = EventBacklog::new(QUEUE_LIMIT);
    backlog.push(NetEvent::Peers(1));
    backlog.push(NetEvent::Failed("first".to_owned()));
    backlog.push(NetEvent::Peers(2));
    backlog.push(NetEvent::Failed("second".to_owned()));
    let mut sent = Vec::new();
    assert_eq!(
        backlog.flush(|event| {
            sent.push(event);
            Ok(())
        }),
        2
    );
    assert_eq!(
        sent,
        [NetEvent::Peers(2), NetEvent::Failed("second".to_owned())]
    );
}

#[test]
fn remote_ops_are_all_kept_in_order_and_fill_the_backlog() {
    let ops = ops(u32::try_from(QUEUE_LIMIT).unwrap_or(u32::MAX));
    let mut backlog = EventBacklog::new(QUEUE_LIMIT);
    for op in &ops {
        assert!(!backlog.is_full());
        backlog.push(NetEvent::RemoteOp(op.clone()));
    }
    assert!(backlog.is_full());
    backlog.push(NetEvent::Peers(1));
    let mut sent = Vec::new();
    let mut room = 3;
    assert_eq!(
        backlog.flush(|event| {
            if room == 0 {
                return Err(event);
            }
            room -= 1;
            sent.push(event);
            Ok(())
        }),
        3
    );
    assert!(!backlog.is_full());
    backlog.flush(|event| {
        sent.push(event);
        Ok(())
    });
    let mut expected: Vec<NetEvent> = ops.into_iter().map(NetEvent::RemoteOp).collect();
    expected.push(NetEvent::Peers(1));
    assert_eq!(sent, expected);
}
