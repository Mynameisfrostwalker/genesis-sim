//! God Mode: 12 Divine Powers (Bless, Heal, Afflict, Genius, Rain, Drought, Plague, Deer,
//! Wisdom, Migrate, Discord, Concord), Interactive Mortal Prayers, Divine Favour, and Aspect.
//! Owned in Wave 2B by `sim-war-mystic`.

use crate::id::{PersonId, PrayerId, TownId};
use crate::types::{CommandResult, GodPower};
use crate::world::SimWorld;

/// Daily mortal prayer generation and expiry.
pub fn step_day_prayers(world: &mut SimWorld) {
    let _ = world;
}

/// Executes one of the 12 God Mode divine powers at `tile` (or targeted person/town).
pub fn cast_god_power(
    world: &mut SimWorld,
    power: GodPower,
    tile: (u16, u16),
    target_person: Option<PersonId>,
    target_town: Option<TownId>,
) -> CommandResult {
    let _ = (world, power, tile, target_person, target_town);
    CommandResult::err("God powers implemented in Wave 2B by sim-war-mystic.")
}

/// Accepts or ignores an active mortal prayer request.
pub fn answer_prayer(world: &mut SimWorld, prayer_id: PrayerId, accept: bool) -> CommandResult {
    let _ = (world, prayer_id, accept);
    CommandResult::err("Prayer answering implemented in Wave 2B by sim-war-mystic.")
}
