use serde::{Deserialize, Serialize};

/// Injected milliseconds supplied by a driver, never read from the OS.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Time(
    /// Millisecond value.
    pub u64,
);
