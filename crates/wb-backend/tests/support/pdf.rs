//! PDF export fixtures: drawing on pages, reading an exported PDF back, and a scratch folder.

// A PDF or fixture the tests cannot read back must fail the test immediately.
#![allow(clippy::unwrap_used)]

use std::collections::BTreeSet;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use wb_backend::{Backend, EditOutcome, files};
use wb_core::{Page, Rgba, WorldPos};

use super::config::{PDF_STROKE_WIDTH, PDF_TOLERANCE};

/// `offset`, in world units, from the top-left corner of `page`.
pub fn on_page(page: Page, offset: (i64, i64)) -> WorldPos {
    let corner = page.bounds().min;
    WorldPos::new(corner.x + offset.0, corner.y + offset.1)
}

/// Draws a stroke through `points` in `color`, `PDF_STROKE_WIDTH` wide; it must go on the board.
pub fn draw(backend: &mut Backend, points: &[WorldPos], color: Rgba) {
    let outcome = backend.add_stroke(points, color, PDF_STROKE_WIDTH);
    assert_eq!(outcome, EditOutcome::Done);
}

/// Draws a short diagonal stroke near the top-left corner of `page`.
pub fn draw_on(backend: &mut Backend, page: Page, color: Rgba) {
    let points = [on_page(page, (1600, 1600)), on_page(page, (3200, 3200))];
    draw(backend, &points, color);
}

/// The pages of a PDF of `pages`, read back.
pub fn export<const N: usize>(backend: &mut Backend, pages: [Page; N]) -> Vec<PdfPage> {
    PdfPage::all_in(&files::pdf(backend.view(), &BTreeSet::from(pages)))
}

/// Fails unless `actual` and `expected` have the same length and each pair is within
/// `PDF_TOLERANCE`.
pub fn assert_close(actual: &[f32], expected: &[f32]) {
    assert_eq!(actual.len(), expected.len(), "{actual:?} vs {expected:?}");
    for (a, e) in actual.iter().zip(expected) {
        assert!((a - e).abs() < PDF_TOLERANCE, "{actual:?} vs {expected:?}");
    }
}

/// The PDF stroke colour operands of `color`: each channel from 0 to 1, alpha left out.
pub fn rgb(Rgba([r, g, b, _]): Rgba) -> Vec<f32> {
    [r, g, b].iter().map(|&c| f32::from(c) / 255.0).collect()
}

/// The permission bits of the file at `path`.
pub fn file_mode(path: &Path) -> u32 {
    std::fs::metadata(path).unwrap().permissions().mode()
}

/// An empty folder of its own for one test, removed with everything in it when dropped.
pub struct ScratchDir(PathBuf);

impl ScratchDir {
    /// A new empty folder in the system's temporary folder, named after `test` and this process.
    pub fn new(test: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("wb-pdf-{test}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    /// `name` inside the folder.
    pub fn path(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }

    /// How many files and folders the folder holds.
    pub fn entries(&self) -> usize {
        std::fs::read_dir(&self.0).unwrap().count()
    }
}

impl Drop for ScratchDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// One page of a PDF.
pub struct PdfPage {
    /// The page's `MediaBox`: left, bottom, right, top, in points.
    pub media_box: Vec<f32>,
    /// The content stream's operators, each with its numeric operands, in order.
    pub ops: Vec<(String, Vec<f32>)>,
}

impl PdfPage {
    /// The operands of every `operator` on the page, in order.
    pub fn operands(&self, operator: &str) -> Vec<Vec<f32>> {
        self.ops
            .iter()
            .filter(|(name, _)| name == operator)
            .map(|(_, operands)| operands.clone())
            .collect()
    }

    /// The operators on the page, in order.
    pub fn operators(&self) -> Vec<&str> {
        self.ops.iter().map(|(name, _)| name.as_str()).collect()
    }

    /// Parses `bytes` as a PDF and returns its pages in order.
    pub fn all_in(bytes: &[u8]) -> Vec<Self> {
        let document = lopdf::Document::load_mem(bytes).unwrap();
        document
            .get_pages()
            .values()
            .map(|&id| {
                let page = document.get_dictionary(id).unwrap();
                let media_box = page
                    .get(b"MediaBox")
                    .unwrap()
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|number| number.as_float().unwrap())
                    .collect();
                let content =
                    lopdf::content::Content::decode(&document.get_page_content(id)).unwrap();
                let ops = content
                    .operations
                    .into_iter()
                    .map(|op| {
                        let operands = op
                            .operands
                            .iter()
                            .filter_map(|operand| operand.as_float().ok())
                            .collect();
                        (op.operator, operands)
                    })
                    .collect();
                Self { media_box, ops }
            })
            .collect()
    }
}
