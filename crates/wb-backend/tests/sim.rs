//! The in-process simulation: peers converge once every op has arrived, miss ops under loss, and
//! catch up on reconnect.

use wb_backend::sim::Simulation;
use wb_core::Board;
use wb_net::Chaos;

use crate::support::config::{
    SIM_EDITS, SIM_LOSS, SIM_OTHER_SEED, SIM_PEERS, SIM_SEED, SIM_SHUFFLE,
};

fn hashes(sim: &Simulation) -> Vec<u128> {
    sim.boards().map(Board::state_hash).collect()
}

#[test]
fn peers_on_a_perfect_network_converge_on_a_board_with_strokes_erases_and_pages() {
    let mut sim = Simulation::new(SIM_SEED, SIM_PEERS, Chaos::default());
    sim.run(SIM_EDITS).expect("edits fit");
    sim.settle();
    assert!(sim.converged());
    assert_eq!(sim.ops_missing(), vec![0; SIM_PEERS]);
    assert_eq!(sim.boards().count(), SIM_PEERS);
    for board in sim.boards() {
        let visible = board.visible().count();
        assert!(visible > 0, "nothing was drawn");
        assert!(board.page_count() > 1, "no page was added");
        // Every op is a stroke, an erase or a page add; fewer visible strokes than the ops left
        // after the page adds means some were erased.
        let pages_added = board.page_count() as usize - 1;
        assert!(visible < sim.ops_made() - pages_added, "nothing was erased");
    }
}

#[test]
fn duplicated_and_reordered_messages_still_converge_without_reconnect() {
    let mut sim = Simulation::new(SIM_SEED, SIM_PEERS, SIM_SHUFFLE);
    sim.run(SIM_EDITS).expect("edits fit");
    sim.settle();
    assert!(sim.converged());
    assert_eq!(sim.ops_missing(), vec![0; SIM_PEERS]);
}

#[test]
fn loss_leaves_ops_missing_until_a_reconnect_without_loss_catches_up() {
    let lossy = Chaos {
        loss: SIM_LOSS,
        ..SIM_SHUFFLE
    };
    let mut sim = Simulation::new(SIM_SEED, SIM_PEERS, lossy);
    sim.run(SIM_EDITS).expect("edits fit");
    sim.settle();
    assert!(!sim.converged());
    let missing = sim.ops_missing();
    assert!(missing.iter().any(|count| *count > 0), "{missing:?}");

    // Time alone repairs nothing.
    sim.settle();
    assert_eq!(sim.ops_missing(), missing);

    sim.net().set_chaos(SIM_SHUFFLE);
    sim.reconnect();
    sim.settle();
    assert!(sim.converged());
    assert_eq!(sim.ops_missing(), vec![0; SIM_PEERS]);
}

#[test]
fn a_partition_keeps_edits_on_their_side_and_healing_unites_the_boards() {
    let mut sim = Simulation::new(SIM_SEED, SIM_PEERS, SIM_SHUFFLE);
    sim.run(SIM_EDITS).expect("edits fit");
    sim.settle();
    let alone = sim.peers()[0];
    sim.net().partition(&[alone]);
    sim.run(SIM_EDITS).expect("edits fit");
    sim.settle();
    let split = hashes(&sim);
    assert_ne!(split[0], split[1], "the lone peer kept up");
    assert_eq!(split[1], split[2], "the peers left together diverged");
    assert!(sim.ops_missing().iter().all(|count| *count > 0));

    sim.net().heal();
    sim.settle();
    assert!(sim.converged());
    assert_eq!(sim.ops_missing(), vec![0; SIM_PEERS]);
}

#[test]
fn the_same_seed_repeats_the_run_and_another_seed_does_not() {
    let run = |seed| {
        let lossy = Chaos {
            loss: SIM_LOSS,
            ..SIM_SHUFFLE
        };
        let mut sim = Simulation::new(seed, SIM_PEERS, lossy);
        sim.run(SIM_EDITS).expect("edits fit");
        sim.settle();
        (hashes(&sim), sim.ops_made(), sim.ops_missing())
    };
    assert_eq!(run(SIM_SEED), run(SIM_SEED));
    assert_ne!(run(SIM_SEED), run(SIM_OTHER_SEED));
}

#[test]
fn a_simulation_without_peers_makes_no_ops_and_counts_as_converged() {
    let mut sim = Simulation::new(SIM_SEED, 0, Chaos::default());
    sim.run(SIM_EDITS).expect("nothing to do");
    sim.reconnect();
    sim.settle();
    assert_eq!(sim.ops_made(), 0);
    assert!(sim.converged());
}
