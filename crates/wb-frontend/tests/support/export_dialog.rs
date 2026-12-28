//! Export dialog fixtures: a backend with pages, a typed page list and a scratch PDF path.

use std::path::PathBuf;

use wb_backend::session::SessionCode;
use wb_backend::{Backend, EditOutcome};
use wb_frontend::export_dialog::ExportDialog;

use super::config::{AUTHOR, FACADE_CODE};

/// A backend with no network and `page_count` pages.
#[allow(clippy::expect_used)] // a fixture code that does not parse must fail the test
pub fn backend_with_pages(page_count: u32) -> Backend {
    let mut backend = Backend::offline(SessionCode::new(FACADE_CODE).expect("valid code"), AUTHOR);
    for _ in 1..page_count {
        assert_eq!(backend.add_page(), EditOutcome::Done);
    }
    backend
}

/// A dialog with `pages` typed into its page list and no path.
pub fn typed(pages: &str) -> ExportDialog {
    let mut dialog = ExportDialog::new(String::new());
    pages.clone_into(&mut dialog.pages);
    dialog
}

/// A path in the temporary directory, unique to this test run and `name`.
pub fn temp_pdf(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!("wb-{name}-{}.pdf", std::process::id()))
}
