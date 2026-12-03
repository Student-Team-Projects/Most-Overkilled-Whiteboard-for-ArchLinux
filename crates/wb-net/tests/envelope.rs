//! The datagram envelope: round trip, rejects in order, and the size limit.

use proptest::prelude::*;
use wb_net::config::{MAGIC, MAX_DATAGRAM, VERSION};
use wb_net::{Body, EncodeError, Inbox, InboxOperations, Reject};

use crate::support::config::{MAX_RANDOM, OURS, OVERHEAD};
use crate::support::envelope::{TestPacket, TestPacketExt, packet};
use crate::support::inbox::counts;

proptest! {
    #[test]
    fn round_trip(packet in packet()) {
        let bytes = packet.encode();
        prop_assert!(bytes.is_ok(), "{bytes:?}");
        let bytes = bytes.unwrap_or_default();
        prop_assert_eq!(&bytes[..MAGIC.len()], &MAGIC[..]);
        prop_assert_eq!(bytes[MAGIC.len()], VERSION);
        prop_assert_eq!(TestPacket::decode(&bytes), Ok(packet));
    }

    /// Garbage is rejected, never a panic, with or without a valid header in front.
    #[test]
    fn random_bytes_never_panic(bytes in prop::collection::vec(any::<u8>(), 0..=MAX_RANDOM)) {
        let _ = TestPacket::decode(&bytes);
        let headed = [&MAGIC[..], &[VERSION], &bytes].concat();
        let _ = TestPacket::decode(&headed);
    }

    /// Arbitrary datagrams are accepted only when they decode for this board; every rejection
    /// increments exactly the counter for its reported reason.
    #[test]
    fn arbitrary_bytes_through_inbox_are_accepted_only_when_valid_and_counted_by_reason(
        bytes in prop::collection::vec(any::<u8>(), 0..=MAX_RANDOM),
    ) {
        let mut inbox = Inbox::new(OURS);
        let headed = [&MAGIC[..], &[VERSION], &bytes].concat();

        for datagram in [&bytes[..], headed.as_slice()] {
            let decoded = TestPacket::decode(datagram);
            let should_accept = matches!(
                decoded,
                Ok(packet) if match packet.body {
                    Body::Discovery(_) => true,
                    Body::Board { board, .. } => board == OURS,
                }
            );
            let before = counts(&inbox);

            let result: Result<Body<Vec<u8>>, Reject> = inbox.accept(datagram);
            prop_assert_eq!(result.is_ok(), should_accept);

            let mut expected = before;
            if let Err(reject) = result {
                expected[reject.reason() as usize] += 1;
            }
            prop_assert_eq!(counts(&inbox), expected);
        }
    }
}

#[test]
fn rejects_wrong_magic() {
    let mut bytes = TestPacket::valid();
    bytes[0] ^= 1;
    assert_eq!(TestPacket::decode(&bytes), Err(Reject::WrongMagic));
    assert_eq!(TestPacket::decode(&[]), Err(Reject::WrongMagic), "empty");
    // Magic is checked first: a bad version behind a bad magic still reports the magic.
    bytes[MAGIC.len()] = VERSION + 1;
    assert_eq!(
        TestPacket::decode(&bytes),
        Err(Reject::WrongMagic),
        "both wrong"
    );
}

#[test]
fn rejects_unknown_version_and_names_it() {
    let mut bytes = TestPacket::valid();
    for got in [1, VERSION + 1] {
        bytes[MAGIC.len()] = got;
        assert_eq!(
            TestPacket::decode(&bytes),
            Err(Reject::UnknownVersion { got })
        );
    }
}

#[test]
fn rejects_body_that_is_not_exactly_one_body() {
    let bytes = TestPacket::valid();
    let cases = [
        ("truncated", bytes[..bytes.len() - 1].to_vec()),
        ("trailing byte", [&bytes[..], &[0]].concat()),
        ("magic only", MAGIC.to_vec()),
        ("header only", [&MAGIC[..], &[VERSION]].concat()),
    ];
    for (case, bytes) in cases {
        assert_eq!(
            TestPacket::decode(&bytes),
            Err(Reject::Undecodable),
            "{case}"
        );
    }
}

#[test]
fn removed_sync_messages_are_undecodable_even_with_the_current_version() {
    // Postcard: Body::Board = 1, eight board-id bytes, old BoardMsg::Sync = 1, empty Vec = 0.
    let bytes = [MAGIC.as_slice(), &[VERSION, 1], &OURS.0, &[1, 0]].concat();
    assert_eq!(TestPacket::decode(&bytes), Err(Reject::Undecodable));
}

#[test]
fn encodes_up_to_max_datagram_and_not_one_byte_more() {
    let sized = |len: usize| TestPacket::new(Body::Discovery(vec![0; len])).encode();
    let fits = sized(MAX_DATAGRAM - OVERHEAD).map(|bytes| bytes.len());
    assert_eq!(fits, Ok(MAX_DATAGRAM));
    assert_eq!(
        sized(MAX_DATAGRAM - OVERHEAD + 1),
        Err(EncodeError::TooBig {
            len: MAX_DATAGRAM + 1
        })
    );
}
