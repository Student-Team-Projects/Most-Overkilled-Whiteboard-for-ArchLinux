//! Simulated-network fixtures: connected peers and numbered messages.

// A fixture that cannot send or read back its own message must fail the test immediately.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use wb_net::{Chaos, LinkEvent, Sim, SimNet, Time};

use super::config::SIM_MANY;

/// A network with two peers that have already taken each other's `PeerUp`.
pub fn pair(seed: u64, chaos: Chaos) -> (SimNet, Sim, Sim) {
    let net = SimNet::new(seed, chaos);
    let (mut a, mut b) = (net.join(), net.join());
    assert_eq!(drain(&mut a), vec![LinkEvent::PeerUp(b.local_peer_id())]);
    assert_eq!(drain(&mut b), vec![LinkEvent::PeerUp(a.local_peer_id())]);
    (net, a, b)
}

/// Every event that is due for `link`, in order.
pub fn drain(link: &mut Sim) -> Vec<LinkEvent> {
    std::iter::from_fn(|| link.poll_event()).collect()
}

/// Sends `SIM_MANY` numbered messages from one peer to another at time 0, then moves the clock
/// from arrival to arrival; returns each arrival as (time, number).
pub fn arrivals(seed: u64, chaos: Chaos) -> Vec<(u64, usize)> {
    let (net, mut a, mut b) = pair(seed, chaos);
    for number in 0..SIM_MANY {
        a.send(b.local_peer_id(), &number.to_le_bytes()).unwrap();
    }
    let mut arrivals = Vec::new();
    while let Some(due) = net.next_arrival() {
        net.advance_to(due);
        for event in drain(&mut b) {
            let LinkEvent::Received(from, bytes) = event else {
                panic!("expected a message, got {event:?}")
            };
            assert_eq!(from, a.local_peer_id());
            let number = usize::from_le_bytes(bytes.try_into().expect("a whole number"));
            arrivals.push((due.0, number));
        }
    }
    assert_eq!(net.now(), Time(arrivals.last().map_or(0, |last| last.0)));
    arrivals
}

/// How many copies of each of the `SIM_MANY` messages arrived.
pub fn copies(seed: u64, chaos: Chaos) -> Vec<usize> {
    let mut copies = vec![0; SIM_MANY];
    for (_, number) in arrivals(seed, chaos) {
        copies[number] += 1;
    }
    copies
}
