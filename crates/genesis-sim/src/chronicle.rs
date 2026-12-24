//! Causal Chronicle (`sparked_by` / `led_to`), Named Wars & Historical Ages, Character Epitaphs,
//! Peacetime Gatherings (Grand Fairs, Tournaments, Pilgrimages), Monotonic 7-Bit Milestones,
//! and Auto-Slow alert matching.
//! Owned in Wave 2B by `sim-war-mystic`.

use crate::id::{ChronicleId, PersonId, TownId};
use crate::types::{ChronicleCategory, ChronicleEntry};
use crate::world::SimWorld;

/// Seasonal peacetime gatherings (Grand Market Fairs, Knightly Tournaments, Holy Pilgrimages)
/// and monotonic milestone checks.
pub fn step_season_gatherings_and_milestones(world: &mut SimWorld) {
    update_milestones(world);
}

/// Annual Named Age transitions and historical era summaries.
pub fn step_year_history(world: &mut SimWorld) {
    let _ = world;
}

/// Monotonically updates the 7-bit `SimWorld::milestones` array (never decrements!).
pub fn update_milestones(world: &mut SimWorld) {
    let _ = world;
}

/// Appends a causal entry to `SimWorld::chronicle` and links `sparked_by` -> `led_to`.
#[allow(clippy::too_many_arguments)]
pub fn log_chronicle(
    world: &mut SimWorld,
    category: ChronicleCategory,
    major: bool,
    headline: String,
    why: String,
    town_id: Option<TownId>,
    tile: Option<(u16, u16)>,
    actors: Vec<PersonId>,
    sparked_by: Option<ChronicleId>,
) -> ChronicleId {
    let id = ChronicleId(world.chronicle.len() as u32);
    let entry = ChronicleEntry {
        id,
        year: world.clock.year,
        season: world.clock.season,
        category,
        major,
        headline,
        why,
        town_id,
        tile,
        actors,
        sparked_by,
        led_to: Vec::new(),
    };
    world.chronicle.push(entry);
    if let Some(parent_id) = sparked_by {
        if let Some(parent) = world.chronicle.get_mut(parent_id.index()) {
            parent.led_to.push(id);
        }
    }
    id
}
