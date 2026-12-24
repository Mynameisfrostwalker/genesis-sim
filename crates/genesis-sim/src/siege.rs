//! Hard Siege Lockdown, Granary Stores, Starvation, Siege Plague, Bread Riots,
//! Open-Harbour Sea Supply vs Naval Blockades, and Breach/Surrender Resolution.
//! Owned in Wave 2B by `sim-war-mystic`.

use crate::id::WarId;
use crate::world::SimWorld;

/// Daily siege tick: drains granary stores, tests naval blockades, advances breach progress
/// (strictly faster with Siegecraft engines), handles starvation/riots, and resolves town capture.
pub fn step_day_sieges(world: &mut SimWorld) {
    let _ = world;
}

/// Atomically lifts all sieges associated with `war_id` and clears `Town::under_siege`.
pub fn lift_sieges_for_war(world: &mut SimWorld, war_id: WarId) {
    world.sieges.retain(|s| s.war_id != war_id);
    for town in &mut world.towns {
        if town.under_siege == Some(war_id) {
            town.under_siege = None;
            town.blockaded_by = None;
        }
    }
}
