//! Adapter fixtures that drive both swarms without a separate net thread.
// Fixture setup failures should stop the test immediately.
#![allow(clippy::unwrap_used)]
use super::config::{LINK_TIMEOUT, LOCAL_LISTEN, OURS};
use wb_net::{Body, Libp2pLink, LinkEvent, Packet};
pub type TestLink = Libp2pLink<Vec<u8>, Vec<u8>>;

pub struct TestLinkPair(TestLink, TestLink);

impl TestLinkPair {
    pub async fn new() -> Self {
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
        Self(a, b)
    }

    pub fn into_links(self) -> (TestLink, TestLink) {
        (self.0, self.1)
    }
}

#[derive(Clone)]
pub struct TestEnvelope(Vec<u8>);

impl TestEnvelope {
    pub fn new(payload: Vec<u8>) -> Self {
        let bytes = Packet::<Vec<u8>, Vec<u8>>::new(Body::Discovery(payload))
            .encode()
            .unwrap();
        Self(bytes)
    }

    pub fn into_bytes(self) -> Vec<u8> {
        self.0
    }
}

impl std::ops::Deref for TestEnvelope {
    type Target = [u8];

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}
