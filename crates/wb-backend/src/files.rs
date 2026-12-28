//! Save, load, and PDF operations for whiteboard boards.

mod board_file;

pub use board_file::{BoardFile, BoardFileError, SavedStroke};

use std::{
    collections::BTreeSet,
    fs::Permissions,
    io::{self, Write},
    os::unix::fs::PermissionsExt,
    path::Path,
};

use pdf_writer::types::{LineCapStyle, LineJoinStyle};
use pdf_writer::{Content, Pdf, Rect, Ref};
use wb_core::{Board, Intersects, Page, Rgba, Stroke, StrokePoints, WorldPos};

use crate::board::BoardView;
use crate::config::NEW_FILE_MODE;

/// A vector PDF of `pages`, top to bottom: one PDF page per board page, of the board page's size
/// in points (landscape A4, 842 × 595 pt), holding the visible strokes that reach it, bottom
/// first, in their colour, with width in points equal to world width / [`Page::UNITS_PER_POINT`]
/// and round caps and joins, clipped to the page. Strokes whose points do not decode are left
/// out. Colours are opaque: alpha is not written (opacity is
/// open, ADR 0028).
///
/// Every page in `pages` is written, also one past the board's last page, which comes out blank.
/// An empty `pages` gives a PDF without pages, which viewers may refuse; the export dialog always
/// chooses at least one page.
///
/// See also: ADR 0027.
#[must_use]
pub fn pdf(mut view: BoardView<'_>, pages: &BTreeSet<Page>) -> Vec<u8> {
    let mut next_ref = Ref::new(1);
    let catalog = next_ref.bump();
    let page_tree = next_ref.bump();
    let page_ids: Vec<(Ref, Ref)> = pages
        .iter()
        .map(|_| (next_ref.bump(), next_ref.bump()))
        .collect();

    let mut pdf = Pdf::new();
    pdf.catalog(catalog).pages(page_tree);
    pdf.pages(page_tree)
        .kids(page_ids.iter().map(|&(page, _)| page))
        .count(i32::try_from(pages.len()).unwrap_or(i32::MAX));
    for (&page, &(page_id, content_id)) in pages.iter().zip(&page_ids) {
        let to_page = PagePoints::new(page);
        let (width, height) = to_page.size;
        pdf.page(page_id)
            .parent(page_tree)
            .media_box(Rect::new(0.0, 0.0, width, height))
            .contents(content_id)
            .resources();
        pdf.stream(content_id, &page_content(&mut view, page, &to_page));
    }
    pdf.finish()
}

/// Writes [`pdf`] of `pages` to `path`, replacing any file there. The PDF goes to a new file in
/// the same folder, which takes the place of the old one only once it is completely written, so
/// the old file is never cut short. Blocks until the file is written.
///
/// # Errors
///
/// The file system's error if `path` cannot be written; a file already at `path` is then
/// unchanged and no new file is left behind.
pub fn write_pdf(view: BoardView<'_>, pages: &BTreeSet<Page>, path: &Path) -> io::Result<()> {
    let bytes = pdf(view, pages);
    let folder = match path.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent,
        _ => Path::new("."),
    };
    let mut file = tempfile::Builder::new()
        .permissions(Permissions::from_mode(NEW_FILE_MODE))
        .tempfile_in(folder)?;
    file.write_all(&bytes)?;
    file.as_file().sync_all()?;
    file.persist(path)?;
    Ok(())
}

fn page_content(view: &mut BoardView<'_>, page: Page, to_page: &PagePoints) -> Vec<u8> {
    let (width, height) = to_page.size;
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
            draw_stroke(&mut content, to_page, stroke, points);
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
        .set_line_width(PagePoints::length(i64::from(stroke.width)));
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
    size: (f32, f32),
}

impl PagePoints {
    fn new(page: Page) -> Self {
        let bounds = page.bounds();
        Self {
            corner: bounds.min,
            size: (
                Self::length(bounds.max.x - bounds.min.x),
                Self::length(bounds.max.y - bounds.min.y),
            ),
        }
    }

    fn length(units: i64) -> f32 {
        units_as_f32(units) / units_as_f32(Page::UNITS_PER_POINT)
    }

    fn point(&self, point: WorldPos) -> (f32, f32) {
        let x = Self::length(point.x.saturating_sub(self.corner.x));
        let y = Self::length(point.y.saturating_sub(self.corner.y));
        (x, self.size.1 - y)
    }
}

#[allow(clippy::cast_precision_loss)] // lengths within a page stay below 2^24, exact in f32
fn units_as_f32(units: i64) -> f32 {
    units as f32
}
