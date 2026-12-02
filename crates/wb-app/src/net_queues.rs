//! The queues on each side of the UI ↔ network boundary (ADR 0033): what the UI holds back until
//! the network thread takes it, and what the network thread holds back until the UI does.

use std::collections::VecDeque;

use crate::net_thread::NetEvent;

/// Items waiting for a bounded channel that was full, oldest first. Nothing in it is dropped;
/// `room` tells the sender how many more items it should hand over before the queue drains.
#[derive(Debug)]
pub struct Outbox<T> {
    items: VecDeque<T>,
    limit: usize,
}

impl<T> Outbox<T> {
    /// An empty outbox meant to hold at most `limit` items.
    #[must_use]
    pub fn new(limit: usize) -> Self {
        Self {
            items: VecDeque::new(),
            limit,
        }
    }

    /// How many more items fit before the outbox is at its limit.
    #[must_use]
    pub fn room(&self) -> usize {
        self.limit.saturating_sub(self.items.len())
    }

    /// Adds `item` behind the others. It is kept even past the limit: respecting `room` is the
    /// caller's part.
    pub fn push(&mut self, item: T) {
        self.items.push_back(item);
    }

    /// Whether nothing waits.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// Hands items to `try_send`, oldest first, until it gives one back; that one and the rest
    /// stay, in order, for the next call.
    pub fn flush(&mut self, mut try_send: impl FnMut(T) -> Result<(), T>) {
        while let Some(item) = self.items.pop_front() {
            if let Err(item) = try_send(item) {
                self.items.push_front(item);
                break;
            }
        }
    }
}

/// Events the network thread could not hand to the UI yet. A remote op is kept until handed over,
/// in order; a state event (`Peers`, `Failed`) replaces a waiting one of its kind, so the UI ends
/// up with the latest state however late it reads.
#[derive(Debug)]
pub struct EventBacklog {
    events: Outbox<NetEvent>,
}

impl EventBacklog {
    /// An empty backlog that is full at `limit` events.
    #[must_use]
    pub fn new(limit: usize) -> Self {
        Self {
            events: Outbox::new(limit),
        }
    }

    /// Adds `event`; a `Peers` or `Failed` event replaces a waiting one of the same kind in place.
    pub fn push(&mut self, event: NetEvent) {
        let same_state = |waiting: &NetEvent| {
            matches!(
                (waiting, &event),
                (NetEvent::Peers(_), NetEvent::Peers(_))
                    | (NetEvent::Failed(_), NetEvent::Failed(_))
            )
        };
        match self
            .events
            .items
            .iter_mut()
            .find(|waiting| same_state(waiting))
        {
            Some(waiting) => *waiting = event,
            None => self.events.push(event),
        }
    }

    /// Adds each of `events` as `push` does.
    pub fn extend(&mut self, events: impl IntoIterator<Item = NetEvent>) {
        for event in events {
            self.push(event);
        }
    }

    /// Whether the backlog is at its limit; the network thread stops reading the link until it
    /// is not.
    #[must_use]
    pub fn is_full(&self) -> bool {
        self.events.room() == 0
    }

    /// Hands events to `try_send`, oldest first, until it gives one back; returns how many it
    /// took.
    pub fn flush(&mut self, mut try_send: impl FnMut(NetEvent) -> Result<(), NetEvent>) -> usize {
        let mut sent = 0;
        self.events.flush(|event| {
            try_send(event)?;
            sent += 1;
            Ok(())
        });
        sent
    }
}
