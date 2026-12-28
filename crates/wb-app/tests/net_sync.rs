//! Two net threads on localhost, joined by session code and address, keep one board in sync.

use std::time::Instant;

use wb_app::local_board::SimpleLocalBoard;
use wb_app::model::Model;
use wb_backend::config::NET_OUTBOX_LIMIT;
use wb_backend::session::net_thread::{Dht, NetCommand, NetEvent, NetThread};
use wb_core::{Board, Op, TombstoneBoard, WorldPos};
use wb_net::join::JoinCommand;
use wb_net::rendezvous::SessionCode;

use crate::support::config::{
    ALICE, BOB, DHT_BOOT_CODE, DHT_CODE, DHT_OTHER_CODE, NET_LISTEN, NET_POLL, NET_SYNC_WAIT,
    REACH, RED, SYNC_CODE, WIDTH,
};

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
fn two_net_threads_union_existing_logs_then_sync_draw_erase_and_pages()
-> Result<(), Box<dyn std::error::Error>> {
    let board = SessionCode::new(SYNC_CODE)?.board_id();
    let mut alice = NetThread::start_for_board(board, NET_LISTEN, Dht::default(), || {})?;
    let mut bob = NetThread::start_for_board(board, NET_LISTEN, Dht::default(), || {})?;
    let alice_address = wait_for(&mut alice, |event| match event {
        NetEvent::Listening { address, .. } => Some(address),
        _ => None,
    })
    .ok_or("alice never listened")?;
    let origin = WorldPos::new(0, 0);
    let mut alice_board = SimpleLocalBoard::new(alice.local_peer_id());
    let mut bob_board = SimpleLocalBoard::new(bob.local_peer_id());
    alice_board.add_stroke(&[origin], RED, WIDTH)?;
    alice_board.erase_touched(origin, REACH);
    alice_board.add_page();
    let before_join = alice_board.take_local_ops();
    assert_eq!(before_join.len(), 3, "add, erase, empty page");
    for op in &before_join {
        alice.send(NetCommand::Publish(op.clone()));
    }
    bob_board.add_stroke(&[origin], RED, WIDTH)?;
    let bob_before_join = bob_board.take_local_ops();
    for op in &bob_before_join {
        bob.send(NetCommand::Publish(op.clone()));
    }
    bob.send(NetCommand::Join(JoinCommand::parse(&format!(
        "join {SYNC_CODE} {alice_address}"
    ))?));
    let remote_op = |event| match event {
        NetEvent::RemoteOp(op) => Some(op),
        _ => None,
    };
    for expected in before_join {
        let op = wait_for(&mut bob, remote_op).ok_or("catch-up missing at bob")?;
        assert_eq!(op, expected);
        bob_board.apply_remote(op);
    }
    for expected in bob_before_join {
        let op = wait_for(&mut alice, remote_op).ok_or("catch-up missing at alice")?;
        assert_eq!(op, expected);
        alice_board.apply_remote(op);
    }
    assert_eq!(
        alice_board.board().state_hash(),
        bob_board.board().state_hash()
    );
    assert_eq!(bob_board.board().page_count(), 2);
    assert_eq!(bob_board.board().visible().count(), 1);
    // Live erase and drawing use the same path as catch-up, in both directions.
    bob_board.erase_touched(origin, REACH);
    for op in bob_board.take_local_ops() {
        bob.send(NetCommand::Publish(op.clone()));
        let received = wait_for(&mut alice, remote_op).ok_or("live erase missing")?;
        assert_eq!(received, op);
        alice_board.apply_remote(received);
    }
    alice_board.add_stroke(&[origin], RED, WIDTH)?;
    for op in alice_board.take_local_ops() {
        alice.send(NetCommand::Publish(op.clone()));
        let received = wait_for(&mut bob, remote_op).ok_or("live drawing missing")?;
        assert_eq!(received, op);
        bob_board.apply_remote(received);
    }
    assert_eq!(
        alice_board.board().state_hash(),
        bob_board.board().state_hash()
    );
    assert_eq!(bob_board.board().visible().count(), 1);
    alice.stop()?;
    bob.stop()?;
    Ok(())
}

#[test]
fn both_sides_report_the_peer_count() -> Result<(), Box<dyn std::error::Error>> {
    let board = SessionCode::new(SYNC_CODE)?.board_id();
    let mut alice = NetThread::start_for_board(board, NET_LISTEN, Dht::default(), || {})?;
    let mut bob = NetThread::start_for_board(board, NET_LISTEN, Dht::default(), || {})?;
    let alice_address = wait_for(&mut alice, |event| match event {
        NetEvent::Listening { address, .. } => Some(address),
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
    let mut bob = NetThread::start_for_board(board, NET_LISTEN, Dht::default(), || {})?;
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
    let mut alice = NetThread::start_for_board(board, NET_LISTEN, Dht::default(), || {})?;
    let mut bob = NetThread::start_for_board(board, NET_LISTEN, Dht::default(), || {})?;
    let alice_address = wait_for(&mut alice, |event| match event {
        NetEvent::Listening { address, .. } => Some(address),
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

fn code_board(code: &str) -> Result<wb_core::BoardId, Box<dyn std::error::Error>> {
    Ok(SessionCode::new(code)?.board_id())
}

#[test]
fn through_the_dht_the_code_alone_finds_the_board_and_syncs_it()
-> Result<(), Box<dyn std::error::Error>> {
    let mut boot = NetThread::start_for_board(
        code_board(DHT_BOOT_CODE)?,
        NET_LISTEN,
        Dht::default(),
        || {},
    )?;
    let boot_address = wait_for(&mut boot, |event| match event {
        NetEvent::Listening { multiaddr, .. } => Some(multiaddr),
        _ => None,
    })
    .ok_or("the bootstrap node never listened")?;
    let dht = Dht {
        bootstrap: vec![boot_address],
        advertise: Some(NET_LISTEN.ip()),
    };
    let board = code_board(DHT_CODE)?;
    let mut alice = NetThread::start_for_board(board, NET_LISTEN, dht.clone(), || {})?;
    let mut bob = NetThread::start_for_board(board, NET_LISTEN, dht.clone(), || {})?;
    let mut carol =
        NetThread::start_for_board(code_board(DHT_OTHER_CODE)?, NET_LISTEN, dht, || {})?;

    let mut replica = TombstoneBoard::new();
    let before_join = page_op(&mut replica, ALICE, 2);
    alice.send(NetCommand::Publish(before_join.clone()));
    alice.send(NetCommand::Join(JoinCommand::parse(&format!(
        "join {DHT_CODE}"
    ))?));
    bob.send(NetCommand::Join(JoinCommand::parse(&format!(
        "join {DHT_CODE}"
    ))?));
    carol.send(NetCommand::Join(JoinCommand::parse(&format!(
        "join {DHT_OTHER_CODE}"
    ))?));

    let at_bob = wait_for(&mut bob, |event| match event {
        NetEvent::RemoteOp(op) => Some(op),
        NetEvent::Failed(reason) => panic!("bob failed: {reason}"),
        _ => None,
    });
    assert_eq!(at_bob, Some(before_join));
    let from_bob = page_op(&mut replica, BOB, 3);
    bob.send(NetCommand::Publish(from_bob.clone()));
    let at_alice = wait_for(&mut alice, |event| match event {
        NetEvent::RemoteOp(op) => Some(op),
        _ => None,
    });
    assert_eq!(at_alice, Some(from_bob));
    assert!(
        std::iter::from_fn(|| carol.try_recv())
            .all(|event| !matches!(event, NetEvent::RemoteOp(_))),
        "a board with another code got an op"
    );
    Ok(())
}
