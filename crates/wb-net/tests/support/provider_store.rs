//! The real holder's store records the keys of inbound provider lookups.
use std::{borrow::Cow, cell::RefCell};

use libp2p::{
    PeerId,
    kad::{
        ProviderRecord, Record, RecordKey,
        store::{self, MemoryStore, RecordStore},
    },
};

/// A real holder's Kademlia store that records every provider-list read.
/// This includes inbound lookup handling and local fixture inspections such as `Holder::evict`.
pub struct ProviderStore {
    inner: MemoryStore,
    lookup_keys: RefCell<Vec<RecordKey>>,
}

impl ProviderStore {
    /// Creates an empty provider store owned by `peer`.
    pub fn new(peer: PeerId) -> Self {
        Self {
            inner: MemoryStore::new(peer),
            lookup_keys: RefCell::default(),
        }
    }

    /// Drains and returns keys from every `providers()` call, including local fixture reads.
    pub fn take_lookup_keys(&mut self) -> Vec<RecordKey> {
        self.lookup_keys.take()
    }
}

impl RecordStore for ProviderStore {
    type RecordsIter<'a> = <MemoryStore as RecordStore>::RecordsIter<'a>;
    type ProvidedIter<'a> = <MemoryStore as RecordStore>::ProvidedIter<'a>;

    fn get(&self, key: &RecordKey) -> Option<Cow<'_, Record>> {
        self.inner.get(key)
    }
    fn put(&mut self, record: Record) -> store::Result<()> {
        self.inner.put(record)
    }
    fn remove(&mut self, key: &RecordKey) {
        self.inner.remove(key);
    }
    fn records(&self) -> Self::RecordsIter<'_> {
        self.inner.records()
    }
    fn add_provider(&mut self, record: ProviderRecord) -> store::Result<()> {
        self.inner.add_provider(record)
    }

    fn providers(&self, key: &RecordKey) -> Vec<ProviderRecord> {
        self.lookup_keys.borrow_mut().push(key.clone());
        self.inner.providers(key)
    }

    fn provided(&self) -> Self::ProvidedIter<'_> {
        self.inner.provided()
    }
    fn remove_provider(&mut self, key: &RecordKey, peer: &PeerId) {
        self.inner.remove_provider(key, peer);
    }
}
