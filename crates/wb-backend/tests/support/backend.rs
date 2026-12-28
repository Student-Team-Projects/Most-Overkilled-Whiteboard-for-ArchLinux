//! Facade fixtures with isolated loopback networking.

// Invalid fixture inputs must fail the test immediately.
#![allow(clippy::unwrap_used)]

use std::time::{Duration, Instant};

use wb_backend::config::{NET_OUTBOX_LIMIT, PIECE_BUDGET_BYTES};
use wb_backend::session::SessionCode;
use wb_backend::session::StartChoice;
use wb_backend::session::net_thread::Dht;
use wb_backend::{Backend, EditOutcome};
use wb_core::{Raw, StrokeCodec, WorldPos};

use super::config::{
    AUTHOR, LONG_STROKE_POINTS, LONG_STROKE_STEP, NET_LISTEN, NET_POLL, NET_SYNC_WAIT, SYNC_CODE,
};

/// A backend with no network and `page_count` pages, so every edit goes straight onto its board.
pub fn offline_with_pages(page_count: u32) -> Backend {
    let mut backend = Backend::offline(SessionCode::new(SYNC_CODE).unwrap(), AUTHOR);
    for _ in 1..page_count {
        assert_eq!(backend.add_page(), EditOutcome::Done);
    }
    backend
}

/// Two facade clients joined at Alice's ephemeral loopback address.
pub struct Pair {
    /// The listener.
    pub alice: Backend,
    /// The client joined at the listener.
    pub bob: Backend,
}

impl Pair {
    /// Opens both clients and polls until each reports the other.
    pub fn joined() -> Self {
        Self::joined_to(StartChoice::new_board(SYNC_CODE).unwrap())
    }

    /// Like `joined`, with Alice's board started by `choice`.
    pub fn joined_to(choice: StartChoice) -> Self {
        let code = choice.session_code().clone();
        let mut alice = Backend::open_with(choice, NET_LISTEN, Dht::default(), || {});
        let deadline = Instant::now() + NET_SYNC_WAIT;
        let address = loop {
            alice.poll();
            if let Some(address) = alice.listening() {
                break address;
            }
            assert!(Instant::now() < deadline, "Alice never listened");
            std::thread::sleep(NET_POLL);
        };
        let bob = Backend::open_with(
            StartChoice::join(code.as_str(), &address.to_string()).unwrap(),
            NET_LISTEN,
            Dht::default(),
            || {},
        );
        let mut pair = Self { alice, bob };
        pair.until(|pair| pair.alice.status().peers == 1 && pair.bob.status().peers == 1);
        pair
    }

    /// Runs complete frames until the predicate holds, failing at the local-network deadline.
    pub fn until(&mut self, done: impl Fn(&Self) -> bool) {
        let deadline = Instant::now() + NET_SYNC_WAIT;
        loop {
            self.alice.poll();
            self.bob.poll();
            self.alice.publish();
            self.bob.publish();
            if done(self) {
                return;
            }
            assert!(Instant::now() < deadline, "facade clients did not converge");
            std::thread::sleep(NET_POLL);
        }
    }

    /// Polls without publishing, for publication-boundary assertions.
    pub fn poll_for(&mut self, duration: Duration) {
        let deadline = Instant::now() + duration;
        while Instant::now() < deadline {
            self.alice.poll();
            self.bob.poll();
            std::thread::sleep(NET_POLL);
        }
    }
}

/// Points and the independent codec's expected piece count.
pub struct LongStroke {
    /// Collinear world-space points.
    pub points: Vec<WorldPos>,
    /// Pieces needed with the production byte budget.
    pub pieces: usize,
}

impl LongStroke {
    /// Encodes this many points to measure the expected number of pieces.
    pub fn new(count: i64) -> Self {
        let points: Vec<_> = (0..count)
            .map(|i| WorldPos::new(i * LONG_STROKE_STEP, 0))
            .collect();
        let pieces = Raw.encode(&points, PIECE_BUDGET_BYTES).unwrap().len();
        Self { points, pieces }
    }

    /// Grows a stroke until it needs more pieces than the entire online outbox.
    pub fn oversized() -> Self {
        let mut count = LONG_STROKE_POINTS;
        loop {
            let stroke = Self::new(count);
            if stroke.pieces > NET_OUTBOX_LIMIT {
                return stroke;
            }
            count *= 2;
        }
    }
}
