//! Unit access to the `wb-sim` success condition.

#[path = "../../src/bin/sim.rs"]
#[allow(dead_code)] // The included binary's entry point is unused by this integration test.
mod cli;

/// Exercises the CLI exit condition with independently chosen board and log status.
pub fn reconnect_succeeded(boards_equal: bool, missing: &[usize]) -> bool {
    cli::reconnect_succeeded(boards_equal, missing)
}
