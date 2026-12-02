//! LAN discovery without sockets: what a peer announces and whom it dials on hearing an
//! announcement.

use std::net::SocketAddr;

use wb_app::lan_discovery::LanDiscovery;
use wb_core::PeerId;

use crate::support::config::{
    ALICE, ALICE_PORT, BOB, BOB_HOST, BOB_PORT, DISCOVERY_SOURCE_PORT, NET_BOARD, OTHER_BOARD,
};

fn from_bob() -> SocketAddr {
    SocketAddr::new(BOB_HOST, DISCOVERY_SOURCE_PORT)
}

fn never_connected(_: PeerId) -> bool {
    false
}

/// Alice, who dials Bob on hearing him: the control each "ignored" case is compared with.
fn alice_dials_bob(alice: &LanDiscovery) -> bool {
    let bob = LanDiscovery::new(NET_BOARD, BOB, BOB_PORT);
    alice
        .on_datagram(from_bob(), &bob.announcement(), never_connected)
        .is_some()
}

#[test]
fn the_lower_peer_dials_the_announcer_at_its_quic_port_on_the_sender_host() {
    let alice = LanDiscovery::new(NET_BOARD, ALICE, ALICE_PORT);
    let bob = LanDiscovery::new(NET_BOARD, BOB, BOB_PORT);
    assert_eq!(
        alice.on_datagram(from_bob(), &bob.announcement(), never_connected),
        Some(SocketAddr::new(BOB_HOST, BOB_PORT))
    );
}

#[test]
fn the_higher_peer_waits_to_be_dialed() {
    let alice = LanDiscovery::new(NET_BOARD, ALICE, ALICE_PORT);
    let bob = LanDiscovery::new(NET_BOARD, BOB, BOB_PORT);
    let from_alice = SocketAddr::new(BOB_HOST, DISCOVERY_SOURCE_PORT);
    assert_eq!(
        bob.on_datagram(from_alice, &alice.announcement(), never_connected),
        None
    );
    assert!(alice_dials_bob(&alice));
}

#[test]
fn another_board_is_ignored() {
    let alice = LanDiscovery::new(NET_BOARD, ALICE, ALICE_PORT);
    let bob_elsewhere = LanDiscovery::new(OTHER_BOARD, BOB, BOB_PORT);
    assert_eq!(
        alice.on_datagram(from_bob(), &bob_elsewhere.announcement(), never_connected),
        None
    );
    assert!(alice_dials_bob(&alice));
}

#[test]
fn a_connected_peer_is_not_dialed_again() {
    let alice = LanDiscovery::new(NET_BOARD, ALICE, ALICE_PORT);
    let bob = LanDiscovery::new(NET_BOARD, BOB, BOB_PORT);
    assert_eq!(
        alice.on_datagram(from_bob(), &bob.announcement(), |peer| peer == BOB),
        None
    );
    assert!(alice_dials_bob(&alice));
}

#[test]
fn its_own_announcement_and_garbage_are_ignored() {
    let alice = LanDiscovery::new(NET_BOARD, ALICE, ALICE_PORT);
    assert_eq!(
        alice.on_datagram(from_bob(), &alice.announcement(), never_connected),
        None
    );
    assert_eq!(
        alice.on_datagram(from_bob(), b"WBRD garbage", never_connected),
        None
    );
    assert!(alice_dials_bob(&alice));
}

#[test]
fn an_announcement_carries_no_session_code() {
    let code = crate::support::config::SYNC_CODE;
    let board = wb_app::board_sync::BoardSync::board_id_for(
        &wb_net::rendezvous::SessionCode::new(code).unwrap(),
    );
    let bytes = LanDiscovery::new(board, ALICE, ALICE_PORT).announcement();
    assert!(!bytes.is_empty());
    assert!(
        !bytes
            .windows(code.len())
            .any(|window| window == code.as_bytes())
    );
}
