//! Notices: messages about the session and the user's actions, and when they go away.

use std::time::Duration;

use wb_frontend::config::JOIN_QUIET_SECONDS;
use wb_frontend::notices::{NoticeKind, Notices, Topic};

use crate::support::config::{FACADE_CODE, LATER};
use crate::support::notices::{error, info, still_looking, texts};

#[test]
fn joining_a_board_says_which_code_it_looks_for() {
    let notices = Notices::for_session(FACADE_CODE, true, 0.0);
    assert_eq!(
        texts(&notices),
        vec![info(&format!("Joining {FACADE_CODE}…"))]
    );
}

#[test]
fn a_new_board_says_how_others_join_it() {
    let notices = Notices::for_session(FACADE_CODE, false, 0.0);
    assert_eq!(
        texts(&notices),
        vec![info(&format!(
            "New board: others join with the code {FACADE_CODE}"
        ))]
    );
}

#[test]
fn notices_stay_until_dismissed() {
    let mut notices = Notices::for_session(FACADE_CODE, false, 0.0);
    notices.observe(0, None, LATER);
    assert_eq!(texts(&notices).len(), 1);
    notices.dismiss(Topic::Connection);
    assert!(texts(&notices).is_empty());
}

#[test]
fn the_first_peer_replaces_the_joining_notice() {
    let mut notices = Notices::for_session(FACADE_CODE, true, 0.0);
    notices.observe(1, None, 1.0);
    assert_eq!(texts(&notices), vec![info("Connected: 1 peer")]);
}

#[test]
fn only_the_newest_peer_change_is_shown() {
    let mut notices = Notices::for_session(FACADE_CODE, false, 0.0);
    notices.observe(1, None, 1.0);
    notices.observe(3, None, 1.1);
    assert_eq!(
        texts(&notices),
        vec![info("2 peers joined: 3 peers connected")]
    );
    notices.observe(2, None, 1.2);
    assert_eq!(
        texts(&notices),
        vec![info("1 peer left: 2 peers connected")]
    );
}

#[test]
fn the_last_peers_leaving_says_nobody_is_connected_until_a_peer_comes_back() {
    let mut notices = Notices::for_session(FACADE_CODE, true, 0.0);
    notices.observe(2, None, 1.0);
    notices.observe(0, None, 2.0);
    assert_eq!(
        texts(&notices),
        vec![info("2 peers left: no peers connected")]
    );
    notices.observe(1, None, 3.0);
    notices.observe(0, None, 4.0);
    assert_eq!(
        texts(&notices),
        vec![info("1 peer left: no peers connected")]
    );
    notices.observe(1, None, 5.0);
    assert_eq!(texts(&notices), vec![info("Connected: 1 peer")]);
}

#[test]
fn a_dismissed_peer_change_comes_back_with_the_next_change() {
    let mut notices = Notices::for_session(FACADE_CODE, true, 0.0);
    notices.observe(1, None, 1.0);
    notices.dismiss(Topic::Connection);
    notices.observe(1, None, 2.0);
    assert!(texts(&notices).is_empty());
    notices.observe(2, None, 3.0);
    assert_eq!(
        texts(&notices),
        vec![info("1 peer joined: 2 peers connected")]
    );
}

#[test]
fn a_problem_shows_as_an_error_until_it_clears() {
    let mut notices = Notices::for_session(FACADE_CODE, false, 0.0);
    notices.dismiss(Topic::Connection);
    notices.observe(0, Some("cannot join: no route"), 1.0);
    notices.observe(0, Some("cannot join: no route"), LATER);
    assert_eq!(texts(&notices), vec![error("cannot join: no route")]);
    notices.observe(0, None, LATER + 1.0);
    assert!(texts(&notices).is_empty());
}

#[test]
fn a_new_problem_replaces_the_old_one() {
    let mut notices = Notices::for_session(FACADE_CODE, false, 0.0);
    notices.dismiss(Topic::Connection);
    notices.observe(0, Some("cannot join: no route"), 1.0);
    notices.observe(0, Some("op not sent: closed"), 2.0);
    assert_eq!(texts(&notices), vec![error("op not sent: closed")]);
}

#[test]
fn a_dismissed_problem_stays_dismissed_until_it_changes_or_comes_back() {
    let mut notices = Notices::for_session(FACADE_CODE, false, 0.0);
    notices.dismiss(Topic::Connection);
    notices.observe(0, Some("cannot join: no route"), 1.0);
    notices.dismiss(Topic::Problem);
    notices.observe(0, Some("cannot join: no route"), 2.0);
    assert!(texts(&notices).is_empty());
    notices.observe(0, None, 3.0);
    notices.observe(0, Some("cannot join: no route"), 4.0);
    assert_eq!(texts(&notices), vec![error("cannot join: no route")]);
}

#[test]
fn a_join_that_finds_nobody_for_a_while_says_it_is_still_looking_once() {
    let mut notices = Notices::for_session(FACADE_CODE, true, 0.0);
    notices.observe(0, None, JOIN_QUIET_SECONDS - 0.1);
    assert_eq!(
        texts(&notices),
        vec![info(&format!("Joining {FACADE_CODE}…"))]
    );
    notices.observe(0, None, JOIN_QUIET_SECONDS);
    assert_eq!(texts(&notices), vec![still_looking()]);
    notices.dismiss(Topic::Connection);
    notices.observe(0, None, LATER);
    assert!(texts(&notices).is_empty());
}

#[test]
fn a_join_that_failed_never_says_still_looking() {
    let mut notices = Notices::for_session(FACADE_CODE, true, 0.0);
    notices.observe(0, Some("cannot join: no route"), 1.0);
    notices.observe(0, None, JOIN_QUIET_SECONDS + 1.0);
    assert!(!texts(&notices).contains(&still_looking()));
    assert_eq!(notices.still_looking_in(JOIN_QUIET_SECONDS + 1.0), None);
}

#[test]
fn a_failed_join_shows_only_its_problem() {
    let mut notices = Notices::for_session(FACADE_CODE, true, 0.0);
    notices.observe(0, Some("cannot join: no route"), 1.0);
    assert_eq!(texts(&notices), vec![error("cannot join: no route")]);
}

#[test]
fn a_problem_on_a_connected_session_keeps_the_connection_notice() {
    let mut notices = Notices::for_session(FACADE_CODE, true, 0.0);
    notices.observe(1, None, 1.0);
    notices.observe(1, Some("op not sent: closed"), 2.0);
    assert_eq!(
        texts(&notices),
        vec![info("Connected: 1 peer"), error("op not sent: closed")]
    );
}

#[test]
fn a_join_that_connected_or_a_new_board_never_says_still_looking() {
    let mut joined = Notices::for_session(FACADE_CODE, true, 0.0);
    joined.observe(1, None, 1.0);
    joined.observe(0, None, 2.0);
    joined.observe(0, None, JOIN_QUIET_SECONDS + 1.0);
    let mut new_board = Notices::for_session(FACADE_CODE, false, 0.0);
    new_board.observe(0, None, JOIN_QUIET_SECONDS + 1.0);
    assert!(!texts(&joined).contains(&still_looking()));
    assert!(!texts(&new_board).contains(&still_looking()));
}

#[test]
fn notices_of_different_topics_show_together_oldest_first() {
    let mut notices = Notices::for_session(FACADE_CODE, false, 0.0);
    notices.observe(0, Some("cannot join: no route"), 1.0);
    notices.post(Topic::Export, NoticeKind::Info, "Exported 1 page to a.pdf");
    assert_eq!(
        texts(&notices),
        vec![
            info(&format!(
                "New board: others join with the code {FACADE_CODE}"
            )),
            error("cannot join: no route"),
            info("Exported 1 page to a.pdf"),
        ]
    );
}

#[test]
fn a_new_export_replaces_the_last_export_notice() {
    let mut notices = Notices::for_session(FACADE_CODE, false, 0.0);
    notices.dismiss(Topic::Connection);
    notices.post(Topic::Export, NoticeKind::Info, "Exported 1 page to a.pdf");
    notices.post(Topic::Export, NoticeKind::Info, "Exported 2 pages to b.pdf");
    assert_eq!(texts(&notices), vec![info("Exported 2 pages to b.pdf")]);
}

#[test]
fn a_join_waiting_for_its_first_peer_wakes_when_it_should_say_still_looking() {
    let mut notices = Notices::for_session(FACADE_CODE, true, 0.0);
    assert_eq!(
        notices.still_looking_in(5.0),
        Some(Duration::from_secs_f64(JOIN_QUIET_SECONDS - 5.0))
    );
    notices.observe(1, None, 6.0);
    assert_eq!(notices.still_looking_in(6.0), None);
    let new_board = Notices::for_session(FACADE_CODE, false, 0.0);
    assert_eq!(new_board.still_looking_in(5.0), None);
}
