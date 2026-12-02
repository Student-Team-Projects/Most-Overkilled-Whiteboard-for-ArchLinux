//! Two net threads on localhost, joined by session code and address, keep one board in sync.

use std::time::Instant;

use wb_app::board_sync::BoardSync;
use wb_app::net_thread::{NetCommand, NetEvent, NetThread};
use wb_core::{Board, Op, TombstoneBoard};
use wb_net::join::JoinCommand;
use wb_net::rendezvous::SessionCode;

use crate::support::config::{
    ALICE, BOB, LAN_CODE, LAN_OTHER_CODE_A, LAN_OTHER_CODE_B, LAN_QUIET_WAIT, LOOPBACK_BROADCAST,
    NET_LISTEN, NET_POLL, NET_SYNC_WAIT, SYNC_CODE,
};

fn wait_for<T>(net: &NetThread, mut wanted: impl FnMut(NetEvent) -> Option<T>) -> Option<T> {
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
    let board = BoardSync::board_id_for(&SessionCode::new(SYNC_CODE)?);
    let mut alice = NetThread::start_for_board(board, NET_LISTEN, None, || {})?;
    let mut bob = NetThread::start_for_board(board, NET_LISTEN, None, || {})?;
    let alice_address = wait_for(&alice, |event| match event {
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

    let early = wait_for(&bob, |event| match event {
        NetEvent::RemoteOp(op) => Some(op),
        _ => None,
    });
    assert_eq!(early, Some(before_join));

    let from_bob = page_op(&mut replica, BOB, 3);
    bob.send(NetCommand::Publish(from_bob.clone()));
    let at_alice = wait_for(&alice, |event| match event {
        NetEvent::RemoteOp(op) => Some(op),
        _ => None,
    });
    assert_eq!(at_alice, Some(from_bob));

    let from_alice = page_op(&mut replica, ALICE, 4);
    alice.send(NetCommand::Publish(from_alice.clone()));
    let at_bob = wait_for(&bob, |event| match event {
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
    let board = BoardSync::board_id_for(&SessionCode::new(SYNC_CODE)?);
    let alice = NetThread::start_for_board(board, NET_LISTEN, None, || {})?;
    let mut bob = NetThread::start_for_board(board, NET_LISTEN, None, || {})?;
    let alice_address = wait_for(&alice, |event| match event {
        NetEvent::Listening(address) => Some(address),
        _ => None,
    })
    .ok_or("alice never listened")?;
    bob.send(NetCommand::Join(JoinCommand::parse(&format!(
        "join {SYNC_CODE} {alice_address}"
    ))?));
    let one_peer = |event| matches!(event, NetEvent::Peers(1)).then_some(());
    assert_eq!(wait_for(&alice, one_peer), Some(()));
    assert_eq!(wait_for(&bob, one_peer), Some(()));
    Ok(())
}

#[test]
fn on_a_lan_the_code_alone_finds_the_board_and_syncs_it() -> Result<(), Box<dyn std::error::Error>>
{
    let board = BoardSync::board_id_for(&SessionCode::new(LAN_CODE)?);
    let mut alice = NetThread::start_for_board(board, NET_LISTEN, Some(LOOPBACK_BROADCAST), || {})?;
    let mut bob = NetThread::start_for_board(board, NET_LISTEN, Some(LOOPBACK_BROADCAST), || {})?;
    let mut replica = TombstoneBoard::new();
    let before_join = page_op(&mut replica, ALICE, 2);
    alice.send(NetCommand::Publish(before_join.clone()));
    bob.send(NetCommand::Join(JoinCommand::parse(&format!(
        "join {LAN_CODE}"
    ))?));
    let at_bob = wait_for(&bob, |event| match event {
        NetEvent::RemoteOp(op) => Some(op),
        NetEvent::Failed(reason) => panic!("bob failed: {reason}"),
        _ => None,
    });
    assert_eq!(at_bob, Some(before_join));
    let from_bob = page_op(&mut replica, BOB, 3);
    bob.send(NetCommand::Publish(from_bob.clone()));
    let at_alice = wait_for(&alice, |event| match event {
        NetEvent::RemoteOp(op) => Some(op),
        _ => None,
    });
    assert_eq!(at_alice, Some(from_bob));
    Ok(())
}

#[test]
fn on_a_lan_another_code_never_connects() -> Result<(), Box<dyn std::error::Error>> {
    let board = |code| -> Result<_, Box<dyn std::error::Error>> {
        Ok(BoardSync::board_id_for(&SessionCode::new(code)?))
    };
    let alice = NetThread::start_for_board(
        board(LAN_OTHER_CODE_A)?,
        NET_LISTEN,
        Some(LOOPBACK_BROADCAST),
        || {},
    )?;
    let bob = NetThread::start_for_board(
        board(LAN_OTHER_CODE_B)?,
        NET_LISTEN,
        Some(LOOPBACK_BROADCAST),
        || {},
    )?;
    std::thread::sleep(LAN_QUIET_WAIT);
    let connected = |net: &NetThread| {
        std::iter::from_fn(|| net.try_recv())
            .any(|event| matches!(event, NetEvent::Peers(n) if n > 0))
    };
    assert!(!connected(&alice));
    assert!(!connected(&bob));
    Ok(())
}
