//! Notice fixtures: what is on screen, as kind and text pairs.

use wb_frontend::notices::{NoticeKind, Notices};

/// The kind and text of every notice on screen, oldest first.
pub fn texts(notices: &Notices) -> Vec<(NoticeKind, String)> {
    notices
        .showing()
        .map(|notice| (notice.kind, notice.text.clone()))
        .collect()
}

/// An info notice reading `text`.
pub fn info(text: &str) -> (NoticeKind, String) {
    (NoticeKind::Info, text.to_owned())
}

/// An error notice reading `text`.
pub fn error(text: &str) -> (NoticeKind, String) {
    (NoticeKind::Error, text.to_owned())
}

/// The notice a join posts after finding nobody for a while.
pub fn still_looking() -> (NoticeKind, String) {
    info("Nobody with this code found yet; still looking")
}
