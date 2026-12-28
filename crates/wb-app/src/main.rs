//! Opens the whiteboard window, with optional stderr logs: `wb [--logs] [open <file>]`.

use std::path::PathBuf;

use crate::config::DEFAULT_LOG_FILTER;
use clap::{Parser, Subcommand};
use tracing_subscriber::EnvFilter;

mod config;

/// Peer-to-peer whiteboard: draw together with peers on a shared board.
#[derive(Parser)]
#[command(name = "wb")]
struct Cli {
    /// Print the logs of every crate, libp2p's too, to stderr.
    #[arg(long, global = true)]
    logs: bool,
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Subcommand)]
enum Command {
    /// Open a saved board file as a new board with a new random code.
    Open {
        /// The board file, usually ending in `.wb`.
        file: PathBuf,
    },
}

fn print_logs() {
    let filter =
        EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new(DEFAULT_LOG_FILTER));
    if let Err(error) = tracing_subscriber::fmt().with_env_filter(filter).try_init() {
        eprintln!("logs not available: {error}");
    }
}

fn main() -> Result<(), wb_frontend::RunError> {
    let cli = Cli::parse();
    if cli.logs {
        print_logs();
    }
    let file = cli.command.map(|Command::Open { file }| file);
    wb_frontend::run(file)
}
