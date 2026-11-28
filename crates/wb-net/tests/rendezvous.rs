use wb_net::join::{JoinAddress, JoinCommand, JoinError};
use wb_net::rendezvous::{ProviderKey, SessionCode};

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
    let command = JoinCommand::parse("join board-7 192.0.2.4:4567").expect("valid IPv4");
    assert_eq!(multiaddr(&command), Some("/ip4/192.0.2.4/udp/4567/quic-v1"));
}

#[test]
fn join_normalizes_bracketed_ipv6_socket_addresses_to_quic() {
    let command = JoinCommand::parse("join board-7 [2001:db8::1]:4567").expect("valid IPv6");
    assert_eq!(
        multiaddr(&command),
        Some("/ip6/2001:db8::1/udp/4567/quic-v1")
    );
}

#[test]
fn join_preserves_a_quic_multiaddr() {
    let address = "/ip4/192.0.2.4/udp/4567/quic-v1";
    let command =
        JoinCommand::parse(&format!("join board-7 {address}")).expect("valid QUIC multiaddr");
    assert_eq!(multiaddr(&command), Some(address));
}

#[test]
fn join_rejects_non_quic_multiaddrs_and_bad_ports() {
    assert_eq!(
        JoinCommand::parse("join board-7 /ip4/192.0.2.4/tcp/4567"),
        Err(JoinError::InvalidAddress)
    );
    assert_eq!(
        JoinCommand::parse("join board-7 192.0.2.4:0"),
        Err(JoinError::InvalidAddress)
    );
    assert_eq!(
        JoinCommand::parse("join board-7 192.0.2.4:65536"),
        Err(JoinError::InvalidAddress)
    );
}

fn multiaddr(command: &JoinCommand) -> Option<&str> {
    match command.address()? {
        JoinAddress::Multiaddr(address) => Some(address.as_str()),
    }
}
