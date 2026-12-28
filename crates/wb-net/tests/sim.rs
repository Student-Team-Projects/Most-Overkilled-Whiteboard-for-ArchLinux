//! The simulated link: whole messages under seeded loss, duplication and reordering, and peer
//! up/down events under partitions (Link guarantees 1 and 4).

use wb_net::{Chaos, LinkEvent, SendError, SimNet, Time, config::MAX_DATAGRAM};

use crate::support::config::{
    SIM_HALF, SIM_JITTER, SIM_LATENCY, SIM_MANY, SIM_OTHER_SEED, SIM_SEED,
};
use crate::support::sim::{arrivals, copies, drain, pair};

#[test]
fn a_perfect_network_delivers_each_message_once_in_order_at_once() {
    let expected: Vec<_> = (0..SIM_MANY).map(|number| (0, number)).collect();
    assert_eq!(arrivals(SIM_SEED, Chaos::default()), expected);
}

#[test]
fn a_message_of_the_size_limit_arrives_whole_and_a_bigger_one_is_refused() {
    let (_, mut a, mut b) = pair(SIM_SEED, Chaos::default());
    let biggest: Vec<u8> = (0..MAX_DATAGRAM).map(|i| i.to_le_bytes()[0]).collect();
    assert_eq!(a.send(b.local_peer_id(), &biggest), Ok(()));
    assert_eq!(
        a.send(b.local_peer_id(), &[0; MAX_DATAGRAM + 1]),
        Err(SendError::TooBig)
    );
    assert_eq!(
        drain(&mut b),
        vec![LinkEvent::Received(a.local_peer_id(), biggest)]
    );
}

#[test]
fn full_loss_accepts_every_message_and_delivers_none() {
    let lossy = Chaos {
        loss: 1.0,
        ..Chaos::default()
    };
    assert_eq!(copies(SIM_SEED, lossy), vec![0; SIM_MANY]);
}

#[test]
fn partial_loss_drops_some_messages_and_delivers_the_rest_once() {
    let lossy = Chaos {
        loss: SIM_HALF,
        ..Chaos::default()
    };
    let copies = copies(SIM_SEED, lossy);
    assert!(copies.contains(&0), "nothing was lost");
    assert!(copies.contains(&1), "nothing arrived");
    assert!(copies.iter().all(|count| *count <= 1));
}

#[test]
fn full_duplication_delivers_each_message_twice() {
    let doubling = Chaos {
        duplicate: 1.0,
        ..Chaos::default()
    };
    assert_eq!(copies(SIM_SEED, doubling), vec![2; SIM_MANY]);
}

#[test]
fn partial_duplication_repeats_some_messages_and_loses_none() {
    let doubling = Chaos {
        duplicate: SIM_HALF,
        ..Chaos::default()
    };
    let copies = copies(SIM_SEED, doubling);
    assert!(copies.contains(&1), "everything was repeated");
    assert!(copies.contains(&2), "nothing was repeated");
    assert!(copies.iter().all(|count| (1..=2).contains(count)));
}

#[test]
fn a_message_is_not_due_before_its_latency_has_passed() {
    let slow = Chaos {
        latency: SIM_LATENCY,
        ..Chaos::default()
    };
    let (net, mut a, mut b) = pair(SIM_SEED, slow);
    a.send(b.local_peer_id(), &[1]).unwrap();
    assert_eq!(net.next_arrival(), Some(Time(SIM_LATENCY)));
    net.advance_to(Time(SIM_LATENCY - 1));
    assert_eq!(b.poll_event(), None);
    net.advance_to(Time(SIM_LATENCY));
    assert_eq!(
        b.poll_event(),
        Some(LinkEvent::Received(a.local_peer_id(), vec![1]))
    );
    assert_eq!(net.next_arrival(), None);
}

#[test]
fn the_clock_never_moves_back() {
    let net = SimNet::new(SIM_SEED, Chaos::default());
    net.advance_to(Time(SIM_LATENCY));
    net.advance_to(Time(0));
    assert_eq!(net.now(), Time(SIM_LATENCY));
}

#[test]
fn jitter_reorders_messages_within_its_bounds_and_loses_none() {
    let jittery = Chaos {
        latency: SIM_LATENCY,
        jitter: SIM_JITTER,
        ..Chaos::default()
    };
    let arrivals = arrivals(SIM_SEED, jittery);
    let mut numbers: Vec<_> = arrivals.iter().map(|(_, number)| *number).collect();
    assert!(!numbers.is_sorted(), "nothing was reordered");
    numbers.sort_unstable();
    assert_eq!(numbers, (0..SIM_MANY).collect::<Vec<_>>());
    assert!(arrivals.is_sorted_by_key(|(due, _)| *due));
    let bounds = SIM_LATENCY..=SIM_LATENCY + SIM_JITTER;
    assert!(arrivals.iter().all(|(due, _)| bounds.contains(due)));
}

#[test]
fn the_same_seed_repeats_the_run_and_another_seed_does_not() {
    let chaos = Chaos {
        loss: SIM_HALF,
        duplicate: SIM_HALF,
        latency: SIM_LATENCY,
        jitter: SIM_JITTER,
    };
    let run = arrivals(SIM_SEED, chaos);
    assert_eq!(run, arrivals(SIM_SEED, chaos));
    assert_ne!(run, arrivals(SIM_OTHER_SEED, chaos));
}

#[test]
fn chaos_set_later_applies_to_messages_sent_after_it() {
    let (net, mut a, mut b) = pair(SIM_SEED, Chaos::default());
    a.send(b.local_peer_id(), &[1]).unwrap();
    net.set_chaos(Chaos {
        loss: 1.0,
        ..Chaos::default()
    });
    a.send(b.local_peer_id(), &[2]).unwrap();
    assert_eq!(
        drain(&mut b),
        vec![LinkEvent::Received(a.local_peer_id(), vec![1])]
    );
}

#[test]
fn sending_to_itself_or_to_a_peer_that_never_joined_is_disconnected() {
    let (net, mut a, _b) = pair(SIM_SEED, Chaos::default());
    let stranger = wb_core::PeerId(u64::MAX);
    assert_eq!(
        a.send(a.local_peer_id(), &[1]),
        Err(SendError::Disconnected)
    );
    assert_eq!(a.send(stranger, &[1]), Err(SendError::Disconnected));
    assert_eq!(net.next_arrival(), None);
}

#[test]
fn a_partition_brings_peers_down_across_the_cut_and_healing_brings_them_up() {
    let net = SimNet::new(SIM_SEED, Chaos::default());
    let (mut a, mut b, mut c) = (net.join(), net.join(), net.join());
    let (a_id, b_id, c_id) = (a.local_peer_id(), b.local_peer_id(), c.local_peer_id());
    assert_eq!(
        drain(&mut a),
        vec![LinkEvent::PeerUp(b_id), LinkEvent::PeerUp(c_id)]
    );
    assert_eq!(
        drain(&mut b),
        vec![LinkEvent::PeerUp(a_id), LinkEvent::PeerUp(c_id)]
    );
    assert_eq!(
        drain(&mut c),
        vec![LinkEvent::PeerUp(a_id), LinkEvent::PeerUp(b_id)]
    );

    net.partition(&[a_id]);
    assert_eq!(
        drain(&mut a),
        vec![LinkEvent::PeerDown(b_id), LinkEvent::PeerDown(c_id)]
    );
    assert_eq!(drain(&mut b), vec![LinkEvent::PeerDown(a_id)]);
    assert_eq!(drain(&mut c), vec![LinkEvent::PeerDown(a_id)]);
    assert_eq!(a.send(b_id, &[1]), Err(SendError::Disconnected));
    assert_eq!(b.send(a_id, &[1]), Err(SendError::Disconnected));
    assert_eq!(b.send(c_id, &[2]), Ok(()));
    assert_eq!(drain(&mut c), vec![LinkEvent::Received(b_id, vec![2])]);

    // A new partition replaces the old one: a is back with c, b is alone.
    net.partition(&[b_id]);
    assert_eq!(drain(&mut a), vec![LinkEvent::PeerUp(c_id)]);
    assert_eq!(drain(&mut b), vec![LinkEvent::PeerDown(c_id)]);
    assert_eq!(
        drain(&mut c),
        vec![LinkEvent::PeerUp(a_id), LinkEvent::PeerDown(b_id)]
    );

    net.heal();
    assert_eq!(drain(&mut a), vec![LinkEvent::PeerUp(b_id)]);
    assert_eq!(
        drain(&mut b),
        vec![LinkEvent::PeerUp(a_id), LinkEvent::PeerUp(c_id)]
    );
    assert_eq!(drain(&mut c), vec![LinkEvent::PeerUp(b_id)]);
    assert_eq!(a.send(b_id, &[3]), Ok(()));
    assert_eq!(drain(&mut b), vec![LinkEvent::Received(a_id, vec![3])]);
}

#[test]
fn a_partition_loses_the_messages_still_on_their_way_across_the_cut() {
    let slow = Chaos {
        latency: SIM_LATENCY,
        ..Chaos::default()
    };
    let (net, mut a, mut b) = pair(SIM_SEED, slow);
    let mut c = net.join();
    assert_eq!(drain(&mut b), vec![LinkEvent::PeerUp(c.local_peer_id())]);
    a.send(b.local_peer_id(), &[1]).unwrap();
    c.send(b.local_peer_id(), &[2]).unwrap();
    net.partition(&[a.local_peer_id()]);
    net.heal();
    net.advance_to(Time(SIM_LATENCY));
    assert_eq!(
        drain(&mut b),
        vec![
            LinkEvent::PeerDown(a.local_peer_id()),
            LinkEvent::PeerUp(a.local_peer_id()),
            LinkEvent::Received(c.local_peer_id(), vec![2]),
        ]
    );
}

#[test]
fn a_partition_ignores_ids_that_never_joined() {
    let (net, mut a, mut b) = pair(SIM_SEED, Chaos::default());
    net.partition(&[wb_core::PeerId(a.local_peer_id().0 + 2)]);
    let mut c = net.join();
    assert_eq!(drain(&mut a), vec![LinkEvent::PeerUp(c.local_peer_id())]);
    assert_eq!(drain(&mut b), vec![LinkEvent::PeerUp(c.local_peer_id())]);
    assert_eq!(drain(&mut c).len(), 2);
}

#[test]
fn a_peer_that_joins_a_split_network_is_up_only_with_its_side() {
    let net = SimNet::new(SIM_SEED, Chaos::default());
    let (mut a, mut b) = (net.join(), net.join());
    net.partition(&[a.local_peer_id()]);
    drain(&mut a);
    drain(&mut b);
    let mut c = net.join();
    assert_eq!(drain(&mut a), vec![]);
    assert_eq!(drain(&mut b), vec![LinkEvent::PeerUp(c.local_peer_id())]);
    assert_eq!(drain(&mut c), vec![LinkEvent::PeerUp(b.local_peer_id())]);
}

#[test]
fn dropping_a_sim_peer_disconnects_it_and_removes_pending_arrivals() {
    let (net, mut a, mut b) = pair(
        SIM_SEED,
        Chaos {
            latency: SIM_LATENCY,
            ..Chaos::default()
        },
    );
    let departed = b.local_peer_id();
    a.send(departed, &[1]).unwrap();
    b.send(a.local_peer_id(), &[2]).unwrap();
    drop(b);
    assert_eq!(a.send(departed, &[3]), Err(SendError::Disconnected));
    assert_eq!(drain(&mut a), vec![LinkEvent::PeerDown(departed)]);
    assert_eq!(net.next_arrival(), None);
    net.advance_to(Time(SIM_LATENCY));
    assert_eq!(a.poll_event(), None);
    net.heal();
    assert_eq!(a.poll_event(), None);
    let c = net.join();
    assert!(c.local_peer_id().0 > departed.0);
}

#[test]
fn departure_does_not_repeat_a_partition_peer_down() {
    let (net, mut a, mut b) = pair(SIM_SEED, Chaos::default());
    let departed = b.local_peer_id();
    net.partition(&[departed]);
    assert_eq!(drain(&mut a), vec![LinkEvent::PeerDown(departed)]);
    drain(&mut b);
    drop(b);
    net.heal();
    assert_eq!(a.poll_event(), None);
    assert_eq!(net.next_arrival(), None);
}
