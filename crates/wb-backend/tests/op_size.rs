//! Board ops made by the app fit the network's packets.

use wb_backend::board::local_board::SimpleLocalBoard;
use wb_backend::session::board_sync::BoardSync;
use wb_core::WorldPos;

use crate::support::config::{ALICE, LONG_STROKE_POINTS, LONG_STROKE_STEP, NET_BOARD, RED, WIDTH};

#[test]
fn every_piece_of_a_long_stroke_fits_in_one_packet() {
    let mut board = SimpleLocalBoard::new(ALICE);
    let points: Vec<WorldPos> = (0..LONG_STROKE_POINTS)
        .map(|i| WorldPos::new(i * LONG_STROKE_STEP, i * LONG_STROKE_STEP))
        .collect();
    board.add_stroke(&points, RED, WIDTH).unwrap();
    let pieces = board.take_local_ops();
    assert!(pieces.len() > 1, "the stroke did not need several pieces");
    let mut sync = BoardSync::new(NET_BOARD, ALICE);
    for piece in &pieces {
        assert_eq!(sync.publish(piece), Ok(()));
    }
}
