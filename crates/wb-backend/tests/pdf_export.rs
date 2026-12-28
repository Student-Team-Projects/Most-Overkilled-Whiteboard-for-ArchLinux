//! PDF export: which pages the dialog checks and what each exported page holds (ADR 0027).

use wb_backend::{Backend, EditOutcome, board::BoardView, board::DecodeAll, files};
use wb_core::{
    Board, EncodedPoints, LinearIndex, Op, Page, PeerId, Raw, Rgba, StrokeCodec, TombstoneBoard,
    WorldPos,
};

use crate::support::config::{PDF_BLUE, PDF_RED, PDF_STROKE_WIDTH, PDF_TOLERANCE};
use crate::support::pdf::{PdfPage, offline_backend};

/// `offset`, in world units, from the top-left corner of `page`.
fn on_page(page: Page, offset: (i64, i64)) -> WorldPos {
    let corner = page.bounds().min;
    WorldPos::new(corner.x + offset.0, corner.y + offset.1)
}

fn draw(backend: &mut Backend, points: &[WorldPos], color: Rgba) {
    let outcome = backend.add_stroke(points, color, PDF_STROKE_WIDTH);
    assert_eq!(outcome, EditOutcome::Done);
}

fn draw_on(backend: &mut Backend, page: Page, color: Rgba) {
    let points = [on_page(page, (1600, 1600)), on_page(page, (3200, 3200))];
    draw(backend, &points, color);
}

fn with_pages(count: u32) -> Backend {
    let mut backend = offline_backend();
    for _ in 1..count {
        assert_eq!(backend.add_page(), EditOutcome::Done);
    }
    backend
}

fn export(backend: &mut Backend, pages: &[Page]) -> Vec<PdfPage> {
    PdfPage::all_in(&files::pdf(backend.view(), pages))
}

fn assert_close(actual: &[f32], expected: &[f32]) {
    assert_eq!(actual.len(), expected.len(), "{actual:?} vs {expected:?}");
    for (a, e) in actual.iter().zip(expected) {
        assert!((a - e).abs() < PDF_TOLERANCE, "{actual:?} vs {expected:?}");
    }
}

fn rgb(Rgba([r, g, b, _]): Rgba) -> Vec<f32> {
    [r, g, b].iter().map(|&c| f32::from(c) / 255.0).collect()
}

#[test]
fn drawn_pages_are_those_a_visible_stroke_touches() {
    let mut backend = with_pages(4);
    draw_on(&mut backend, Page(0), PDF_RED);
    draw_on(&mut backend, Page(2), PDF_BLUE);
    draw_on(&mut backend, Page(3), PDF_BLUE);
    let erased = backend.erase_touched(on_page(Page(3), (1600, 1600)), PDF_STROKE_WIDTH);
    assert_eq!(erased, 1);

    assert_eq!(files::drawn_pages(backend.board()), vec![Page(0), Page(2)]);
}

#[test]
fn a_new_board_has_no_drawn_pages() {
    assert!(files::drawn_pages(offline_backend().board()).is_empty());
}

#[test]
fn export_writes_one_landscape_a4_page_per_chosen_page_top_to_bottom() {
    let mut backend = with_pages(3);
    draw_on(&mut backend, Page(0), PDF_RED);
    draw_on(&mut backend, Page(2), PDF_BLUE);

    let pages = export(&mut backend, &[Page(2), Page(0), Page(2)]);

    assert_eq!(pages.len(), 2);
    for page in &pages {
        assert_close(&page.media_box, &[0.0, 0.0, 842.0, 595.0]);
    }
    assert_eq!(pages[0].operands("RG"), vec![rgb(PDF_RED)]);
    assert_eq!(pages[1].operands("RG"), vec![rgb(PDF_BLUE)]);
}

#[test]
fn a_stroke_keeps_its_place_colour_and_width_in_points() {
    let mut backend = with_pages(2);
    let points = [
        on_page(Page(1), (1600, 1600)),
        on_page(Page(1), (3200, 4800)),
        on_page(Page(1), (4800, 1600)),
    ];
    draw(&mut backend, &points, PDF_RED);

    let page = &export(&mut backend, &[Page(1)])[0];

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
    let mut backend = offline_backend();
    draw(&mut backend, &[on_page(Page(0), (1600, 1600))], PDF_RED);

    let page = &export(&mut backend, &[Page(0)])[0];

    assert_close(&page.operands("m")[0], &[100.0, 495.0]);
    assert_close(&page.operands("l")[0], &[100.0, 495.0]);
    assert_eq!(page.operands("S").len(), 1);
}

#[test]
fn strokes_are_drawn_bottom_first() {
    let mut backend = offline_backend();
    draw_on(&mut backend, Page(0), PDF_RED);
    draw_on(&mut backend, Page(0), PDF_BLUE);

    let page = &export(&mut backend, &[Page(0)])[0];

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

    let pages = PdfPage::all_in(&files::pdf(view, &[Page(0)]));

    assert!(pages[0].operands("S").is_empty());
}

#[test]
fn every_page_is_clipped_to_its_bounds_before_any_stroke() {
    let mut backend = offline_backend();
    draw_on(&mut backend, Page(0), PDF_RED);

    let page = &export(&mut backend, &[Page(0)])[0];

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
    let mut backend = with_pages(2);
    draw_on(&mut backend, Page(0), PDF_RED);
    draw_on(&mut backend, Page(1), PDF_BLUE);

    let pages = export(&mut backend, &[Page(1)]);

    assert_eq!(pages[0].operands("RG"), vec![rgb(PDF_BLUE)]);
}

#[test]
fn an_empty_page_is_exported_blank() {
    let mut backend = with_pages(2);
    draw_on(&mut backend, Page(0), PDF_RED);

    let pages = export(&mut backend, &[Page(1)]);

    assert_eq!(pages.len(), 1);
    assert!(pages[0].operands("S").is_empty());
}

#[test]
fn write_pdf_writes_the_same_bytes_to_the_file() {
    let mut backend = offline_backend();
    draw_on(&mut backend, Page(0), PDF_RED);
    let path = std::env::temp_dir().join(format!("wb-export-{}.pdf", std::process::id()));

    files::write_pdf(backend.view(), &[Page(0)], &path).expect("written");

    let written = std::fs::read(&path).expect("readable");
    let _ = std::fs::remove_file(&path);
    assert_eq!(written, files::pdf(backend.view(), &[Page(0)]));
}

#[test]
fn write_pdf_reports_a_path_it_cannot_write() {
    let mut backend = offline_backend();
    let path = std::env::temp_dir()
        .join(format!("wb-missing-dir-{}", std::process::id()))
        .join("board.pdf");

    assert!(files::write_pdf(backend.view(), &[Page(0)], &path).is_err());
}
