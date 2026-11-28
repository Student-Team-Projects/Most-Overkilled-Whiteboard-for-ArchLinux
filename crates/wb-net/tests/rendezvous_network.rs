//! Kademlia rendezvous and manual-join behavior across real localhost swarms.
// Setup and timeout failures must fail the test immediately.
#![allow(clippy::unwrap_used)]

use crate::support::config::{
    INVALID_EXTERNAL_ADDRESSES, LINK_TIMEOUT, LOCAL_LISTEN, OTHER_RENDEZVOUS_CODE, OURS,
    RENDEZVOUS_CODE, WILDCARD_LISTEN,
};
use crate::support::link::TestLink;
use crate::support::log_capture::{TraceCapture, capture_logs, logs};
use crate::support::rendezvous::{Holder, participant};
use wb_net::rendezvous::ProviderKey;
use wb_net::rendezvous::SessionCode;
use wb_net::{LinkError, LinkEvent, join::JoinCommand};

#[tokio::test]
async fn provider_announcement_contains_dialable_addresses() {
    let code = SessionCode::new(RENDEZVOUS_CODE).unwrap();
    let mut holder = Holder::new().await;
    let mut provider = participant(&holder, Some(&code)).await;
    let record = holder.published(&mut provider).await;
    assert_eq!(record.key.as_ref(), ProviderKey::derive(&code).as_bytes());
    assert_eq!(record.addresses.len(), 1);
    assert_eq!(record.addresses[0].to_string(), provider.listen_multiaddr());
}

#[tokio::test]
async fn same_code_connects_via_provider_lookup_after_routing_eviction() {
    let code = SessionCode::new(RENDEZVOUS_CODE).unwrap();
    let mut holder = Holder::new().await;
    let mut provider = participant(&holder, Some(&code)).await;
    let record = holder.published(&mut provider).await;
    holder.settle(&mut provider).await;
    holder.evict(&record);
    holder.take_lookup_keys();
    let responses_before = holder.provider_responses;
    let mut consumer = participant(&holder, Some(&code)).await;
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
async fn different_codes_do_not_connect_through_the_record_holder() {
    let code = SessionCode::new(RENDEZVOUS_CODE).unwrap();
    let other = SessionCode::new(OTHER_RENDEZVOUS_CODE).unwrap();
    let mut holder = Holder::new().await;
    let mut provider = participant(&holder, Some(&code)).await;
    let record = holder.published(&mut provider).await;
    holder.settle(&mut provider).await;
    holder.evict(&record);
    holder.take_lookup_keys();
    let lookups_before = holder.lookups;
    let responses_before = holder.provider_responses;
    let mut consumer = participant(&holder, Some(&other)).await;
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
    let mut provider = participant(&holder, Some(&code)).await;
    let record = holder.published(&mut provider).await;
    holder.settle(&mut provider).await;
    holder.evict(&record);
    holder.take_lookup_keys();
    let lookups_before = holder.lookups;
    let mut consumer = participant(&holder, None).await;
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
    let code = SessionCode::new(RENDEZVOUS_CODE).unwrap();
    let mut holder = Holder::new().await;
    let mut alice = participant(&holder, Some(&code)).await;
    let record = holder.published(&mut alice).await;
    holder.settle(&mut alice).await;
    holder.evict(&record);
    let responses_before = holder.provider_responses;
    let mut bob = participant(&holder, Some(&code)).await;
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
