//! Private retry policy and provider/transport event integration.
use std::{net::UdpSocket, num::NonZeroUsize, time::Duration};

use futures::StreamExt;
use libp2p::{
    PeerId, identity, kad,
    swarm::{NetworkBehaviour, SwarmEvent},
};

use super::{BehaviourEvent, FromProviderKey, Libp2pLink, retry::Retry};
use wb_core::Time;

const BOARD: wb_core::BoardId = wb_core::BoardId([1; 8]);
const LISTEN: &str = "127.0.0.1:0";
const PROVIDER_KEY: &[u8] = b"retry-provider";
const NETWORK_TIMEOUT: Duration = Duration::from_secs(10);
const BACKGROUND_DIAL_WINDOW: Duration = Duration::from_millis(100);
const FIRST_PROGRESS: NonZeroUsize = NonZeroUsize::MIN;
const SECOND: Time = Time(3_000);
const BEFORE_SECOND: Time = Time(2_999);

const DOWN: Time = Time(0);
const FIRST: Time = Time(1_000);
const BEFORE_FIRST: Time = Time(999);
const RETRIES: [u64; 7] = [1_000, 3_000, 7_000, 15_000, 31_000, 61_000, 91_000];
const BEFORE_EXPIRY: Time = Time(119_999);
const EXPIRY: Time = Time(120_000);
const LATER_DOWN: Time = Time(4_000);
const BEFORE_RESET: Time = Time(4_999);
const RESET_FIRST: Time = Time(5_000);
const MANUAL_RETRY_DUE: Time = Time(1_000);

#[test]
fn reconnect_starts_at_one_second_and_backoff_caps_at_thirty_seconds() {
    let mut retry = Retry::new();
    retry.down(DOWN);
    assert!(!retry.due(BEFORE_FIRST));
    for due in RETRIES {
        assert!(!retry.due(Time(due - 1)), "retry too early before {due}");
        assert!(retry.due(Time(due)), "retry missing at {due}");
    }
}

#[test]
fn repeated_failure_does_not_restart_backoff_or_expiry() {
    let mut retry = Retry::new();
    retry.down(DOWN);
    retry.down(BEFORE_FIRST);
    assert!(retry.due(FIRST));
    retry.down(BEFORE_EXPIRY);
    assert!(!retry.expired(BEFORE_EXPIRY));
    assert!(retry.expired(EXPIRY));
}

#[test]
fn peer_is_forgotten_after_two_minutes_without_contact() {
    let mut retry = Retry::new();
    retry.down(DOWN);
    assert!(!retry.expired(BEFORE_EXPIRY));
    assert!(retry.expired(EXPIRY));
}

#[test]
fn reconnect_resets_backoff_and_live_peer_never_expires() {
    let mut retry = Retry::new();
    retry.down(DOWN);
    assert!(retry.due(FIRST));
    retry.up();
    assert!(!retry.expired(EXPIRY));
    assert!(!retry.due(EXPIRY));
    retry.down(LATER_DOWN);
    assert!(!retry.due(BEFORE_RESET));
    assert!(retry.due(RESET_FIRST));
    assert!(!retry.expired(DOWN));
}

// R2 private-item exception: verifies the adapter submits the public provider-key bytes unchanged.
#[test]
fn kademlia_record_key_is_the_rendezvous_provider_hash() {
    let code = crate::rendezvous::SessionCode::new("abc").unwrap();
    let provider = crate::rendezvous::ProviderKey::derive(&code);
    let record_key = kad::RecordKey::from_provider_key(&provider);
    assert_eq!(record_key.as_ref(), provider.as_bytes());
}

// R2 exception: provider events and injected retry time are private to the adapter.
#[tokio::test]
async fn discovered_provider_is_dialed_when_retry_is_due_after_first_dial_failure() {
    let mut link = Libp2pLink::<Vec<u8>, Vec<u8>>::new(BOARD, LISTEN.parse().unwrap())
        .await
        .unwrap();
    let provider = identity::Keypair::generate_ed25519().public().to_peer_id();
    // Bind without answering QUIC so failure is real and the port cannot be reused.
    let blackhole = UdpSocket::bind(LISTEN).unwrap();
    let address =
        <libp2p::Multiaddr as super::FromSocket>::from_socket(blackhole.local_addr().unwrap());
    link.swarm
        .behaviour_mut()
        .kad
        .add_address(&provider, address);
    found_provider(&mut link, provider);
    assert_eq!(pending_dials(&link), 1);
    // Query addresses can disappear before retry; routing must not be its only source.
    link.swarm.behaviour_mut().kad.remove_peer(&provider);
    tokio::time::timeout(NETWORK_TIMEOUT, async {
        loop {
            let event = link.swarm.select_next_some().await;
            let failed = matches!(&event, SwarmEvent::OutgoingConnectionError {
                peer_id: Some(id), error: libp2p::swarm::DialError::Transport(_), ..
            } if id == &provider);
            link.swarm_event(event);
            if failed {
                break;
            }
        }
    })
    .await
    .expect("initial QUIC dial must fail");
    assert_eq!(pending_dials(&link), 0);
    link.tick(BEFORE_FIRST);
    found_provider(&mut link, provider);
    assert_eq!(
        pending_dials(&link),
        0,
        "rediscovery must not bypass backoff"
    );
    link.tick(FIRST);
    assert_eq!(
        pending_dials(&link),
        1,
        "due retry must start a real dial with retained addresses"
    );
    found_provider(&mut link, provider);
    assert_eq!(
        pending_dials(&link),
        1,
        "rediscovery must not duplicate a pending dial"
    );
    link.tick(BEFORE_SECOND);
    found_provider(&mut link, provider);
    let retry = &mut link.peers.get_mut(&provider).unwrap().retry;
    assert!(!retry.due(BEFORE_SECOND));
    assert!(
        retry.due(SECOND),
        "rediscovery must preserve the next backoff deadline"
    );
    let local = *link.swarm.local_peer_id();
    found_provider(&mut link, local);
    assert!(!link.peers.contains_key(&local));
}

fn pending_dials(link: &Libp2pLink<Vec<u8>, Vec<u8>>) -> u32 {
    link.swarm
        .network_info()
        .connection_counters()
        .num_pending_outgoing()
}

// R2 exception: provider discovery and synchronous dial failure are private swarm events.
#[tokio::test]
async fn provider_retry_uses_addresses_learned_after_initial_no_addresses_failure() {
    let mut link = Libp2pLink::<Vec<u8>, Vec<u8>>::new(BOARD, LISTEN.parse().unwrap())
        .await
        .unwrap();
    let provider = identity::Keypair::generate_ed25519().public().to_peer_id();
    found_provider(&mut link, provider);
    assert_eq!(pending_dials(&link), 0, "first dial has no addresses");
    let blackhole = UdpSocket::bind(LISTEN).unwrap();
    let address =
        <libp2p::Multiaddr as super::FromSocket>::from_socket(blackhole.local_addr().unwrap());
    link.swarm
        .behaviour_mut()
        .kad
        .add_address(&provider, address);
    link.tick(BEFORE_FIRST);
    link.swarm.behaviour_mut().kad.get_closest_peers(provider);
    let _ = tokio::time::timeout(BACKGROUND_DIAL_WINDOW, async {
        loop {
            let event = link.swarm.select_next_some().await;
            link.swarm_event(event);
            if pending_dials(&link) > 0 {
                break;
            }
        }
    })
    .await;
    assert_eq!(
        pending_dials(&link),
        0,
        "Kademlia must respect backoff after synchronous NoAddresses"
    );
    link.tick(FIRST);
    assert_eq!(
        pending_dials(&link),
        1,
        "due retry must consult current Kademlia addresses"
    );
}

// R2 exception: manual-join dial registration is private swarm behavior.
#[tokio::test]
async fn peer_qualified_manual_join_is_registered_before_a_failed_first_dial() {
    let mut link = Libp2pLink::<Vec<u8>, Vec<u8>>::new(BOARD, LISTEN.parse().unwrap())
        .await
        .unwrap();
    let peer = identity::Keypair::generate_ed25519().public().to_peer_id();
    let blackhole = UdpSocket::bind(LISTEN).unwrap();
    let route =
        <libp2p::Multiaddr as super::FromSocket>::from_socket(blackhole.local_addr().unwrap());
    let endpoint = route.clone().with(libp2p::multiaddr::Protocol::P2p(peer));
    let join_address = crate::join::JoinAddress::parse(&endpoint.to_string()).unwrap();
    let code = crate::rendezvous::SessionCode::new("manual-retry").unwrap();

    link.join_session(&code, Some(&join_address)).unwrap();
    assert!(link.peers.get(&peer).unwrap().addresses.contains(&route));
    let connection_id = libp2p::swarm::dial_opts::DialOpts::peer_id(peer)
        .build()
        .connection_id();
    assert!(
        link.swarm
            .behaviour_mut()
            .kad
            .handle_pending_outbound_connection(
                connection_id,
                Some(peer),
                &[],
                libp2p::core::Endpoint::Dialer,
            )
            .unwrap_or_default()
            .contains(&endpoint)
    );

    tokio::time::timeout(NETWORK_TIMEOUT, async {
        loop {
            let event = link.swarm.select_next_some().await;
            let failed = matches!(&event, SwarmEvent::OutgoingConnectionError {
                peer_id: Some(id), ..
            } if id == &peer);
            link.swarm_event(event);
            if failed {
                break;
            }
        }
    })
    .await
    .expect("manual QUIC dial must fail");
    assert_eq!(pending_dials(&link), 0);
    link.tick(MANUAL_RETRY_DUE);
    assert_eq!(
        pending_dials(&link),
        1,
        "due retry must redial the endpoint"
    );
}

// R2 exception: Identify-to-Kademlia address wiring is private swarm behavior.
#[tokio::test]
async fn identify_listen_addresses_are_added_to_kademlia_for_connected_peers() {
    let mut local = Libp2pLink::<Vec<u8>, Vec<u8>>::new(BOARD, LISTEN.parse().unwrap())
        .await
        .unwrap();
    let mut remote = Libp2pLink::<Vec<u8>, Vec<u8>>::new(BOARD, LISTEN.parse().unwrap())
        .await
        .unwrap();
    let peer = *remote.swarm.local_peer_id();
    let advertised = <libp2p::Multiaddr as super::FromSocket>::from_socket(remote.listen_addr());
    local.connect(remote.listen_addr()).unwrap();

    tokio::time::timeout(NETWORK_TIMEOUT, async {
        loop {
            tokio::select! {
                event = local.swarm.select_next_some() => {
                    let identified = matches!(&event,
                        SwarmEvent::Behaviour(BehaviourEvent::Identify(event))
                            if matches!(&**event, libp2p::identify::Event::Received { peer_id, .. } if peer_id == &peer));
                    local.swarm_event(event);
                    if identified {
                        break;
                    }
                }
                event = remote.swarm.select_next_some() => remote.swarm_event(event),
            }
        }
    })
    .await
    .expect("Identify must report the connected peer's listen address");

    let connection_id = libp2p::swarm::dial_opts::DialOpts::peer_id(peer)
        .build()
        .connection_id();
    assert!(
        local
            .swarm
            .behaviour_mut()
            .kad
            .handle_pending_outbound_connection(
                connection_id,
                Some(peer),
                &[],
                libp2p::core::Endpoint::Dialer,
            )
            .unwrap_or_default()
            .contains(&advertised.with(libp2p::multiaddr::Protocol::P2p(peer)))
    );
}

fn found_provider(link: &mut Libp2pLink<Vec<u8>, Vec<u8>>, provider: PeerId) {
    let key = kad::RecordKey::new(&PROVIDER_KEY);
    let id = link.swarm.behaviour_mut().kad.get_providers(key.clone());
    link.swarm_event(SwarmEvent::Behaviour(BehaviourEvent::Kad(Box::new(
        kad::Event::OutboundQueryProgressed {
            id,
            result: kad::QueryResult::GetProviders(Ok(kad::GetProvidersOk::FoundProviders {
                key,
                providers: std::collections::HashSet::from([provider]),
            })),
            stats: kad::QueryStats::empty(),
            step: kad::ProgressStep {
                count: FIRST_PROGRESS,
                last: false,
            },
        },
    ))));
}
