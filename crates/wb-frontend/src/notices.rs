//! Short messages about the session and the user's actions, shown for a while over the board.

use std::time::Duration;

use crate::config::{JOIN_QUIET_SECONDS, NOTICE_LIMIT, NOTICE_SECONDS};

/// Whether a notice is news or says that something went wrong.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoticeKind {
    /// Something happened as expected.
    Info,
    /// Something failed or was lost.
    Error,
}

/// One message and when it was posted.
#[derive(Clone, Debug, PartialEq)]
pub struct Notice {
    /// News or a failure.
    pub kind: NoticeKind,
    /// What the user reads.
    pub text: String,
    /// When it was posted, in seconds on the window's clock.
    pub posted_at: f64,
}

/// The board screen's messages: the ones the screen posts for the user's actions, and the ones
/// that follow from changes in the session's peer count and problem.
#[derive(Debug)]
pub struct Notices {
    posted: Vec<Notice>,
    peers: usize,
    problem: Option<String>,
    looking_since: Option<f64>,
}

impl Notices {
    /// Notices for a session with `code`; `joining` when the user joined an existing board rather
    /// than starting a new one. Posts how the session starts.
    #[must_use]
    pub fn for_session(code: &str, joining: bool, now: f64) -> Self {
        let mut notices = Self {
            posted: Vec::new(),
            peers: 0,
            problem: None,
            looking_since: joining.then_some(now),
        };
        let start = if joining {
            format!("Joining {code}…")
        } else {
            format!("New board: others join with the code {code}")
        };
        notices.post(NoticeKind::Info, start, now);
        notices
    }

    /// Posts what changed since the last call: peers that connected or left, all of them lost, a
    /// new problem, or a join that has found nobody for a while.
    pub fn observe(&mut self, peers: usize, problem: Option<&str>, now: f64) {
        if let Some(text) = peer_change(self.peers, peers) {
            let kind = if peers == 0 {
                NoticeKind::Error
            } else {
                NoticeKind::Info
            };
            self.post(kind, text, now);
        }
        self.peers = peers;
        if peers > 0 {
            self.looking_since = None;
        }
        if let Some(problem) = problem
            && self.problem.as_deref() != Some(problem)
        {
            self.post(NoticeKind::Error, problem, now);
        }
        self.problem = problem.map(str::to_owned);
        if self
            .looking_since
            .is_some_and(|since| now - since >= JOIN_QUIET_SECONDS)
        {
            self.looking_since = None;
            self.post(
                NoticeKind::Info,
                "Nobody with this code found yet; still looking",
                now,
            );
        }
    }

    /// Posts `text` as a notice of `kind`.
    pub fn post(&mut self, kind: NoticeKind, text: impl Into<String>, now: f64) {
        self.posted.retain(|notice| is_showing(notice, now));
        self.posted.push(Notice {
            kind,
            text: text.into(),
            posted_at: now,
        });
        if self.posted.len() > NOTICE_LIMIT {
            self.posted.drain(..self.posted.len() - NOTICE_LIMIT);
        }
    }

    /// The notices still on screen at `now`, oldest first.
    pub fn showing(&self, now: f64) -> impl Iterator<Item = &Notice> {
        self.posted
            .iter()
            .filter(move |notice| is_showing(notice, now))
    }

    /// How long until the screen changes without any new event: the oldest notice on screen goes
    /// away, or a join says it is still looking. `None` when neither is due.
    #[must_use]
    pub fn next_change_in(&self, now: f64) -> Option<Duration> {
        let expiry = self
            .showing(now)
            .next()
            .map(|notice| notice.posted_at + NOTICE_SECONDS);
        let still_looking = self.looking_since.map(|since| since + JOIN_QUIET_SECONDS);
        [expiry, still_looking]
            .into_iter()
            .flatten()
            .reduce(f64::min)
            .and_then(|at| Duration::try_from_secs_f64((at - now).max(0.0)).ok())
    }
}

fn is_showing(notice: &Notice, now: f64) -> bool {
    now - notice.posted_at < NOTICE_SECONDS
}

/// What a change from `before` to `after` connected peers reads as; `None` when nothing changed.
fn peer_change(before: usize, after: usize) -> Option<String> {
    match (before, after) {
        _ if before == after => None,
        (0, _) => Some(format!("Connected: {}", peers(after))),
        (_, 0) => Some("Connection lost: no peers connected".to_owned()),
        _ if after > before => Some(format!(
            "{} joined: {} connected",
            peers(after - before),
            peers(after)
        )),
        _ => Some(format!(
            "{} left: {} connected",
            peers(before - after),
            peers(after)
        )),
    }
}

fn peers(count: usize) -> String {
    if count == 1 {
        "1 peer".to_owned()
    } else {
        format!("{count} peers")
    }
}
