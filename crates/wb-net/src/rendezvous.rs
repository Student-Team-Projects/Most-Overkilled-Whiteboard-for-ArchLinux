use std::fmt;

use sha2::{Digest, Sha256};
use thiserror::Error;
use wb_core::BoardId;

const PROVIDER_KEY_DOMAIN: &[u8] = b"wb-rendezvous-v1";

/// A session code used to locate a board without exposing the code to discovery.
///
/// Codes must be non-empty and contain no whitespace. Its debug and display forms
/// are always redacted; callers must not log the secret value.
#[derive(Clone, Eq, PartialEq)]
pub struct SessionCode(String);

impl SessionCode {
    /// Creates a session code from its UTF-8 text.
    ///
    /// # Errors
    ///
    /// Returns [`SessionCodeError`] if the code is empty or contains whitespace.
    pub fn new(value: impl Into<String>) -> Result<Self, SessionCodeError> {
        let value = value.into();
        if value.is_empty() || value.chars().any(char::is_whitespace) {
            return Err(SessionCodeError);
        }
        Ok(Self(value))
    }

    /// The board every peer using this code shares: the first eight bytes of the code's
    /// `ProviderKey`. A joiner knows only the code, and the link drops envelopes for any other
    /// board.
    ///
    /// See also ADR 0016 (amended), ADR 0032.
    #[must_use]
    pub fn board_id(&self) -> BoardId {
        BoardId::from_digest(ProviderKey::derive(self).as_bytes())
    }

    /// Returns the code text for the protocol operation that needs it.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for SessionCode {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("SessionCode([REDACTED])")
    }
}

impl fmt::Display for SessionCode {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("[REDACTED]")
    }
}

/// The session code is empty or contains whitespace.
#[derive(Clone, Copy, Debug, Eq, Error, PartialEq)]
#[error("session code must be non-empty and contain no whitespace")]
pub struct SessionCodeError;

/// A 32-byte hash used as the Kademlia provider key for a session.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ProviderKey([u8; 32]);

impl ProviderKey {
    /// Derives the provider key as SHA-256 of the rendezvous domain and code bytes.
    #[must_use]
    pub fn derive(session_code: &SessionCode) -> Self {
        let mut hasher = Sha256::new();
        hasher.update(PROVIDER_KEY_DOMAIN);
        hasher.update(session_code.as_str().as_bytes());
        Self(hasher.finalize().into())
    }

    /// Returns the provider key bytes in their hash order.
    #[must_use]
    pub fn as_bytes(&self) -> &[u8; 32] {
        &self.0
    }
}
