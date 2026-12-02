//! Reconnect timing policy, using only the driver's injected clock.
use crate::config::{PEER_FORGET_MS, RECONNECT_MAX_MS, RECONNECT_MIN_MS};
use wb_core::Time;

pub(super) struct Retry {
    down_since: Option<Time>,
    next: Time,
    delay: u64,
}

impl Retry {
    pub fn new() -> Self {
        Self {
            down_since: None,
            next: Time(0),
            delay: RECONNECT_MIN_MS,
        }
    }

    pub fn down(&mut self, now: Time) {
        if self.down_since.is_none() {
            self.down_since = Some(now);
            self.delay = RECONNECT_MIN_MS;
            self.next = Time(now.0.saturating_add(self.delay));
        }
    }

    pub fn up(&mut self) {
        self.down_since = None;
        self.delay = RECONNECT_MIN_MS;
    }

    pub fn expired(&self, now: Time) -> bool {
        self.down_since
            .is_some_and(|since| now.0.saturating_sub(since.0) >= PEER_FORGET_MS)
    }

    pub fn due(&mut self, now: Time) -> bool {
        if self.down_since.is_none() || now < self.next {
            return false;
        }
        self.delay = self.delay.saturating_mul(2).min(RECONNECT_MAX_MS);
        self.next = Time(now.0.saturating_add(self.delay));
        true
    }
}
