//! `LanDiscovery`: finding the peers of a board on the local network from the board id alone. No
//! I/O; the net thread broadcasts the announcement and hands back what it hears.

use std::net::SocketAddr;

use serde::{Deserialize, Serialize};
use wb_core::{BoardId, PeerId};
use wb_net::{Body, Packet};

/// "Peer `peer` has `board` open and takes QUIC connections on `port`", broadcast on the LAN in a
/// `Discovery` envelope. Holds the board id, a hash of the session code, never the code itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
struct Announcement {
    board: BoardId,
    peer: PeerId,
    port: u16,
}

type DiscoveryPacket = Packet<Announcement, ()>;

/// What this peer announces on the LAN, and which announcements it answers by dialing.
///
/// Of two peers of the same board, only the one with the lower `PeerId` dials, so the two never
/// dial each other at once; the other is found when it hears the first. A peer already connected
/// is not dialed again.
#[derive(Debug)]
pub struct LanDiscovery {
    announcement: Announcement,
}

impl LanDiscovery {
    /// Discovery for peer `me` with `board` open, taking QUIC connections on `port`.
    #[must_use]
    pub const fn new(board: BoardId, me: PeerId, port: u16) -> Self {
        Self {
            announcement: Announcement {
                board,
                peer: me,
                port,
            },
        }
    }

    /// The datagram to broadcast: a `Discovery` envelope with this peer's announcement, or empty
    /// if it does not encode (it always fits; it is a few dozen bytes).
    #[must_use]
    pub fn announcement(&self) -> Vec<u8> {
        DiscoveryPacket::new(Body::Discovery(self.announcement))
            .encode()
            .unwrap_or_default()
    }

    /// The address to dial for a datagram heard `from` a host: the announcer's QUIC port on that
    /// host. `None` unless it is an announcement of this board from another peer with a higher
    /// `PeerId` that is not `connected`.
    pub fn on_datagram(
        &self,
        from: SocketAddr,
        bytes: &[u8],
        connected: impl Fn(PeerId) -> bool,
    ) -> Option<SocketAddr> {
        let Body::Discovery(heard) = DiscoveryPacket::decode(bytes).ok()?.body else {
            return None;
        };
        let me = self.announcement;
        let answer = heard.board == me.board && heard.peer > me.peer && !connected(heard.peer);
        answer.then(|| SocketAddr::new(from.ip(), heard.port))
    }
}
