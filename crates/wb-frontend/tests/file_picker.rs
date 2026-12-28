//! A file picker answers later, without blocking the frame that asks.

use std::path::PathBuf;

use crate::support::saving::open_picker;

#[test]
fn an_open_picker_has_no_answer_yet() {
    let (_answer, pick) = open_picker();
    assert_eq!(pick.try_take(), None);
}

#[test]
fn a_closed_picker_gives_the_chosen_path_or_a_cancel() {
    let (answer, pick) = open_picker();
    assert!(answer.send(Some(PathBuf::from("board.wb"))).is_ok());
    assert_eq!(pick.try_take(), Some(Some(PathBuf::from("board.wb"))));

    let (answer, pick) = open_picker();
    assert!(answer.send(None).is_ok());
    assert_eq!(pick.try_take(), Some(None));
}

#[test]
fn a_picker_gone_without_an_answer_counts_as_cancelled() {
    let (answer, pick) = open_picker();
    drop(answer);
    assert_eq!(pick.try_take(), Some(None));
}
