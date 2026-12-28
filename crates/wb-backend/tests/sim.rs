//! The in-process simulation: peers converge once every op has arrived, miss ops under loss, and
//! catch up on reconnect.

use wb_backend::{board::local_board::SimpleLocalBoard, sim::Simulation};
use wb_core::{Aabb, Board, Op, PeerId, Rgba, SpatialIndex, WorldPos};
use wb_net::{Chaos, Sim, SimNet};

use crate::support::config::{
    NET_BOARD, SIM_EDITS, SIM_LOSS, SIM_OTHER_SEED, SIM_PEERS, SIM_SEED, SIM_SHUFFLE,
};
use crate::support::sim::{SyncPeer, hashes, settle as settle_peers};
use crate::support::sim_cli::reconnect_succeeded;

#[test]
fn peers_on_a_perfect_network_converge_on_strokes_and_pages() {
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

#[test]
fn settle_cannot_spin_on_an_unmanaged_peer() {
    let mut sim = Simulation::new(SIM_SEED, SIM_PEERS, Chaos::default());
    let mut retained: Sim = sim.net().join();
    sim.run(1).expect("edit fits");
    sim.settle();
    assert!(
        matches!(retained.poll_event(), Some(wb_net::LinkEvent::PeerUp(_))),
        "settle consumed unmanaged inbox"
    );

    let dropped: Sim = sim.net().join();
    drop(dropped);
    sim.settle();
}

#[test]
fn a_real_erase_hides_its_target_stroke() {
    let mut board = SimpleLocalBoard::new(PeerId(1));
    board
        .add_stroke(
            &[WorldPos::new(0, 0), WorldPos::new(10, 0)],
            Rgba([0, 0, 0, 255]),
            2,
        )
        .expect("stroke fits");
    let add = board.take_local_ops();
    let target = match add.as_slice() {
        [Op::Add(stroke)] => stroke.id,
        _ => panic!("expected one added stroke"),
    };
    board.erase_touched(WorldPos::new(0, 0), 10);
    let erase = board.take_local_ops();
    assert!(matches!(erase.as_slice(), [Op::Erase { target: erased, .. }] if *erased == target));
    assert_eq!(board.board().visible().count(), 0);
}

#[test]
fn rejoining_after_departure_gets_a_fresh_id_and_catches_up() {
    let net = SimNet::new(SIM_SEED, Chaos::default());
    let mut owner = SyncPeer::join(&net, NET_BOARD);
    let mut departed = SyncPeer::join(&net, NET_BOARD);
    settle_peers(&net, &mut [&mut owner, &mut departed]);

    owner
        .board
        .add_stroke(
            &[WorldPos::new(0, 0), WorldPos::new(10, 0)],
            Rgba([0, 0, 0, 255]),
            2,
        )
        .expect("stroke fits");
    let add = owner.board.take_local_ops();
    let target = match add.as_slice() {
        [Op::Add(stroke)] => stroke.id,
        _ => panic!("expected one added stroke"),
    };
    owner.board.erase_touched(WorldPos::new(0, 0), 10);
    let erase = owner.board.take_local_ops();
    owner.board.add_page();
    let page = owner.board.take_local_ops();
    let ops = add.into_iter().chain(erase).chain(page).collect::<Vec<_>>();
    assert!(
        matches!(ops.as_slice(), [Op::Add(_), Op::Erase { target: erased, .. }, Op::AddPage { .. }] if *erased == target)
    );
    owner.publish(ops);
    settle_peers(&net, &mut [&mut owner, &mut departed]);
    let departed_id = departed.link.local_peer_id();
    drop(departed);
    owner.poll();
    assert_eq!(owner.sync.peer_count(), 0);

    let mut rejoined = SyncPeer::join(&net, NET_BOARD);
    let rejoined_id = rejoined.link.local_peer_id();
    assert!(rejoined_id > departed_id);
    settle_peers(&net, &mut [&mut owner, &mut rejoined]);
    assert_eq!(
        owner.board.board().state_hash(),
        rejoined.board.board().state_hash()
    );
    assert_eq!(rejoined.board.board().page_count(), 2);
    assert_eq!(rejoined.board.board().visible().count(), 0);
    assert_eq!(rejoined.accepted_ops, 3);
}

#[test]
fn erase_delivered_before_add_stays_erased_after_heal() {
    let net = SimNet::new(SIM_SEED, Chaos::default());
    let mut author = SyncPeer::join(&net, NET_BOARD);
    let mut receiver = SyncPeer::join(&net, NET_BOARD);
    settle_peers(&net, &mut [&mut author, &mut receiver]);
    net.partition(&[receiver.link.local_peer_id()]);
    settle_peers(&net, &mut [&mut author, &mut receiver]);

    author
        .board
        .add_stroke(
            &[WorldPos::new(0, 0), WorldPos::new(10, 0)],
            Rgba([0, 0, 0, 255]),
            2,
        )
        .expect("stroke fits");
    let add = author.board.take_local_ops();
    let target = match add.as_slice() {
        [Op::Add(stroke)] => stroke.id,
        _ => panic!("expected one added stroke"),
    };
    author.board.erase_touched(WorldPos::new(0, 0), 10);
    let erase = author.board.take_local_ops();
    let add = add.into_iter().next().expect("added stroke");
    let erase = erase.into_iter().next().expect("erased stroke");
    assert!(
        matches!((&add, &erase), (Op::Add(_), Op::Erase { target: erased, .. }) if *erased == target)
    );
    author
        .board
        .add_stroke(
            &[WorldPos::new(100, 100), WorldPos::new(110, 100)],
            Rgba([0, 0, 0, 255]),
            2,
        )
        .expect("surviving stroke fits");
    let survivor = author.board.take_local_ops();
    let survivor_id = match survivor.as_slice() {
        [Op::Add(stroke)] => stroke.id,
        _ => panic!("expected one surviving stroke"),
    };
    author.publish([erase, add].into_iter().chain(survivor));

    net.heal();
    author.poll();
    receiver.poll();
    author.flush();
    for expected in ["erase", "add", "survivor"] {
        let op = receiver.receive_next();
        match (expected, &op) {
            ("erase", Op::Erase { target: erased, .. }) if *erased == target => {}
            ("add", Op::Add(stroke)) if stroke.id == target => {}
            ("survivor", Op::Add(stroke)) if stroke.id == survivor_id => {}
            _ => panic!("received op did not match expected {expected}"),
        }
    }
    assert_eq!(receiver.link.poll_event(), None);
    assert_eq!(receiver.accepted_ops, 3);
    assert_eq!(receiver.board.board().visible().count(), 1);
    assert_eq!(
        receiver
            .board
            .board()
            .visible()
            .next()
            .map(|stroke| stroke.id),
        Some(survivor_id)
    );
    assert_eq!(
        receiver.board.board().state_hash(),
        author.board.board().state_hash()
    );
    let view = receiver.board.view();
    for stroke in view.board.visible() {
        view.cache.get(stroke).expect("visible stroke decodes");
    }
    let mut indexed = Vec::new();
    view.index.query(
        Aabb::new(WorldPos::new(-10, -10), WorldPos::new(120, 120)),
        &mut indexed,
    );
    assert_eq!(indexed, vec![survivor_id]);

    let accepted = receiver.accepted_ops;
    net.partition(&[receiver.link.local_peer_id()]);
    settle_peers(&net, &mut [&mut author, &mut receiver]);
    net.heal();
    settle_peers(&net, &mut [&mut author, &mut receiver]);
    assert_eq!(
        receiver.accepted_ops, accepted,
        "replayed log added new ops"
    );
    assert_eq!(receiver.board.board().visible().count(), 1);
    assert_eq!(
        receiver
            .board
            .board()
            .visible()
            .next()
            .map(|stroke| stroke.id),
        Some(survivor_id)
    );
}

#[test]
fn one_peer_needs_no_transport() {
    let mut sim = Simulation::new(SIM_SEED, 1, Chaos::default());
    sim.run(SIM_EDITS).expect("edits fit");
    sim.settle();
    assert!(sim.converged());
    assert!(sim.ops_made() > 0);
    assert_eq!(sim.ops_missing(), vec![0]);
    assert_eq!(sim.net().next_arrival(), None);
}

#[test]
fn total_loss_is_repaired_only_by_fault_free_reconnect() {
    let mut sim = Simulation::new(
        SIM_SEED,
        SIM_PEERS,
        Chaos {
            loss: 1.0,
            ..Chaos::default()
        },
    );
    sim.run(SIM_EDITS).expect("edits fit");
    sim.settle();
    let missing = sim.ops_missing();
    assert!(missing.iter().any(|count| *count > 0), "{missing:?}");
    assert!(!sim.converged());

    sim.settle();
    assert_eq!(sim.ops_missing(), missing);
    sim.net().set_chaos(Chaos::default());
    sim.settle();
    assert_eq!(sim.ops_missing(), missing);
    sim.net().set_chaos(Chaos {
        loss: 1.0,
        ..Chaos::default()
    });
    sim.reconnect();
    sim.settle();
    assert_eq!(sim.ops_missing(), missing);

    sim.net().set_chaos(Chaos::default());
    sim.reconnect();
    sim.settle();
    assert!(sim.converged());
    assert_eq!(sim.ops_missing(), vec![0; SIM_PEERS]);
}

#[test]
fn cli_reconnect_requires_zero_missing_ops() {
    assert!(reconnect_succeeded(true, &[0, 0]));
    assert!(!reconnect_succeeded(true, &[0, 1]));
    assert!(!reconnect_succeeded(false, &[0, 0]));
}
