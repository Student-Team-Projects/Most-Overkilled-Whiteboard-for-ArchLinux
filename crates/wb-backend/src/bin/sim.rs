//! Deterministic simulation command-line entry point.

use std::process::ExitCode;
use std::str::FromStr;

use wb_backend::config::{
    SIM_DEFAULT_EDITS, SIM_DEFAULT_LOSS, SIM_DEFAULT_PEERS, SIM_DEFAULT_SEED, SIM_DUPLICATE,
    SIM_JITTER_MS, SIM_LATENCY_MS,
};
use wb_backend::sim::Simulation;
use wb_net::Chaos;

const USAGE: &str = "usage: wb-sim [seed] [peers] [edits] [loss 0..1]";

fn main() -> ExitCode {
    match run(std::env::args().skip(1)) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(problem) => {
            eprintln!("{problem}\n{USAGE}");
            ExitCode::from(2)
        }
    }
}

/// Runs random edits over a faulty network, then a fault-free reconnect; prints what was missing
/// before it and succeeds only when every board is equal and every op arrived.
fn run(mut args: impl Iterator<Item = String>) -> Result<bool, String> {
    let seed = arg(&mut args, SIM_DEFAULT_SEED)?;
    let peers = arg(&mut args, SIM_DEFAULT_PEERS)?;
    let edits = arg(&mut args, SIM_DEFAULT_EDITS)?;
    let loss = arg(&mut args, SIM_DEFAULT_LOSS)?;
    if !(0.0..=1.0).contains(&loss) {
        return Err(format!("loss {loss} is not between 0 and 1"));
    }
    let chaos = Chaos {
        loss,
        duplicate: SIM_DUPLICATE,
        latency: SIM_LATENCY_MS,
        jitter: SIM_JITTER_MS,
    };
    let mut sim = Simulation::new(seed, peers, chaos);
    sim.run(edits).map_err(|error| error.to_string())?;
    sim.settle();
    println!("seed {seed}: {peers} peers made {} ops", sim.ops_made());
    println!(
        "after live broadcast: ops missing per peer {:?}, boards equal: {}",
        sim.ops_missing(),
        sim.converged()
    );
    sim.net().set_chaos(Chaos::default());
    sim.reconnect();
    sim.settle();
    println!(
        "after reconnect without faults: ops missing per peer {:?}, boards equal: {}",
        sim.ops_missing(),
        sim.converged()
    );
    Ok(reconnect_succeeded(sim.converged(), &sim.ops_missing()))
}

/// Whether reconnect restored both board equality and complete operation counts.
pub(crate) fn reconnect_succeeded(boards_equal: bool, missing: &[usize]) -> bool {
    boards_equal && missing.iter().all(|count| *count == 0)
}

/// The next argument parsed, or `default` when there is none.
fn arg<T: FromStr>(args: &mut impl Iterator<Item = String>, default: T) -> Result<T, String> {
    args.next().map_or(Ok(default), |text| {
        text.parse()
            .map_err(|_| format!("cannot read `{text}` as a number"))
    })
}
