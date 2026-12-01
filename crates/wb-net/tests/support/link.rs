//! Adapter fixtures that drive both swarms without a separate net thread.
// Fixture setup failures should stop the test immediately.
#![allow(clippy::unwrap_used)]
use super::config::{LINK_TIMEOUT, LOCAL_LISTEN, OURS};
use wb_net::{Body, Libp2pLink, LinkEvent, Packet};
pub type TestLink = Libp2pLink<Vec<u8>, Vec<u8>>;

pub async fn pair() -> (TestLink, TestLink) {
    let mut a = TestLink::new(OURS, LOCAL_LISTEN).await.unwrap();
    let mut b = TestLink::new(OURS, LOCAL_LISTEN).await.unwrap();
    a.connect(b.listen_addr()).unwrap();
    tokio::time::timeout(LINK_TIMEOUT, async {
        let (mut up_a, mut up_b) = (false, false);
        while !up_a || !up_b {
            tokio::select! {
                e = a.next_event() => { assert_eq!(e, LinkEvent::PeerUp(b.local_peer_id())); up_a = true; }
                e = b.next_event() => { assert_eq!(e, LinkEvent::PeerUp(a.local_peer_id())); up_b = true; }
            }
        }
    }).await.unwrap();
    (a, b)
}

pub fn envelope(payload: Vec<u8>) -> Vec<u8> {
    Packet::<Vec<u8>, Vec<u8>>::new(Body::Discovery(payload))
        .encode()
        .unwrap()
}
