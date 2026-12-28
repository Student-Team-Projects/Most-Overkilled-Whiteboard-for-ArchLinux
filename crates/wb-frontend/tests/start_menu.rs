//! The start menu: a new board under a random or typed session code, or a join by code with an
//! optional address.

use wb_backend::config::{SESSION_CODE_ALPHABET, SESSION_CODE_GROUP_LEN, SESSION_CODE_GROUPS};
use wb_backend::files::BoardFileError;
use wb_backend::session::{JoinAddress, JoinError};
use wb_backend::session::{StartChoice, StartError};
use wb_frontend::start_menu::StartMenu;

use crate::support::config::{
    JOIN_CODE, JOIN_IPV4, JOIN_IPV4_AS_MULTIADDR, JOIN_MULTIADDR, TYPED_CODE,
};

fn joined(menu: &mut StartMenu) -> Option<wb_backend::session::JoinCommand> {
    match menu.join() {
        Some(StartChoice::Join(command)) => Some(command),
        _ => None,
    }
}

fn address(command: &wb_backend::session::JoinCommand) -> Option<&str> {
    command
        .address()
        .map(|JoinAddress::Multiaddr(address)| address.as_str())
}

#[test]
fn new_menu_offers_a_random_code_in_dash_separated_groups() {
    let menu = StartMenu::new();
    let groups: Vec<&str> = menu.new_code.split('-').collect();
    assert_eq!(groups.len(), SESSION_CODE_GROUPS);
    for group in groups {
        assert_eq!(group.len(), SESSION_CODE_GROUP_LEN);
        assert!(
            group
                .bytes()
                .all(|byte| SESSION_CODE_ALPHABET.contains(&byte))
        );
    }
    assert_eq!(menu.error(), None);
}

#[test]
fn two_menus_offer_different_codes() {
    assert_ne!(StartMenu::new().new_code, StartMenu::new().new_code);
}

#[test]
fn create_uses_the_offered_code() {
    let mut menu = StartMenu::new();
    let offered = menu.new_code.clone();
    match menu.create() {
        Some(StartChoice::NewBoard(code)) => assert_eq!(code.as_str(), offered),
        other => panic!("expected a new board, got {other:?}"),
    }
}

#[test]
fn create_uses_a_typed_code_without_surrounding_spaces() {
    let mut menu = StartMenu::new();
    menu.new_code = format!("  {TYPED_CODE} ");
    match menu.create() {
        Some(StartChoice::NewBoard(code)) => assert_eq!(code.as_str(), TYPED_CODE),
        other => panic!("expected a new board, got {other:?}"),
    }
}

#[test]
fn create_with_a_blank_code_stays_in_the_menu_with_an_error() {
    let mut menu = StartMenu::new();
    menu.new_code = "   ".to_owned();
    assert!(menu.create().is_none());
    assert!(matches!(menu.error(), Some(StartError::Code(_))));
}

#[test]
fn create_with_a_space_inside_the_code_stays_in_the_menu_with_an_error() {
    let mut menu = StartMenu::new();
    menu.new_code = "two words".to_owned();
    assert!(menu.create().is_none());
    assert!(matches!(menu.error(), Some(StartError::Code(_))));
}

#[test]
fn join_requires_a_session_code() {
    let mut menu = StartMenu::new();
    menu.join_address = JOIN_IPV4.to_owned();
    assert!(menu.join().is_none());
    assert_eq!(
        menu.error(),
        Some(&StartError::Join(JoinError::MissingCode))
    );
}

#[test]
fn join_rejects_a_code_with_a_space_inside() {
    let mut menu = StartMenu::new();
    menu.join_code = "two words".to_owned();
    assert!(menu.join().is_none());
    assert!(matches!(menu.error(), Some(StartError::Join(_))));
}

#[test]
fn join_with_only_a_code_has_no_address() {
    let mut menu = StartMenu::new();
    menu.join_code = format!(" {JOIN_CODE} ");
    let command = joined(&mut menu).expect("a join");
    assert_eq!(command.session_code().as_str(), JOIN_CODE);
    assert_eq!(address(&command), None);
}

#[test]
fn join_accepts_an_ip_and_port() {
    let mut menu = StartMenu::new();
    menu.join_code = JOIN_CODE.to_owned();
    menu.join_address = format!(" {JOIN_IPV4} ");
    assert_eq!(
        address(&joined(&mut menu).expect("a join")),
        Some(JOIN_IPV4_AS_MULTIADDR)
    );
}

#[test]
fn join_accepts_a_multiaddr() {
    let mut menu = StartMenu::new();
    menu.join_code = JOIN_CODE.to_owned();
    menu.join_address = JOIN_MULTIADDR.to_owned();
    assert_eq!(
        address(&joined(&mut menu).expect("a join")),
        Some(JOIN_MULTIADDR)
    );
}

#[test]
fn join_rejects_a_malformed_address() {
    for bad in ["localhost:4000", "10.0.0.7", "10.0.0.7:0", "10.0.0.7: 4000"] {
        let mut menu = StartMenu::new();
        menu.join_code = JOIN_CODE.to_owned();
        menu.join_address = bad.to_owned();
        assert!(menu.join().is_none(), "{bad:?} was accepted");
        assert_eq!(
            menu.error(),
            Some(&StartError::Join(JoinError::InvalidAddress)),
            "{bad:?}"
        );
    }
}

#[test]
fn a_successful_choice_clears_the_previous_error() {
    let mut menu = StartMenu::new();
    assert!(menu.join().is_none());
    assert!(menu.error().is_some());
    assert!(menu.create().is_some());
    assert_eq!(menu.error(), None);
}

#[allow(clippy::expect_used)] // no scratch folder means the test cannot run
fn saved_board() -> (tempfile::TempDir, std::path::PathBuf) {
    let folder = tempfile::tempdir().expect("a scratch folder");
    let path = folder.path().join("board.wb");
    let mut backend = crate::support::saving::backend_with_a_stroke();
    assert!(backend.save(&path).is_ok());
    (folder, path)
}

#[test]
fn open_file_starts_a_new_board_with_its_picture_and_a_code_nobody_typed() {
    let (_folder, path) = saved_board();
    let mut menu = StartMenu::new();
    TYPED_CODE.clone_into(&mut menu.new_code);
    match menu.open_file(&path) {
        Some(StartChoice::OpenFile { code, file }) => {
            assert_ne!(code.as_str(), TYPED_CODE);
            assert_eq!(file.strokes.len(), 1);
        }
        other => panic!("expected an opened file, got {other:?}"),
    }
    assert_eq!(menu.error(), None);
}

#[test]
fn a_file_that_does_not_open_stays_in_the_menu_with_the_reason() {
    let (_folder, path) = saved_board();
    let mut menu = StartMenu::new();
    assert_eq!(menu.open_file(&path.with_extension("missing")), None);
    assert!(matches!(
        menu.error(),
        Some(StartError::File(BoardFileError::Read(_)))
    ));

    assert!(std::fs::write(&path, b"not a board").is_ok());
    assert_eq!(menu.open_file(&path), None);
    assert!(matches!(
        menu.error(),
        Some(StartError::File(BoardFileError::NotABoardFile))
    ));
}
