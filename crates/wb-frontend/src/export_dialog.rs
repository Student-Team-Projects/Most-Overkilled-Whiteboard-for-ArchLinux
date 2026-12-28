//! The PDF export dialog: which pages go into the file and where it is written.

use std::{collections::BTreeSet, path::Path};

use thiserror::Error;
use wb_backend::{board::BoardView, files};
use wb_core::{Board, Page};

/// Why the typed page list names no pages to export.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum PageListError {
    /// An item is neither a page number nor a range `a-b`.
    #[error("\"{0}\" is not a page number or a range a-b")]
    NotAPage(String),
    /// A page number is 0 or past the last page.
    #[error("page {page} does not exist; the board has pages 1-{count}")]
    NoSuchPage {
        /// The typed page number, counted from 1.
        page: u32,
        /// How many pages the board has.
        count: u32,
    },
    /// A range whose first page is after its last.
    #[error("range {first}-{last} runs backwards")]
    Backwards {
        /// The typed first page.
        first: u32,
        /// The typed last page.
        last: u32,
    },
}

/// The pages the user typed, the file path and why the last export failed.
#[derive(Debug)]
pub struct ExportDialog {
    /// Pages to export, counted from 1: numbers and closed ranges `a-b`, separated by commas.
    /// Blank means every page.
    pub pages: String,
    /// Where the PDF is written; an existing file there is replaced only after the user confirms.
    pub path: String,
    problem: Option<String>,
    asked_to_replace: Option<String>,
}

impl ExportDialog {
    /// A dialog that exports every page to `path`.
    #[must_use]
    pub fn new(path: String) -> Self {
        Self {
            pages: String::new(),
            path,
            problem: None,
            asked_to_replace: None,
        }
    }

    /// The pages `pages` names on a board of `page_count` pages.
    ///
    /// # Errors
    ///
    /// The first item that is not a page number or range, names a page outside 1 to
    /// `page_count`, or is a range that runs backwards.
    pub fn chosen(&self, page_count: u32) -> Result<BTreeSet<Page>, PageListError> {
        if self.pages.trim().is_empty() {
            return Ok((0..page_count).map(Page).collect());
        }
        let mut pages = BTreeSet::new();
        for item in self.pages.split(',') {
            let (first, last) = page_range(item.trim())?;
            for page in [first, last] {
                if page == 0 || page > page_count {
                    return Err(PageListError::NoSuchPage {
                        page,
                        count: page_count,
                    });
                }
            }
            if first > last {
                return Err(PageListError::Backwards { first, last });
            }
            pages.extend((first - 1..last).map(Page));
        }
        Ok(pages)
    }

    /// Writes the chosen pages of `view` as a PDF to `path` and returns a message saying how many
    /// pages went where. Returns `None` when nothing was written: the page list is wrong or the
    /// file cannot be written, and [`problem`](Self::problem) says why; or a file is already at
    /// `path`, and the dialog only asks to replace it ([`replace_question`](Self::replace_question)),
    /// so the next export to the same path replaces it.
    pub fn export(&mut self, view: BoardView<'_>) -> Option<String> {
        let result = self
            .chosen(view.board.page_count())
            .map_err(|error| error.to_string())
            .and_then(|pages| {
                if Path::new(&self.path).exists() && !self.asks_to_replace() {
                    self.asked_to_replace = Some(self.path.clone());
                    return Ok(None);
                }
                files::write_pdf(view, &pages, Path::new(&self.path))
                    .map(|()| Some(pages.len()))
                    .map_err(|error| format!("Cannot write {}: {error}", self.path))
            });
        self.problem = result.as_ref().err().cloned();
        let written = result.ok().flatten()?;
        self.asked_to_replace = None;
        let pages = if written == 1 { "page" } else { "pages" };
        Some(format!("Exported {written} {pages} to {}", self.path))
    }

    /// Whether the dialog waits for the user to confirm replacing the file at `path`: the last
    /// export found a file there and `path` has not changed since.
    #[must_use]
    pub fn asks_to_replace(&self) -> bool {
        self.asked_to_replace.as_deref() == Some(self.path.as_str())
    }

    /// The question to show while [`asks_to_replace`](Self::asks_to_replace), naming the file.
    #[must_use]
    pub fn replace_question(&self) -> Option<String> {
        self.asks_to_replace().then(|| {
            format!(
                "{} already exists. Press Replace to overwrite it.",
                self.path
            )
        })
    }

    /// Why the last export failed; `None` before any export, after one that worked and while the
    /// dialog asks to replace a file.
    #[must_use]
    pub fn problem(&self) -> Option<&str> {
        self.problem.as_deref()
    }
}

/// The first and last page, counted from 1, of an item that is a page number `n` or a range
/// `a-b`, with spaces allowed around the numbers.
fn page_range(item: &str) -> Result<(u32, u32), PageListError> {
    let not_a_page = || PageListError::NotAPage(item.to_owned());
    let number = |text: &str| {
        let text = text.trim();
        let digits_only = !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit());
        digits_only.then(|| text.parse::<u32>().ok()).flatten()
    };
    match item.split_once('-') {
        None => number(item).map(|page| (page, page)).ok_or_else(not_a_page),
        Some((first, last)) => Ok((
            number(first).ok_or_else(not_a_page)?,
            number(last).ok_or_else(not_a_page)?,
        )),
    }
}
