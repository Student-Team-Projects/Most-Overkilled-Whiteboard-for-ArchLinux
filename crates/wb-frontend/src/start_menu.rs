//! The start menu: create a board, join one by session code or open a board file.

use std::path::Path;

use wb_backend::session::{StartChoice, StartError};

/// What the user typed into the start menu, and the last error. Spaces around each field are
/// ignored.
#[derive(Debug)]
pub struct StartMenu {
    /// Code for a new board; starts as a random code the user may replace.
    pub new_code: String,
    /// Code of the board to join.
    pub join_code: String,
    /// Address of a peer of the board to join, as `ip:port` or a QUIC multiaddr; may be blank.
    pub join_address: String,
    error: Option<StartError>,
}

impl StartMenu {
    /// An empty menu offering a random code for a new board: `SESSION_CODE_GROUPS` groups of
    /// `SESSION_CODE_GROUP_LEN` characters from `SESSION_CODE_ALPHABET`, joined by `-`. If the
    /// operating system has no random bytes, the code is blank and `error` says why.
    #[must_use]
    pub fn new() -> Self {
        let (new_code, error) = match StartChoice::random_code() {
            Ok(code) => (code, None),
            Err(error) => (String::new(), Some(error)),
        };
        Self {
            new_code,
            join_code: String::new(),
            join_address: String::new(),
            error,
        }
    }

    /// Chooses a new board under `new_code`. Returns `None` and keeps the reason in `error`
    /// when the code is blank or has a space inside.
    pub fn create(&mut self) -> Option<StartChoice> {
        let choice = StartChoice::new_board(&self.new_code);
        self.settle(choice)
    }

    /// Chooses to join the board with `join_code`, at `join_address` when it is not blank.
    /// Returns `None` and keeps the parser's reason in `error` when the code is missing or the
    /// two fields are not a valid `join <code> [ip:port | multiaddr]` command, e.g. a space inside
    /// the code or an address that is neither `ip:port` nor a QUIC multiaddr.
    pub fn join(&mut self) -> Option<StartChoice> {
        let choice = StartChoice::join(&self.join_code, &self.join_address);
        self.settle(choice)
    }

    /// Chooses a new board with the picture in the file at `path` and a new random code; the
    /// typed codes are not used. Returns `None` and keeps the reason in `error` when the file
    /// cannot be read or is not a whole board file of this version.
    pub fn open_file(&mut self, path: &Path) -> Option<StartChoice> {
        let choice = StartChoice::open_file(path);
        self.settle(choice)
    }

    /// Why the last choice failed, or why no code is offered; `None` after a successful choice.
    #[must_use]
    pub fn error(&self) -> Option<&StartError> {
        self.error.as_ref()
    }

    fn settle(&mut self, choice: Result<StartChoice, StartError>) -> Option<StartChoice> {
        match choice {
            Ok(choice) => {
                self.error = None;
                Some(choice)
            }
            Err(error) => {
                self.error = Some(error);
                None
            }
        }
    }
}

impl Default for StartMenu {
    fn default() -> Self {
        Self::new()
    }
}
