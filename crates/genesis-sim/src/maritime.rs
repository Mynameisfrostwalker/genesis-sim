//! Persistent Shipyard-Built Ships (Fishing Boats, Trade Cogs, Explorer Caravels, War Galleys,
//! Troop Transports, Corsair Raiders), Ocean A* Sea Lanes, Naval Battles, Naval Blockades,
//! Overseas Colonies (empty-island priority + inherited tech + starter Wooden Pier), and Maturation.
//! Owned in Wave 2B by `sim-war-mystic`.

use crate::world::SimWorld;

/// Per-phase ship movement strictly on `is_ocean` tiles, naval engagements, blockades, and landings.
pub fn step_phase_ships(world: &mut SimWorld) {
    let _ = world;
}

/// Seasonal shipyard construction, explorer/colony launches, commerce raiding, and colonial autonomy.
pub fn step_season_maritime(world: &mut SimWorld) {
    let _ = world;
}
