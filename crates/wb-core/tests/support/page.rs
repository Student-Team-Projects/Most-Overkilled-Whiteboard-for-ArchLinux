//! Page geometry helpers.

use wb_core::{Aabb, WorldPos};

/// The same box `by` world units lower.
pub fn moved_down(area: Aabb, by: i64) -> Aabb {
    Aabb::new(
        WorldPos::new(area.min.x, area.min.y + by),
        WorldPos::new(area.max.x, area.max.y + by),
    )
}
