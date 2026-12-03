use wb_core::BoardId;
use wb_net::LinkEvent;
use wb_net::join::{JoinCommand, JoinError};
use wb_net::rendezvous::{ProviderKey, SessionCode};

use crate::support::{
    config::{
        JOIN_BAD_PEER_SUFFIXES, JOIN_DNS_ENDPOINTS, JOIN_IPV4_QUIC, JOIN_IPV4_SOCKET,
        JOIN_IPV6_QUIC, JOIN_IPV6_SOCKET, JOIN_OVERFLOW_PORT, JOIN_PEER_ID, JOIN_TCP,
        JOIN_ZERO_PORT, LINK_TIMEOUT, LOCAL_LISTEN, OURS,
    },
    link::TestLink,
    rendezvous::multiaddr,
};

#[tokio::test]
async fn manual_join_without_peer_suffix_connects_both_endpoint_forms() {
    for socket_endpoint in [true, false] {
        let mut host = TestLink::new(OURS, LOCAL_LISTEN).await.unwrap();
        let address = if socket_endpoint {
            host.listen_addr().to_string()
        } else {
            host.listen_multiaddr()
        };
        let mut joiner = TestLink::new(OURS, LOCAL_LISTEN).await.unwrap();
        let command = JoinCommand::parse(&format!("join local-only {address}")).unwrap();
        joiner
            .join_session(command.session_code(), command.address())
            .unwrap();

        tokio::time::timeout(LINK_TIMEOUT, async {
            let (mut host_up, mut joiner_up) = (false, false);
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
        .expect("manual endpoint must establish a whiteboard link");
    }
}

#[test]
fn provider_key_matches_named_sha256_vectors() {
    // Independently verified with: printf 'wb-rendezvous-v1abc' | sha256sum
    let abc = SessionCode::new("abc").expect("test code is valid");
    assert_eq!(
        ProviderKey::derive(&abc).as_bytes(),
        &[
            0xd7, 0x07, 0x66, 0x35, 0xb7, 0xf3, 0x18, 0xed, 0xdd, 0xff, 0x38, 0xaf, 0x0a, 0x5c,
            0x86, 0x59, 0x0b, 0xbe, 0xf8, 0xb3, 0x25, 0x05, 0x71, 0x4c, 0xe3, 0xf2, 0x80, 0x5b,
            0x57, 0x6c, 0x8b, 0xcc,
        ]
    );
}

#[test]
fn provider_key_matches_a_second_named_sha256_vector() {
    // Independently verified with: printf 'wb-rendezvous-v1room-42' | sha256sum
    let code = SessionCode::new("room-42").expect("test code is valid");
    assert_eq!(
        ProviderKey::derive(&code).as_bytes(),
        &[
            0x78, 0xcb, 0x11, 0x5f, 0xcf, 0xb2, 0xc5, 0xc2, 0x20, 0x86, 0xfe, 0x9c, 0x9d, 0x66,
            0xc9, 0x22, 0x5a, 0xab, 0x83, 0x26, 0x80, 0x65, 0x09, 0xc0, 0x7f, 0x97, 0x3b, 0xa5,
            0x3b, 0x1e, 0x9d, 0xda,
        ]
    );
}

#[test]
fn board_id_is_the_first_eight_bytes_of_the_provider_key() {
    // The first eight bytes of the `abc` vector above.
    let abc = SessionCode::new("abc").expect("test code is valid");
    assert_eq!(
        abc.board_id(),
        BoardId([0xd7, 0x07, 0x66, 0x35, 0xb7, 0xf3, 0x18, 0xed])
    );
    let other = SessionCode::new("room-42").expect("test code is valid");
    assert_ne!(abc.board_id(), other.board_id());
}

#[test]
fn session_code_formatting_is_redacted() {
    let code = SessionCode::new("secret-session-9382").expect("test code is valid");
    let formatted = format!("{code:?} {code}");
    assert!(!formatted.contains("secret-session-9382"));
    assert!(formatted.contains("REDACTED"));
}

#[test]
fn join_requires_a_session_code() {
    assert_eq!(JoinCommand::parse("join"), Err(JoinError::MissingCode));
    assert_eq!(JoinCommand::parse(""), Err(JoinError::MissingCode));
}

#[test]
fn join_accepts_only_a_session_code() {
    let command = JoinCommand::parse("join board-7").expect("join command parses");
    assert_eq!(command.session_code().as_str(), "board-7");
    assert_eq!(command.address(), None);
}

#[test]
fn join_normalizes_ipv4_socket_addresses_to_quic() {
    let command =
        JoinCommand::parse(&format!("join board-7 {JOIN_IPV4_SOCKET}")).expect("valid IPv4");
    assert_eq!(multiaddr(&command), Some(JOIN_IPV4_QUIC));
}

#[test]
fn join_normalizes_bracketed_ipv6_socket_addresses_to_quic() {
    let command =
        JoinCommand::parse(&format!("join board-7 {JOIN_IPV6_SOCKET}")).expect("valid IPv6");
    assert_eq!(multiaddr(&command), Some(JOIN_IPV6_QUIC));
}

#[test]
fn join_preserves_a_quic_multiaddr() {
    let address = JOIN_IPV4_QUIC;
    let command =
        JoinCommand::parse(&format!("join board-7 {address}")).expect("valid QUIC multiaddr");
    assert_eq!(multiaddr(&command), Some(address));
}

#[test]
fn join_rejects_non_quic_multiaddrs_and_bad_ports() {
    for address in [JOIN_TCP, JOIN_ZERO_PORT, JOIN_OVERFLOW_PORT] {
        assert_eq!(
            JoinCommand::parse(&format!("join board-7 {address}")),
            Err(JoinError::InvalidAddress)
        );
    }
}

#[test]
fn join_rejects_malformed_peer_suffixes_before_network_effects() {
    for suffix in JOIN_BAD_PEER_SUFFIXES {
        assert_eq!(
            JoinCommand::parse(&format!("join board-7 {JOIN_IPV4_QUIC}{suffix}")),
            Err(JoinError::InvalidAddress),
            "accepted invalid peer suffix {suffix:?}"
        );
    }
}

#[test]
fn join_rejects_dns_endpoints_unsupported_by_the_transport() {
    for address in JOIN_DNS_ENDPOINTS {
        assert_eq!(
            JoinCommand::parse(&format!("join board-7 {address}")),
            Err(JoinError::InvalidAddress),
            "accepted unsupported DNS endpoint {address}"
        );
    }
}

#[test]
fn join_preserves_a_valid_peer_qualified_quic_multiaddr() {
    let address = format!("{JOIN_IPV4_QUIC}/p2p/{JOIN_PEER_ID}");
    let command =
        JoinCommand::parse(&format!("join board-7 {address}")).expect("valid peer qualifier");
    assert_eq!(multiaddr(&command), Some(address.as_str()));
}
