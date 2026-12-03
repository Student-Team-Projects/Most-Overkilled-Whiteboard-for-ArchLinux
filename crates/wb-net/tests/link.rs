//! The adapter's message boundary over real localhost QUIC connections.

use crate::support::config::{LINK_TIMEOUT, LOCAL_LISTEN, OTHER, OURS, OVERHEAD};
use crate::support::link::{TestEnvelope, TestLink as Link, TestLinkPair};
use wb_core::PeerId;
use wb_net::config::{MAGIC, MAX_DATAGRAM, VERSION};
use wb_net::{BoardMsg, Body, Packet, Reason};
use wb_net::{LinkEvent, SendError};

#[tokio::test]
async fn each_run_has_a_fresh_peer_identity_and_ephemeral_port() {
    let a = Link::new(OURS, LOCAL_LISTEN).await.unwrap();
    let b = Link::new(OURS, LOCAL_LISTEN).await.unwrap();
    assert_ne!(a.local_peer_id(), b.local_peer_id());
    assert_ne!(a.listen_addr(), b.listen_addr());
    assert_ne!(a.listen_addr().port(), 0);
}

#[tokio::test]
async fn send_reports_local_errors_for_oversize_and_disconnected_peer() {
    let mut a = Link::new(OURS, LOCAL_LISTEN).await.unwrap();
    assert_eq!(
        a.send(PeerId(0), &vec![0; MAX_DATAGRAM + 1]),
        Err(SendError::TooBig)
    );
    assert_eq!(
        a.send(PeerId(0), &TestEnvelope::new(vec![])),
        Err(SendError::Disconnected)
    );
}

#[tokio::test]
async fn two_swarms_quic_noise_identify_peer_up_and_received_both_ways() {
    let (mut a, mut b) = TestLinkPair::new().await.into_links();
    let to_b = TestEnvelope::new(vec![1]).into_bytes();
    let to_a = TestEnvelope::new(vec![2]).into_bytes();
    a.send(b.local_peer_id(), &to_b).unwrap();
    b.send(a.local_peer_id(), &to_a).unwrap();
    tokio::time::timeout(LINK_TIMEOUT, async {
        let (mut got_a, mut got_b) = (false,false);
        while !got_a || !got_b {
            tokio::select! {
                e = a.next_event() => { assert_eq!(e, LinkEvent::Received(b.local_peer_id(), to_a.clone())); got_a = true; }
                e = b.next_event() => { assert_eq!(e, LinkEvent::Received(a.local_peer_id(), to_b.clone())); got_b = true; }
            }
        }
    }).await.unwrap();
}

#[tokio::test]
async fn full_1200_byte_envelope_is_delivered_without_prefix_in_cap() {
    let (mut a, mut b) = TestLinkPair::new().await.into_links();
    let bytes = TestEnvelope::new(vec![0; MAX_DATAGRAM - OVERHEAD]).into_bytes();
    assert_eq!(bytes.len(), MAX_DATAGRAM);
    a.send(b.local_peer_id(), &bytes).unwrap();
    tokio::time::timeout(LINK_TIMEOUT, async {
        tokio::select! {
            e = b.next_event() => assert_eq!(e, LinkEvent::Received(a.local_peer_id(), bytes)),
            e = a.next_event() => panic!("unexpected sender event: {e:?}"),
        }
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn malformed_envelopes_count_each_t26_reason_and_keep_stream_up() {
    let (mut a, mut b) = TestLinkPair::new().await.into_links();
    let foreign = Packet::<Vec<u8>, Vec<u8>>::new(Body::Board {
        board: OTHER,
        msg: BoardMsg::Sync(vec![]),
    })
    .encode()
    .unwrap();
    let bad = [
        vec![],
        [MAGIC.as_slice(), &[VERSION + 1]].concat(),
        [MAGIC.as_slice(), &[VERSION]].concat(),
        foreign,
    ];
    for bytes in bad {
        a.send(b.local_peer_id(), &bytes).unwrap();
    }
    let good = TestEnvelope::new(vec![7]).into_bytes();
    a.send(b.local_peer_id(), &good).unwrap();
    tokio::time::timeout(LINK_TIMEOUT, async {
        tokio::select! {
            e = b.next_event() => assert_eq!(e, LinkEvent::Received(a.local_peer_id(), good)),
            e = a.next_event() => panic!("stream went down: {e:?}"),
        }
    })
    .await
    .unwrap();
    for reason in Reason::ALL {
        assert_eq!(b.dropped(reason), 1, "{reason:?}");
    }
}

#[tokio::test]
async fn peer_id_is_first_eight_sha256_bytes_big_endian_of_libp2p_peer_id() {
    use crate::support::{
        config::{EMPTY_ENVELOPE_PREFIX, MAPPED_IDENTITY},
        raw_link::RawPeer,
    };
    let mut raw = RawPeer::new().await;
    let mut link = Link::new(OURS, LOCAL_LISTEN).await.unwrap();
    link.connect(raw.addr).unwrap();
    let mut stream = raw.connected(&mut link).await;
    let bytes = TestEnvelope::new(vec![]).into_bytes();
    tokio::time::timeout(LINK_TIMEOUT, async {
        tokio::select! {
            result = async {
                use futures::AsyncWriteExt;
                stream.write_all(&EMPTY_ENVELOPE_PREFIX).await.unwrap();
                stream.write_all(&bytes).await.unwrap();
                stream.flush().await.unwrap();
                std::future::pending::<()>().await;
            } => result,
            event = link.next_event() => assert_eq!(event, LinkEvent::Received(MAPPED_IDENTITY, bytes.clone())),
        }
    }).await.unwrap();
}

#[tokio::test]
async fn decoded_length_above_1200_resets_stream_before_reading_payload() {
    use crate::support::{
        config::{MAPPED_IDENTITY, OVERSIZE_PREFIX},
        raw_link::RawPeer,
    };
    use futures::{AsyncReadExt, AsyncWriteExt};
    let mut raw = RawPeer::new().await;
    let mut link = Link::new(OURS, LOCAL_LISTEN).await.unwrap();
    link.connect(raw.addr).unwrap();
    let mut stream = raw.connected(&mut link).await;
    tokio::time::timeout(LINK_TIMEOUT, async {
        // No oversized body follows: rejection must happen immediately after the two-byte prefix.
        stream.write_all(&OVERSIZE_PREFIX).await.unwrap();
        stream.flush().await.unwrap();
        assert_eq!(
            link.next_event().await,
            LinkEvent::PeerDown(MAPPED_IDENTITY)
        );
        let mut byte = [0];
        let result = stream.read(&mut byte).await;
        assert!(
            matches!(result, Ok(0) | Err(_)),
            "stream still readable: {result:?}"
        );
    })
    .await
    .unwrap();
    for reason in Reason::ALL {
        assert_eq!(link.dropped(reason), 0);
    }
}

#[tokio::test]
async fn send_queue_is_bounded_and_reports_full_without_blocking() {
    let (mut a, b) = TestLinkPair::new().await.into_links();
    let bytes = TestEnvelope::new(vec![]).into_bytes();
    for _ in 0..wb_net::config::LINK_QUEUE {
        a.send(b.local_peer_id(), &bytes).unwrap();
    }
    assert_eq!(a.send(b.local_peer_id(), &bytes), Err(SendError::Full));
}

#[tokio::test]
async fn reconnect_emits_down_then_up_and_never_replays_old_queue() {
    use crate::support::{
        config::{AFTER_RECONNECT, DISCARDED, MAPPED_IDENTITY, RECONNECT_AT},
        raw_link::RawPeer,
    };
    use futures::AsyncReadExt;
    let mut raw = RawPeer::new().await;
    let mut link = Link::new(OURS, LOCAL_LISTEN).await.unwrap();
    link.connect(raw.addr).unwrap();
    let old_stream = raw.connected(&mut link).await;
    link.send(MAPPED_IDENTITY, &TestEnvelope::new(DISCARDED.to_vec()))
        .unwrap();
    raw.disconnect().await;
    drop(old_stream);
    tokio::time::timeout(LINK_TIMEOUT, async {
        assert_eq!(
            link.next_event().await,
            LinkEvent::PeerDown(MAPPED_IDENTITY)
        );
    })
    .await
    .unwrap();
    assert_eq!(
        link.send(MAPPED_IDENTITY, &TestEnvelope::new(DISCARDED.to_vec())),
        Err(SendError::Disconnected)
    );
    link.tick(RECONNECT_AT);
    let mut new_stream = raw.connected(&mut link).await;
    let expected = TestEnvelope::new(AFTER_RECONNECT.to_vec()).into_bytes();
    link.send(MAPPED_IDENTITY, &expected).unwrap();
    tokio::time::timeout(LINK_TIMEOUT, async {
        tokio::select! {
            event = link.next_event() => panic!("unexpected reconnect event: {event:?}"),
            received = async {
                let mut prefix = [0; size_of::<u16>()];
                new_stream.read_exact(&mut prefix).await.unwrap();
                let mut bytes = vec![0; usize::from(u16::from_be_bytes(prefix))];
                new_stream.read_exact(&mut bytes).await.unwrap();
                bytes
            } => assert_eq!(received, expected, "old stream's queued envelope was replayed"),
        }
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn stale_outbound_failure_cannot_expire_live_inbound_recovery() {
    use crate::support::{
        config::{MAPPED_IDENTITY, RECONNECT_AT, RECOVERED_CONTACT, RECOVERED_EXPIRY},
        raw_link::{DialProbe, RawPeer},
    };
    use futures::{AsyncReadExt, AsyncWriteExt};

    let mut raw = RawPeer::new().await;
    let mut link = Link::new(OURS, LOCAL_LISTEN).await.unwrap();
    link.connect(raw.addr).unwrap();
    let old_stream = raw.connected(&mut link).await;
    raw.disconnect().await;
    drop(old_stream);
    assert_eq!(
        tokio::time::timeout(LINK_TIMEOUT, link.next_event())
            .await
            .unwrap(),
        LinkEvent::PeerDown(MAPPED_IDENTITY)
    );
    raw.shutdown().await;
    let probe = DialProbe::new(raw.addr).await;
    link.tick(RECONNECT_AT);
    probe.attempt(&mut link).await;

    // The same identity recovers inbound from a new port while the old dial is pending.
    let mut recovered = RawPeer::dialing(link.listen_addr()).await;
    let mut stream = recovered.connected(&mut link).await;
    probe.finish_attempt(&mut link).await;
    link.tick(RECOVERED_CONTACT);
    let fresh = TestEnvelope::new(vec![]).into_bytes();
    tokio::time::timeout(LINK_TIMEOUT, async {
        let send = async {
            stream
                .write_all(&crate::support::config::EMPTY_ENVELOPE_PREFIX)
                .await
                .unwrap();
            stream.write_all(&fresh).await.unwrap();
            stream.flush().await.unwrap();
        };
        let ((), event) = tokio::join!(send, link.next_event());
        assert_eq!(event, LinkEvent::Received(MAPPED_IDENTITY, fresh.clone()));
    })
    .await
    .unwrap();
    assert_eq!(link.send(MAPPED_IDENTITY, &fresh), Ok(()));
    link.tick(RECOVERED_EXPIRY);
    assert_eq!(
        link.send(MAPPED_IDENTITY, &fresh),
        Ok(()),
        "live peer expired after fresh contact"
    );
    tokio::time::timeout(LINK_TIMEOUT, async {
        tokio::select! {
            event = link.next_event() => panic!("live stream went down: {event:?}"),
            result = async {
                let mut prefix = [0; size_of::<u16>()];
                stream.read_exact(&mut prefix).await.unwrap();
                let mut bytes = vec![0; usize::from(u16::from_be_bytes(prefix))];
                stream.read_exact(&mut bytes).await.unwrap();
                bytes
            } => assert_eq!(result, fresh),
        }
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn adapter_obeys_capped_backoff_then_recovers_without_replaying_old_queue() {
    use crate::support::{
        config::{ADAPTER_RETRIES, AFTER_RECONNECT, DISCARDED, MAPPED_IDENTITY},
        raw_link::{DialProbe, RawPeer},
    };
    use futures::AsyncReadExt;
    let mut raw = RawPeer::new().await;
    let mut link = Link::new(OURS, LOCAL_LISTEN).await.unwrap();
    link.connect(raw.addr).unwrap();
    let stream = raw.connected(&mut link).await;
    link.send(MAPPED_IDENTITY, &TestEnvelope::new(DISCARDED.to_vec()))
        .unwrap();
    raw.disconnect().await;
    drop(stream);
    assert_eq!(
        tokio::time::timeout(LINK_TIMEOUT, link.next_event())
            .await
            .unwrap(),
        LinkEvent::PeerDown(MAPPED_IDENTITY)
    );
    raw.shutdown().await;
    let probe = DialProbe::new(raw.addr).await;
    for deadline in ADAPTER_RETRIES {
        link.tick(wb_core::Time(deadline - 1));
        probe.quiet(&mut link).await;
        link.tick(wb_core::Time(deadline));
        probe.attempt(&mut link).await;
        // Finish the failed QUIC handshake before observing the next injected deadline,
        // so retransmitted packets cannot be mistaken for a new reconnect attempt.
        probe.finish_attempt(&mut link).await;
    }
    let mut recovered = RawPeer::dialing(link.listen_addr()).await;
    let mut stream = recovered.connected(&mut link).await;
    let expected = TestEnvelope::new(AFTER_RECONNECT.to_vec()).into_bytes();
    link.send(MAPPED_IDENTITY, &expected).unwrap();
    tokio::time::timeout(LINK_TIMEOUT, async {
        tokio::select! {
            event = link.next_event() => panic!("unexpected recovery event: {event:?}"),
            received = async {
                let mut prefix = [0; size_of::<u16>()];
                stream.read_exact(&mut prefix).await.unwrap();
                let mut bytes = vec![0; usize::from(u16::from_be_bytes(prefix))];
                stream.read_exact(&mut bytes).await.unwrap();
                bytes
            } => assert_eq!(received, expected, "old stream's queued envelope was replayed"),
        }
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn adapter_retains_disconnected_peer_before_expiry_then_forgets_without_more_retries() {
    use crate::support::{
        config::{AFTER_FORGET, BEFORE_FORGET, FORGET_AT, MAPPED_IDENTITY, RETAINED_RETRY},
        raw_link::{DialProbe, RawPeer},
    };
    let mut raw = RawPeer::new().await;
    let mut link = Link::new(OURS, LOCAL_LISTEN).await.unwrap();
    link.connect(raw.addr).unwrap();
    let stream = raw.connected(&mut link).await;
    raw.disconnect().await;
    drop(stream);
    assert_eq!(
        tokio::time::timeout(LINK_TIMEOUT, link.next_event())
            .await
            .unwrap(),
        LinkEvent::PeerDown(MAPPED_IDENTITY)
    );
    raw.shutdown().await;
    let probe = DialProbe::new(raw.addr).await;
    link.tick(RETAINED_RETRY);
    probe.attempt(&mut link).await;
    probe.finish_attempt(&mut link).await;
    link.tick(BEFORE_FORGET);
    probe.quiet(&mut link).await;
    link.tick(FORGET_AT);
    probe.quiet(&mut link).await;
    link.tick(AFTER_FORGET);
    probe.quiet(&mut link).await;
    assert_eq!(
        link.send(MAPPED_IDENTITY, &TestEnvelope::new(vec![])),
        Err(SendError::Disconnected)
    );
}
