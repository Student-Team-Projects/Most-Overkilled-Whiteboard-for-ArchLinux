//! The simplest cache: decode each stroke once and keep it.

use std::collections::HashMap;
use std::collections::hash_map::Entry;

use wb_core::{Aabb, CodecError, Stroke, StrokeCodec, StrokeId, StrokePoints};

/// Decodes a stroke on its first `get` and keeps the points until `forget`; `set_resident` drops
/// nothing. One stroke id must always come with the same encoded points.
#[derive(Debug)]
pub struct DecodeAll<C> {
    codec: C,
    points: HashMap<StrokeId, StrokePoints>,
}

impl<C: StrokeCodec> DecodeAll<C> {
    /// An empty cache that decodes with `codec`.
    #[must_use]
    pub fn new(codec: C) -> Self {
        Self {
            codec,
            points: HashMap::new(),
        }
    }

    /// Returns `stroke`'s points as the cache's codec decodes them, from the cache or decoded now.
    ///
    /// # Errors
    ///
    /// The codec's error if `stroke`'s points do not decode.
    pub fn get(&mut self, stroke: &Stroke) -> Result<&StrokePoints, CodecError> {
        match self.points.entry(stroke.id) {
            Entry::Occupied(cached) => Ok(cached.into_mut()),
            Entry::Vacant(missing) => Ok(missing.insert(self.codec.decode(&stroke.points)?)),
        }
    }

    /// Accepts the visible world area plus a margin; this cache keeps all decoded points.
    pub fn set_resident(&mut self, _area: Aabb) {}

    /// Drops whatever the cache holds for `id`, an erased stroke.
    pub fn forget(&mut self, id: StrokeId) {
        self.points.remove(&id);
    }
}
