//! Two net threads on localhost, joined by session code and address, keep one board in sync.

use std::time::Instant;

use wb_app::config::NET_OUTBOX_LIMIT;
use wb_app::local_board::LocalBoard;
use wb_app::model::Model;
use wb_app::net_thread::{NetCommand, NetEvent, NetThread};
use wb_core::{Board, Op, TombstoneBoard};
use wb_net::join::JoinCommand;
use wb_net::rendezvous::SessionCode;

use crate::support::config::{ALICE, BOB, NET_LISTEN, NET_POLL, NET_SYNC_WAIT, SYNC_CODE};

fn wait_for<T>(net: &mut NetThread, mut wanted: impl FnMut(NetEvent) -> Option<T>) -> Option<T> {
    let deadline = Instant::now() + NET_SYNC_WAIT;
    while Instant::now() < deadline {
        while let Some(event) = net.try_recv() {
            if let Some(found) = wanted(event) {
                return Some(found);
            }
        }
        std::thread::sleep(NET_POLL);
    }
    None
}

fn page_op(board: &mut TombstoneBoard, author: wb_core::PeerId, count: u32) -> Op {
    Op::add_page(board.stamp(author), count)
}

#[test]
fn a_joiner_gets_earlier_ops_and_both_sides_get_new_ones() -> Result<(), Box<dyn std::error::Error>>
{
    let board = SessionCode::new(SYNC_CODE)?.board_id();
    let mut alice = NetThread::start_for_board(board, NET_LISTEN, || {})?;
    let mut bob = NetThread::start_for_board(board, NET_LISTEN, || {})?;
    let alice_address = wait_for(&mut alice, |event| match event {
        NetEvent::Listening(address) => Some(address),
        _ => None,
    })
    .ok_or("alice never listened")?;

    let mut replica = TombstoneBoard::new();
    let before_join = page_op(&mut replica, ALICE, 2);
    alice.send(NetCommand::Publish(before_join.clone()));
    bob.send(NetCommand::Join(JoinCommand::parse(&format!(
        "join {SYNC_CODE} {alice_address}"
    ))?));

    let early = wait_for(&mut bob, |event| match event {
        NetEvent::RemoteOp(op) => Some(op),
        _ => None,
    });
    assert_eq!(early, Some(before_join));

    let from_bob = page_op(&mut replica, BOB, 3);
    bob.send(NetCommand::Publish(from_bob.clone()));
    let at_alice = wait_for(&mut alice, |event| match event {
        NetEvent::RemoteOp(op) => Some(op),
        _ => None,
    });
    assert_eq!(at_alice, Some(from_bob));

    let from_alice = page_op(&mut replica, ALICE, 4);
    alice.send(NetCommand::Publish(from_alice.clone()));
    let at_bob = wait_for(&mut bob, |event| match event {
        NetEvent::RemoteOp(op) => Some(op),
        _ => None,
    });
    assert_eq!(at_bob, Some(from_alice));

    alice.stop()?;
    bob.stop()?;
    Ok(())
}

#[test]
fn both_sides_report_the_peer_count() -> Result<(), Box<dyn std::error::Error>> {
    let board = SessionCode::new(SYNC_CODE)?.board_id();
    let mut alice = NetThread::start_for_board(board, NET_LISTEN, || {})?;
    let mut bob = NetThread::start_for_board(board, NET_LISTEN, || {})?;
    let alice_address = wait_for(&mut alice, |event| match event {
        NetEvent::Listening(address) => Some(address),
        _ => None,
    })
    .ok_or("alice never listened")?;
    bob.send(NetCommand::Join(JoinCommand::parse(&format!(
        "join {SYNC_CODE} {alice_address}"
    ))?));
    let one_peer = |event| matches!(event, NetEvent::Peers(1)).then_some(());
    assert_eq!(wait_for(&mut alice, one_peer), Some(()));
    assert_eq!(wait_for(&mut bob, one_peer), Some(()));
    Ok(())
}

#[test]
fn joining_by_code_alone_reports_why_it_cannot_start() -> Result<(), Box<dyn std::error::Error>> {
    let board = SessionCode::new(SYNC_CODE)?.board_id();
    let mut bob = NetThread::start_for_board(board, NET_LISTEN, || {})?;
    bob.send(NetCommand::Join(JoinCommand::parse(&format!(
        "join {SYNC_CODE}"
    ))?));
    let failure = wait_for(&mut bob, |event| match event {
        NetEvent::Failed(reason) => Some(reason),
        _ => None,
    });
    assert!(failure.is_some());
    Ok(())
}

/// Alice and Bob on one board, Bob joined at Alice's address and both up.
fn joined_pair() -> Result<(NetThread, NetThread), Box<dyn std::error::Error>> {
    let board = SessionCode::new(SYNC_CODE)?.board_id();
    let mut alice = NetThread::start_for_board(board, NET_LISTEN, || {})?;
    let mut bob = NetThread::start_for_board(board, NET_LISTEN, || {})?;
    let alice_address = wait_for(&mut alice, |event| match event {
        NetEvent::Listening(address) => Some(address),
        _ => None,
    })
    .ok_or("alice never listened")?;
    bob.send(NetCommand::Join(JoinCommand::parse(&format!(
        "join {SYNC_CODE} {alice_address}"
    ))?));
    let up = |event| matches!(event, NetEvent::Peers(1)).then_some(());
    wait_for(&mut alice, up).ok_or("alice never saw bob")?;
    wait_for(&mut bob, up).ok_or("bob never saw alice")?;
    Ok((alice, bob))
}

#[test]
fn a_full_outbox_drains_with_retries_alone_and_every_op_arrives()
-> Result<(), Box<dyn std::error::Error>> {
    let (mut alice, mut bob) = joined_pair()?;
    let mut replica = TombstoneBoard::new();
    let mut published = Vec::new();
    while alice.room() > 0 && published.len() < NET_OUTBOX_LIMIT {
        let count = u32::try_from(published.len()).unwrap_or(u32::MAX) + 2;
        let op = page_op(&mut replica, ALICE, count);
        published.push(op.clone());
        alice.send(NetCommand::Publish(op));
    }
    let deadline = Instant::now() + NET_SYNC_WAIT;
    while let Some(after) = alice.retry_after() {
        assert!(Instant::now() < deadline, "the outbox never drained");
        std::thread::sleep(after);
        alice.flush();
    }
    let mut received = Vec::new();
    while received.len() < published.len() {
        let op = wait_for(&mut bob, |event| match event {
            NetEvent::RemoteOp(op) => Some(op),
            _ => None,
        })
        .ok_or("an op never arrived")?;
        received.push(op);
    }
    assert_eq!(received, published);
    Ok(())
}

#[test]
fn ops_drawn_here_are_authored_by_the_link_peer_id() -> Result<(), Box<dyn std::error::Error>> {
    let (mut alice, mut bob) = joined_pair()?;
    let mut model = Model::new(alice.local_peer_id());
    model.add_page();
    for op in model.board.take_local_ops() {
        alice.send(NetCommand::Publish(op));
    }
    let author = wait_for(&mut bob, |event| match event {
        NetEvent::RemoteOp(Op::AddPage { id, .. }) => Some(id.peer),
        _ => None,
    });
    assert_eq!(author, Some(alice.local_peer_id()));
    Ok(())
}
