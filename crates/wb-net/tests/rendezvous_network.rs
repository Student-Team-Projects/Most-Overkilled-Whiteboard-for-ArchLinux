//! Kademlia rendezvous and manual-join behavior across real localhost swarms.
#![allow(clippy::unwrap_used)]

use crate::support::config::{LINK_TIMEOUT, LOCAL_LISTEN, OURS};
use std::sync::{Mutex, Once};
use wb_net::rendezvous::SessionCode;
use wb_net::{Libp2pLink, LinkEvent, join::JoinCommand};

type TestLink = Libp2pLink<Vec<u8>, Vec<u8>>;

static LOGGER: CaptureLogger = CaptureLogger;
static LOGGER_INIT: Once = Once::new();
static LOGS: Mutex<Vec<String>> = Mutex::new(Vec::new());

struct CaptureLogger;

impl log::Log for CaptureLogger {
    fn enabled(&self, _: &log::Metadata<'_>) -> bool {
        true
    }
    fn log(&self, record: &log::Record<'_>) {
        if let Ok(mut logs) = LOGS.lock() {
            logs.push(record.args().to_string());
        }
    }
    fn flush(&self) {}
}

fn capture_logs() {
    LOGGER_INIT.call_once(|| {
        assert!(
            log::set_logger(&LOGGER).is_ok(),
            "test logger could not be installed"
        );
        log::set_max_level(log::LevelFilter::Trace);
    });
    if let Ok(mut logs) = LOGS.lock() {
        logs.clear();
    }
}

#[tokio::test]
async fn manual_join_with_session_code_dials_the_supplied_address() {
    let mut host = TestLink::new(OURS, LOCAL_LISTEN).await.unwrap();
    let address = host.listen_addr();
    let mut joiner = TestLink::new(OURS, LOCAL_LISTEN).await.unwrap();
    let command =
        JoinCommand::parse(&format!("join local-only 127.0.0.1:{}", address.port())).unwrap();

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
    let code = SessionCode::new("test-secret-session-71").unwrap();
    let mut bootstrap = TestLink::new(OURS, LOCAL_LISTEN).await.unwrap();
    let bootstrap_address = bootstrap.listen_multiaddr();
    let mut alice =
        TestLink::new_with_bootstrap(OURS, LOCAL_LISTEN, std::slice::from_ref(&bootstrap_address))
            .await
            .unwrap();
    let mut bob =
        TestLink::new_with_bootstrap(OURS, LOCAL_LISTEN, std::slice::from_ref(&bootstrap_address))
            .await
            .unwrap();
    alice.join_session(&code, None).unwrap();
    bob.join_session(&code, None).unwrap();

    tokio::time::timeout(LINK_TIMEOUT, async {
        let (mut alice_saw_bob, mut bob_saw_alice) = (false, false);
        while !alice_saw_bob || !bob_saw_alice {
            tokio::select! {
                event = alice.next_event() => {
                    alice_saw_bob |= event == LinkEvent::PeerUp(bob.local_peer_id());
                }
                event = bob.next_event() => {
                    bob_saw_alice |= event == LinkEvent::PeerUp(alice.local_peer_id());
                }
                event = bootstrap.next_event() => { let _ = event; }
            }
        }
    })
    .await
    .unwrap();

    let logs = LOGS.lock().unwrap().join("\n");
    assert!(
        !logs.contains(code.as_str()),
        "session code appeared in logs: {logs}"
    );
}
