//! Precomputed spatial topology (`landmass_id`, `water_body_id`, `is_ocean`, `SeaGraph`, `RouteCache`).
//! Owned in Wave 2B by `sim-world`.
//!
//! Strictly deterministic (`Vec` / `BTreeMap` / `BTreeSet` / `BinaryHeap` — zero `HashMap`/`HashSet`).

use crate::id::TownId;
use crate::types::{
    BridgeMaterial, SeaGraph, TerrainKind, WallKind, LAKE_MIN_TILES, OCEAN_MIN_TILES,
};
use crate::world::SimWorld;
use std::cmp::Reverse;
use std::collections::{BinaryHeap, VecDeque};

const COARSE_CELL_SIZE: u16 = 4;
const CARDINAL_DIRS: [(i32, i32); 4] = [(0, -1), (1, 0), (0, 1), (-1, 0)];

/// Returns true iff `wall` is a solid defensive wall blocking foot pathfinding
/// (while `Gatehouse` and `WaterGate` remain open passages!).
#[inline]
pub fn is_solid_wall(wall: WallKind) -> bool {
    matches!(
        wall,
        WallKind::TimberPalisade | WallKind::StoneWall | WallKind::Watchtower
    )
}

/// Returns true iff the underlying terrain or an intact bridge supports foot travel
/// (ignoring solid wall rings — used for landmass connectivity so walls don't fragment continents).
#[inline]
pub fn is_walkable_terrain_or_bridge(world: &SimWorld, x: u16, y: u16) -> bool {
    if !world.in_bounds(x as i32, y as i32) {
        return false;
    }
    let tile = world.tile(x, y);
    if matches!(tile.bridge, BridgeMaterial::Timber | BridgeMaterial::StoneArch) {
        return true;
    }
    tile.terrain.is_walkable_land()
}

/// Rebuilds landmass/waterbody connected components, coarse `SeaGraph`, cached town metadata
/// (`landmass_id`, `has_ocean_access`, `has_fishing_water`, `port_tile`), outside-wall
/// coastal landing beachheads (`outer_beachheads`), and contiguous BFS `territory_owner`.
pub fn rebuild_topology(world: &mut SimWorld) {
    let w = world.width as usize;
    let h = world.height as usize;
    let n = w * h;
    if n == 0 || world.tiles.len() != n {
        return;
    }

    // 1. Landmass flood fill (4-connected walkable land + intact bridges).
    let mut landmass_id = vec![0u16; n];
    let mut next_land_id: u16 = 0;
    let mut queue: VecDeque<(u16, u16)> = VecDeque::with_capacity(256);

    for y in 0..world.height {
        for x in 0..world.width {
            let idx = (y as usize) * w + (x as usize);
            if landmass_id[idx] != 0 || !is_walkable_terrain_or_bridge(world, x, y) {
                continue;
            }
            next_land_id = next_land_id.saturating_add(1);
            landmass_id[idx] = next_land_id;
            queue.clear();
            queue.push_back((x, y));

            while let Some((cx, cy)) = queue.pop_front() {
                for (dx, dy) in CARDINAL_DIRS {
                    let nx = cx as i32 + dx;
                    let ny = cy as i32 + dy;
                    if !world.in_bounds(nx, ny) {
                        continue;
                    }
                    let (ux, uy) = (nx as u16, ny as u16);
                    let nidx = (uy as usize) * w + (ux as usize);
                    if landmass_id[nidx] == 0 && is_walkable_terrain_or_bridge(world, ux, uy) {
                        landmass_id[nidx] = next_land_id;
                        queue.push_back((ux, uy));
                    }
                }
            }
        }
    }

    // 2. Water-body flood fill:
    //    Pass A: Sea basins (`DeepOcean | ShallowWater`) — kept distinct from inland rivers/lakes
    //            so narrow rivers feeding into the coast never mark inland towns as ocean ports!
    //    Pass B: Freshwater bodies (`River | Lake`) — rivers and lakes >= 12 tiles support fishing.
    let mut water_body_id = vec![0u16; n];
    let mut water_body_size: Vec<u32> = vec![0];
    let mut is_ocean: Vec<bool> = vec![false];
    let mut is_lake_or_river: Vec<bool> = vec![false];
    let mut next_water_id: u16 = 0;

    // Pass A: DeepOcean & ShallowWater basins
    for y in 0..world.height {
        for x in 0..world.width {
            let idx = (y as usize) * w + (x as usize);
            if water_body_id[idx] != 0 {
                continue;
            }
            let t = world.tiles[idx].terrain;
            if !matches!(t, TerrainKind::DeepOcean | TerrainKind::ShallowWater) {
                continue;
            }
            next_water_id = next_water_id.saturating_add(1);
            water_body_id[idx] = next_water_id;
            queue.clear();
            queue.push_back((x, y));

            let mut size: u32 = 0;
            let mut touches_border = false;
            let mut has_deep = false;

            while let Some((cx, cy)) = queue.pop_front() {
                size += 1;
                if cx == 0 || cy == 0 || cx + 1 == world.width || cy + 1 == world.height {
                    touches_border = true;
                }
                let ct = world.tiles[(cy as usize) * w + (cx as usize)].terrain;
                if ct == TerrainKind::DeepOcean {
                    has_deep = true;
                }
                for (dx, dy) in CARDINAL_DIRS {
                    let nx = cx as i32 + dx;
                    let ny = cy as i32 + dy;
                    if !world.in_bounds(nx, ny) {
                        continue;
                    }
                    let (ux, uy) = (nx as u16, ny as u16);
                    let nidx = (uy as usize) * w + (ux as usize);
                    if water_body_id[nidx] == 0 {
                        let nt = world.tiles[nidx].terrain;
                        if matches!(nt, TerrainKind::DeepOcean | TerrainKind::ShallowWater) {
                            water_body_id[nidx] = next_water_id;
                            queue.push_back((ux, uy));
                        }
                    }
                }
            }

            let ocean_flag = size >= OCEAN_MIN_TILES && (touches_border || has_deep);
            let lake_flag = ocean_flag || size >= LAKE_MIN_TILES;
            water_body_size.push(size);
            is_ocean.push(ocean_flag);
            is_lake_or_river.push(lake_flag);
        }
    }

    // Pass B: River & Lake freshwater bodies
    for y in 0..world.height {
        for x in 0..world.width {
            let idx = (y as usize) * w + (x as usize);
            if water_body_id[idx] != 0 {
                continue;
            }
            let t = world.tiles[idx].terrain;
            if !matches!(t, TerrainKind::River | TerrainKind::Lake) {
                continue;
            }
            next_water_id = next_water_id.saturating_add(1);
            water_body_id[idx] = next_water_id;
            queue.clear();
            queue.push_back((x, y));

            let mut size: u32 = 0;
            let mut has_river = false;

            while let Some((cx, cy)) = queue.pop_front() {
                size += 1;
                if world.tiles[(cy as usize) * w + (cx as usize)].terrain == TerrainKind::River {
                    has_river = true;
                }
                for (dx, dy) in CARDINAL_DIRS {
                    let nx = cx as i32 + dx;
                    let ny = cy as i32 + dy;
                    if !world.in_bounds(nx, ny) {
                        continue;
                    }
                    let (ux, uy) = (nx as u16, ny as u16);
                    let nidx = (uy as usize) * w + (ux as usize);
                    if water_body_id[nidx] == 0 {
                        let nt = world.tiles[nidx].terrain;
                        if matches!(nt, TerrainKind::River | TerrainKind::Lake) {
                            water_body_id[nidx] = next_water_id;
                            queue.push_back((ux, uy));
                        }
                    }
                }
            }

            water_body_size.push(size);
            is_ocean.push(false);
            is_lake_or_river.push(has_river || size >= LAKE_MIN_TILES);
        }
    }

    // 3. Build coarse 4x4 navigable SeaGraph (strictly `is_ocean` tiles).
    let cols = world.width.div_ceil(COARSE_CELL_SIZE);
    let rows = world.height.div_ceil(COARSE_CELL_SIZE);
    let cell_count = (cols as usize) * (rows as usize);
    let mut navigable = vec![false; cell_count];
    let mut cell_anchor = vec![(0u16, 0u16); cell_count];

    for cy in 0..rows {
        for cx in 0..cols {
            let x0 = cx * COARSE_CELL_SIZE;
            let y0 = cy * COARSE_CELL_SIZE;
            let x1 = (x0 + COARSE_CELL_SIZE).min(world.width);
            let y1 = (y0 + COARSE_CELL_SIZE).min(world.height);

            // Prefer the ocean tile closest to the center of the 4x4 cell.
            let mid_x = (x0 + x1) / 2;
            let mid_y = (y0 + y1) / 2;
            let mut best: Option<(u32, (u16, u16))> = None;

            for ty in y0..y1 {
                for tx in x0..x1 {
                    let wid = water_body_id[(ty as usize) * w + (tx as usize)] as usize;
                    if wid != 0 && is_ocean.get(wid).copied().unwrap_or(false) {
                        let d = tx.abs_diff(mid_x) as u32 + ty.abs_diff(mid_y) as u32;
                        if best.is_none_or(|(bd, _)| d < bd) {
                            best = Some((d, (tx, ty)));
                        }
                    }
                }
            }
            if let Some((_, anchor)) = best {
                let cidx = (cy as usize) * (cols as usize) + (cx as usize);
                navigable[cidx] = true;
                cell_anchor[cidx] = anchor;
            }
        }
    }

    world.topology.width = world.width;
    world.topology.height = world.height;
    world.topology.landmass_id = landmass_id;
    world.topology.water_body_id = water_body_id;
    world.topology.water_body_size = water_body_size;
    world.topology.is_ocean = is_ocean;
    world.topology.is_lake_or_river = is_lake_or_river;
    world.topology.sea_graph = SeaGraph {
        cell_size: COARSE_CELL_SIZE,
        cols,
        rows,
        navigable,
        cell_anchor,
    };
    world.topology.route_cache.sea_routes.clear();
    world.topology.route_cache.land_routes.clear();
    world.topology.route_cache.outer_beachheads.clear();
    world.topology.topology_version = world.topology.topology_version.wrapping_add(1);

    // 4. Synchronize per-town spatial connectivity & precompute outside-wall beachheads.
    let town_ids: Vec<TownId> = world.towns.iter().map(|t| t.id).collect();
    for tid in town_ids {
        sync_town_topology_fields(world, tid);
    }

    // 5. Recompute contiguous multi-source BFS territory ownership grid.
    recompute_territory_owner(world);
}

/// Recomputes `SimWorld::territory_owner` (and syncs `Tile::owner_town`) via bounded
/// multi-source Dijkstra/BFS weighted by `(pop + dev/2 + wall_tier * 15)` up to radius `12..=24`,
/// stopping at `DeepOcean`, `ShallowWater`, and impassable `Mountain` peaks.
pub fn recompute_territory_owner(world: &mut SimWorld) {
    let w = world.width as usize;
    let h = world.height as usize;
    let n = w * h;
    if n == 0 || world.tiles.len() != n {
        return;
    }

    let mut owner: Vec<Option<TownId>> = vec![None; n];
    let mut best_cost: Vec<u32> = vec![u32::MAX; n];
    // Deterministic min-heap: (weighted_cost, step_dist, town_id.0, y, x)
    let mut heap: BinaryHeap<Reverse<(u32, u16, u32, u16, u16)>> = BinaryHeap::new();
    let mut max_radius_by_town: Vec<u16> = vec![12; world.towns.len()];
    let mut step_weight_by_town: Vec<u32> = vec![100; world.towns.len()];

    for town in &world.towns {
        if !town.alive {
            continue;
        }
        let (cx, cy) = town.center;
        if !world.in_bounds(cx as i32, cy as i32) {
            continue;
        }
        let pop = town.residents.len() as u32;
        let influence = pop + (town.development as u32) / 2 + (town.wall_tier as u32) * 15;
        let max_r = (12 + influence / 10).clamp(12, 24) as u16;
        // Higher influence -> lower per-tile cost so grand cities push borders gracefully
        let step_w = 120u32.saturating_sub((influence / 3).min(55)).max(55);
        max_radius_by_town[town.id.index()] = max_r;
        step_weight_by_town[town.id.index()] = step_w;

        let idx = (cy as usize) * w + (cx as usize);
        best_cost[idx] = 0;
        owner[idx] = Some(town.id);
        heap.push(Reverse((0, 0, town.id.0, cy, cx)));
    }

    while let Some(Reverse((cur_cost, steps, tid_raw, cy, cx))) = heap.pop() {
        let idx = (cy as usize) * w + (cx as usize);
        if cur_cost > best_cost[idx] {
            continue;
        }
        let tid = TownId(tid_raw);
        let max_r = max_radius_by_town[tid.index()];
        if steps >= max_r {
            continue;
        }
        let step_w = step_weight_by_town[tid.index()];

        for (dx, dy) in CARDINAL_DIRS {
            let nx = cx as i32 + dx;
            let ny = cy as i32 + dy;
            if !world.in_bounds(nx, ny) {
                continue;
            }
            let (ux, uy) = (nx as u16, ny as u16);
            let nidx = (uy as usize) * w + (ux as usize);
            let t = world.tiles[nidx].terrain;
            if matches!(
                t,
                TerrainKind::DeepOcean | TerrainKind::ShallowWater | TerrainKind::Mountain
            ) {
                continue;
            }
            let terrain_mult = match t {
                TerrainKind::River | TerrainKind::Lake => 135,
                TerrainKind::Hills | TerrainKind::MountainPass | TerrainKind::Marsh => 120,
                _ => 100,
            };
            let next_cost = cur_cost.saturating_add((step_w * terrain_mult) / 100);
            if next_cost < best_cost[nidx] {
                best_cost[nidx] = next_cost;
                owner[nidx] = Some(tid);
                heap.push(Reverse((next_cost, steps + 1, tid_raw, uy, ux)));
            }
        }
    }

    for i in 0..n {
        world.tiles[i].owner_town = owner[i];
    }
    world.territory_owner = owner;
}

/// Incremental helper invoked whenever bridges, canals, or town walls change.
/// Avoids redundant full-map landmass/water/SeaGraph flood-fills when geometry is already built,
/// keeping cached ocean routes intact (ships pass under bridges!) while refreshing land routes,
/// town beachheads, and territory ownership.
pub fn invalidate_and_rebuild_incremental(world: &mut SimWorld) {
    let n = world.tiles.len();
    if world.topology.landmass_id.len() != n || world.topology.water_body_id.len() != n {
        rebuild_topology(world);
        return;
    }
    world.topology.topology_version = world.topology.topology_version.saturating_add(1);
    world.topology.route_cache.land_routes.clear();
    world.topology.route_cache.outer_beachheads.clear();

    let town_ids: Vec<TownId> = world.towns.iter().map(|t| t.id).collect();
    for tid in town_ids {
        sync_town_topology_fields(world, tid);
    }
    recompute_territory_owner(world);
}

fn sync_town_topology_fields(world: &mut SimWorld, town_id: TownId) {
    let Some((center, alive, wall_tiles_snapshot, old_port)) = world
        .town(town_id)
        .map(|t| (t.center, t.alive, t.wall_tiles.clone(), t.port_tile))
    else {
        return;
    };
    if !alive {
        return;
    }

    let mut land_id = landmass_at(world, center.0, center.1);
    if land_id == 0 {
        if let Some((wx, wy)) = nearest_walkable_tile(world, center, 4) {
            land_id = landmass_at(world, wx, wy);
        }
    }

    // Determine real ocean access (strictly `is_ocean`, NEVER inland lake/river/puddle)
    // and real fishing water (`is_ocean || is_lake_or_river`, NEVER a <12 tile puddle!).
    let mut best_port: Option<(u32, (u16, u16))> = None;
    let mut has_fishing = false;

    // If an existing port tile is still valid ocean adjacent to town's landmass within radius 6, keep it.
    if let Some((px, py)) = old_port {
        let dist = px.abs_diff(center.0).max(py.abs_diff(center.1));
        if dist <= 6 && is_ocean_tile(world, px, py) && tile_touches_landmass(world, px, py, land_id) {
            best_port = Some((0, (px, py)));
        }
    }

    let search_r: i32 = 5;
    for dy in -search_r..=search_r {
        for dx in -search_r..=search_r {
            let nx = center.0 as i32 + dx;
            let ny = center.1 as i32 + dy;
            if !world.in_bounds(nx, ny) {
                continue;
            }
            let (ux, uy) = (nx as u16, ny as u16);
            let d2 = (dx * dx + dy * dy) as u32;
            if d2 > 28 {
                continue;
            }
            if is_fishing_water_tile(world, ux, uy) {
                has_fishing = true;
            }
            if best_port.is_none_or(|(bd, _)| d2 < bd)
                && is_ocean_tile(world, ux, uy)
                && tile_touches_landmass(world, ux, uy, land_id)
            {
                best_port = Some((d2, (ux, uy)));
            }
        }
    }

    let port_tile = best_port.map(|(_, p)| p);
    let has_ocean = port_tile.is_some();
    if has_ocean {
        has_fishing = true;
    }

    // Compute outside-wall coastal beachheads strictly outside any fortification ring.
    let mut beachheads: Vec<(u16, u16)> = Vec::new();
    if let Some((px, py)) = port_tile {
        let port_wid = water_body_at(world, px, py);
        let wall_radius = if wall_tiles_snapshot.is_empty() {
            2u16
        } else {
            wall_tiles_snapshot
                .iter()
                .map(|&(wx, wy)| wx.abs_diff(center.0).max(wy.abs_diff(center.1)))
                .max()
                .unwrap_or(3)
        };

        let mut candidates: Vec<(u32, (u16, u16))> = Vec::new();
        let beach_r: i32 = (wall_radius as i32 + 8).min(14);
        for dy in -beach_r..=beach_r {
            for dx in -beach_r..=beach_r {
                let nx = center.0 as i32 + dx;
                let ny = center.1 as i32 + dy;
                if !world.in_bounds(nx, ny) {
                    continue;
                }
                let (ux, uy) = (nx as u16, ny as u16);
                let cheb = ux.abs_diff(center.0).max(uy.abs_diff(center.1));
                if cheb <= wall_radius {
                    continue;
                }
                if !is_passable_on_foot(world, ux, uy) {
                    continue;
                }
                if land_id != 0 && landmass_at(world, ux, uy) != land_id {
                    continue;
                }
                let tile = world.tile(ux, uy);
                if tile.wall != WallKind::None || tile.building.is_some() {
                    continue;
                }
                if wall_tiles_snapshot.contains(&(ux, uy)) {
                    continue;
                }
                // Must be adjacent to the same navigable ocean body.
                let touches_same_ocean = CARDINAL_DIRS.iter().any(|&(ox, oy)| {
                    let ax = ux as i32 + ox;
                    let ay = uy as i32 + oy;
                    world.in_bounds(ax, ay)
                        && is_ocean_tile(world, ax as u16, ay as u16)
                        && (port_wid == 0 || water_body_at(world, ax as u16, ay as u16) == port_wid)
                });
                if touches_same_ocean {
                    let d2 = (dx * dx + dy * dy) as u32;
                    candidates.push((d2, (ux, uy)));
                }
            }
        }
        candidates.sort_by_key(|&(d2, pos)| (d2, pos.1, pos.0));
        for (_, pos) in candidates.into_iter().take(16) {
            beachheads.push(pos);
        }
    }

    if let Some(town) = world.town_mut(town_id) {
        town.landmass_id = land_id;
        town.has_ocean_access = has_ocean;
        town.has_fishing_water = has_fishing;
        town.port_tile = port_tile;
        if !has_ocean {
            town.dock_tier = 0;
        }
        if !has_fishing && town.camp_label.eq_ignore_ascii_case("Fishing camp") {
            town.camp_label = "Foraging camp".to_string();
        }
    }
    if !beachheads.is_empty() {
        world
            .topology
            .route_cache
            .outer_beachheads
            .insert(town_id, beachheads);
    }
}

/// Returns true iff tile `(x, y)` is passable on foot (walkable land OR intact bridge,
/// strictly blocking solid `TimberPalisade`/`StoneWall`/`Watchtower` tiles so foot units
/// route through `Gatehouse` passages while boats pass under `WaterGate`s!).
#[inline]
pub fn is_passable_on_foot(world: &SimWorld, x: u16, y: u16) -> bool {
    if !world.in_bounds(x as i32, y as i32) {
        return false;
    }
    let tile = world.tile(x, y);
    if is_solid_wall(tile.wall) {
        return false;
    }
    if matches!(tile.bridge, BridgeMaterial::Timber | BridgeMaterial::StoneArch) {
        return true;
    }
    tile.terrain.is_walkable_land()
}

/// Returns true iff tile `(x, y)` is navigable by ocean vessels (ships pass freely under bridges!).
#[inline]
pub fn is_navigable_by_ship(world: &SimWorld, x: u16, y: u16) -> bool {
    if !world.in_bounds(x as i32, y as i32) {
        return false;
    }
    if !world.topology.water_body_id.is_empty() {
        return is_ocean_tile(world, x, y);
    }
    world.tile(x, y).terrain.is_navigable_sea()
}

#[inline]
pub fn landmass_at(world: &SimWorld, x: u16, y: u16) -> u16 {
    if !world.in_bounds(x as i32, y as i32) {
        return 0;
    }
    let idx = world.tile_idx(x, y);
    world.topology.landmass_id.get(idx).copied().unwrap_or(0)
}

#[inline]
pub fn water_body_at(world: &SimWorld, x: u16, y: u16) -> u16 {
    if !world.in_bounds(x as i32, y as i32) {
        return 0;
    }
    let idx = world.tile_idx(x, y);
    world.topology.water_body_id.get(idx).copied().unwrap_or(0)
}

#[inline]
pub fn is_ocean_tile(world: &SimWorld, x: u16, y: u16) -> bool {
    let wid = water_body_at(world, x, y) as usize;
    wid != 0 && world.topology.is_ocean.get(wid).copied().unwrap_or(false)
}

#[inline]
pub fn is_fishing_water_tile(world: &SimWorld, x: u16, y: u16) -> bool {
    let wid = water_body_at(world, x, y) as usize;
    wid != 0
        && (world.topology.is_ocean.get(wid).copied().unwrap_or(false)
            || world
                .topology
                .is_lake_or_river
                .get(wid)
                .copied()
                .unwrap_or(false))
}

pub fn tile_touches_landmass(world: &SimWorld, x: u16, y: u16, land_id: u16) -> bool {
    for (dx, dy) in CARDINAL_DIRS {
        let nx = x as i32 + dx;
        let ny = y as i32 + dy;
        if world.in_bounds(nx, ny) {
            let (ux, uy) = (nx as u16, ny as u16);
            if is_passable_on_foot(world, ux, uy)
                && (land_id == 0 || landmass_at(world, ux, uy) == land_id)
            {
                return true;
            }
        }
    }
    false
}

/// Finds nearest walkable land tile within `radius` of `center`.
pub fn nearest_walkable_tile(world: &SimWorld, center: (u16, u16), radius: u16) -> Option<(u16, u16)> {
    if is_passable_on_foot(world, center.0, center.1) {
        return Some(center);
    }
    let r = radius as i32;
    let mut best: Option<(u32, (u16, u16))> = None;
    for dy in -r..=r {
        for dx in -r..=r {
            let nx = center.0 as i32 + dx;
            let ny = center.1 as i32 + dy;
            if !world.in_bounds(nx, ny) {
                continue;
            }
            let (ux, uy) = (nx as u16, ny as u16);
            if is_passable_on_foot(world, ux, uy) {
                let d2 = (dx * dx + dy * dy) as u32;
                if best.is_none_or(|(bd, bp)| (d2, uy, ux) < (bd, bp.1, bp.0)) {
                    best = Some((d2, (ux, uy)));
                }
            }
        }
    }
    best.map(|(_, p)| p)
}

/// Finds nearest `is_ocean` tile within `radius` of `center`.
pub fn nearest_ocean_tile(world: &SimWorld, center: (u16, u16), radius: u16) -> Option<(u16, u16)> {
    if is_ocean_tile(world, center.0, center.1) {
        return Some(center);
    }
    let r = radius as i32;
    let mut best: Option<(u32, (u16, u16))> = None;
    for dy in -r..=r {
        for dx in -r..=r {
            let nx = center.0 as i32 + dx;
            let ny = center.1 as i32 + dy;
            if !world.in_bounds(nx, ny) {
                continue;
            }
            let (ux, uy) = (nx as u16, ny as u16);
            if is_ocean_tile(world, ux, uy) {
                let d2 = (dx * dx + dy * dy) as u32;
                if best.is_none_or(|(bd, bp)| (d2, uy, ux) < (bd, bp.1, bp.0)) {
                    best = Some((d2, (ux, uy)));
                }
            }
        }
    }
    best.map(|(_, p)| p)
}

/// Returns precomputed outside-wall coastal landing tiles for an amphibious invasion of `town_id`.
pub fn outer_landing_tiles_for(world: &SimWorld, town_id: TownId) -> Vec<(u16, u16)> {
    world
        .topology
        .route_cache
        .outer_beachheads
        .get(&town_id)
        .cloned()
        .unwrap_or_default()
}

/// Checks whether two adjacent coarse `4x4` SeaGraph cells share at least one contiguous ocean edge.
fn coarse_cells_ocean_connected(
    world: &SimWorld,
    c1: (u16, u16),
    c2: (u16, u16),
    target_wid: u16,
) -> bool {
    let cs = world.topology.sea_graph.cell_size.max(1);
    if c1.0 + 1 == c2.0 && c1.1 == c2.1 {
        let bx = (c2.0 * cs).min(world.width.saturating_sub(1));
        if bx == 0 {
            return false;
        }
        let y0 = c1.1 * cs;
        let y1 = (y0 + cs).min(world.height);
        for y in y0..y1 {
            if water_body_at(world, bx - 1, y) == target_wid
                && water_body_at(world, bx, y) == target_wid
            {
                return true;
            }
        }
        false
    } else if c2.0 + 1 == c1.0 && c1.1 == c2.1 {
        coarse_cells_ocean_connected(world, c2, c1, target_wid)
    } else if c1.1 + 1 == c2.1 && c1.0 == c2.0 {
        let by = (c2.1 * cs).min(world.height.saturating_sub(1));
        if by == 0 {
            return false;
        }
        let x0 = c1.0 * cs;
        let x1 = (x0 + cs).min(world.width);
        for x in x0..x1 {
            if water_body_at(world, x, by - 1) == target_wid
                && water_body_at(world, x, by) == target_wid
            {
                return true;
            }
        }
        false
    } else if c2.1 + 1 == c1.1 && c1.0 == c2.0 {
        coarse_cells_ocean_connected(world, c2, c1, target_wid)
    } else {
        false
    }
}

/// Finds a sea route strictly along contiguous `is_ocean` tiles around intervening islands
/// using the coarse `4x4` `SeaGraph` corridor A* followed by exact tile refinement.
pub fn find_sea_route(
    world: &mut SimWorld,
    start: (u16, u16),
    goal: (u16, u16),
) -> Option<Vec<(u16, u16)>> {
    world.topology.route_cache.total_searches =
        world.topology.route_cache.total_searches.saturating_add(1);

    let s = nearest_ocean_tile(world, start, 6)?;
    let g = nearest_ocean_tile(world, goal, 6)?;
    if s == g {
        return Some(vec![s]);
    }
    let swid = water_body_at(world, s.0, s.1);
    let gwid = water_body_at(world, g.0, g.1);
    if swid == 0 || swid != gwid {
        return None;
    }

    // Stage 1: Coarse 4x4 SeaGraph A* (~400-1120 cells, < 0.05 ms).
    let cs = world.topology.sea_graph.cell_size.max(1);
    let cols = world.topology.sea_graph.cols;
    let rows = world.topology.sea_graph.rows;
    if cols > 0 && rows > 0 {
        let sc = (s.0 / cs, s.1 / cs);
        let gc = (g.0 / cs, g.1 / cs);
        if let Some(corridor_cells) = coarse_sea_astar(world, sc, gc, swid) {
            // Stage 2: Tile-level A* strictly inside the coarse corridor (+1 cell margin).
            let mut allowed_cell = vec![false; (cols as usize) * (rows as usize)];
            for &(cx, cy) in &corridor_cells {
                for dy in -1i32..=1 {
                    for dx in -1i32..=1 {
                        let nx = cx as i32 + dx;
                        let ny = cy as i32 + dy;
                        if nx >= 0 && ny >= 0 && (nx as u16) < cols && (ny as u16) < rows {
                            allowed_cell[(ny as usize) * (cols as usize) + (nx as usize)] = true;
                        }
                    }
                }
            }
            if let Some(path) = tile_sea_astar(world, s, g, swid, Some(&allowed_cell), 6000) {
                return Some(path);
            }
        }
    }

    // Fallback: unrestricted tile-level A* on the same ocean body.
    if let Some(path) = tile_sea_astar(world, s, g, swid, None, 14_000) {
        return Some(path);
    }

    world.topology.route_cache.failed_searches =
        world.topology.route_cache.failed_searches.saturating_add(1);
    None
}

fn coarse_sea_astar(
    world: &SimWorld,
    start: (u16, u16),
    goal: (u16, u16),
    wid: u16,
) -> Option<Vec<(u16, u16)>> {
    let cols = world.topology.sea_graph.cols as usize;
    let rows = world.topology.sea_graph.rows as usize;
    let total = cols * rows;
    let sidx = (start.1 as usize) * cols + (start.0 as usize);
    let gidx = (goal.1 as usize) * cols + (goal.0 as usize);
    if sidx >= total || gidx >= total {
        return None;
    }

    let mut g_score = vec![u32::MAX; total];
    let mut came_from = vec![usize::MAX; total];
    let mut heap: BinaryHeap<Reverse<(u32, u32, usize)>> = BinaryHeap::new();

    g_score[sidx] = 0;
    let h0 = start.0.abs_diff(goal.0) as u32 + start.1.abs_diff(goal.1) as u32;
    heap.push(Reverse((h0, 0, sidx)));

    while let Some(Reverse((_, curr_g, cur))) = heap.pop() {
        if cur == gidx {
            let mut out = Vec::new();
            let mut k = cur;
            while k != usize::MAX {
                out.push(((k % cols) as u16, (k / cols) as u16));
                if k == sidx {
                    break;
                }
                k = came_from[k];
            }
            out.reverse();
            return Some(out);
        }
        if curr_g > g_score[cur] {
            continue;
        }
        let cx = (cur % cols) as u16;
        let cy = (cur / cols) as u16;
        for (dx, dy) in CARDINAL_DIRS {
            let nx = cx as i32 + dx;
            let ny = cy as i32 + dy;
            if nx < 0 || ny < 0 || nx >= cols as i32 || ny >= rows as i32 {
                continue;
            }
            let (ux, uy) = (nx as u16, ny as u16);
            let nidx = (uy as usize) * cols + (ux as usize);
            if !world.topology.sea_graph.navigable[nidx] {
                continue;
            }
            if !coarse_cells_ocean_connected(world, (cx, cy), (ux, uy), wid) {
                continue;
            }
            let ng = curr_g + 1;
            if ng < g_score[nidx] {
                g_score[nidx] = ng;
                came_from[nidx] = cur;
                let h = ux.abs_diff(goal.0) as u32 + uy.abs_diff(goal.1) as u32;
                heap.push(Reverse((ng + h, ng, nidx)));
            }
        }
    }
    None
}

fn tile_sea_astar(
    world: &SimWorld,
    start: (u16, u16),
    goal: (u16, u16),
    wid: u16,
    allowed_cells: Option<&[bool]>,
    max_expansions: usize,
) -> Option<Vec<(u16, u16)>> {
    // Use compact bounding box when searching inside a coarse corridor (10-30x smaller allocation!)
    let (bx0, by0, bx1, by1) = if allowed_cells.is_some() {
        let pad = 18u16;
        (
            start.0.min(goal.0).saturating_sub(pad),
            start.1.min(goal.1).saturating_sub(pad),
            (start.0.max(goal.0) + pad).min(world.width.saturating_sub(1)),
            (start.1.max(goal.1) + pad).min(world.height.saturating_sub(1)),
        )
    } else {
        (
            0,
            0,
            world.width.saturating_sub(1),
            world.height.saturating_sub(1),
        )
    };
    let bw = (bx1 - bx0 + 1) as usize;
    let bh = (by1 - by0 + 1) as usize;
    let bn = bw * bh;
    let w = world.width as usize;
    let cs = world.topology.sea_graph.cell_size.max(1) as usize;
    let cols = world.topology.sea_graph.cols as usize;

    let to_local = |x: u16, y: u16| -> usize {
        ((y - by0) as usize) * bw + ((x - bx0) as usize)
    };
    let sidx = to_local(start.0, start.1);
    let gidx = to_local(goal.0, goal.1);

    let mut g_score = vec![u32::MAX; bn];
    let mut came_from = vec![usize::MAX; bn];
    let mut heap: BinaryHeap<Reverse<(u32, u32, usize)>> = BinaryHeap::new();

    g_score[sidx] = 0;
    let h0 = start.0.abs_diff(goal.0) as u32 + start.1.abs_diff(goal.1) as u32;
    heap.push(Reverse((h0, 0, sidx)));

    let mut expansions = 0usize;
    while let Some(Reverse((_, curr_g, cur))) = heap.pop() {
        if cur == gidx {
            let mut out = Vec::new();
            let mut k = cur;
            while k != usize::MAX {
                let lx = (k % bw) as u16 + bx0;
                let ly = (k / bw) as u16 + by0;
                out.push((lx, ly));
                if k == sidx {
                    break;
                }
                k = came_from[k];
            }
            out.reverse();
            return Some(out);
        }
        if curr_g > g_score[cur] {
            continue;
        }
        expansions += 1;
        if expansions > max_expansions {
            break;
        }
        let cx = (cur % bw) as u16 + bx0;
        let cy = (cur / bw) as u16 + by0;

        for (dx, dy) in CARDINAL_DIRS {
            let nx = cx as i32 + dx;
            let ny = cy as i32 + dy;
            if nx < bx0 as i32 || ny < by0 as i32 || nx > bx1 as i32 || ny > by1 as i32 {
                continue;
            }
            let (ux, uy) = (nx as u16, ny as u16);
            let widx = (uy as usize) * w + (ux as usize);
            if world.topology.water_body_id[widx] != wid {
                continue;
            }
            if let Some(mask) = allowed_cells {
                let cidx = ((uy as usize) / cs) * cols + ((ux as usize) / cs);
                if !mask.get(cidx).copied().unwrap_or(false) {
                    continue;
                }
            }
            let nidx = to_local(ux, uy);
            let ng = curr_g + 1;
            if ng < g_score[nidx] {
                g_score[nidx] = ng;
                came_from[nidx] = cur;
                let h = ux.abs_diff(goal.0) as u32 + uy.abs_diff(goal.1) as u32;
                heap.push(Reverse((ng + h, ng, nidx)));
            }
        }
    }
    None
}

/// Finds an overland route strictly on the same landmass (never stepping on unbridged water
/// or solid wall tiles!). Uses a compact bounding-box fast pass before full-map fallback.
pub fn find_land_route(
    world: &mut SimWorld,
    start: (u16, u16),
    goal: (u16, u16),
) -> Option<Vec<(u16, u16)>> {
    world.topology.route_cache.total_searches =
        world.topology.route_cache.total_searches.saturating_add(1);

    let s = nearest_walkable_tile(world, start, 3)?;
    let g = nearest_walkable_tile(world, goal, 3)?;
    if s == g {
        return Some(vec![s]);
    }
    let sl = landmass_at(world, s.0, s.1);
    let gl = landmass_at(world, g.0, g.1);
    if sl == 0 || sl != gl {
        return None;
    }

    // Fast bounded pass (margin 16 tiles around start..goal -> 10-25x smaller allocation!)
    let pad = 16u16;
    let bx0 = s.0.min(g.0).saturating_sub(pad);
    let by0 = s.1.min(g.1).saturating_sub(pad);
    let bx1 = (s.0.max(g.0) + pad).min(world.width.saturating_sub(1));
    let by1 = (s.1.max(g.1) + pad).min(world.height.saturating_sub(1));
    if let Some(path) = land_astar_boxed(world, s, g, sl, (bx0, by0, bx1, by1), 5000) {
        return Some(path);
    }

    // Full-map fallback for winding peninsulas or mountain-spine detours
    if let Some(path) = land_astar_boxed(
        world,
        s,
        g,
        sl,
        (0, 0, world.width.saturating_sub(1), world.height.saturating_sub(1)),
        12_000,
    ) {
        return Some(path);
    }

    world.topology.route_cache.failed_searches =
        world.topology.route_cache.failed_searches.saturating_add(1);
    None
}

fn land_astar_boxed(
    world: &SimWorld,
    s: (u16, u16),
    g: (u16, u16),
    sl: u16,
    bounds: (u16, u16, u16, u16),
    max_expansions: usize,
) -> Option<Vec<(u16, u16)>> {
    let (bx0, by0, bx1, by1) = bounds;
    let bw = (bx1 - bx0 + 1) as usize;
    let bh = (by1 - by0 + 1) as usize;
    let bn = bw * bh;
    let w = world.width as usize;

    let to_local = |x: u16, y: u16| -> usize {
        ((y - by0) as usize) * bw + ((x - bx0) as usize)
    };
    let sidx = to_local(s.0, s.1);
    let gidx = to_local(g.0, g.1);

    let mut g_score = vec![u32::MAX; bn];
    let mut came_from = vec![usize::MAX; bn];
    let mut heap: BinaryHeap<Reverse<(u32, u32, usize)>> = BinaryHeap::new();

    g_score[sidx] = 0;
    let h0 = (s.0.abs_diff(g.0) as u32 + s.1.abs_diff(g.1) as u32) * 2;
    heap.push(Reverse((h0, 0, sidx)));

    let mut expansions = 0usize;
    while let Some(Reverse((_, curr_g, cur))) = heap.pop() {
        if cur == gidx {
            let mut out = Vec::new();
            let mut k = cur;
            while k != usize::MAX {
                let lx = (k % bw) as u16 + bx0;
                let ly = (k / bw) as u16 + by0;
                out.push((lx, ly));
                if k == sidx {
                    break;
                }
                k = came_from[k];
            }
            out.reverse();
            return Some(out);
        }
        if curr_g > g_score[cur] {
            continue;
        }
        expansions += 1;
        if expansions > max_expansions {
            break;
        }
        let cx = (cur % bw) as u16 + bx0;
        let cy = (cur / bw) as u16 + by0;

        for (dx, dy) in CARDINAL_DIRS {
            let nx = cx as i32 + dx;
            let ny = cy as i32 + dy;
            if nx < bx0 as i32 || ny < by0 as i32 || nx > bx1 as i32 || ny > by1 as i32 {
                continue;
            }
            let (ux, uy) = (nx as u16, ny as u16);
            let widx = (uy as usize) * w + (ux as usize);
            if world.topology.landmass_id[widx] != sl {
                continue;
            }
            let tile = &world.tiles[widx];
            if is_solid_wall(tile.wall) {
                continue;
            }
            let step_cost = if matches!(tile.bridge, BridgeMaterial::Timber | BridgeMaterial::StoneArch)
            {
                2
            } else if tile.road != crate::types::RoadTier::None {
                2
            } else {
                match tile.terrain {
                    TerrainKind::Plains
                    | TerrainKind::FertileFloodplain
                    | TerrainKind::Steppe
                    | TerrainKind::BeachSand
                    | TerrainKind::Oasis => 3,
                    TerrainKind::Forest | TerrainKind::Tundra | TerrainKind::Desert | TerrainKind::SaltFlat => 4,
                    TerrainKind::Hills | TerrainKind::MountainPass | TerrainKind::DenseDeepwoods | TerrainKind::Marsh => 5,
                    _ => continue,
                }
            };
            let nidx = to_local(ux, uy);
            let ng = curr_g + step_cost;
            if ng < g_score[nidx] {
                g_score[nidx] = ng;
                came_from[nidx] = cur;
                let h = (ux.abs_diff(g.0) as u32 + uy.abs_diff(g.1) as u32) * 2;
                heap.push(Reverse((ng + h, ng, nidx)));
            }
        }
    }
    None
}

/// Cached port-to-port sea route between two coastal towns.
pub fn find_town_sea_route(world: &mut SimWorld, a: TownId, b: TownId) -> Option<Vec<(u16, u16)>> {
    if a == b {
        return None;
    }
    let key = if a <= b { (a, b) } else { (b, a) };
    if let Some(cached) = world.topology.route_cache.sea_routes.get(&key) {
        let mut path = cached.clone();
        if a > b {
            path.reverse();
        }
        return Some(path);
    }
    let port_a = world.town(a).and_then(|t| t.port_tile)?;
    let port_b = world.town(b).and_then(|t| t.port_tile)?;
    let forward = find_sea_route(world, port_a, port_b)?;
    let mut store = forward.clone();
    if a > b {
        store.reverse();
    }
    world.topology.route_cache.sea_routes.insert(key, store);
    Some(forward)
}

/// Cached town-to-town overland route on the same landmass.
pub fn find_town_land_route(world: &mut SimWorld, a: TownId, b: TownId) -> Option<Vec<(u16, u16)>> {
    if a == b {
        return None;
    }
    let key = if a <= b { (a, b) } else { (b, a) };
    if let Some(cached) = world.topology.route_cache.land_routes.get(&key) {
        let mut path = cached.clone();
        if a > b {
            path.reverse();
        }
        return Some(path);
    }
    let (ca, la) = world.town(a).map(|t| (t.center, t.landmass_id))?;
    let (cb, lb) = world.town(b).map(|t| (t.center, t.landmass_id))?;
    if la == 0 || la != lb {
        return None;
    }
    let forward = find_land_route(world, ca, cb)?;
    let mut store = forward.clone();
    if a > b {
        store.reverse();
    }
    world.topology.route_cache.land_routes.insert(key, store);
    Some(forward)
}

/// Returns true iff two towns share a landmass OR both have ocean ports on the same ocean body.
pub fn towns_have_route(world: &SimWorld, a: TownId, b: TownId, allow_sea: bool) -> bool {
    let (Some(ta), Some(tb)) = (world.town(a), world.town(b)) else {
        return false;
    };
    if !ta.alive || !tb.alive {
        return false;
    }
    if ta.landmass_id != 0 && ta.landmass_id == tb.landmass_id {
        return true;
    }
    if allow_sea && ta.has_ocean_access && tb.has_ocean_access && ta.dock_tier > 0 && tb.dock_tier > 0
    {
        if let (Some(pa), Some(pb)) = (ta.port_tile, tb.port_tile) {
            let wa = water_body_at(world, pa.0, pa.1);
            let wb = water_body_at(world, pb.0, pb.1);
            return wa != 0 && wa == wb;
        }
    }
    false
}
