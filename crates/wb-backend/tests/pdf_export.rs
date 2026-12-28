//! PDF export: which pages the file holds and what each exported page holds (ADR 0027).

use std::collections::BTreeSet;

use wb_backend::{board::BoardView, board::DecodeAll, files};
use wb_core::{
    Board, EncodedPoints, LinearIndex, Op, Page, PeerId, Raw, StrokeCodec, TombstoneBoard,
};

use crate::support::backend::offline_with_pages;
use crate::support::config::{PDF_BLUE, PDF_ERASER_REACH, PDF_RED, PDF_STROKE_WIDTH};
use crate::support::pdf::{
    PdfPage, ScratchDir, assert_close, draw, draw_on, export, file_mode, on_page, rgb,
};

#[test]
fn export_writes_one_landscape_a4_page_per_chosen_page_top_to_bottom() {
    let mut backend = offline_with_pages(3);
    draw_on(&mut backend, Page(0), PDF_RED);
    draw_on(&mut backend, Page(2), PDF_BLUE);

    let pages = export(&mut backend, [Page(2), Page(0)]);

    assert_eq!(pages.len(), 2);
    for page in &pages {
        assert_close(&page.media_box, &[0.0, 0.0, 842.0, 595.0]);
    }
    assert_eq!(pages[0].operands("RG"), vec![rgb(PDF_RED)]);
    assert_eq!(pages[1].operands("RG"), vec![rgb(PDF_BLUE)]);
}

#[test]
fn a_stroke_keeps_its_place_colour_and_width_in_points() {
    let mut backend = offline_with_pages(2);
    let points = [
        on_page(Page(1), (1600, 1600)),
        on_page(Page(1), (3200, 4800)),
        on_page(Page(1), (4800, 1600)),
    ];
    draw(&mut backend, &points, PDF_RED);

    let page = &export(&mut backend, [Page(1)])[0];

    assert_close(&page.operands("RG")[0], &rgb(PDF_RED));
    assert_close(&page.operands("w")[0], &[2.0]);
    assert_eq!(page.operands("J"), vec![vec![1.0]]);
    assert_eq!(page.operands("j"), vec![vec![1.0]]);
    assert_close(&page.operands("m")[0], &[100.0, 495.0]);
    let lines = page.operands("l");
    assert_eq!(lines.len(), 2);
    assert_close(&lines[0], &[200.0, 295.0]);
    assert_close(&lines[1], &[300.0, 495.0]);
    assert_eq!(page.operands("S").len(), 1);
}

#[test]
fn a_single_point_is_drawn_as_a_dot() {
    let mut backend = offline_with_pages(1);
    draw(&mut backend, &[on_page(Page(0), (1600, 1600))], PDF_RED);

    let page = &export(&mut backend, [Page(0)])[0];

    assert_close(&page.operands("m")[0], &[100.0, 495.0]);
    assert_close(&page.operands("l")[0], &[100.0, 495.0]);
    assert_eq!(page.operands("S").len(), 1);
}

#[test]
fn strokes_are_drawn_bottom_first() {
    let mut backend = offline_with_pages(1);
    draw_on(&mut backend, Page(0), PDF_RED);
    draw_on(&mut backend, Page(0), PDF_BLUE);

    let page = &export(&mut backend, [Page(0)])[0];

    assert_eq!(page.operands("RG"), vec![rgb(PDF_RED), rgb(PDF_BLUE)]);
}

#[test]
fn a_stroke_whose_points_do_not_decode_is_left_out() {
    let broken = EncodedPoints(vec![0xff]);
    assert!(Raw.decode(&broken).is_err());
    let mut board = TombstoneBoard::new();
    let stamp = board.stamp(PeerId(1));
    let bbox = Page(0).printable_area();
    board.apply(Op::add(stamp, PDF_RED, PDF_STROKE_WIDTH, broken, bbox));
    let index = LinearIndex::new();
    let mut cache = DecodeAll::new(Raw);
    let view = BoardView {
        board: &board,
        index: &index,
        cache: &mut cache,
    };

    let pages = PdfPage::all_in(&files::pdf(view, &BTreeSet::from([Page(0)])));

    assert!(pages[0].operands("S").is_empty());
}

#[test]
fn every_page_is_clipped_to_its_bounds_before_any_stroke() {
    let mut backend = offline_with_pages(1);
    draw_on(&mut backend, Page(0), PDF_RED);

    let page = &export(&mut backend, [Page(0)])[0];

    let operators = page.operators();
    let clip = operators.iter().position(|&op| op == "W").expect("a clip");
    let first_stroke = operators
        .iter()
        .position(|&op| op == "S")
        .expect("a stroke");
    assert!(clip < first_stroke);
    assert_eq!(operators[clip - 1], "re");
    assert_close(&page.operands("re")[0], &[0.0, 0.0, 842.0, 595.0]);
}

#[test]
fn a_page_holds_only_the_strokes_that_reach_it() {
    let mut backend = offline_with_pages(2);
    draw_on(&mut backend, Page(0), PDF_RED);
    draw_on(&mut backend, Page(1), PDF_BLUE);

    let pages = export(&mut backend, [Page(1)]);

    assert_eq!(pages[0].operands("RG"), vec![rgb(PDF_BLUE)]);
}

#[test]
fn an_empty_page_is_exported_blank() {
    let mut backend = offline_with_pages(2);
    draw_on(&mut backend, Page(0), PDF_RED);

    let pages = export(&mut backend, [Page(1)]);

    assert_eq!(pages.len(), 1);
    assert!(pages[0].operands("S").is_empty());
}

#[test]
fn a_new_board_exports_one_blank_page() {
    let mut backend = offline_with_pages(1);
    let all = BTreeSet::from([Page(0)]);

    let pages = PdfPage::all_in(&files::pdf(backend.view(), &all));

    assert_eq!(pages.len(), 1);
    assert!(pages[0].operands("S").is_empty());
}

#[test]
fn an_erased_stroke_is_not_exported() {
    let mut backend = offline_with_pages(1);
    draw_on(&mut backend, Page(0), PDF_RED);
    draw(&mut backend, &[on_page(Page(0), (8000, 8000))], PDF_BLUE);
    assert_eq!(
        backend.erase_touched(on_page(Page(0), (8000, 8000)), PDF_ERASER_REACH),
        1
    );

    let page = &export(&mut backend, [Page(0)])[0];

    assert_eq!(page.operands("RG"), vec![rgb(PDF_RED)]);
}

#[test]
fn write_pdf_writes_the_same_bytes_to_the_file() {
    let mut backend = offline_with_pages(1);
    draw_on(&mut backend, Page(0), PDF_RED);
    let dir = ScratchDir::new("write");
    let path = dir.path("board.pdf");

    files::write_pdf(backend.view(), &BTreeSet::from([Page(0)]), &path).expect("written");

    assert_eq!(
        std::fs::read(&path).expect("readable"),
        files::pdf(backend.view(), &BTreeSet::from([Page(0)]))
    );
}

#[test]
fn write_pdf_puts_a_new_file_in_place_and_never_writes_into_the_old_one() {
    let mut backend = offline_with_pages(1);
    let dir = ScratchDir::new("replace");
    let path = dir.path("board.pdf");
    std::fs::write(&path, b"old").expect("old file");
    let other_name = dir.path("same-file.pdf");
    std::fs::hard_link(&path, &other_name).expect("hard link");

    files::write_pdf(backend.view(), &BTreeSet::from([Page(0)]), &path).expect("written");

    assert_eq!(std::fs::read(&other_name).expect("readable"), b"old");
    assert_eq!(
        std::fs::read(&path).expect("readable"),
        files::pdf(backend.view(), &BTreeSet::from([Page(0)]))
    );
}

#[test]
fn a_new_pdf_gets_the_permissions_of_any_new_file() {
    let mut backend = offline_with_pages(1);
    let dir = ScratchDir::new("mode");
    let usual = dir.path("usual");
    std::fs::write(&usual, b"").expect("usual file");
    let path = dir.path("board.pdf");

    files::write_pdf(backend.view(), &BTreeSet::from([Page(0)]), &path).expect("written");

    assert_eq!(file_mode(&path), file_mode(&usual));
}

#[test]
fn a_failed_write_pdf_reports_it_and_leaves_nothing_behind() {
    let mut backend = offline_with_pages(1);
    let dir = ScratchDir::new("failed");
    let taken = dir.path("board.pdf");
    std::fs::create_dir(&taken).expect("directory in the way");

    assert!(files::write_pdf(backend.view(), &BTreeSet::from([Page(0)]), &taken).is_err());

    assert!(taken.is_dir());
    assert_eq!(dir.entries(), 1);
}

#[test]
fn write_pdf_reports_a_path_it_cannot_write() {
    let mut backend = offline_with_pages(1);
    let dir = ScratchDir::new("missing");
    let path = dir.path("missing").join("board.pdf");

    assert!(files::write_pdf(backend.view(), &BTreeSet::from([Page(0)]), &path).is_err());
}
