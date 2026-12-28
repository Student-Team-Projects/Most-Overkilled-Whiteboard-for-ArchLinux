//! Direct tests of the decoded stroke cache guarantees.

use proptest::prelude::*;
use wb_backend::board::DecodeAll;
use wb_core::{Raw, StrokeCodec, WorldPos};

use crate::support::stroke_cache::{CountingCodec, Step, board, session, stroke_through};

proptest! {
    #[test]
    fn matches_decode(strokes in board(), steps in session()) {
        let mut cache = DecodeAll::new(CountingCodec::default());
        for step in &steps {
            match step {
                Step::Get(which) => {
                    let stroke = which.get(&strokes);
                    prop_assert_eq!(cache.get(stroke).cloned(), Raw.decode(&stroke.points));
                }
                Step::SetResident(area) => cache.set_resident(*area),
                Step::Forget(which) => cache.forget(which.get(&strokes).id),
            }
        }
    }
}

/// A get after `forget` has to decode again, so the cache kept nothing for the id.
#[test]
fn forget_drops() -> Result<(), TestCaseError> {
    let codec = CountingCodec::default();
    let mut cache = DecodeAll::new(codec.clone());
    let line = stroke_through(0, &[WorldPos::new(0, 0), WorldPos::new(5, -5)])
        .ok_or_else(|| TestCaseError::fail("a short line fits one piece"))?;
    let expected = Raw.decode(&line.points);
    prop_assert_eq!(cache.get(&line).cloned(), expected.clone());
    cache.forget(line.id);
    let before = codec.decodes();
    prop_assert_eq!(cache.get(&line).cloned(), expected);
    prop_assert_eq!(
        codec.decodes(),
        before + 1,
        "the forgotten stroke is decoded again"
    );
    Ok(())
}
