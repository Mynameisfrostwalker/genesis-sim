//! Delayed Carrier-Driven Information & Fog-of-Knowledge, Alliances, Defensive Pacts,
//! Betrothals/Marriages, Diplomatic Hostages, House-Level Memory & Blood Feuds, and Envoys.
//! Owned in Wave 2B by `sim-politics`.

use crate::id::TownId;
use crate::world::SimWorld;

/// Amortized daily diplomacy bucket (`town_idx % 8 == bucket`).
pub fn step_day_bucket(world: &mut SimWorld, bucket: usize) {
    let _ = (world, bucket);
}

/// Single-source-of-truth interaction gate enforcing Fog-of-Knowledge & physical reachability:
/// two towns cannot trade, ally, marry, or declare war unless they actually know of each other
/// (via physical scout/ship/envoy contact or war) and share land or sea connectivity.
pub fn can_towns_interact(
    world: &SimWorld,
    town_a: TownId,
    town_b: TownId,
    is_sea_enabled: bool,
    is_war_diplomacy: bool,
) -> bool {
    if town_a == town_b {
        return true;
    }
    let (Some(a), Some(b)) = (world.town(town_a), world.town(town_b)) else {
        return false;
    };
    if !a.alive || !b.alive {
        return false;
    }
    let mutually_known = a.known_towns.contains(&town_b)
        && (is_war_diplomacy || b.known_towns.contains(&town_a));
    if !mutually_known {
        return false;
    }
    let same_landmass = a.landmass_id != 0 && a.landmass_id == b.landmass_id;
    if same_landmass {
        return true;
    }
    is_sea_enabled && a.has_ocean_access && b.has_ocean_access
}
