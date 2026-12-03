//! Outbound session discovery scoping, Link guarantee 5 (ADR 0036 / D-053).
use crate::support::{
    config::{LOCAL_LISTEN, OTHER_RENDEZVOUS_CODE, OURS, RENDEZVOUS_CODE},
    rendezvous::{Holder, Participant},
};
use wb_net::rendezvous::SessionCode;

// Link guarantee 5: both peers advertise the board protocol and share a live DHT,
// but neither code gives either peer permission to open a session to the other.
#[tokio::test]
async fn different_codes_sharing_a_board_capable_bootstrap_emit_no_peer_up() {
    let code = SessionCode::new(RENDEZVOUS_CODE).unwrap();
    let other = SessionCode::new(OTHER_RENDEZVOUS_CODE).unwrap();
    let mut holder = Holder::new().await;
    let mut provider = holder.participant(Some(&code)).await;
    holder.published(&mut provider).await;
    let lookups_before = holder.lookups;
    // Include the other-code provider as a routing bootstrap too, so both production
    // adapters necessarily exchange Identify regardless of randomly generated peer IDs.
    let mut consumer = Participant::session(
        &[holder.address.clone(), provider.listen_multiaddr()],
        &other,
    )
    .await;
    let _ = tokio::time::timeout(crate::support::config::RENDEZVOUS_QUIET, async {
        loop {
            tokio::select! {
                () = holder.step() => {}
                event = provider.next_event() => panic!("unqualified session: {event:?}"),
                event = consumer.next_event() => panic!("unqualified session: {event:?}"),
            }
        }
    })
    .await;
    assert!(
        holder.lookups > lookups_before,
        "consumer never reached the DHT"
    );
    assert_eq!(holder.announcements.len(), 2);
}

#[tokio::test]
async fn same_code_provider_already_connected_as_bootstrap_establishes_a_session() {
    let code = SessionCode::new(RENDEZVOUS_CODE).unwrap();
    let mut provider = Participant::session(&[], &code).await;
    let mut consumer = crate::support::link::TestLink::new_with_bootstrap(
        OURS,
        LOCAL_LISTEN,
        &[provider.listen_multiaddr()],
    )
    .await
    .unwrap();
    // First establish the DHT transport without joining any session.
    let _ = tokio::time::timeout(crate::support::config::RENDEZVOUS_QUIET, async {
        tokio::select! {
            event = provider.next_event() => panic!("bootstrap opened a session: {event:?}"),
            event = consumer.next_event() => panic!("routing opened a session: {event:?}"),
        }
    })
    .await;
    consumer
        .confirm_external_address(consumer.listen_addr())
        .unwrap();
    consumer.join_session(&code, None).unwrap();
    crate::support::rendezvous::connected(&mut provider, &mut consumer).await;
}

#[tokio::test]
async fn manual_join_accepts_inbound_from_a_different_code() {
    let code = SessionCode::new(RENDEZVOUS_CODE).unwrap();
    let other = SessionCode::new(OTHER_RENDEZVOUS_CODE).unwrap();
    let mut host = Participant::session(&[], &code).await;
    let mut joiner = Participant::session(&[], &other).await;
    let address = wb_net::join::JoinAddress::parse(&host.listen_multiaddr()).unwrap();
    joiner.join_session(&other, Some(&address)).unwrap();
    crate::support::rendezvous::connected(&mut host, &mut joiner).await;
}
