//! Network lifecycle fixtures.

use std::sync::mpsc::{self, Receiver};

use super::config::NET_CLOCK_FIRST;

/// A clock that panics after startup, with a notification so shutdown cannot race the panic.
pub fn panic_after_startup() -> (impl FnMut() -> u64 + Send, Receiver<()>) {
    let (tx, rx) = mpsc::channel();
    let mut started = false;
    let source = move || {
        if started {
            let _ = tx.send(());
            std::panic::resume_unwind(Box::new("injected network clock panic"));
        }
        started = true;
        NET_CLOCK_FIRST
    };
    (source, rx)
}
