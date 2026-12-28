//! Short messages about the session and the user's actions, shown over the board until the user
//! dismisses them or they stop being true.

use std::time::Duration;

use crate::config::JOIN_QUIET_SECONDS;

/// Whether a notice is news or says that something went wrong.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoticeKind {
    /// Something happened as expected.
    Info,
    /// Something failed or was lost.
    Error,
}

/// What a notice is about; a new notice replaces the one on the same topic.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Topic {
    /// How the session started and which peers are connected.
    Connection,
    /// The backend's current problem.
    Problem,
    /// The result of the last PDF export.
    Export,
}

/// One message on the screen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Notice {
    /// What it is about.
    pub topic: Topic,
    /// News or a failure.
    pub kind: NoticeKind,
    /// What the user reads.
    pub text: String,
}

/// The board screen's messages: the ones the screen posts for the user's actions, and the ones
/// that follow from changes in the session's peer count and problem.
#[derive(Debug)]
pub struct Notices {
    showing: Vec<Notice>,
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
            showing: Vec::new(),
            peers: 0,
            problem: None,
            looking_since: joining.then_some(now),
        };
        let start = if joining {
            format!("Joining {code}…")
        } else {
            format!("New board: others join with the code {code}")
        };
        notices.post(Topic::Connection, NoticeKind::Info, start);
        notices
    }

    /// Posts what changed since the last call: peers that connected or left, all of them lost, a
    /// new problem, or a join that has found nobody for a while and reported no problem. A problem
    /// that cleared goes away.
    pub fn observe(&mut self, peers: usize, problem: Option<&str>, now: f64) {
        if let Some(text) = peer_change(self.peers, peers) {
            let kind = if peers == 0 {
                NoticeKind::Error
            } else {
                NoticeKind::Info
            };
            self.post(Topic::Connection, kind, text);
        }
        self.peers = peers;
        if peers > 0 || problem.is_some() {
            self.looking_since = None;
        }
        match problem {
            Some(problem) if self.problem.as_deref() != Some(problem) => {
                self.post(Topic::Problem, NoticeKind::Error, problem);
            }
            None => self.dismiss(Topic::Problem),
            Some(_) => {}
        }
        self.problem = problem.map(str::to_owned);
        if self
            .looking_since
            .is_some_and(|since| now - since >= JOIN_QUIET_SECONDS)
        {
            self.looking_since = None;
            self.post(
                Topic::Connection,
                NoticeKind::Info,
                "Nobody with this code found yet; still looking",
            );
        }
    }

    /// Shows `text` as a notice of `kind` on `topic`, in place of the one already on it.
    pub fn post(&mut self, topic: Topic, kind: NoticeKind, text: impl Into<String>) {
        self.dismiss(topic);
        self.showing.push(Notice {
            topic,
            kind,
            text: text.into(),
        });
    }

    /// Takes the notice on `topic` off the screen; the next notice on it shows again.
    pub fn dismiss(&mut self, topic: Topic) {
        self.showing.retain(|notice| notice.topic != topic);
    }

    /// The notices on screen, oldest first.
    pub fn showing(&self) -> impl Iterator<Item = &Notice> {
        self.showing.iter()
    }

    /// How long until a join that still has no peer says it is still looking; `None` when no
    /// such notice is due.
    #[must_use]
    pub fn still_looking_in(&self, now: f64) -> Option<Duration> {
        let at = self.looking_since? + JOIN_QUIET_SECONDS;
        Duration::try_from_secs_f64((at - now).max(0.0)).ok()
    }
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
