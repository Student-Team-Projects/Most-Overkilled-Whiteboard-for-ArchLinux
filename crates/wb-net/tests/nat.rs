//! Peers that cannot dial each other, on localhost; real NATs → `scripts/devnet-hole-punch-test.sh`.
#![allow(clippy::unwrap_used)]

use wb_net::{LinkEvent, Time, rendezvous::SessionCode};

use crate::support::{
    config::{LINK_TIMEOUT, LOCAL_LISTEN, OURS, POLL, RENDEZVOUS_CODE, UNREACHABLE},
    link::{TestEnvelope, TestLink},
    relay_node::RelayNode,
};

/// Joins the session advertising only an address nobody can dial.
async fn natted(relay: &RelayNode) -> TestLink {
    let mut link =
        TestLink::new_with_bootstrap(OURS, LOCAL_LISTEN, std::slice::from_ref(&relay.address))
            .await
            .unwrap();
    link.confirm_external_address(UNREACHABLE).unwrap();
    link.join_session(&SessionCode::new(RENDEZVOUS_CODE).unwrap(), None)
        .unwrap();
    link
}

/// Drives both links, on the real clock, until each has seen the event it waits for.
async fn both_see(
    (left, left_event): (&mut TestLink, LinkEvent),
    (right, right_event): (&mut TestLink, LinkEvent),
) {
    let started = tokio::time::Instant::now();
    let mut ticks = tokio::time::interval(POLL);
    tokio::time::timeout(LINK_TIMEOUT, async {
        let (mut left_done, mut right_done) = (false, false);
        while !left_done || !right_done {
            tokio::select! {
                event = left.next_event() => left_done |= event == left_event,
                event = right.next_event() => right_done |= event == right_event,
                now = ticks.tick() => {
                    let now = Time(u64::try_from((now - started).as_millis()).unwrap());
                    left.tick(now);
                    right.tick(now);
                }
            }
        }
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn unreachable_peers_meet_through_a_relay_and_then_no_longer_need_it() {
    let mut relay = RelayNode::new(LOCAL_LISTEN, false).await.unwrap();
    let mut alice = natted(&relay).await;
    let mut bob = natted(&relay).await;
    let (alice_id, bob_id) = (alice.local_peer_id(), bob.local_peer_id());

    tokio::select! {
        () = relay.run() => unreachable!("the relay runs until dropped"),
        () = both_see(
            (&mut alice, LinkEvent::PeerUp(bob_id)),
            (&mut bob, LinkEvent::PeerUp(alice_id)),
        ) => {}
    }
    drop(relay);

    let (from_alice, from_bob) = (TestEnvelope::new(vec![1]), TestEnvelope::new(vec![2]));
    alice.send(bob_id, &from_alice).unwrap();
    bob.send(alice_id, &from_bob).unwrap();
    both_see(
        (
            &mut alice,
            LinkEvent::Received(bob_id, from_bob.into_bytes()),
        ),
        (
            &mut bob,
            LinkEvent::Received(alice_id, from_alice.into_bytes()),
        ),
    )
    .await;
}
