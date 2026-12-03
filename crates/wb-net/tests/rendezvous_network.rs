//! Kademlia rendezvous and manual-join behavior across real localhost swarms.
// Setup and timeout failures must fail the test immediately.
#![allow(clippy::unwrap_used)]

use std::cmp::Ordering;

use crate::support::config::{
    BOOTSTRAP_RETRY_OBSERVATION, INVALID_EXTERNAL_ADDRESSES, KADEMLIA_RETRY_WINDOW, LINK_TIMEOUT,
    LOCAL_LISTEN, OTHER_RENDEZVOUS_CODE, OURS, RECONNECT_AT, RENDEZVOUS_CODE, WILDCARD_LISTEN,
};
use crate::support::link::TestLink;
use crate::support::log_capture::{TraceCapture, capture_logs, logs};
use crate::support::rendezvous::{Holder, Participant, connect_through, settle_links};
use wb_net::rendezvous::ProviderKey;
use wb_net::rendezvous::SessionCode;
use wb_net::{LinkError, LinkEvent, join::JoinCommand};

#[tokio::test]
async fn kademlia_manual_peer_waits_for_link_retry_tick() {
    let (mut remote, mut adapter) = Holder::manual_peer().await;
    adapter.connect(remote.listen_addr()).unwrap();
    tokio::time::timeout(LINK_TIMEOUT, async {
        loop {
            tokio::select! {
                () = remote.step() => {}
                event = adapter.next_event() => if matches!(event, LinkEvent::PeerUp(_)) { break; }
            }
        }
    })
    .await
    .unwrap();
    remote.settle(&mut adapter).await;
    remote.cut(&adapter);
    let started = std::time::Instant::now();
    let mut down = false;
    let reconnected = tokio::time::timeout(KADEMLIA_RETRY_WINDOW, async {
        loop {
            tokio::select! {
                () = remote.step() => {}
                event = adapter.next_event() => match event {
                    LinkEvent::PeerDown(_) => down = true,
                    LinkEvent::PeerUp(_) if down => break,
                    _ => {}
                }
            }
        }
    })
    .await
    .is_ok();
    println!(
        "PeerDown={down}; reconnect_without_tick={reconnected}; elapsed={:?}",
        started.elapsed()
    );
    assert_eq!(remote.outbound_connections, 0, "remote initiated a dial");
    assert!(down, "disconnect was never observed");
    assert!(
        !reconnected,
        "Kademlia bypassed Link's first 1000ms retry deadline"
    );

    adapter.tick(RECONNECT_AT);
    tokio::time::timeout(LINK_TIMEOUT, async {
        loop {
            tokio::select! {
                () = remote.step() => {}
                event = adapter.next_event() => if matches!(event, LinkEvent::PeerUp(_)) { break; }
            }
        }
    })
    .await
    .unwrap();
    assert_eq!(remote.outbound_connections, 0);
}

#[tokio::test]
async fn initial_bootstrap_dial_failure_is_retried() {
    use crate::support::{
        config::{IDENTITY_SEED, RECONNECT_AT},
        raw_link::DialProbe,
    };

    let key = libp2p::identity::Keypair::ed25519_from_bytes(IDENTITY_SEED).unwrap();
    let peer = key.public().to_peer_id();
    let socket = std::net::UdpSocket::bind(LOCAL_LISTEN).unwrap();
    let addr = socket.local_addr().unwrap();
    drop(socket);
    let probe = DialProbe::new(addr).await;
    let seed = format!("/ip4/127.0.0.1/udp/{}/quic-v1/p2p/{peer}", addr.port());
    let mut adapter = TestLink::new_with_bootstrap(OURS, LOCAL_LISTEN, &[seed])
        .await
        .unwrap();

    probe.attempt(&mut adapter).await;
    probe.finish_attempt(&mut adapter).await;
    probe.quiet(&mut adapter).await;
    adapter.tick(RECONNECT_AT);
    tokio::time::timeout(BOOTSTRAP_RETRY_OBSERVATION, probe.attempt(&mut adapter))
        .await
        .expect("Link did not retry the failed initial bootstrap dial");
}

#[tokio::test]
async fn same_code_discovers_through_a_production_bootstrap() {
    let code = SessionCode::new(RENDEZVOUS_CODE).unwrap();
    let mut bootstrap = TestLink::new(OURS, LOCAL_LISTEN).await.unwrap();
    let seeds = [bootstrap.listen_multiaddr()];
    let mut provider = Participant::session(&seeds, &code).await;
    settle_links(&mut provider, &mut bootstrap).await;
    let mut consumer = Participant::session(&seeds, &code).await;
    connect_through(&mut provider, &mut bootstrap, &mut consumer).await;
}

#[tokio::test]
async fn manually_joined_participant_is_discoverable_by_a_third_peer() {
    let (mut provider, mut seed, code) = Participant::manually_joined(true).await;
    let mut consumer = Participant::session(&[seed.listen_multiaddr()], &code).await;
    connect_through(&mut seed, &mut provider, &mut consumer).await;
}

#[tokio::test]
async fn unconfirmed_manual_seed_forwards_discovery_to_an_existing_provider() {
    let (mut provider, mut seed, code) = Participant::manually_joined(false).await;
    let mut consumer = Participant::session(&[provider.listen_multiaddr()], &code).await;
    connect_through(&mut provider, &mut seed, &mut consumer).await;
}

#[tokio::test]
async fn provider_announcement_contains_dialable_addresses() {
    let code = SessionCode::new(RENDEZVOUS_CODE).unwrap();
    let mut holder = Holder::new().await;
    let mut provider = holder.participant(Some(&code)).await;
    let record = holder.published(&mut provider).await;
    assert_eq!(record.key.as_ref(), ProviderKey::derive(&code).as_bytes());
    assert_eq!(record.addresses.len(), 1);
    assert_eq!(record.addresses[0].to_string(), provider.listen_multiaddr());
}

#[tokio::test]
async fn same_code_connects_via_provider_lookup_after_routing_eviction() {
    let code = SessionCode::new(RENDEZVOUS_CODE).unwrap();
    let mut holder = Holder::new().await;
    let mut provider = holder.participant(Some(&code)).await;
    let record = holder.published(&mut provider).await;
    holder.settle(&mut provider).await;
    holder.evict(&record);
    holder.take_lookup_keys();
    let responses_before = holder.provider_responses;
    let mut consumer = holder.participant(Some(&code)).await;
    holder.connect(&mut provider, &mut consumer).await;
    assert!(
        holder.provider_responses > responses_before,
        "no provider response was sent"
    );
    assert!(
        !holder.contains(record.provider),
        "holder relearned the provider's routing address"
    );
    let keys = holder.take_lookup_keys();
    assert!(!keys.is_empty());
    assert!(
        keys.iter()
            .all(|key| key.as_ref() == ProviderKey::derive(&code).as_bytes())
    );
}

#[tokio::test]
async fn kademlia_only_bootstrap_discovers_when_adapters_win_stream_ordering() {
    Box::pin(kademlia_only_bootstrap_discovers(Ordering::Less)).await;
}

#[tokio::test]
async fn kademlia_only_bootstrap_discovers_when_adapters_lose_stream_ordering() {
    Box::pin(kademlia_only_bootstrap_discovers(Ordering::Greater)).await;
}

async fn kademlia_only_bootstrap_discovers(ordering: Ordering) {
    let code = SessionCode::new(RENDEZVOUS_CODE).unwrap();
    let (mut holder, mut provider, mut consumer) =
        Holder::ordered_kademlia_participants(&code, ordering).await;
    let record = holder.published(&mut provider).await;
    holder.settle(&mut provider).await;
    assert_eq!(
        holder.closed_connections, 0,
        "bootstrap transport was closed"
    );
    holder.evict(&record);
    let responses_before = holder.provider_responses;
    holder.connect(&mut provider, &mut consumer).await;
    assert!(holder.provider_responses > responses_before);
    assert!(!holder.contains(record.provider));
    assert_eq!(
        holder.closed_connections, 0,
        "bootstrap transport was closed"
    );
}

#[tokio::test]
async fn different_codes_do_not_connect_through_the_record_holder() {
    let code = SessionCode::new(RENDEZVOUS_CODE).unwrap();
    let other = SessionCode::new(OTHER_RENDEZVOUS_CODE).unwrap();
    let mut holder = Holder::new().await;
    let mut provider = holder.participant(Some(&code)).await;
    let record = holder.published(&mut provider).await;
    holder.settle(&mut provider).await;
    holder.evict(&record);
    holder.take_lookup_keys();
    let lookups_before = holder.lookups;
    let responses_before = holder.provider_responses;
    let mut consumer = holder.participant(Some(&other)).await;
    holder.remain_separate(&mut provider, &mut consumer).await;
    assert!(
        holder.lookups > lookups_before,
        "negative control never looked up providers"
    );
    assert_eq!(holder.provider_responses, responses_before);
    assert!(
        holder
            .announcements
            .iter()
            .any(|record| record.key.as_ref() == ProviderKey::derive(&other).as_bytes())
    );
    let keys = holder.take_lookup_keys();
    assert!(!keys.is_empty());
    assert!(
        keys.iter()
            .all(|key| key.as_ref() == ProviderKey::derive(&other).as_bytes())
    );
}

#[tokio::test]
async fn no_join_does_not_connect_through_the_record_holder() {
    let code = SessionCode::new(RENDEZVOUS_CODE).unwrap();
    let mut holder = Holder::new().await;
    let mut provider = holder.participant(Some(&code)).await;
    let record = holder.published(&mut provider).await;
    holder.settle(&mut provider).await;
    holder.evict(&record);
    holder.take_lookup_keys();
    let lookups_before = holder.lookups;
    let mut consumer = holder.participant(None).await;
    holder.remain_separate(&mut provider, &mut consumer).await;
    assert_eq!(holder.lookups, lookups_before);
    assert_eq!(holder.announcements.len(), 1);
    assert!(holder.take_lookup_keys().is_empty());
}

#[tokio::test]
async fn join_requires_explicit_reachability_confirmation_even_on_a_wildcard_listener() {
    let code = SessionCode::new(RENDEZVOUS_CODE).unwrap();
    let mut link = TestLink::new(OURS, WILDCARD_LISTEN).await.unwrap();
    assert!(matches!(
        link.join_session(&code, None),
        Err(LinkError::NoExternalAddress)
    ));
    for address in INVALID_EXTERNAL_ADDRESSES {
        assert!(matches!(
            link.confirm_external_address(address.parse().unwrap()),
            Err(LinkError::InvalidExternalAddress)
        ));
    }
    assert!(matches!(
        link.join_session(&code, None),
        Err(LinkError::NoExternalAddress)
    ));
}

#[tokio::test]
async fn manual_join_with_session_code_dials_the_supplied_address() {
    let mut host = TestLink::new(OURS, LOCAL_LISTEN).await.unwrap();
    let address = host.listen_addr();
    let mut joiner = TestLink::new(OURS, LOCAL_LISTEN).await.unwrap();
    let command = JoinCommand::parse(&format!("join local-only {address}")).unwrap();

    joiner
        .join_session(command.session_code(), command.address())
        .unwrap();
    tokio::time::timeout(LINK_TIMEOUT, async {
        let mut host_up = false;
        let mut joiner_up = false;
        while !host_up || !joiner_up {
            tokio::select! {
                event = host.next_event() => {
                    assert_eq!(event, LinkEvent::PeerUp(joiner.local_peer_id()));
                    host_up = true;
                }
                event = joiner.next_event() => {
                    assert_eq!(event, LinkEvent::PeerUp(host.local_peer_id()));
                    joiner_up = true;
                }
            }
        }
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn three_swarms_discover_each_other_through_hashed_provider_records() {
    capture_logs();
    let traces = TraceCapture::install();
    let span = tracing::info_span!(
        "capture_fixture",
        created = "span-created",
        later = tracing::field::Empty
    );
    span.record("later", "span-updated");
    tracing::info!(emitted = "event-emitted");
    let text = traces.text();
    for witness in ["span-created", "span-updated", "event-emitted"] {
        assert!(text.contains(witness), "missing {witness}: {text}");
    }
    let code = SessionCode::new(RENDEZVOUS_CODE).unwrap();
    let mut holder = Holder::new().await;
    let mut alice = holder.participant(Some(&code)).await;
    let record = holder.published(&mut alice).await;
    holder.settle(&mut alice).await;
    holder.evict(&record);
    let responses_before = holder.provider_responses;
    let mut bob = holder.participant(Some(&code)).await;
    holder.connect(&mut alice, &mut bob).await;
    assert!(holder.provider_responses > responses_before);
    assert_eq!(record.key.as_ref(), ProviderKey::derive(&code).as_bytes());
    assert_eq!(record.addresses[0].to_string(), alice.listen_multiaddr());
    for info in &holder.identified {
        assert!(!format!("{info:?}").contains(code.as_str()));
    }
    let trace_text = traces.text();
    assert!(
        trace_text.contains("libp2p_kad"),
        "dependency tracing was not captured: {trace_text}"
    );
    assert!(
        !trace_text.contains(code.as_str()),
        "session code appeared in tracing"
    );
    let logs = logs();
    assert!(
        !logs.contains(code.as_str()),
        "session code appeared in logs: {logs}"
    );
}

#[tokio::test]
#[should_panic(expected = "Elapsed")]
async fn pair_driver_times_out_when_peers_cannot_discover_each_other() {
    let mut left = TestLink::new(OURS, LOCAL_LISTEN).await.unwrap();
    let mut right = TestLink::new(OURS, LOCAL_LISTEN).await.unwrap();
    crate::support::rendezvous::connected(&mut left, &mut right).await;
}
