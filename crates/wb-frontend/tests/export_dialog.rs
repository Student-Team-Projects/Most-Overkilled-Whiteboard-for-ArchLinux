//! The PDF export dialog: default page choice and the export it runs.

use wb_backend::{Backend, EditOutcome, session::SessionCode};
use wb_core::{Page, WorldPos};
use wb_frontend::export_dialog::ExportDialog;

use crate::support::config::{AUTHOR, FACADE_CODE, RED, WIDTH};

#[allow(clippy::expect_used)] // a fixture code that does not parse must fail the test
fn backend_with_pages(count: u32) -> Backend {
    let mut backend = Backend::offline(SessionCode::new(FACADE_CODE).expect("valid code"), AUTHOR);
    for _ in 1..count {
        assert_eq!(backend.add_page(), EditOutcome::Done);
    }
    backend
}

fn temp_pdf(name: &str) -> std::path::PathBuf {
    std::env::temp_dir().join(format!("wb-{name}-{}.pdf", std::process::id()))
}

#[test]
fn every_page_is_listed_and_only_drawn_pages_start_checked() {
    let dialog = ExportDialog::new(4, &[Page(1), Page(3)], String::new());

    assert_eq!(dialog.checked, vec![false, true, false, true]);
    assert_eq!(dialog.chosen(), vec![Page(1), Page(3)]);
}

#[test]
fn chosen_follows_the_checkboxes_top_to_bottom() {
    let mut dialog = ExportDialog::new(3, &[Page(1)], String::new());
    dialog.checked[2] = true;
    dialog.checked[1] = false;
    dialog.checked[0] = true;

    assert_eq!(dialog.chosen(), vec![Page(0), Page(2)]);
}

#[test]
fn export_writes_the_chosen_pages_to_the_typed_path() {
    let mut backend = backend_with_pages(2);
    let point = Page(1).printable_area().min;
    let stroke = [point, WorldPos::new(point.x + 100, point.y + 100)];
    assert_eq!(backend.add_stroke(&stroke, RED, WIDTH), EditOutcome::Done);
    let path = temp_pdf("dialog-export");
    let mut dialog = ExportDialog::new(2, &[Page(1)], path.display().to_string());

    assert!(dialog.export(backend.view()));

    let written = std::fs::read(&path).expect("written");
    let _ = std::fs::remove_file(&path);
    assert_eq!(written, wb_backend::files::pdf(backend.view(), &[Page(1)]));
    assert_eq!(dialog.problem(), None);
}

#[test]
fn export_with_no_page_checked_writes_nothing_and_says_why() {
    let mut backend = backend_with_pages(1);
    let path = temp_pdf("dialog-nothing");
    let mut dialog = ExportDialog::new(1, &[], path.display().to_string());

    assert!(!dialog.export(backend.view()));

    assert!(!path.exists());
    assert!(dialog.problem().is_some());
}

#[test]
fn export_to_a_path_it_cannot_write_says_why() {
    let mut backend = backend_with_pages(1);
    let path = std::env::temp_dir()
        .join(format!("wb-no-such-dir-{}", std::process::id()))
        .join("board.pdf");
    let mut dialog = ExportDialog::new(1, &[Page(0)], path.display().to_string());

    assert!(!dialog.export(backend.view()));

    assert!(dialog.problem().is_some());
}
