//! Notices: messages about the session and the user's actions, and how long they stay.

use std::time::Duration;

use wb_frontend::config::{JOIN_QUIET_SECONDS, NOTICE_LIMIT, NOTICE_SECONDS};
use wb_frontend::notices::{NoticeKind, Notices};

use crate::support::config::FACADE_CODE;

fn texts(notices: &Notices, now: f64) -> Vec<(NoticeKind, String)> {
    notices
        .showing(now)
        .map(|notice| (notice.kind, notice.text.clone()))
        .collect()
}

fn info(text: &str) -> (NoticeKind, String) {
    (NoticeKind::Info, text.to_owned())
}

fn error(text: &str) -> (NoticeKind, String) {
    (NoticeKind::Error, text.to_owned())
}

fn after_start(notices: &Notices, now: f64) -> Vec<(NoticeKind, String)> {
    texts(notices, now).into_iter().skip(1).collect()
}

#[test]
fn joining_a_board_says_which_code_it_looks_for() {
    let notices = Notices::for_session(FACADE_CODE, true, 0.0);
    assert_eq!(
        texts(&notices, 0.0),
        vec![info(&format!("Joining {FACADE_CODE}…"))]
    );
}

#[test]
fn a_new_board_says_how_others_join_it() {
    let notices = Notices::for_session(FACADE_CODE, false, 0.0);
    assert_eq!(
        texts(&notices, 0.0),
        vec![info(&format!(
            "New board: others join with the code {FACADE_CODE}"
        ))]
    );
}

#[test]
fn an_unchanged_status_posts_nothing() {
    let mut notices = Notices::for_session(FACADE_CODE, false, 0.0);
    notices.observe(0, None, 0.1);
    notices.observe(0, None, 0.2);
    assert!(after_start(&notices, 0.2).is_empty());
}

#[test]
fn the_first_peer_says_connected() {
    let mut notices = Notices::for_session(FACADE_CODE, true, 0.0);
    notices.observe(1, None, 1.0);
    assert_eq!(after_start(&notices, 1.0), vec![info("Connected: 1 peer")]);
}

#[test]
fn more_peers_say_who_joined_and_fewer_say_who_left() {
    let mut notices = Notices::for_session(FACADE_CODE, false, 0.0);
    notices.observe(1, None, 1.0);
    notices.observe(3, None, 1.1);
    notices.observe(2, None, 1.2);
    assert_eq!(
        after_start(&notices, 1.2),
        vec![
            info("Connected: 1 peer"),
            info("2 peers joined: 3 peers connected"),
            info("1 peer left: 2 peers connected"),
        ]
    );
}

#[test]
fn losing_every_peer_is_an_error() {
    let mut notices = Notices::for_session(FACADE_CODE, true, 0.0);
    notices.observe(2, None, 1.0);
    notices.observe(0, None, 2.0);
    assert_eq!(
        after_start(&notices, 2.0).last(),
        Some(&error("Connection lost: no peers connected"))
    );
}

#[test]
fn a_new_problem_is_posted_once_as_an_error() {
    let mut notices = Notices::for_session(FACADE_CODE, true, 0.0);
    notices.observe(0, Some("cannot join: no route"), 1.0);
    notices.observe(0, Some("cannot join: no route"), 1.1);
    notices.observe(0, Some("op not sent: closed"), 1.2);
    assert_eq!(
        after_start(&notices, 1.2),
        vec![error("cannot join: no route"), error("op not sent: closed")]
    );
}

#[test]
fn a_problem_that_clears_and_comes_back_is_posted_again() {
    let mut notices = Notices::for_session(FACADE_CODE, true, 0.0);
    notices.observe(0, Some("cannot join: no route"), 1.0);
    notices.observe(0, None, 1.1);
    notices.observe(0, Some("cannot join: no route"), 1.2);
    assert_eq!(
        after_start(&notices, 1.2),
        vec![
            error("cannot join: no route"),
            error("cannot join: no route")
        ]
    );
}

#[test]
fn a_join_that_finds_nobody_for_a_while_says_it_is_still_looking_once() {
    let still_looking = info("Nobody with this code found yet; still looking");
    let count = |notices: &Notices, now| {
        texts(notices, now)
            .iter()
            .filter(|&notice| notice == &still_looking)
            .count()
    };
    let mut notices = Notices::for_session(FACADE_CODE, true, 0.0);
    notices.observe(0, None, JOIN_QUIET_SECONDS - 0.1);
    assert_eq!(count(&notices, JOIN_QUIET_SECONDS - 0.1), 0);
    notices.observe(0, None, JOIN_QUIET_SECONDS);
    notices.observe(0, None, JOIN_QUIET_SECONDS + 1.0);
    assert_eq!(count(&notices, JOIN_QUIET_SECONDS + 1.0), 1);
}

#[test]
fn a_join_that_connected_or_a_new_board_never_says_still_looking() {
    let mut joined = Notices::for_session(FACADE_CODE, true, 0.0);
    joined.observe(1, None, 1.0);
    joined.observe(0, None, 2.0);
    joined.observe(0, None, JOIN_QUIET_SECONDS + 1.0);
    let mut new_board = Notices::for_session(FACADE_CODE, false, 0.0);
    new_board.observe(0, None, JOIN_QUIET_SECONDS + 1.0);
    let still_looking = info("Nobody with this code found yet; still looking");
    assert!(!texts(&joined, JOIN_QUIET_SECONDS + 1.0).contains(&still_looking));
    assert!(!texts(&new_board, JOIN_QUIET_SECONDS + 1.0).contains(&still_looking));
}

#[test]
fn a_notice_goes_away_after_its_time() {
    let mut notices = Notices::for_session(FACADE_CODE, false, 0.0);
    notices.post(NoticeKind::Info, "Exported", 1.0);
    assert_eq!(texts(&notices, NOTICE_SECONDS).len(), 1);
    assert_eq!(
        texts(&notices, 1.0 + NOTICE_SECONDS - 0.01),
        vec![info("Exported")]
    );
    assert!(texts(&notices, 1.0 + NOTICE_SECONDS).is_empty());
}

#[test]
fn only_the_newest_notices_are_shown() {
    let mut notices = Notices::for_session(FACADE_CODE, false, 0.0);
    let posted: Vec<String> = (0..=NOTICE_LIMIT).map(|n| format!("notice {n}")).collect();
    for text in &posted {
        notices.post(NoticeKind::Info, text.clone(), 1.0);
    }
    let shown: Vec<String> = notices.showing(1.0).map(|n| n.text.clone()).collect();
    assert_eq!(shown, posted[posted.len() - NOTICE_LIMIT..]);
}

#[test]
fn the_next_change_is_when_the_oldest_shown_notice_goes_away() {
    let mut notices = Notices::for_session(FACADE_CODE, false, 0.0);
    notices.post(NoticeKind::Error, "failed", 2.0);
    let next = notices.next_change_in(3.0).unwrap();
    assert!((next.as_secs_f64() - (NOTICE_SECONDS - 3.0)).abs() < 1e-9);
    assert_eq!(notices.next_change_in(2.0 + NOTICE_SECONDS), None);
}

#[test]
fn a_join_waiting_for_its_first_peer_wakes_when_it_should_say_still_looking() {
    let notices = Notices::for_session(FACADE_CODE, true, 0.0);
    let after_start_notice = NOTICE_SECONDS + 1.0;
    assert_eq!(
        notices.next_change_in(after_start_notice),
        Some(Duration::from_secs_f64(
            JOIN_QUIET_SECONDS - after_start_notice
        ))
    );
}
