//! The PDF export dialog: which pages go into the file and where it is written.

use std::path::Path;

use wb_backend::{board::BoardView, files};
use wb_core::Page;

/// The pages the user picked, the file path they typed and why the last export failed.
#[derive(Debug)]
pub struct ExportDialog {
    /// One entry per board page, top to bottom: whether that page is exported.
    pub checked: Vec<bool>,
    /// Where the PDF is written; an existing file there is replaced.
    pub path: String,
    problem: Option<String>,
}

impl ExportDialog {
    /// A dialog listing `page_count` pages with the pages in `drawn` checked, writing to `path`.
    #[must_use]
    pub fn new(page_count: u32, drawn: &[Page], path: String) -> Self {
        Self {
            checked: (0..page_count)
                .map(|page| drawn.contains(&Page(page)))
                .collect(),
            path,
            problem: None,
        }
    }

    /// The checked pages, top to bottom.
    #[must_use]
    pub fn chosen(&self) -> Vec<Page> {
        (0..)
            .zip(&self.checked)
            .filter(|&(_, &checked)| checked)
            .map(|(page, _)| Page(page))
            .collect()
    }

    /// Writes the checked pages of `view` as a PDF to `path` and returns whether it was written.
    /// With no page checked, or when the file cannot be written, nothing is written and
    /// [`problem`](Self::problem) says why.
    pub fn export(&mut self, view: BoardView<'_>) -> bool {
        let pages = self.chosen();
        let result = if pages.is_empty() {
            Err("Check at least one page".to_owned())
        } else {
            files::write_pdf(view, &pages, Path::new(&self.path))
                .map_err(|error| format!("Cannot write {}: {error}", self.path))
        };
        self.problem = result.err();
        self.problem.is_none()
    }

    /// Why the last export failed; `None` before any export and after one that worked.
    #[must_use]
    pub fn problem(&self) -> Option<&str> {
        self.problem.as_deref()
    }
}
