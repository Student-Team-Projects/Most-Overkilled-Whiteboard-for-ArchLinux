//! Opens the whiteboard window, with optional stderr logs.

use crate::config::DEFAULT_LOG_FILTER;
use tracing_subscriber::EnvFilter;

mod config;

/// With `--logs` among the arguments, prints the logs of every crate, libp2p's too, to stderr.
fn print_logs_if_asked() {
    if !std::env::args()
        .skip(1)
        .any(|argument| argument == "--logs")
    {
        return;
    }
    let filter =
        EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new(DEFAULT_LOG_FILTER));
    if let Err(error) = tracing_subscriber::fmt().with_env_filter(filter).try_init() {
        eprintln!("logs not available: {error}");
    }
}

fn main() -> Result<(), wb_frontend::RunError> {
    print_logs_if_asked();
    wb_frontend::run()
}
