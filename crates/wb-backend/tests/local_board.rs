//! `SimpleLocalBoard`: strokes in through the codec, out through the eraser.

use wb_backend::board::local_board::{SimpleLocalBoard, StrokeAdmission};
use wb_core::{Aabb, Board, CodecError, Op, Raw, Stroke, StrokeCodec, WorldPos};

use crate::support::config::{
    AUTHOR, BOB, LONG_STROKE_POINTS, LONG_STROKE_STEP, REACH, RED, WIDTH,
};

fn points_of(stroke: &Stroke) -> Option<Vec<WorldPos>> {
    Some(Vec::from(&Raw.decode(&stroke.points).ok()?))
}

#[test]
fn a_stroke_is_stored_once_with_bounds_covering_its_width() {
    let mut board = SimpleLocalBoard::new(AUTHOR);
    let points = [WorldPos::new(0, 0), WorldPos::new(100, -50)];
    board.add_stroke(&points, RED, WIDTH).unwrap();
    let strokes: Vec<&Stroke> = board.board().visible().collect();
    let [stroke] = strokes.as_slice() else {
        panic!("expected one stroke, got {}", strokes.len());
    };
    assert_eq!(points_of(stroke).unwrap(), points);
    let half = i64::from(WIDTH / 2);
    assert_eq!(
        stroke.bbox,
        Aabb::new(
            WorldPos::new(-half, -50 - half),
            WorldPos::new(100 + half, half)
        )
    );
    assert_eq!((stroke.color, stroke.width), (RED, WIDTH));
}

#[test]
fn a_long_stroke_becomes_pieces_that_meet_end_to_start() {
    let mut board = SimpleLocalBoard::new(AUTHOR);
    let points: Vec<WorldPos> = (0..LONG_STROKE_POINTS)
        .map(|i| WorldPos::new(i * LONG_STROKE_STEP, 0))
        .collect();
    board.add_stroke(&points, RED, WIDTH).unwrap();
    let pieces: Vec<Vec<WorldPos>> = board
        .board()
        .visible()
        .map(|s| points_of(s).unwrap())
        .collect();
    assert!(
        pieces.len() > 1,
        "the stroke fits one piece; make it longer"
    );
    for pair in pieces.windows(2) {
        assert_eq!(pair[0].last(), pair[1].first());
    }
    let mut joined = pieces[0].clone();
    for piece in &pieces[1..] {
        joined.extend_from_slice(&piece[1..]);
    }
    assert_eq!(joined, points);
}

#[test]
fn no_points_add_nothing() {
    let mut board = SimpleLocalBoard::new(AUTHOR);
    board.add_stroke(&[], RED, WIDTH).unwrap();
    assert_eq!(board.board().visible().count(), 0);
}

#[test]
fn the_eraser_removes_only_the_strokes_it_touches() {
    let mut board = SimpleLocalBoard::new(AUTHOR);
    let touched = [WorldPos::new(0, 0), WorldPos::new(1_000, 0)];
    let untouched = [WorldPos::new(0, 1_000), WorldPos::new(1_000, 1_000)];
    board.add_stroke(&touched, RED, WIDTH).unwrap();
    board.add_stroke(&untouched, RED, WIDTH).unwrap();
    board.erase_touched(WorldPos::new(500, i64::from(REACH)), REACH);
    let left: Vec<Vec<WorldPos>> = board
        .board()
        .visible()
        .map(|s| points_of(s).unwrap())
        .collect();
    assert_eq!(left, [untouched.to_vec()]);
}

#[test]
fn the_eraser_misses_a_stroke_just_out_of_reach() {
    let mut board = SimpleLocalBoard::new(AUTHOR);
    board
        .add_stroke(&[WorldPos::new(0, 0)], RED, WIDTH)
        .unwrap();
    let just_out = i64::from(REACH) + i64::from(WIDTH / 2) + 1;
    board.erase_touched(WorldPos::new(just_out, 0), REACH);
    assert_eq!(board.board().visible().count(), 1);
    board.erase_touched(WorldPos::new(just_out - 1, 0), REACH);
    assert_eq!(board.board().visible().count(), 0);
}

#[test]
fn adding_a_page_grows_the_board_by_one_page_and_leaves_its_strokes() {
    let mut board = SimpleLocalBoard::new(AUTHOR);
    board
        .add_stroke(&[WorldPos::new(0, 0)], RED, WIDTH)
        .unwrap();
    assert_eq!(board.board().page_count(), 1);
    board.add_page();
    board.add_page();
    assert_eq!(board.board().page_count(), 3);
    assert_eq!(board.board().visible().count(), 1);
}

fn draw(board: &mut SimpleLocalBoard, from: WorldPos, to: WorldPos) -> Result<(), CodecError> {
    board.add_stroke(&[from, to], RED, WIDTH)
}

#[test]
fn ops_made_here_are_handed_out_once() {
    let mut board = SimpleLocalBoard::new(AUTHOR);
    draw(&mut board, WorldPos::new(0, 0), WorldPos::new(100, 0)).unwrap();
    board.add_page();
    board.erase_touched(WorldPos::new(50, 0), REACH);
    let ops = board.take_local_ops();
    assert!(matches!(
        ops.as_slice(),
        [Op::Add(_), Op::AddPage { .. }, Op::Erase { .. }]
    ));
    assert!(board.take_local_ops().is_empty());
}

#[test]
fn replaying_ops_from_another_peer_gives_the_same_board_and_nothing_to_send() {
    let mut theirs = SimpleLocalBoard::new(AUTHOR);
    draw(&mut theirs, WorldPos::new(0, 0), WorldPos::new(100, 0)).unwrap();
    draw(
        &mut theirs,
        WorldPos::new(0, 1000),
        WorldPos::new(100, 1000),
    )
    .unwrap();
    theirs.add_page();
    theirs.erase_touched(WorldPos::new(50, 0), REACH);
    let mut ours = SimpleLocalBoard::new(BOB);
    for op in theirs.take_local_ops() {
        ours.apply_remote(op);
    }
    assert_eq!(ours.board().state_hash(), theirs.board().state_hash());
    let ids =
        |board: &SimpleLocalBoard| -> Vec<_> { board.board().visible().map(|s| s.id).collect() };
    assert_eq!(ids(&ours), ids(&theirs));
    assert!(ours.take_local_ops().is_empty());
}

#[test]
fn a_stroke_from_another_peer_can_be_erased_here() {
    let mut theirs = SimpleLocalBoard::new(AUTHOR);
    draw(&mut theirs, WorldPos::new(0, 0), WorldPos::new(100, 0)).unwrap();
    let mut ours = SimpleLocalBoard::new(BOB);
    for op in theirs.take_local_ops() {
        ours.apply_remote(op);
    }
    ours.erase_touched(WorldPos::new(50, 0), REACH);
    assert_eq!(ours.board().visible().count(), 0);
    assert!(matches!(
        ours.take_local_ops().as_slice(),
        [Op::Erase { .. }]
    ));
}

fn long_stroke() -> Vec<WorldPos> {
    (0..LONG_STROKE_POINTS)
        .map(|i| WorldPos::new(i * LONG_STROKE_STEP, 0))
        .collect()
}

#[test]
fn a_stroke_needing_more_ops_than_allowed_adds_nothing_and_says_how_many() {
    let mut board = SimpleLocalBoard::new(AUTHOR);
    let needed = match board
        .add_stroke_within(&long_stroke(), RED, WIDTH, 1)
        .unwrap()
    {
        StrokeAdmission::NoRoom { needed } => needed,
        StrokeAdmission::Added(ops) => panic!("added {ops} ops with room for 1"),
    };
    assert!(needed > 1);
    assert_eq!(board.board().visible().count(), 0);
    assert!(board.take_local_ops().is_empty());
    assert_eq!(
        board
            .add_stroke_within(&long_stroke(), RED, WIDTH, needed)
            .unwrap(),
        StrokeAdmission::Added(needed)
    );
    assert_eq!(board.take_local_ops().len(), needed);
}

#[test]
fn the_eraser_erases_at_most_the_allowed_number_of_strokes() {
    let mut board = SimpleLocalBoard::new(AUTHOR);
    draw(&mut board, WorldPos::new(0, 0), WorldPos::new(100, 0)).unwrap();
    draw(&mut board, WorldPos::new(0, 10), WorldPos::new(100, 10)).unwrap();
    let _ = board.take_local_ops();
    assert_eq!(
        board.erase_touched_within(WorldPos::new(50, 5), REACH, 1),
        1
    );
    assert_eq!(board.board().visible().count(), 1);
    assert_eq!(
        board.erase_touched_within(WorldPos::new(50, 5), REACH, 1),
        1
    );
    assert_eq!(board.board().visible().count(), 0);
}

#[test]
fn remote_ops_in_any_order_and_repeated_give_the_same_board() {
    let mut theirs = SimpleLocalBoard::new(AUTHOR);
    draw(&mut theirs, WorldPos::new(0, 0), WorldPos::new(100, 0)).unwrap();
    draw(
        &mut theirs,
        WorldPos::new(0, 1000),
        WorldPos::new(100, 1000),
    )
    .unwrap();
    theirs.add_page();
    theirs.erase_touched(WorldPos::new(50, 0), REACH);
    let ops = theirs.take_local_ops();
    let mut ours = SimpleLocalBoard::new(BOB);
    for op in ops.iter().rev().chain(&ops) {
        ours.apply_remote(op.clone());
    }
    assert_eq!(ours.board().state_hash(), theirs.board().state_hash());
    let ids =
        |board: &SimpleLocalBoard| -> Vec<_> { board.board().visible().map(|s| s.id).collect() };
    assert_eq!(ids(&ours), ids(&theirs));
    ours.erase_touched(WorldPos::new(50, 1000), REACH);
    assert_eq!(
        ours.board().visible().count(),
        0,
        "a stroke applied out of order is not erasable"
    );
}

#[test]
fn separated_local_adds_are_reported_as_one_covering_area() {
    let mut board = SimpleLocalBoard::new(AUTHOR);
    board
        .add_stroke(&[WorldPos::new(0, 0)], RED, WIDTH)
        .unwrap();
    board
        .add_stroke(&[WorldPos::new(10_000, 20_000)], RED, WIDTH)
        .unwrap();

    let bounds: Vec<_> = board.board().visible().map(|stroke| stroke.bbox).collect();
    let [first, second] = bounds.as_slice() else {
        panic!("expected two strokes, got {}", bounds.len());
    };
    let expected = Aabb::new(
        WorldPos::new(first.min.x.min(second.min.x), first.min.y.min(second.min.y)),
        WorldPos::new(first.max.x.max(second.max.x), first.max.y.max(second.max.y)),
    );
    assert_eq!(board.take_changed_area(), Some(expected));
    assert_eq!(board.take_changed_area(), None);
}

#[test]
fn local_erase_reports_its_area_and_adding_a_page_does_not() {
    let mut board = SimpleLocalBoard::new(AUTHOR);
    board.add_page();
    assert_eq!(board.take_changed_area(), None);

    board
        .add_stroke(&[WorldPos::new(0, 0)], RED, WIDTH)
        .unwrap();
    let bbox = board.board().visible().next().unwrap().bbox;
    assert_eq!(board.take_changed_area(), Some(bbox));

    board.erase_touched(WorldPos::new(0, 0), REACH);
    assert_eq!(board.take_changed_area(), Some(bbox));
}

#[test]
fn remote_add_and_erase_each_report_their_changed_area() {
    let mut source = SimpleLocalBoard::new(AUTHOR);
    source
        .add_stroke(&[WorldPos::new(0, 0)], RED, WIDTH)
        .unwrap();
    let add = source.take_local_ops().remove(0);
    let Op::Add(stroke) = &add else {
        panic!("expected a stroke add");
    };
    let bbox = stroke.bbox;

    let mut board = SimpleLocalBoard::new(BOB);
    board.apply_remote(add);
    assert_eq!(board.take_changed_area(), Some(bbox));

    source.erase_touched(WorldPos::new(0, 0), REACH);
    let erase = source.take_local_ops().remove(0);
    board.apply_remote(erase);
    assert_eq!(board.take_changed_area(), Some(bbox));
    assert_eq!(board.take_changed_area(), None);
}

#[test]
fn duplicate_remote_add_and_erase_before_add_report_nothing() {
    let mut source = SimpleLocalBoard::new(AUTHOR);
    source
        .add_stroke(&[WorldPos::new(0, 0)], RED, WIDTH)
        .unwrap();
    let add = source.take_local_ops().remove(0);
    source.erase_touched(WorldPos::new(0, 0), REACH);
    let erase = source.take_local_ops().remove(0);

    let mut duplicate = SimpleLocalBoard::new(BOB);
    duplicate.apply_remote(add.clone());
    assert!(duplicate.take_changed_area().is_some());
    duplicate.apply_remote(add.clone());
    assert_eq!(duplicate.take_changed_area(), None);

    let mut out_of_order = SimpleLocalBoard::new(BOB);
    out_of_order.apply_remote(erase);
    assert_eq!(out_of_order.take_changed_area(), None);
    out_of_order.apply_remote(add);
    assert_eq!(out_of_order.take_changed_area(), None);
}
