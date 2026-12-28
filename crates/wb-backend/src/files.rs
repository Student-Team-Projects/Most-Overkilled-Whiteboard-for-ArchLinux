//! Save, load, and PDF operations for whiteboard boards.

use std::{io, path::Path};

use pdf_writer::types::{LineCapStyle, LineJoinStyle};
use pdf_writer::{Content, Pdf, Rect, Ref};
use wb_core::{Board, Intersects, Page, Rgba, Stroke, StrokePoints, WorldPos};

use crate::board::BoardView;
use crate::config::PDF_PAGE_SIZE_PT;

/// The pages a visible stroke's bounding box touches, top to bottom: the pages the export dialog
/// checks by default.
///
/// See also: ADR 0027.
#[must_use]
pub fn drawn_pages(board: &impl Board) -> Vec<Page> {
    (0..board.page_count())
        .map(Page)
        .filter(|page| {
            let bounds = page.bounds();
            board
                .visible()
                .any(|stroke| stroke.bbox.intersects(&bounds))
        })
        .collect()
}

/// A vector PDF of `pages`, top to bottom whatever their order in `pages`, each once: one
/// landscape A4 page of 842 × 595 pt per board page, holding the visible strokes that reach it,
/// bottom first, in their colour, with width in points equal to world width / 16 and round caps
/// and joins, clipped to the page. Strokes whose points do not decode are left out.
///
/// See also: ADR 0027.
#[must_use]
pub fn pdf(mut view: BoardView<'_>, pages: &[Page]) -> Vec<u8> {
    let mut pages = pages.to_vec();
    pages.sort_unstable();
    pages.dedup();

    let mut ids = (1..).map(Ref::new);
    let mut next_id = || ids.next().unwrap_or(Ref::new(i32::MAX));
    let catalog = next_id();
    let page_tree = next_id();
    let page_ids: Vec<(Ref, Ref)> = pages.iter().map(|_| (next_id(), next_id())).collect();

    let mut pdf = Pdf::new();
    pdf.catalog(catalog).pages(page_tree);
    pdf.pages(page_tree)
        .kids(page_ids.iter().map(|&(page, _)| page))
        .count(i32::try_from(pages.len()).unwrap_or(i32::MAX));
    let (width, height) = PDF_PAGE_SIZE_PT;
    for (&page, &(page_id, content_id)) in pages.iter().zip(&page_ids) {
        pdf.page(page_id)
            .parent(page_tree)
            .media_box(Rect::new(0.0, 0.0, width, height))
            .contents(content_id)
            .resources();
        pdf.stream(content_id, &page_content(&mut view, page));
    }
    pdf.finish()
}

/// Writes [`pdf`] of `pages` to `path`, replacing any file there.
///
/// # Errors
///
/// The file system's error if `path` cannot be written.
pub fn write_pdf(view: BoardView<'_>, pages: &[Page], path: &Path) -> io::Result<()> {
    std::fs::write(path, pdf(view, pages))
}

fn page_content(view: &mut BoardView<'_>, page: Page) -> Vec<u8> {
    let (width, height) = PDF_PAGE_SIZE_PT;
    let to_page = PagePoints::new(page);
    let mut content = Content::new();
    content
        .save_state()
        .rect(0.0, 0.0, width, height)
        .clip_nonzero()
        .end_path()
        .set_line_cap(LineCapStyle::RoundCap)
        .set_line_join(LineJoinStyle::RoundJoin);
    let bounds = page.bounds();
    for stroke in view.board.visible() {
        if stroke.bbox.intersects(&bounds)
            && let Ok(points) = view.cache.get(stroke)
        {
            draw_stroke(&mut content, &to_page, stroke, points);
        }
    }
    content.restore_state();
    content.finish().to_vec()
}

/// Strokes a line through `points`; a lone point becomes a line of length zero, which the round
/// cap draws as a dot.
fn draw_stroke(
    content: &mut Content,
    to_page: &PagePoints,
    stroke: &Stroke,
    points: &StrokePoints,
) {
    let points = Vec::from(points);
    let Some((&first, rest)) = points.split_first() else {
        return;
    };
    let Rgba([red, green, blue, _]) = stroke.color;
    let [red, green, blue] =
        [red, green, blue].map(|channel| f32::from(channel) / f32::from(u8::MAX));
    content
        .set_stroke_rgb(red, green, blue)
        .set_line_width(to_page.length(i64::from(stroke.width)));
    let (start_x, start_y) = to_page.point(first);
    content.move_to(start_x, start_y);
    if rest.is_empty() {
        content.line_to(start_x, start_y);
    }
    for &point in rest {
        let (x, y) = to_page.point(point);
        content.line_to(x, y);
    }
    content.stroke();
}

/// Maps world positions on one board page to PDF points on its exported page, whose origin is
/// the bottom-left corner and whose `y` grows upwards.
struct PagePoints {
    corner: WorldPos,
    points_per_unit: f32,
}

impl PagePoints {
    fn new(page: Page) -> Self {
        let bounds = page.bounds();
        let width_in_units = bounds.max.x - bounds.min.x;
        Self {
            corner: bounds.min,
            points_per_unit: PDF_PAGE_SIZE_PT.0 / units_as_f32(width_in_units),
        }
    }

    fn length(&self, units: i64) -> f32 {
        units_as_f32(units) * self.points_per_unit
    }

    fn point(&self, point: WorldPos) -> (f32, f32) {
        let x = self.length(point.x.saturating_sub(self.corner.x));
        let y = self.length(point.y.saturating_sub(self.corner.y));
        (x, PDF_PAGE_SIZE_PT.1 - y)
    }
}

#[allow(clippy::cast_precision_loss)] // lengths within a page stay below 2^24, exact in f32
fn units_as_f32(units: i64) -> f32 {
    units as f32
}
