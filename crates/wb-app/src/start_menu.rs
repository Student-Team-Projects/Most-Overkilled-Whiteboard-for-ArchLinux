//! The start menu: create a board or join one by session code.

use thiserror::Error;
use wb_net::join::{JoinCommand, JoinError};
use wb_net::rendezvous::{SessionCode, SessionCodeError};

use crate::config::{SESSION_CODE_ALPHABET, SESSION_CODE_GROUP_LEN, SESSION_CODE_GROUPS};

/// How the user wants to start.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StartChoice {
    /// A new board that others join with this code.
    NewBoard(SessionCode),
    /// Join the board with this code, at an address if one was given.
    Join(JoinCommand),
}

impl StartChoice {
    /// The session code of the board, whichever way it was started.
    #[must_use]
    pub fn session_code(&self) -> &SessionCode {
        match self {
            Self::NewBoard(code) => code,
            Self::Join(command) => command.session_code(),
        }
    }
}

/// Why the menu stayed open, or why it opened without a code to offer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
pub enum MenuError {
    /// The operating system gave no random bytes for the offered code; the user types one.
    #[error("could not pick a random code ({0}); type one")]
    NoRandomCode(getrandom::Error),
    /// The code for a new board is blank or has a space inside.
    #[error("{0}")]
    Code(SessionCodeError),
    /// The join code or address is invalid.
    #[error("{0}")]
    Join(JoinError),
}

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
    error: Option<MenuError>,
}

impl StartMenu {
    /// An empty menu offering a random code for a new board: `SESSION_CODE_GROUPS` groups of
    /// `SESSION_CODE_GROUP_LEN` characters from `SESSION_CODE_ALPHABET`, joined by `-`. If the
    /// operating system has no random bytes, the code is blank and `error` says why.
    #[must_use]
    pub fn new() -> Self {
        let (new_code, error) = match random_code() {
            Ok(code) => (code, None),
            Err(error) => (String::new(), Some(MenuError::NoRandomCode(error))),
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
        let choice = SessionCode::new(self.new_code.trim())
            .map(StartChoice::NewBoard)
            .map_err(MenuError::Code);
        self.settle(choice)
    }

    /// Chooses to join the board with `join_code`, at `join_address` when it is not blank.
    /// Returns `None` and keeps the parser's reason in `error` when the code is missing or the
    /// two fields are not a valid `join <code> [ip:port | multiaddr]` command, e.g. a space inside
    /// the code or an address that is neither `ip:port` nor a QUIC multiaddr.
    pub fn join(&mut self) -> Option<StartChoice> {
        let choice = self
            .join_command()
            .map(StartChoice::Join)
            .map_err(MenuError::Join);
        self.settle(choice)
    }

    /// Why the last choice failed, or why no code is offered; `None` after a successful choice.
    #[must_use]
    pub fn error(&self) -> Option<&MenuError> {
        self.error.as_ref()
    }

    /// The two fields as one `join <code> [address]` command for `JoinCommand::parse`, which
    /// does all the checking. A blank code is caught first: the parser would take the address
    /// for the code.
    fn join_command(&self) -> Result<JoinCommand, JoinError> {
        let code = self.join_code.trim();
        if code.is_empty() {
            return Err(JoinError::MissingCode);
        }
        JoinCommand::parse(&format!("join {code} {}", self.join_address.trim()))
    }

    fn settle(&mut self, choice: Result<StartChoice, MenuError>) -> Option<StartChoice> {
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

fn random_code() -> Result<String, getrandom::Error> {
    let mut bytes = [0u8; SESSION_CODE_GROUPS * SESSION_CODE_GROUP_LEN];
    getrandom::fill(&mut bytes)?;
    let groups: Vec<String> = bytes
        .chunks(SESSION_CODE_GROUP_LEN)
        .map(|group| {
            group
                .iter()
                .map(|byte| {
                    char::from(
                        SESSION_CODE_ALPHABET[usize::from(*byte) % SESSION_CODE_ALPHABET.len()],
                    )
                })
                .collect()
        })
        .collect();
    Ok(groups.join("-"))
}
