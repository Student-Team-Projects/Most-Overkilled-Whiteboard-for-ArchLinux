//! Session choices, validation, and offered random codes.

use super::{JoinCommand, JoinError, SessionCode, SessionCodeError};
use crate::config::{SESSION_CODE_ALPHABET, SESSION_CODE_GROUP_LEN, SESSION_CODE_GROUPS};
use crate::files::{BoardFile, BoardFileError};
use std::path::Path;
use thiserror::Error;

/// How the user wants to start.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StartChoice {
    /// A new board that others join with this code.
    NewBoard(SessionCode),
    /// Join the board with this code, at an address if one was given.
    Join(JoinCommand),
    /// A new board that starts with the picture from a file.
    OpenFile {
        /// Code others join the new board with.
        code: SessionCode,
        /// The picture.
        file: BoardFile,
    },
}

impl StartChoice {
    /// The session code of the board, whichever way it was started.
    #[must_use]
    pub fn session_code(&self) -> &SessionCode {
        match self {
            Self::NewBoard(code) | Self::OpenFile { code, .. } => code,
            Self::Join(command) => command.session_code(),
        }
    }
}

/// Why the menu stayed open, or why it opened without a code to offer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
pub enum StartError {
    /// The operating system gave no random bytes for the offered code; the user types one.
    #[error("could not pick a random code ({0}); type one")]
    NoRandomCode(getrandom::Error),
    /// The code for a new board is blank or has a space inside.
    #[error("{0}")]
    Code(SessionCodeError),
    /// The join code or address is invalid.
    #[error("{0}")]
    Join(JoinError),
    /// The board file cannot be opened.
    #[error("{0}")]
    File(BoardFileError),
}

impl StartChoice {
    /// Chooses a new board after trimming surrounding whitespace from its code.
    ///
    /// # Errors
    /// Returns `StartError::Code` when the code is blank or contains whitespace.
    pub fn new_board(code: &str) -> Result<Self, StartError> {
        SessionCode::new(code.trim())
            .map(Self::NewBoard)
            .map_err(StartError::Code)
    }

    /// Chooses a board by code and an optional address, trimming both fields.
    ///
    /// # Errors
    /// Returns `StartError::Join` when either field is invalid. A blank code is reported
    /// before the address is parsed.
    pub fn join(code: &str, address: &str) -> Result<Self, StartError> {
        let code = code.trim();
        if code.is_empty() {
            return Err(StartError::Join(JoinError::MissingCode));
        }
        JoinCommand::parse(&format!("join {code} {}", address.trim()))
            .map(Self::Join)
            .map_err(StartError::Join)
    }

    /// Reads the board file at `path` and chooses a new board with its picture and a random code.
    ///
    /// # Errors
    /// Returns `StartError::File` when the file cannot be read or is not a whole board file of
    /// this version, and `StartError::NoRandomCode` as `random_code` does.
    pub fn open_file(path: &Path) -> Result<Self, StartError> {
        let file = BoardFile::read(path).map_err(StartError::File)?;
        let code = SessionCode::new(Self::random_code()?).map_err(StartError::Code)?;
        Ok(Self::OpenFile { code, file })
    }

    /// Offers a random session code in dash-separated groups from the configured alphabet.
    ///
    /// # Errors
    /// Returns `StartError::NoRandomCode` when the operating system supplies no random bytes.
    pub fn random_code() -> Result<String, StartError> {
        let mut bytes = [0u8; SESSION_CODE_GROUPS * SESSION_CODE_GROUP_LEN];
        getrandom::fill(&mut bytes).map_err(StartError::NoRandomCode)?;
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
}
