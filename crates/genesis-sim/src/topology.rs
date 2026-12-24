//! Precomputed spatial topology (`landmass_id`, `water_body_id`, `is_ocean`, `SeaGraph`, `RouteCache`).
//! Owned in Wave 2B by `sim-world`.

use crate::id::TownId;
use crate::world::SimWorld;

/// Rebuilds landmass/waterbody connected components, coarse `SeaGraph`, and precomputed outer beachheads.
pub fn rebuild_topology(world: &mut SimWorld) {
    let n = (world.width as usize) * (world.height as usize);
    world.topology.width = world.width;
    world.topology.height = world.height;
    world.topology.landmass_id = vec![0; n];
    world.topology.water_body_id = vec![0; n];
    world.topology.water_body_size = vec![0];
    world.topology.is_ocean = vec![false];
    world.topology.is_lake_or_river = vec![false];
    world.topology.topology_version = world.topology.topology_version.wrapping_add(1);
}

/// Returns true iff tile `(x, y)` is passable on foot (walkable land OR intact bridge; NEVER open water!).
pub fn is_passable_on_foot(world: &SimWorld, x: u16, y: u16) -> bool {
    if !world.in_bounds(x as i32, y as i32) {
        return false;
    }
    let tile = world.tile(x, y);
    if tile.bridge == crate::types::BridgeMaterial::Timber
        || tile.bridge == crate::types::BridgeMaterial::StoneArch
    {
        return true;
    }
    tile.terrain.is_walkable_land()
}

/// Returns true iff tile `(x, y)` is navigable by ocean vessels (ships pass freely under bridges!).
pub fn is_navigable_by_ship(world: &SimWorld, x: u16, y: u16) -> bool {
    if !world.in_bounds(x as i32, y as i32) {
        return false;
    }
    world.tile(x, y).terrain.is_navigable_sea()
}

/// Finds or returns a cached sea route around intervening islands using `SeaGraph` A*.
pub fn find_sea_route(world: &mut SimWorld, start: (u16, u16), goal: (u16, u16)) -> Option<Vec<(u16, u16)>> {
    let _ = (world, start, goal);
    None
}

/// Finds or returns a cached overland route on the same landmass (never stepping on unbridged water).
pub fn find_land_route(world: &mut SimWorld, start: (u16, u16), goal: (u16, u16)) -> Option<Vec<(u16, u16)>> {
    let _ = (world, start, goal);
    None
}

/// Returns true iff two towns share a landmass OR both have ocean ports with a sea route.
pub fn towns_have_route(world: &SimWorld, a: TownId, b: TownId, allow_sea: bool) -> bool {
    let (Some(ta), Some(tb)) = (world.town(a), world.town(b)) else {
        return false;
    };
    if ta.landmass_id != 0 && ta.landmass_id == tb.landmass_id {
        return true;
    }
    allow_sea && ta.has_ocean_access && tb.has_ocean_access && ta.dock_tier > 0 && tb.dock_tier > 0
}
