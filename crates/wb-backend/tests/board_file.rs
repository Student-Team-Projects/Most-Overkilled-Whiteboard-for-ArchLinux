//! Saving a board to a file and opening the file as a new session.

use std::io::ErrorKind;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

use proptest::prelude::*;
use wb_backend::EditOutcome;
use wb_backend::board::local_board::SimpleLocalBoard;
use wb_backend::config::{
    BOARD_FILE_MAX_BYTES, BOARD_FILE_MAX_PAGES, BOARD_FILE_VERSION, NET_OUTBOX_LIMIT,
    PIECE_BUDGET_BYTES,
};
use wb_backend::files::{BoardFile, BoardFileError};
use wb_backend::session::{StartChoice, StartError};
use wb_core::{Aabb, Board, EncodedPoints, Op, Page, Raw, StrokeCodec, WorldPos};

use crate::support::backend::{LongStroke, Pair};
use crate::support::board_file::{
    Dir, Picture, apply, edits, file_with, offline, open, oversize_points, refusal,
};
use crate::support::config::{
    BOB, COLOR, DOT_FILE, DOT_POINTS_AT, FILE_VERSION_AT, JUNK_LEN, LARGE_FILE_STROKES,
    LONG_STROKE_POINTS, ORIGIN, REACH, RED, WIDTH,
};
use crate::support::stroke_cache::numbered_stroke;

#[test]
fn a_saved_board_is_the_documented_bytes() {
    let mut board = offline();
    assert_eq!(board.add_stroke(&[ORIGIN], RED, WIDTH), EditOutcome::Done);
    assert_eq!(board.add_page(), EditOutcome::Done);
    let dir = Dir::new();
    board.save(&dir.path("board.wb")).unwrap();
    assert_eq!(std::fs::read(dir.path("board.wb")).unwrap(), DOT_FILE);
}

#[test]
fn an_opened_file_shows_its_strokes_and_pages() {
    let path = Dir::new();
    let board = open(StartChoice::open_file(&path.file("board.wb", &DOT_FILE)).unwrap());
    let half = i64::from(WIDTH / 2);
    let bbox = Aabb::new(WorldPos::new(-half, -half), WorldPos::new(half, half));
    let points = EncodedPoints(DOT_FILE[DOT_POINTS_AT + 1..].to_vec());
    assert_eq!(
        Picture::of(&board),
        Picture {
            pages: 2,
            strokes: vec![(RED, WIDTH, bbox, points)],
        }
    );
}

proptest! {
    // Each case starts a network thread.
    #![proptest_config(ProptestConfig::with_cases(32))]

    #[test]
    fn a_board_opens_as_it_was_saved(edits in edits()) {
        let mut saved = offline();
        apply(&mut saved, &edits);
        let dir = Dir::new();
        saved.save(&dir.path("board.wb")).unwrap();
        let opened = open(StartChoice::open_file(&dir.path("board.wb")).unwrap());
        prop_assert_eq!(Picture::of(&opened), Picture::of(&saved));
    }
}

proptest! {
    #[test]
    fn a_file_with_one_byte_changed_opens_or_is_refused(at in 0..DOT_FILE.len(), byte: u8) {
        let mut bytes = DOT_FILE;
        bytes[at] = byte;
        // Returning at all is the check: no panic.
        let _ = refusal(&bytes);
    }

    #[test]
    fn any_bytes_open_or_are_refused(junk in prop::collection::vec(any::<u8>(), 0..JUNK_LEN)) {
        // Behind a valid header, so the junk reaches the decoder.
        let bytes = [&DOT_FILE[..=FILE_VERSION_AT], &junk].concat();
        prop_assert!(matches!(refusal(&bytes), None | Some(BoardFileError::Damaged)));
    }
}

#[test]
fn a_stroke_drawn_on_an_opened_board_is_on_top() {
    let mut board = open(StartChoice::open_file(&Dir::new().file("a.wb", &DOT_FILE)).unwrap());
    assert_eq!(board.add_stroke(&[ORIGIN], COLOR, WIDTH), EditOutcome::Done);
    let colors: Vec<_> = board.board().visible().map(|s| s.color).collect();
    assert_eq!(colors, [RED, COLOR]);
}

#[test]
fn the_eraser_works_on_opened_strokes() {
    let mut board = open(StartChoice::open_file(&Dir::new().file("a.wb", &DOT_FILE)).unwrap());
    assert_eq!(board.erase_touched(ORIGIN, REACH), 1);
    assert_eq!(board.board().visible().count(), 0);
}

#[test]
fn opening_a_file_twice_gives_two_sessions() {
    let dir = Dir::new();
    let path = dir.file("board.wb", &DOT_FILE);
    let first = StartChoice::open_file(&path).unwrap();
    let second = StartChoice::open_file(&path).unwrap();
    assert_ne!(first.session_code(), second.session_code());
}

#[test]
fn a_peer_gets_a_file_larger_than_the_outbox_and_edits_do_not_wait() {
    let strokes = usize::try_from(LARGE_FILE_STROKES).unwrap();
    assert!(strokes > NET_OUTBOX_LIMIT);
    let mut saved = offline();
    for i in 0..LARGE_FILE_STROKES {
        let stroke = saved.add_stroke(&[WorldPos::new(i, 0)], RED, WIDTH);
        assert_eq!(stroke, EditOutcome::Done);
    }
    assert_eq!(saved.add_page(), EditOutcome::Done);
    let dir = Dir::new();
    saved.save(&dir.path("board.wb")).unwrap();
    let choice = StartChoice::open_file(&dir.path("board.wb")).unwrap();
    let mut opened = open(choice.clone());
    opened.poll();
    assert!(!opened.status().edits_paused);

    let mut pair = Pair::joined_to(choice);
    pair.until(|pair| {
        pair.bob.board().visible().count() == strokes && pair.bob.board().page_count() == 2
    });
    assert_eq!(Picture::of(&pair.bob), Picture::of(&saved));
}

#[test]
fn a_file_of_another_kind_or_version_is_told_apart_from_a_damaged_one() {
    assert_eq!(refusal(b""), Some(BoardFileError::NotABoardFile));
    assert_eq!(refusal(b"%PDF-1.7"), Some(BoardFileError::NotABoardFile));
    let mut newer = DOT_FILE;
    newer[FILE_VERSION_AT] = BOARD_FILE_VERSION + 1;
    assert_eq!(
        refusal(&newer),
        Some(BoardFileError::UnknownVersion {
            got: BOARD_FILE_VERSION + 1,
            expected: BOARD_FILE_VERSION,
        })
    );
}

#[test]
fn a_file_cut_anywhere_or_with_bytes_added_is_damaged() {
    for len in FILE_VERSION_AT..DOT_FILE.len() {
        assert_eq!(
            refusal(&DOT_FILE[..len]),
            Some(BoardFileError::Damaged),
            "{len} bytes"
        );
    }
    let longer = [&DOT_FILE[..], &[0]].concat();
    assert_eq!(refusal(&longer), Some(BoardFileError::Damaged));
}

#[test]
fn a_file_with_a_stroke_that_does_not_decode_is_damaged() {
    // One byte of points instead of five.
    let bytes = [&DOT_FILE[..DOT_POINTS_AT], &[1, 0]].concat();
    assert_eq!(refusal(&bytes), Some(BoardFileError::Damaged));
}

#[test]
fn a_file_with_a_stroke_too_big_to_send_is_damaged() {
    let points = oversize_points().0;
    // The length as a two-byte varint.
    let len = [
        u8::try_from(points.len() % 128).unwrap() | 128,
        u8::try_from(points.len() / 128).unwrap(),
    ];
    let bytes = [&DOT_FILE[..DOT_POINTS_AT], &len, &points].concat();
    assert_eq!(refusal(&bytes), Some(BoardFileError::Damaged));
}

#[test]
fn a_long_stroke_with_pieces_of_exactly_the_limit_is_kept_whole() {
    let mut saved = offline();
    let stroke = LongStroke::new(LONG_STROKE_POINTS);
    assert_eq!(
        saved.add_stroke(&stroke.points, RED, WIDTH),
        EditOutcome::Done
    );
    assert!(
        saved
            .board()
            .visible()
            .any(|s| s.points.0.len() == PIECE_BUDGET_BYTES)
    );
    let dir = Dir::new();
    saved.save(&dir.path("board.wb")).unwrap();
    let opened = open(StartChoice::open_file(&dir.path("board.wb")).unwrap());
    assert_eq!(Picture::of(&opened), Picture::of(&saved));
}

#[test]
fn a_file_over_the_size_limit_is_refused_before_it_is_read_whole() {
    let dir = Dir::new();
    let path = dir.file("board.wb", &DOT_FILE[..=FILE_VERSION_AT]);
    let resize = |len: usize| {
        let file = std::fs::OpenOptions::new().write(true).open(&path).unwrap();
        file.set_len(u64::try_from(len).unwrap()).unwrap();
    };
    resize(BOARD_FILE_MAX_BYTES + 1);
    assert_eq!(BoardFile::read(&path), Err(BoardFileError::TooLarge));
    // At the limit the zeros are read: no pages, no strokes, then bytes left over.
    resize(BOARD_FILE_MAX_BYTES);
    assert_eq!(BoardFile::read(&path), Err(BoardFileError::Damaged));
    // A big file of another kind is told by how it starts.
    let video = dir.file("video.mp4", b"....ftyp");
    std::fs::OpenOptions::new()
        .write(true)
        .open(&video)
        .unwrap()
        .set_len(u64::try_from(BOARD_FILE_MAX_BYTES).unwrap() * 4)
        .unwrap();
    assert_eq!(BoardFile::read(&video), Err(BoardFileError::NotABoardFile));
    // Endless: reading it whole would never return.
    let endless = BoardFile::read(Path::new("/dev/zero"));
    assert_eq!(endless, Err(BoardFileError::NotABoardFile));
}

#[test]
fn a_file_with_more_pages_than_the_limit_is_damaged() {
    let at_limit = file_with(BOARD_FILE_MAX_PAGES, &[]);
    assert_eq!(refusal(&at_limit), None);
    let over = file_with(BOARD_FILE_MAX_PAGES + 1, &[]);
    assert_eq!(refusal(&over), Some(BoardFileError::Damaged));
}

#[test]
fn a_file_with_a_stroke_below_the_last_page_is_damaged() {
    // The first row past the last page a file may hold, gap included.
    let past = Page(BOARD_FILE_MAX_PAGES).bounds().min.y;
    let reach = i64::from(WIDTH / 2);
    let lowest = file_with(1, &[WorldPos::new(0, past - 1 - reach)]);
    assert_eq!(refusal(&lowest), None);
    let below = file_with(1, &[WorldPos::new(0, past - reach)]);
    assert_eq!(refusal(&below), Some(BoardFileError::Damaged));
}

#[test]
fn a_board_past_the_page_limit_saves_the_pages_and_strokes_that_fit() {
    let mut board = offline();
    assert_eq!(board.add_stroke(&[ORIGIN], RED, WIDTH), EditOutcome::Done);
    let past = WorldPos::new(0, Page(BOARD_FILE_MAX_PAGES).bounds().min.y);
    assert_eq!(board.add_stroke(&[past], COLOR, WIDTH), EditOutcome::Done);
    assert_eq!(board.board().page_count(), BOARD_FILE_MAX_PAGES + 1);
    let dir = Dir::new();
    board.save(&dir.path("board.wb")).unwrap();
    let file = BoardFile::read(&dir.path("board.wb")).unwrap();
    assert_eq!(file.pages, BOARD_FILE_MAX_PAGES);
    assert_eq!(
        file.strokes.iter().map(|s| s.color).collect::<Vec<_>>(),
        [RED]
    );
}

#[test]
fn a_board_too_big_for_a_file_is_not_saved_over_the_old_one() {
    // Strokes from a peer, each as big as fits one op: cheaper than drawing them.
    let piece = Raw
        .encode(
            &LongStroke::new(LONG_STROKE_POINTS).points,
            PIECE_BUDGET_BYTES,
        )
        .unwrap()
        .remove(0);
    let mut board = SimpleLocalBoard::new(BOB);
    for seq in 0..=u64::try_from(BOARD_FILE_MAX_BYTES / piece.0.len()).unwrap() {
        let bbox = Aabb::new(ORIGIN, ORIGIN);
        board.apply_remote(Op::Add(numbered_stroke(seq, piece.clone(), bbox)));
    }
    let dir = Dir::new();
    let path = dir.file("board.wb", &DOT_FILE);
    let error = BoardFile::write(board.board(), &path).unwrap_err();
    assert_eq!(error.kind(), ErrorKind::FileTooLarge);
    assert_eq!(std::fs::read(&path).unwrap(), DOT_FILE);
    assert_eq!(dir.file_count(), 1);
}

#[test]
fn a_missing_file_is_reported_by_the_start_choice() {
    assert_eq!(
        StartChoice::open_file(&Dir::new().path("missing.wb")),
        Err(StartError::File(BoardFileError::Read(ErrorKind::NotFound)))
    );
}

#[test]
fn strokes_a_file_could_not_open_with_are_left_out() {
    let mut board = SimpleLocalBoard::new(BOB);
    board.add_stroke(&[ORIGIN], RED, WIDTH).unwrap();
    let bbox = Aabb::new(ORIGIN, ORIGIN);
    board.apply_remote(Op::Add(numbered_stroke(1, EncodedPoints(vec![0]), bbox)));
    board.apply_remote(Op::Add(numbered_stroke(2, oversize_points(), bbox)));
    assert_eq!(board.board().visible().count(), 3);
    let dir = Dir::new();
    BoardFile::write(board.board(), &dir.path("board.wb")).unwrap();
    let file = BoardFile::read(&dir.path("board.wb")).unwrap();
    assert_eq!(
        file.strokes.iter().map(|s| s.color).collect::<Vec<_>>(),
        [RED]
    );
}

#[test]
fn saving_puts_a_new_file_in_place_and_never_writes_into_the_old_one() {
    let dir = Dir::new();
    let path = dir.file("board.wb", &DOT_FILE);
    // A second name for the old file shows what happened to its contents.
    let old = dir.path("old.wb");
    std::fs::hard_link(&path, &old).unwrap();
    offline().save(&path).unwrap();
    assert_eq!(BoardFile::read(&path).unwrap().strokes, []);
    assert_eq!(std::fs::read(&old).unwrap(), DOT_FILE);
    assert_eq!(dir.file_count(), 2);
}

#[test]
fn saving_through_a_symlink_replaces_the_file_it_points_to() {
    let dir = Dir::new();
    let target = dir.file("target.wb", &DOT_FILE);
    let link = dir.path("link.wb");
    std::os::unix::fs::symlink(&target, &link).unwrap();
    offline().save(&link).unwrap();
    assert!(link.is_symlink());
    assert_eq!(BoardFile::read(&target).unwrap().strokes, []);
}

#[test]
fn saving_through_a_symlink_to_nothing_fails_and_keeps_the_link() {
    let dir = Dir::new();
    let link = dir.path("link.wb");
    std::os::unix::fs::symlink(dir.path("missing.wb"), &link).unwrap();
    let error = offline().save(&link).unwrap_err();
    assert_eq!(error.kind(), ErrorKind::NotFound);
    assert!(link.is_symlink());
    assert_eq!(dir.file_count(), 1);
}

#[test]
fn a_save_that_cannot_start_keeps_the_old_file_and_the_unsaved_changes() {
    let dir = Dir::new();
    let path = dir.file("board.wb", &DOT_FILE);
    let mut board = offline();
    assert_eq!(board.add_page(), EditOutcome::Done);
    // Nothing can be created next to the old file.
    dir.set_mode(0o555);
    let saved = board.save(&path);
    dir.set_mode(0o755);
    assert_eq!(saved.unwrap_err().kind(), ErrorKind::PermissionDenied);
    assert_eq!(std::fs::read(&path).unwrap(), DOT_FILE);
    assert_eq!(dir.file_count(), 1);
    assert!(board.has_unsaved_changes());
}

#[test]
fn saving_keeps_the_permissions_of_the_old_file() {
    let mode = |path: &Path| std::fs::metadata(path).unwrap().permissions().mode() & 0o777;
    let dir = Dir::new();
    let path = dir.file("board.wb", b"");
    // More private, and more open, than the usual umask gives.
    for kept in [0o600, 0o666] {
        std::fs::set_permissions(&path, PermissionsExt::from_mode(kept)).unwrap();
        offline().save(&path).unwrap();
        assert_eq!(mode(&path), kept);
    }
    let usual = dir.file("usual", b"");
    offline().save(&dir.path("new.wb")).unwrap();
    assert_eq!(mode(&dir.path("new.wb")), mode(&usual));
}

#[test]
fn a_failed_save_reports_it_leaves_no_file_and_keeps_changes_unsaved() {
    let dir = Dir::new();
    // The last step, putting the file in place, fails: a directory is in the way.
    let taken = dir.path("board.wb");
    std::fs::create_dir(&taken).unwrap();
    let mut board = offline();
    assert_eq!(board.add_page(), EditOutcome::Done);
    assert!(board.save(&taken).is_err());
    assert!(board.has_unsaved_changes());
    assert!(taken.is_dir());
    assert_eq!(dir.file_count(), 1);
    assert_eq!(
        board
            .save(&dir.path("missing/board.wb"))
            .unwrap_err()
            .kind(),
        ErrorKind::NotFound
    );
}

#[test]
fn changes_are_unsaved_until_a_save() {
    let dir = Dir::new();
    let mut board = offline();
    assert!(!board.has_unsaved_changes(), "a new board");
    let edits: [fn(&mut wb_backend::Backend); 3] = [
        |board| assert_eq!(board.add_stroke(&[ORIGIN], RED, WIDTH), EditOutcome::Done),
        |board| assert_eq!(board.add_page(), EditOutcome::Done),
        |board| assert_eq!(board.erase_touched(ORIGIN, REACH), 1),
    ];
    for edit in edits {
        edit(&mut board);
        assert!(board.has_unsaved_changes());
        board.save(&dir.path("board.wb")).unwrap();
        assert!(!board.has_unsaved_changes());
    }
    let opened = open(StartChoice::open_file(&dir.file("dot.wb", &DOT_FILE)).unwrap());
    assert!(!opened.has_unsaved_changes(), "an opened file");
}

#[test]
fn changes_from_peers_are_unsaved_too() {
    let mut pair = Pair::joined();
    assert!(!pair.bob.has_unsaved_changes());
    assert_eq!(pair.alice.add_page(), EditOutcome::Done);
    pair.until(|pair| pair.bob.board().page_count() == 2);
    assert!(pair.bob.has_unsaved_changes());
}
