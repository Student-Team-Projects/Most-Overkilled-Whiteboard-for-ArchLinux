//! The headless facade used by the window: admission, publication and replication.

use std::time::Instant;

use wb_backend::config::{NET_OUTBOX_LIMIT, NET_TICK_INTERVAL};
use wb_backend::session::net_thread::Dht;
use wb_backend::session::{SessionCode, StartChoice};
use wb_backend::{Backend, EditError, EditOutcome};
use wb_core::{Board, CodecError, WorldPos};

use crate::support::backend::{LongStroke, Pair};
use crate::support::config::{
    AUTHOR, COLOR, FACADE_UNPUBLISHED_WAIT, LONG_STROKE_POINTS, NET_LISTEN, NET_POLL,
    NET_SYNC_WAIT, REACH, RED, SYNC_CODE, WIDTH,
};

#[test]
fn two_backends_draw_erase_and_add_pages_in_sync() {
    let mut pair = Pair::joined();
    let origin = WorldPos::new(0, 0);
    assert_eq!(
        pair.alice.add_stroke(&[origin], RED, WIDTH),
        EditOutcome::Done
    );
    let erased = pair.alice.board().visible().next().unwrap().id;
    assert_eq!(pair.alice.erase_touched(origin, REACH), 1);
    assert_eq!(
        pair.alice
            .add_stroke(&[WorldPos::new(10_000, 0)], RED, WIDTH),
        EditOutcome::Done
    );
    assert_eq!(
        pair.bob
            .add_stroke(&[WorldPos::new(20_000, 0)], COLOR, WIDTH + 1),
        EditOutcome::Done
    );
    assert_eq!(pair.alice.add_page(), EditOutcome::Done);
    pair.until(|pair| {
        pair.alice.board().visible().count() == 2
            && pair.bob.board().visible().count() == 2
            && pair.alice.board().page_count() == 2
            && pair.bob.board().page_count() == 2
            && pair.alice.board().state_hash() == pair.bob.board().state_hash()
    });
    let alice: Vec<_> = pair
        .alice
        .board()
        .visible()
        .map(|s| (s.id, s.color, s.width))
        .collect();
    let bob: Vec<_> = pair
        .bob
        .board()
        .visible()
        .map(|s| (s.id, s.color, s.width))
        .collect();
    assert_eq!(alice, bob);
    assert!(alice.iter().all(|(id, _, _)| *id != erased));
    assert!(
        alice
            .iter()
            .any(|(_, color, width)| *color == RED && *width == WIDTH)
    );
    assert!(
        alice
            .iter()
            .any(|(_, color, width)| *color == COLOR && *width == WIDTH + 1)
    );
}

#[test]
fn local_ops_reach_the_peer_only_after_publish() {
    let mut pair = Pair::joined();
    assert_eq!(
        pair.alice.add_stroke(&[WorldPos::new(0, 0)], RED, WIDTH),
        EditOutcome::Done
    );
    pair.poll_for(FACADE_UNPUBLISHED_WAIT);
    assert_eq!(pair.alice.board().visible().count(), 1);
    assert_eq!(pair.bob.board().visible().count(), 0);
    pair.alice.publish();
    pair.until(|pair| pair.bob.board().visible().count() == 1);
    assert_eq!(
        pair.alice.board().state_hash(),
        pair.bob.board().state_hash()
    );
}

#[test]
fn the_frame_admission_budget_is_256_ops() {
    let mut backend = Backend::open_with(
        StartChoice::new_board(SYNC_CODE).unwrap(),
        NET_LISTEN,
        Dht::default(),
        || {},
    );
    assert_eq!(NET_OUTBOX_LIMIT, 256);
    assert_eq!(backend.add_stroke(&[], RED, WIDTH), EditOutcome::Done);
    for i in 0..NET_OUTBOX_LIMIT {
        assert_eq!(
            backend.add_stroke(&[WorldPos::new(i64::try_from(i).unwrap(), 0)], RED, WIDTH),
            EditOutcome::Done
        );
    }
    assert_eq!(
        backend.add_stroke(&[WorldPos::new(-1, 0)], RED, WIDTH),
        EditOutcome::Wait
    );
    assert_eq!(backend.board().visible().count(), NET_OUTBOX_LIMIT);
    assert!(backend.status().edits_paused);
    // Polling before publication must still reserve every unpublished op.
    backend.poll();
    assert_eq!(
        backend.add_stroke(&[WorldPos::new(-1, 0)], RED, WIDTH),
        EditOutcome::Wait
    );
    backend.publish();
    assert_eq!(
        backend.add_page(),
        EditOutcome::Wait,
        "publish restored room within the frame"
    );
}

#[test]
fn nothing_accepted_is_lost_after_a_full_frame() {
    let mut pair = Pair::joined();
    for i in 0..NET_OUTBOX_LIMIT {
        assert_eq!(
            pair.alice
                .add_stroke(&[WorldPos::new(i64::try_from(i).unwrap(), 0)], RED, WIDTH),
            EditOutcome::Done
        );
    }
    assert_eq!(
        pair.alice.add_stroke(&[WorldPos::new(-1, 0)], RED, WIDTH),
        EditOutcome::Wait
    );
    let expected: Vec<_> = pair.alice.board().visible().map(|s| s.id).collect();
    assert_eq!(expected.len(), NET_OUTBOX_LIMIT);
    pair.alice.publish();
    pair.until(|pair| pair.bob.board().visible().count() == NET_OUTBOX_LIMIT);
    assert_eq!(
        pair.bob.board().visible().map(|s| s.id).collect::<Vec<_>>(),
        expected
    );
}

#[test]
fn every_accepted_op_debits_the_frame_budget() {
    let stroke = LongStroke::new(LONG_STROKE_POINTS);
    assert!(stroke.pieces > 1 && stroke.pieces + 1 < NET_OUTBOX_LIMIT);
    let mut backend = Backend::open_with(
        StartChoice::new_board(SYNC_CODE).unwrap(),
        NET_LISTEN,
        Dht::default(),
        || {},
    );
    assert_eq!(
        backend.add_stroke(&stroke.points, RED, WIDTH),
        EditOutcome::Done
    );
    assert_eq!(backend.board().visible().count(), stroke.pieces);
    assert_eq!(backend.erase_touched(WorldPos::new(0, 0), REACH), 1);
    for _ in 0..NET_OUTBOX_LIMIT - stroke.pieces - 1 {
        assert_eq!(backend.add_page(), EditOutcome::Done);
    }
    assert_eq!(backend.add_page(), EditOutcome::Wait);
    assert_eq!(
        backend.board().page_count(),
        u32::try_from(NET_OUTBOX_LIMIT - stroke.pieces).unwrap()
    );
}

#[test]
fn a_stroke_that_does_not_fit_adds_nothing() {
    let stroke = LongStroke::new(LONG_STROKE_POINTS);
    assert!(stroke.pieces > 1 && stroke.pieces < NET_OUTBOX_LIMIT);
    let mut backend = Backend::open_with(
        StartChoice::new_board(SYNC_CODE).unwrap(),
        NET_LISTEN,
        Dht::default(),
        || {},
    );
    for _ in 0..NET_OUTBOX_LIMIT - (stroke.pieces - 1) {
        assert_eq!(backend.add_page(), EditOutcome::Done);
    }
    assert!(
        !backend.status().edits_paused,
        "remaining room must be nonzero"
    );
    assert_eq!(
        backend.add_stroke(&stroke.points, RED, WIDTH),
        EditOutcome::Wait
    );
    assert_eq!(backend.board().visible().count(), 0);
    assert!(backend.take_changed_area().is_none());
    backend.publish();
    let deadline = Instant::now() + NET_SYNC_WAIT;
    loop {
        backend.poll();
        match backend.add_stroke(&stroke.points, RED, WIDTH) {
            EditOutcome::Done => break,
            EditOutcome::Wait => {}
            other @ EditOutcome::Dropped(_) => panic!("retry dropped a valid stroke: {other:?}"),
        }
        assert!(Instant::now() < deadline, "stroke never fit");
        std::thread::sleep(NET_POLL);
    }
    assert_eq!(backend.board().visible().count(), stroke.pieces);
    let ids: std::collections::BTreeSet<_> = backend.board().visible().map(|s| s.id).collect();
    assert_eq!(ids.len(), stroke.pieces);
    backend.publish();
    backend.poll();
    assert_eq!(backend.board().visible().count(), stroke.pieces);
}

#[test]
fn a_stroke_needing_more_than_the_whole_outbox_is_dropped() {
    let stroke = LongStroke::oversized();
    let mut backend = Backend::open_with(
        StartChoice::new_board(SYNC_CODE).unwrap(),
        NET_LISTEN,
        Dht::default(),
        || {},
    );
    let EditOutcome::Dropped(EditError::TooManyPieces { needed }) =
        backend.add_stroke(&stroke.points, RED, WIDTH)
    else {
        panic!("oversized stroke was not dropped");
    };
    assert_eq!(needed, stroke.pieces);
    assert_eq!(
        EditError::TooManyPieces { needed }.to_string(),
        format!("{needed} pieces, more than the outbox holds")
    );
    assert_eq!(backend.board().visible().count(), 0);
    assert!(backend.take_changed_area().is_none());
}

#[test]
fn with_no_room_a_page_waits_and_is_not_queued() {
    let mut backend = Backend::open_with(
        StartChoice::new_board(SYNC_CODE).unwrap(),
        NET_LISTEN,
        Dht::default(),
        || {},
    );
    for _ in 0..NET_OUTBOX_LIMIT {
        assert_eq!(backend.add_page(), EditOutcome::Done);
    }
    let pages = backend.board().page_count();
    assert_eq!(backend.add_page(), EditOutcome::Wait);
    backend.publish();
    let deadline = Instant::now() + NET_SYNC_WAIT;
    while backend.status().edits_paused {
        backend.poll();
        assert!(Instant::now() < deadline, "outbox never made room");
        std::thread::sleep(NET_POLL);
    }
    backend.poll();
    assert_eq!(backend.board().page_count(), pages);
}

#[test]
fn the_eraser_erases_only_as_many_as_there_is_room_for() {
    let mut backend = Backend::open_with(
        StartChoice::new_board(SYNC_CODE).unwrap(),
        NET_LISTEN,
        Dht::default(),
        || {},
    );
    for _ in 0..3 {
        assert_eq!(
            backend.add_stroke(&[WorldPos::new(0, 0)], RED, WIDTH),
            EditOutcome::Done
        );
    }
    let before: Vec<_> = backend.board().visible().map(|s| s.id).collect();
    for _ in 0..NET_OUTBOX_LIMIT - before.len() - 1 {
        assert_eq!(backend.add_page(), EditOutcome::Done);
    }
    assert_eq!(backend.erase_touched(WorldPos::new(0, 0), REACH), 1);
    assert_eq!(
        backend.board().visible().map(|s| s.id).collect::<Vec<_>>(),
        before[1..]
    );
    assert_eq!(backend.erase_touched(WorldPos::new(0, 0), REACH), 0);
    assert!(backend.status().edits_paused);
}

#[test]
fn offline_has_no_admission_limit() {
    let stroke = LongStroke::oversized();
    let mut backend = Backend::offline(SessionCode::new(SYNC_CODE).unwrap(), AUTHOR);
    assert_eq!(
        backend.add_stroke(&stroke.points, RED, WIDTH),
        EditOutcome::Done
    );
    assert_eq!(backend.board().visible().count(), stroke.pieces);
    assert_eq!(backend.erase_touched(WorldPos::new(0, 0), REACH), 1);
    for _ in 0..3 {
        assert_eq!(backend.add_page(), EditOutcome::Done);
    }
    let hash = backend.board().state_hash();
    backend.publish();
    backend.poll();
    assert_eq!(backend.board().state_hash(), hash);
    assert_eq!(backend.board().visible().count(), stroke.pieces - 1);
    assert_eq!(backend.board().page_count(), 4);
    assert!(!backend.status().edits_paused);
    assert!(backend.listening().is_none());
    assert!(backend.retry_after(false).is_none());
    assert_eq!(backend.retry_after(true), Some(NET_TICK_INTERVAL));
    assert!(matches!(
        backend.add_stroke(
            &[WorldPos::new(0, 0), WorldPos::new(i64::MAX, 0)],
            RED,
            WIDTH
        ),
        EditOutcome::Dropped(EditError::Codec(CodecError::UnsplittableDelta))
    ));
    assert_eq!(backend.board().state_hash(), hash);
}

#[test]
fn open_with_reports_a_start_failure_and_still_opens() {
    let occupied = std::net::UdpSocket::bind(NET_LISTEN).unwrap();
    let mut backend = Backend::open_with(
        StartChoice::new_board(SYNC_CODE).unwrap(),
        occupied.local_addr().unwrap(),
        Dht::default(),
        || {},
    );
    assert!(backend.status().problem.is_some());
    assert!(backend.listening().is_none());
    assert_eq!(
        backend.add_stroke(&[WorldPos::new(0, 0)], RED, WIDTH),
        EditOutcome::Done
    );
    assert_eq!(backend.board().visible().count(), 1);
    assert!(!backend.status().edits_paused);
}
