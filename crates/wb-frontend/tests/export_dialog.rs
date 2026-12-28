//! The PDF export dialog: the typed page list and the export it runs.

use std::collections::BTreeSet;

use wb_backend::EditOutcome;
use wb_core::{Page, WorldPos};
use wb_frontend::export_dialog::{ExportDialog, PageListError};

use crate::support::config::{RED, WIDTH};
use crate::support::export_dialog::{backend_with_pages, temp_pdf, typed};

#[test]
fn a_blank_page_list_exports_every_page() {
    assert_eq!(
        typed("").chosen(3),
        Ok(BTreeSet::from([Page(0), Page(1), Page(2)]))
    );
    assert_eq!(
        typed("  ").chosen(2),
        Ok(BTreeSet::from([Page(0), Page(1)]))
    );
}

#[test]
fn a_new_dialog_starts_with_a_blank_page_list() {
    assert!(ExportDialog::new(String::new()).pages.is_empty());
}

#[test]
fn page_numbers_count_from_one() {
    assert_eq!(typed("2").chosen(3), Ok(BTreeSet::from([Page(1)])));
    assert_eq!(
        typed("1, 3").chosen(3),
        Ok(BTreeSet::from([Page(0), Page(2)]))
    );
}

#[test]
fn a_range_includes_both_ends() {
    assert_eq!(
        typed("2-4").chosen(5),
        Ok(BTreeSet::from([Page(1), Page(2), Page(3)]))
    );
    assert_eq!(typed("3-3").chosen(5), Ok(BTreeSet::from([Page(2)])));
    assert_eq!(typed("1-5").chosen(5).map(|pages| pages.len()), Ok(5));
}

#[test]
fn overlapping_and_repeated_items_name_each_page_once() {
    assert_eq!(
        typed("4, 1-2, 2, 3-4").chosen(4),
        Ok(BTreeSet::from([Page(0), Page(1), Page(2), Page(3)]))
    );
}

#[test]
fn spaces_around_numbers_dashes_and_commas_are_ignored() {
    assert_eq!(
        typed(" 1 - 2 ,4 ").chosen(4),
        Ok(BTreeSet::from([Page(0), Page(1), Page(3)]))
    );
}

#[test]
fn an_item_that_is_not_a_page_or_range_is_reported() {
    for item in ["a", "1-", "-2", "1-2-3", "1.5", "+2"] {
        assert_eq!(
            typed(item).chosen(5),
            Err(PageListError::NotAPage(item.to_owned())),
            "{item}"
        );
    }
    assert_eq!(
        typed("1,,2").chosen(5),
        Err(PageListError::NotAPage(String::new()))
    );
}

#[test]
fn a_page_outside_the_board_is_reported() {
    let no_such = |page| Err(PageListError::NoSuchPage { page, count: 3 });
    assert_eq!(typed("0").chosen(3), no_such(0));
    assert_eq!(typed("4").chosen(3), no_such(4));
    assert_eq!(typed("2-9").chosen(3), no_such(9));
    assert_eq!(
        typed("99999999999").chosen(3),
        Err(PageListError::NotAPage("99999999999".to_owned()))
    );
}

#[test]
fn a_backwards_range_is_reported() {
    assert_eq!(
        typed("3-1").chosen(3),
        Err(PageListError::Backwards { first: 3, last: 1 })
    );
}

#[test]
fn export_writes_the_chosen_pages_to_the_typed_path() {
    let mut backend = backend_with_pages(2);
    let point = Page(1).printable_area().min;
    let stroke = [point, WorldPos::new(point.x + 100, point.y + 100)];
    assert_eq!(backend.add_stroke(&stroke, RED, WIDTH), EditOutcome::Done);
    let path = temp_pdf("dialog-export");
    let mut dialog = ExportDialog::new(path.display().to_string());
    "2".clone_into(&mut dialog.pages);

    assert_eq!(
        dialog.export(backend.view()),
        Some(format!("Exported 1 page to {}", path.display()))
    );

    let written = std::fs::read(&path).expect("written");
    let _ = std::fs::remove_file(&path);
    assert_eq!(
        written,
        wb_backend::files::pdf(backend.view(), &BTreeSet::from([Page(1)]))
    );
    assert_eq!(dialog.problem(), None);
}

#[test]
fn the_export_message_counts_every_page_written() {
    let mut backend = backend_with_pages(3);
    let path = temp_pdf("dialog-export-all");
    let mut dialog = ExportDialog::new(path.display().to_string());

    let message = dialog.export(backend.view());

    let _ = std::fs::remove_file(&path);
    assert_eq!(
        message,
        Some(format!("Exported 3 pages to {}", path.display()))
    );
}

#[test]
fn export_of_a_wrong_page_list_writes_nothing_and_says_why() {
    let mut backend = backend_with_pages(2);
    let path = temp_pdf("dialog-wrong-pages");
    let mut dialog = ExportDialog::new(path.display().to_string());
    "3".clone_into(&mut dialog.pages);

    assert_eq!(dialog.export(backend.view()), None);

    assert!(!path.exists());
    let expected = PageListError::NoSuchPage { page: 3, count: 2 }.to_string();
    assert_eq!(dialog.problem(), Some(expected.as_str()));
}

#[test]
fn export_to_a_path_it_cannot_write_says_why() {
    let mut backend = backend_with_pages(1);
    let path = std::env::temp_dir()
        .join(format!("wb-no-such-dir-{}", std::process::id()))
        .join("board.pdf");
    let mut dialog = ExportDialog::new(path.display().to_string());

    assert_eq!(dialog.export(backend.view()), None);

    assert!(dialog.problem().is_some());
}
