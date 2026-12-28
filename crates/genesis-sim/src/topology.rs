//! Precomputed spatial topology (`landmass_id`, `water_body_id`, `is_ocean`, `SeaGraph`, `RouteCache`).
//! Owned in Wave 2B by `sim-world`.
//!
//! Strictly deterministic (`Vec` / `BTreeMap` / `BTreeSet` / `BinaryHeap` — zero `HashMap`/`HashSet`).

use crate::id::TownId;
use crate::types::{
    BridgeMaterial, SeaGraph, TerrainKind, WallKind, LAKE_MIN_TILES, OCEAN_MIN_TILES,
};
use crate::world::SimWorld;
use std::cell::RefCell;
use std::cmp::Reverse;
use std::collections::{BinaryHeap, VecDeque};

const COARSE_CELL_SIZE: u16 = 4;
const CARDINAL_DIRS: [(i32, i32); 4] = [(0, -1), (1, 0), (0, 1), (-1, 0)];

#[derive(Default)]
struct AstarScratch {
    gen: u32,
    seen_gen: Vec<u32>,
    g_score: Vec<u32>,
    came_from: Vec<u32>,
    heap: BinaryHeap<Reverse<(u32, u32, u32, u32)>>,
}

impl AstarScratch {
    #[inline]
    fn begin(&mut self, n: usize) -> u32 {
        if self.seen_gen.len() < n {
            self.seen_gen.resize(n, 0);
            self.g_score.resize(n, u32::MAX);
            self.came_from.resize(n, u32::MAX);
        }
        self.heap.clear();
        self.gen = self.gen.wrapping_add(1);
        if self.gen == 0 {
            self.seen_gen.fill(0);
            self.gen = 1;
        }
        self.gen
    }
}

#[derive(Clone, Copy, Eq, PartialEq, Default)]
struct HpaCacheKey {
    seed: u64,
    preset: u8,
    width: u16,
    height: u16,
    topology_version: u32,
    bridges_len: usize,
    wall_tiles: usize,
    sample_hash: u64,
}

#[derive(Clone, Copy)]
struct HpaNode {
    cx: u16,
    cy: u16,
    rep_x: u16,
    rep_y: u16,
}

#[derive(Clone, Copy)]
struct HpaEdge {
    to: u32,
    cost: u16,
    exit_x: u16,
    exit_y: u16,
    entry_x: u16,
    entry_y: u16,
}

#[derive(Default)]
struct HpaGraph {
    valid: bool,
    key: HpaCacheKey,
    cs: u16,
    tile_node: Vec<u32>,
    nodes: Vec<HpaNode>,
    adj_head: Vec<u32>,
    adj_edges: Vec<HpaEdge>,
    // Reused high-level A* scratch
    hl_gen: u32,
    hl_seen: Vec<u32>,
    hl_g: Vec<u32>,
    hl_from_node: Vec<u32>,
    hl_from_edge: Vec<u32>,
    hl_heap: BinaryHeap<Reverse<(u32, u32, u32, u32)>>,
    // Reused local CS*CS A* scratch
    loc_gen: u32,
    loc_seen: Vec<u32>,
    loc_g: Vec<u32>,
    loc_from: Vec<u16>,
    loc_heap: BinaryHeap<Reverse<(u32, u32, u32, u16)>>,
}

#[derive(Default)]
struct HpaCache {
    land: HpaGraph,
    sea: HpaGraph,
}

thread_local! {
    static ASTAR_SCRATCH: RefCell<AstarScratch> = RefCell::new(AstarScratch::default());
    static HPA_CACHE: RefCell<HpaCache> = RefCell::new(HpaCache::default());
}

/// Returns true iff `wall` is a solid defensive wall blocking foot pathfinding
/// (while `Gatehouse` and `WaterGate` remain open passages!).
#[inline]
pub fn is_solid_wall(wall: WallKind) -> bool {
    matches!(
        wall,
        WallKind::TimberPalisade
            | WallKind::TimberTower
            | WallKind::StoneWall
            | WallKind::Watchtower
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

    // Pass A2: Navigable Major Rivers — wide (>= 2x2) river channels flowing into an ocean
    // join that ocean's `water_body_id`, enabling true inland River Ports & riverine trade hubs!
    // Narrow 1-tile tributaries and landlocked rivers stay freshwater-only (zero puddle ports!).
    let is_wide_river_tile = |tx: u16, ty: u16| -> bool {
        let t = world.tiles[(ty as usize) * w + (tx as usize)].terrain;
        if t != TerrainKind::River {
            return false;
        }
        for oy in -1i32..=0 {
            for ox in -1i32..=0 {
                let bx = tx as i32 + ox;
                let by = ty as i32 + oy;
                if bx < 0 || by < 0 || bx + 1 >= world.width as i32 || by + 1 >= world.height as i32 {
                    continue;
                }
                let mut all_nav = true;
                for dy in 0..=1 {
                    for dx in 0..=1 {
                        let nt = world.tiles[((by + dy) as usize) * w + ((bx + dx) as usize)].terrain;
                        if !matches!(
                            nt,
                            TerrainKind::River | TerrainKind::ShallowWater | TerrainKind::DeepOcean
                        ) {
                            all_nav = false;
                            break;
                        }
                    }
                    if !all_nav {
                        break;
                    }
                }
                if all_nav {
                    return true;
                }
            }
        }
        false
    };

    let mut river_queue: VecDeque<(u16, u16, u16)> = VecDeque::new();
    for y in 0..world.height {
        for x in 0..world.width {
            let idx = (y as usize) * w + (x as usize);
            if water_body_id[idx] != 0 || !is_wide_river_tile(x, y) {
                continue;
            }
            for (dx, dy) in CARDINAL_DIRS {
                let nx = x as i32 + dx;
                let ny = y as i32 + dy;
                if !world.in_bounds(nx, ny) {
                    continue;
                }
                let nwid = water_body_id[(ny as usize) * w + (nx as usize)];
                if nwid != 0 && is_ocean.get(nwid as usize).copied().unwrap_or(false) {
                    water_body_id[idx] = nwid;
                    water_body_size[nwid as usize] = water_body_size[nwid as usize].saturating_add(1);
                    river_queue.push_back((x, y, nwid));
                    break;
                }
            }
        }
    }
    while let Some((cx, cy, ocean_wid)) = river_queue.pop_front() {
        for (dx, dy) in CARDINAL_DIRS {
            let nx = cx as i32 + dx;
            let ny = cy as i32 + dy;
            if !world.in_bounds(nx, ny) {
                continue;
            }
            let (ux, uy) = (nx as u16, ny as u16);
            let nidx = (uy as usize) * w + (ux as usize);
            if water_body_id[nidx] == 0 && is_wide_river_tile(ux, uy) {
                water_body_id[nidx] = ocean_wid;
                water_body_size[ocean_wid as usize] =
                    water_body_size[ocean_wid as usize].saturating_add(1);
                river_queue.push_back((ux, uy, ocean_wid));
            }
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

    // 3. Build adaptive coarse navigable SeaGraph (4x4 on Small/Grand, 8x8 on Vast/Colossal, 16x16 on Titanic).
    let cell_size = if world.width <= 256 {
        COARSE_CELL_SIZE
    } else if world.width <= 1024 {
        8
    } else {
        16
    };
    let cols = world.width.div_ceil(cell_size);
    let rows = world.height.div_ceil(cell_size);
    let cell_count = (cols as usize) * (rows as usize);
    let mut navigable = vec![false; cell_count];
    let mut cell_anchor = vec![(0u16, 0u16); cell_count];

    for cy in 0..rows {
        for cx in 0..cols {
            let x0 = cx * cell_size;
            let y0 = cy * cell_size;
            let x1 = (x0 + cell_size).min(world.width);
            let y1 = (y0 + cell_size).min(world.height);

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
        cell_size,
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

    // Sparse O(towns * r^2) territory update on Vast/Colossal/Titanic maps (never scans 4M Tiles!)
    if world.territory_owner.len() != n {
        world.territory_owner = vec![None; n];
    } else if n > 100_000 {
        for (i, slot) in world.territory_owner.iter_mut().enumerate() {
            if slot.is_some() {
                *slot = None;
                world.tiles[i].owner_town = None;
            }
        }
    } else {
        for i in 0..n {
            world.territory_owner[i] = None;
            world.tiles[i].owner_town = None;
        }
    }

    let size_bonus: u32 = match world.rules.map_size {
        crate::types::WorldSize::Small
        | crate::types::WorldSize::Standard
        | crate::types::WorldSize::Grand => 0,
        crate::types::WorldSize::Vast => 8,
        crate::types::WorldSize::Colossal => 14,
        crate::types::WorldSize::Titanic => 22,
    };

    // Deterministic min-heap: (weighted_cost, step_dist, town_id.0, y, x)
    type TerritoryNode = (u32, u16, u32, u16, u16);
    let mut heap: BinaryHeap<Reverse<TerritoryNode>> = BinaryHeap::new();
    let mut max_radius_by_town: Vec<u16> = vec![12; world.towns.len()];
    let mut step_weight_by_town: Vec<u32> = vec![100; world.towns.len()];
    let use_sparse = n > 1_000_000;
    let mut dense_cost: Vec<u32> = if use_sparse { Vec::new() } else { vec![u32::MAX; n] };
    let mut sparse_cost: std::collections::BTreeMap<usize, u32> = std::collections::BTreeMap::new();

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
        let max_r = (12 + influence / 10 + size_bonus).clamp(12, 24 + size_bonus) as u16;
        let step_w = 120u32.saturating_sub((influence / 3).min(55)).max(55);
        max_radius_by_town[town.id.index()] = max_r;
        step_weight_by_town[town.id.index()] = step_w;

        let idx = (cy as usize) * w + (cx as usize);
        if use_sparse {
            sparse_cost.insert(idx, 0);
        } else {
            dense_cost[idx] = 0;
        }
        world.territory_owner[idx] = Some(town.id);
        world.tiles[idx].owner_town = Some(town.id);
        heap.push(Reverse((0, 0, town.id.0, cy, cx)));
    }

    while let Some(Reverse((cur_cost, steps, tid_raw, cy, cx))) = heap.pop() {
        let idx = (cy as usize) * w + (cx as usize);
        let recorded = if use_sparse {
            sparse_cost.get(&idx).copied().unwrap_or(u32::MAX)
        } else {
            dense_cost[idx]
        };
        if cur_cost > recorded {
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
            let prev_best = if use_sparse {
                sparse_cost.get(&nidx).copied().unwrap_or(u32::MAX)
            } else {
                dense_cost[nidx]
            };
            if next_cost < prev_best {
                if use_sparse {
                    sparse_cost.insert(nidx, next_cost);
                } else {
                    dense_cost[nidx] = next_cost;
                }
                world.territory_owner[nidx] = Some(tid);
                world.tiles[nidx].owner_town = Some(tid);
                heap.push(Reverse((next_cost, steps + 1, tid_raw, uy, ux)));
            }
        }
    }
}

/// Grants ocean port access to any living town whose expanded `territory_owner` now reaches
/// an ocean shoreline (within 12 tiles on the same landmass), enabling Sailing & Dock construction.
pub fn sync_coastal_territory_ports(world: &mut SimWorld) {
    let candidates: Vec<(TownId, (u16, u16), u16)> = world
        .towns
        .iter()
        .filter(|t| t.alive && !t.has_ocean_access && t.landmass_id != 0)
        .map(|t| (t.id, t.center, t.landmass_id))
        .collect();

    for (tid, center, land_id) in candidates {
        let mut best_port: Option<(u32, (u16, u16))> = None;
        let max_r = 12i32;
        for dy in -max_r..=max_r {
            for dx in -max_r..=max_r {
                let nx = center.0 as i32 + dx;
                let ny = center.1 as i32 + dy;
                if !world.in_bounds(nx, ny) {
                    continue;
                }
                let (ux, uy) = (nx as u16, ny as u16);
                let idx = world.tile_idx(ux, uy);
                if world.territory_owner.get(idx).copied().flatten() != Some(tid) {
                    continue;
                }
                if !is_passable_on_foot(world, ux, uy)
                    || landmass_at(world, ux, uy) != land_id
                    || world.tiles[idx].building.is_some()
                {
                    continue;
                }
                for (ox, oy) in CARDINAL_DIRS {
                    let wx = nx + ox;
                    let wy = ny + oy;
                    if world.in_bounds(wx, wy) && is_ocean_tile(world, wx as u16, wy as u16) {
                        let d2 = (dx * dx + dy * dy) as u32;
                        if best_port.is_none_or(|(bd, _)| d2 < bd) {
                            best_port = Some((d2, (wx as u16, wy as u16)));
                        }
                    }
                }
            }
        }
        if let Some((_, port_xy)) = best_port {
            if let Some(t) = world.town_mut(tid) {
                t.port_tile = Some(port_xy);
                t.has_ocean_access = true;
                t.has_fishing_water = true;
            }
        }
    }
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

    // Refresh `landmass_id` whenever a built or burned bridge changes land connectivity!
    let bridge_changed_landmass = world.bridges.iter().any(|b| {
        let intact = matches!(b.material, BridgeMaterial::Timber | BridgeMaterial::StoneArch);
        b.tiles.iter().any(|&(bx, by)| {
            if !world.in_bounds(bx as i32, by as i32) {
                return false;
            }
            let cur_lm = landmass_at(world, bx, by);
            if !intact {
                return cur_lm != 0;
            }
            if cur_lm == 0 {
                return true;
            }
            CARDINAL_DIRS.iter().any(|&(dx, dy)| {
                let nx = bx as i32 + dx;
                let ny = by as i32 + dy;
                world.in_bounds(nx, ny) && {
                    let nlm = landmass_at(world, nx as u16, ny as u16);
                    nlm != 0 && nlm != cur_lm
                }
            })
        })
    });
    if bridge_changed_landmass {
        rebuild_landmasses_only(world);
    }

    let town_ids: Vec<TownId> = world.towns.iter().map(|t| t.id).collect();
    for tid in town_ids {
        sync_town_topology_fields(world, tid);
    }
    recompute_territory_owner(world);
}

fn rebuild_landmasses_only(world: &mut SimWorld) {
    let w = world.width as usize;
    let h = world.height as usize;
    let n = w * h;
    if n == 0 || world.tiles.len() != n {
        return;
    }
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
    world.topology.landmass_id = landmass_id;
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

    let existing_valid_port = world.town(town_id).and_then(|t| t.port_tile).filter(|&(px, py)| {
        is_ocean_tile(world, px, py)
            && tile_touches_landmass(world, px, py, land_id)
            && px.abs_diff(center.0).max(py.abs_diff(center.1)) <= 13
    });
    let port_tile = best_port.map(|(_, p)| p).or(existing_valid_port);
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

#[inline]
fn hpa_cache_key(world: &SimWorld) -> HpaCacheKey {
    let n = world.tiles.len();
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    if n > 0 {
        let step = (n / 16).max(1);
        let mut idx = 0usize;
        while idx < n {
            let lm = world.topology.landmass_id.get(idx).copied().unwrap_or(0) as u64;
            let wb = world.topology.water_body_id.get(idx).copied().unwrap_or(0) as u64;
            let wl = world.tiles[idx].wall as u64;
            let br = world.tiles[idx].bridge as u64;
            h ^= lm ^ (wb << 16) ^ (wl << 32) ^ (br << 40);
            h = h.wrapping_mul(0x0000_0100_0000_01b3);
            idx += step;
        }
    }
    for br in &world.bridges {
        h ^= ((br.id.0 as u64) << 8) ^ (br.material as u64) ^ ((br.tiles.len() as u64) << 4);
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    let wall_tiles: usize = world.towns.iter().map(|t| t.wall_tiles.len()).sum();
    HpaCacheKey {
        seed: world.seed,
        preset: world.preset as u8,
        width: world.width,
        height: world.height,
        topology_version: world.topology.topology_version,
        bridges_len: world.bridges.len(),
        wall_tiles,
        sample_hash: h,
    }
}

#[inline]
fn land_tile_step_cost(world: &SimWorld, idx: usize) -> u32 {
    let tile = &world.tiles[idx];
    if matches!(tile.bridge, BridgeMaterial::Timber | BridgeMaterial::StoneArch) {
        2
    } else {
        match tile.terrain {
            TerrainKind::Plains
            | TerrainKind::FertileFloodplain
            | TerrainKind::Steppe
            | TerrainKind::BeachSand
            | TerrainKind::Oasis => 3,
            TerrainKind::Forest
            | TerrainKind::Tundra
            | TerrainKind::Desert
            | TerrainKind::SaltFlat => 4,
            _ => 5,
        }
    }
}

/// Deterministic integer cross-product deviation from straight line `s -> g` (`B-1`).
/// Used strictly as an A* tie-breaker so equal-cost corridors hug the true straight line
/// instead of bending into 90-degree L/rectangle detours.
#[inline]
fn line_deviation(s: (u16, u16), g: (u16, u16), p: (u16, u16)) -> u32 {
    let dx1 = p.0 as i32 - g.0 as i32;
    let dy1 = p.1 as i32 - g.1 as i32;
    let dx2 = s.0 as i32 - g.0 as i32;
    let dy2 = s.1 as i32 - g.1 as i32;
    (dx1 * dy2 - dx2 * dy1).unsigned_abs()
}

/// Traces a strictly 4-connected (cardinal) Bresenham line from `a` to `b` (`|dx|+|dy| == 1` per step).
fn trace_cardinal_line(a: (u16, u16), b: (u16, u16), out: &mut Vec<(u16, u16)>) {
    out.clear();
    let mut x = a.0 as i32;
    let mut y = a.1 as i32;
    let x1 = b.0 as i32;
    let y1 = b.1 as i32;
    let dx = (x1 - x).abs();
    let dy = (y1 - y).abs();
    let sx = (x1 - x).signum();
    let sy = (y1 - y).signum();
    let mut err = dx - dy;
    out.push((x as u16, y as u16));
    while x != x1 || y != y1 {
        if err >= 0 && x != x1 {
            x += sx;
            err -= dy;
        } else if y != y1 {
            y += sy;
            err += dx;
        } else {
            x += sx;
            err -= dy;
        }
        out.push((x as u16, y as u16));
    }
}

/// Cost-preserving 4-connected line-of-sight smoother (`B-1`): eliminates HPA* cluster-seam kinks
/// and 90-degree L-bends across open plains/sea while keeping every step strictly 4-connected,
/// staying on the same landmass/water body, avoiding solid walls, and respecting fast road/bridge routes.
fn smooth_cardinal_path(
    world: &SimWorld,
    path: Vec<(u16, u16)>,
    is_sea: bool,
    group_id: u16,
) -> Vec<(u16, u16)> {
    if path.len() <= 3 {
        return path;
    }
    let w = world.width as usize;
    let mut prefix_cost = Vec::with_capacity(path.len());
    let mut acc = 0u32;
    prefix_cost.push(0);
    for &(tx, ty) in path.iter().skip(1) {
        let idx = (ty as usize) * w + (tx as usize);
        acc = acc.saturating_add(if is_sea { 1 } else { land_tile_step_cost(world, idx) });
        prefix_cost.push(acc);
    }

    let mut out = Vec::with_capacity(path.len());
    let mut line_buf = Vec::with_capacity(64);
    out.push(path[0]);
    let mut i = 0usize;
    let last = path.len() - 1;

    while i < last {
        let anchor = path[i];
        let max_j = (i + 40).min(last);
        let mut chosen_j = i + 1;
        let mut chosen_line: Vec<(u16, u16)> = Vec::new();

        // Check descending lookahead horizons so open plains/water straighten in O(L) time
        let mut probe_j = max_j;
        while probe_j > i + 1 {
            let target = path[probe_j];
            let orig_cost = prefix_cost[probe_j] - prefix_cost[i];
            trace_cardinal_line(anchor, target, &mut line_buf);

            let mut ok = true;
            let mut line_cost = 0u32;
            for &(lx, ly) in line_buf.iter().skip(1) {
                if !world.in_bounds(lx as i32, ly as i32) {
                    ok = false;
                    break;
                }
                let idx = (ly as usize) * w + (lx as usize);
                if is_sea {
                    let wid = world.topology.water_body_id.get(idx).copied().unwrap_or(0);
                    if wid != group_id
                        || !world.topology.is_ocean.get(wid as usize).copied().unwrap_or(false)
                    {
                        ok = false;
                        break;
                    }
                    line_cost += 1;
                } else {
                    if world.topology.landmass_id.get(idx).copied().unwrap_or(0) != group_id
                        || is_solid_wall(world.tiles[idx].wall)
                    {
                        ok = false;
                        break;
                    }
                    line_cost += land_tile_step_cost(world, idx);
                }
                if line_cost > orig_cost {
                    ok = false;
                    break;
                }
            }

            if ok && line_cost <= orig_cost {
                chosen_j = probe_j;
                chosen_line.clear();
                chosen_line.extend_from_slice(&line_buf[1..]);
                break;
            }
            let span = probe_j - i;
            probe_j = i + (span / 2);
        }

        if !chosen_line.is_empty() {
            out.extend_from_slice(&chosen_line);
        } else {
            out.push(path[i + 1]);
        }
        i = chosen_j;
    }
    out
}

impl HpaGraph {
    fn ensure_built(&mut self, world: &SimWorld, is_sea: bool) {
        let key = hpa_cache_key(world);
        if self.valid && self.key == key {
            return;
        }
        self.rebuild(world, key, is_sea);
    }

    fn rebuild(&mut self, world: &SimWorld, key: HpaCacheKey, is_sea: bool) {
        let w = world.width as usize;
        let h = world.height as usize;
        let n = w * h;
        let cs: u16 = if world.width <= 256 {
            8
        } else if world.width <= 1024 {
            16
        } else {
            32
        };
        let cols = world.width.div_ceil(cs);
        let rows = world.height.div_ceil(cs);

        self.cs = cs;
        self.key = key;
        self.tile_node.clear();
        self.tile_node.resize(n, u32::MAX);
        self.nodes.clear();
        self.adj_head.clear();
        self.adj_edges.clear();

        let group_at = |idx: usize| -> u16 {
            if is_sea {
                let wid = world.topology.water_body_id.get(idx).copied().unwrap_or(0);
                if wid != 0 && world.topology.is_ocean.get(wid as usize).copied().unwrap_or(false) {
                    wid
                } else {
                    0
                }
            } else {
                let lm = world.topology.landmass_id.get(idx).copied().unwrap_or(0);
                if lm != 0 && !is_solid_wall(world.tiles[idx].wall) {
                    lm
                } else {
                    0
                }
            }
        };

        // 1. Partition every CS x CS cluster into maximal 4-connected walkable components.
        let mut queue: VecDeque<(u16, u16)> = VecDeque::with_capacity((cs as usize) * (cs as usize));
        for cy in 0..rows {
            let y0 = cy * cs;
            let y1 = (y0 + cs).min(world.height);
            for cx in 0..cols {
                let x0 = cx * cs;
                let x1 = (x0 + cs).min(world.width);
                for sy in y0..y1 {
                    let row_base = (sy as usize) * w;
                    for sx in x0..x1 {
                        let sidx = row_base + (sx as usize);
                        if self.tile_node[sidx] != u32::MAX {
                            continue;
                        }
                        let grp = group_at(sidx);
                        if grp == 0 {
                            continue;
                        }
                        let nid = self.nodes.len() as u32;
                        self.tile_node[sidx] = nid;
                        queue.clear();
                        queue.push_back((sx, sy));
                        let mut sum_x = 0u32;
                        let mut sum_y = 0u32;
                        let mut cnt = 0u32;
                        while let Some((tx, ty)) = queue.pop_front() {
                            sum_x += tx as u32;
                            sum_y += ty as u32;
                            cnt += 1;
                            for (dx, dy) in CARDINAL_DIRS {
                                let nx = tx as i32 + dx;
                                let ny = ty as i32 + dy;
                                if nx < x0 as i32
                                    || ny < y0 as i32
                                    || nx >= x1 as i32
                                    || ny >= y1 as i32
                                {
                                    continue;
                                }
                                let (ux, uy) = (nx as u16, ny as u16);
                                let nidx = (uy as usize) * w + (ux as usize);
                                if self.tile_node[nidx] == u32::MAX && group_at(nidx) == grp {
                                    self.tile_node[nidx] = nid;
                                    queue.push_back((ux, uy));
                                }
                            }
                        }
                        self.nodes.push(HpaNode {
                            cx,
                            cy,
                            rep_x: (sum_x / cnt.max(1)) as u16,
                            rep_y: (sum_y / cnt.max(1)) as u16,
                        });
                    }
                }
            }
        }

        // 2. Extract exact portal edges across every shared East and South cluster seam.
        let mut raw_edges: Vec<(u32, HpaEdge)> = Vec::with_capacity(self.nodes.len() * 4);
        let push_portal = |raw: &mut Vec<(u32, HpaEdge)>,
                           nodes: &[HpaNode],
                           na: u32,
                           nb: u32,
                           ax: u16,
                           ay: u16,
                           bx: u16,
                           by: u16,
                           fast_portal: bool| {
            let ra = nodes[na as usize];
            let rb = nodes[nb as usize];
            let dist = (ra.rep_x.abs_diff(rb.rep_x) as u32 + ra.rep_y.abs_diff(rb.rep_y) as u32)
                .max(1);
            let mult = if is_sea {
                1
            } else if fast_portal {
                2
            } else {
                3
            };
            let cost = (dist * mult).min(u16::MAX as u32) as u16;
            raw.push((
                na,
                HpaEdge {
                    to: nb,
                    cost,
                    exit_x: ax,
                    exit_y: ay,
                    entry_x: bx,
                    entry_y: by,
                },
            ));
            raw.push((
                nb,
                HpaEdge {
                    to: na,
                    cost,
                    exit_x: bx,
                    exit_y: by,
                    entry_x: ax,
                    entry_y: ay,
                },
            ));
        };

        let is_fast_tile = |x: u16, y: u16| -> bool {
            if is_sea {
                return false;
            }
            matches!(
                world.tile(x, y).bridge,
                BridgeMaterial::Timber | BridgeMaterial::StoneArch
            )
        };

        // East seams: (bx - 1, y) <-> (bx, y)
        for cy in 0..rows {
            let y0 = cy * cs;
            let y1 = (y0 + cs).min(world.height);
            for cx in 0..cols.saturating_sub(1) {
                let bx = (cx + 1) * cs;
                if bx == 0 || bx >= world.width {
                    continue;
                }
                let mut run_pair: Option<(u32, u32)> = None;
                let mut run_start = y0;
                let mut run_end = y0;
                let mut road_y: Option<u16> = None;
                for y in y0..y1 {
                    let ia = (y as usize) * w + ((bx - 1) as usize);
                    let ib = (y as usize) * w + (bx as usize);
                    let na = self.tile_node[ia];
                    let nb = self.tile_node[ib];
                    let pair = if na != u32::MAX && nb != u32::MAX && group_at(ia) == group_at(ib) {
                        Some((na, nb))
                    } else {
                        None
                    };
                    if pair == run_pair {
                        if pair.is_some() {
                            run_end = y;
                            if road_y.is_none() && (is_fast_tile(bx - 1, y) || is_fast_tile(bx, y))
                            {
                                road_y = Some(y);
                            }
                        }
                    } else {
                        if let Some((pa, pb)) = run_pair {
                            let ym = road_y.unwrap_or((run_start + run_end) / 2);
                            push_portal(
                                &mut raw_edges,
                                &self.nodes,
                                pa,
                                pb,
                                bx - 1,
                                ym,
                                bx,
                                ym,
                                road_y.is_some(),
                            );
                        }
                        run_pair = pair;
                        run_start = y;
                        run_end = y;
                        road_y = if pair.is_some()
                            && (is_fast_tile(bx - 1, y) || is_fast_tile(bx, y))
                        {
                            Some(y)
                        } else {
                            None
                        };
                    }
                }
                if let Some((pa, pb)) = run_pair {
                    let ym = road_y.unwrap_or((run_start + run_end) / 2);
                    push_portal(
                        &mut raw_edges,
                        &self.nodes,
                        pa,
                        pb,
                        bx - 1,
                        ym,
                        bx,
                        ym,
                        road_y.is_some(),
                    );
                }
            }
        }

        // South seams: (x, by - 1) <-> (x, by)
        for cy in 0..rows.saturating_sub(1) {
            let by = (cy + 1) * cs;
            if by == 0 || by >= world.height {
                continue;
            }
            for cx in 0..cols {
                let x0 = cx * cs;
                let x1 = (x0 + cs).min(world.width);
                let mut run_pair: Option<(u32, u32)> = None;
                let mut run_start = x0;
                let mut run_end = x0;
                let mut road_x: Option<u16> = None;
                for x in x0..x1 {
                    let ia = ((by - 1) as usize) * w + (x as usize);
                    let ib = (by as usize) * w + (x as usize);
                    let na = self.tile_node[ia];
                    let nb = self.tile_node[ib];
                    let pair = if na != u32::MAX && nb != u32::MAX && group_at(ia) == group_at(ib) {
                        Some((na, nb))
                    } else {
                        None
                    };
                    if pair == run_pair {
                        if pair.is_some() {
                            run_end = x;
                            if road_x.is_none() && (is_fast_tile(x, by - 1) || is_fast_tile(x, by))
                            {
                                road_x = Some(x);
                            }
                        }
                    } else {
                        if let Some((pa, pb)) = run_pair {
                            let xm = road_x.unwrap_or((run_start + run_end) / 2);
                            push_portal(
                                &mut raw_edges,
                                &self.nodes,
                                pa,
                                pb,
                                xm,
                                by - 1,
                                xm,
                                by,
                                road_x.is_some(),
                            );
                        }
                        run_pair = pair;
                        run_start = x;
                        run_end = x;
                        road_x = if pair.is_some()
                            && (is_fast_tile(x, by - 1) || is_fast_tile(x, by))
                        {
                            Some(x)
                        } else {
                            None
                        };
                    }
                }
                if let Some((pa, pb)) = run_pair {
                    let xm = road_x.unwrap_or((run_start + run_end) / 2);
                    push_portal(
                        &mut raw_edges,
                        &self.nodes,
                        pa,
                        pb,
                        xm,
                        by - 1,
                        xm,
                        by,
                        road_x.is_some(),
                    );
                }
            }
        }

        // 3. Sort, deduplicate (keeping best road/bridge portal per pair), and pack into flat CSR.
        raw_edges.sort_by_key(|&(from, e)| (from, e.to, e.cost, e.exit_y, e.exit_x));
        raw_edges.dedup_by(|a, b| a.0 == b.0 && a.1.to == b.1.to);

        let num_nodes = self.nodes.len();
        self.adj_head.resize(num_nodes + 1, 0);
        for &(from, _) in &raw_edges {
            self.adj_head[from as usize + 1] += 1;
        }
        for i in 0..num_nodes {
            self.adj_head[i + 1] += self.adj_head[i];
        }
        self.adj_edges.reserve(raw_edges.len());
        for (_, e) in raw_edges {
            self.adj_edges.push(e);
        }
        self.valid = true;
    }

    fn find_path(
        &mut self,
        world: &SimWorld,
        s: (u16, u16),
        g: (u16, u16),
        is_sea: bool,
    ) -> Option<Vec<(u16, u16)>> {
        self.ensure_built(world, is_sea);
        let w = world.width as usize;
        let sn = self.tile_node[(s.1 as usize) * w + (s.0 as usize)];
        let gn = self.tile_node[(g.1 as usize) * w + (g.0 as usize)];
        if sn == u32::MAX || gn == u32::MAX {
            return None;
        }
        if sn == gn {
            return self.local_cluster_astar(world, s, g, sn, is_sea);
        }

        // High-level exact A* over cluster-component graph (runs to completion in < 0.2 ms!)
        let num_nodes = self.nodes.len();
        if self.hl_seen.len() < num_nodes {
            self.hl_seen.resize(num_nodes, 0);
            self.hl_g.resize(num_nodes, u32::MAX);
            self.hl_from_node.resize(num_nodes, u32::MAX);
            self.hl_from_edge.resize(num_nodes, u32::MAX);
        }
        self.hl_heap.clear();
        self.hl_gen = self.hl_gen.wrapping_add(1);
        if self.hl_gen == 0 {
            self.hl_seen.fill(0);
            self.hl_gen = 1;
        }
        let stamp = self.hl_gen;
        let h_mult: u32 = if is_sea { 1 } else { 2 };

        self.hl_seen[sn as usize] = stamp;
        self.hl_g[sn as usize] = 0;
        self.hl_from_node[sn as usize] = u32::MAX;
        self.hl_from_edge[sn as usize] = u32::MAX;
        let s_rep = self.nodes[sn as usize];
        let h0 = (s_rep.rep_x.abs_diff(g.0) as u32 + s_rep.rep_y.abs_diff(g.1) as u32) * h_mult;
        self.hl_heap.push(Reverse((h0, 0, 0, sn)));

        let mut reached = false;
        while let Some(Reverse((_, _, curr_g, cur))) = self.hl_heap.pop() {
            if cur == gn {
                reached = true;
                break;
            }
            if curr_g > self.hl_g[cur as usize] {
                continue;
            }
            let e_start = self.adj_head[cur as usize] as usize;
            let e_end = self.adj_head[cur as usize + 1] as usize;
            for ei in e_start..e_end {
                let edge = self.adj_edges[ei];
                let nxt = edge.to as usize;
                let ng = curr_g + edge.cost as u32;
                let prev_g = if self.hl_seen[nxt] == stamp {
                    self.hl_g[nxt]
                } else {
                    u32::MAX
                };
                if ng < prev_g {
                    self.hl_seen[nxt] = stamp;
                    self.hl_g[nxt] = ng;
                    self.hl_from_node[nxt] = cur;
                    self.hl_from_edge[nxt] = ei as u32;
                    let n_rep = self.nodes[nxt];
                    let heur = (n_rep.rep_x.abs_diff(g.0) as u32
                        + n_rep.rep_y.abs_diff(g.1) as u32)
                        * h_mult;
                    let dev = line_deviation(s, g, (n_rep.rep_x, n_rep.rep_y));
                    self.hl_heap.push(Reverse((ng + heur, dev, ng, edge.to)));
                }
            }
        }
        if !reached {
            return None;
        }

        // Reconstruct high-level portal chain: [edge_0, edge_1, ..., edge_{k-1}]
        let mut portal_edges: Vec<(u32, HpaEdge)> = Vec::new();
        let mut k = gn;
        while k != sn {
            let prev = self.hl_from_node[k as usize];
            let ei = self.hl_from_edge[k as usize];
            if prev == u32::MAX || ei == u32::MAX {
                return None;
            }
            portal_edges.push((prev, self.adj_edges[ei as usize]));
            k = prev;
        }
        portal_edges.reverse();

        // Stitch exact tile-by-tile path inside each cluster-component (mathematically guaranteed!)
        let mut full: Vec<(u16, u16)> = Vec::with_capacity((portal_edges.len() + 1) * self.cs as usize);
        let mut cur_tile = s;
        for &(from_node, edge) in &portal_edges {
            let seg = self.local_cluster_astar(
                world,
                cur_tile,
                (edge.exit_x, edge.exit_y),
                from_node,
                is_sea,
            )?;
            let skip = usize::from(full.last() == seg.first());
            full.extend_from_slice(&seg[skip..]);
            cur_tile = (edge.entry_x, edge.entry_y);
        }
        let last_seg = self.local_cluster_astar(world, cur_tile, g, gn, is_sea)?;
        let skip = usize::from(full.last() == last_seg.first());
        full.extend_from_slice(&last_seg[skip..]);
        Some(full)
    }

    fn local_cluster_astar(
        &mut self,
        world: &SimWorld,
        s: (u16, u16),
        g: (u16, u16),
        node_id: u32,
        is_sea: bool,
    ) -> Option<Vec<(u16, u16)>> {
        if s == g {
            return Some(vec![s]);
        }
        let meta = self.nodes[node_id as usize];
        let cs = self.cs;
        let x0 = meta.cx * cs;
        let y0 = meta.cy * cs;
        let x1 = (x0 + cs).min(world.width);
        let y1 = (y0 + cs).min(world.height);
        let bw = (x1 - x0) as usize;
        let bh = (y1 - y0) as usize;
        let bn = bw * bh;
        let w = world.width as usize;

        if self.loc_seen.len() < bn {
            self.loc_seen.resize(bn, 0);
            self.loc_g.resize(bn, u32::MAX);
            self.loc_from.resize(bn, u16::MAX);
        }
        self.loc_heap.clear();
        self.loc_gen = self.loc_gen.wrapping_add(1);
        if self.loc_gen == 0 {
            self.loc_seen.fill(0);
            self.loc_gen = 1;
        }
        let stamp = self.loc_gen;

        let sidx = (((s.1 - y0) as usize) * bw + ((s.0 - x0) as usize)) as u16;
        let gidx = (((g.1 - y0) as usize) * bw + ((g.0 - x0) as usize)) as u16;
        let h_mult: u32 = if is_sea { 1 } else { 2 };

        self.loc_seen[sidx as usize] = stamp;
        self.loc_g[sidx as usize] = 0;
        self.loc_from[sidx as usize] = u16::MAX;
        let h0 = (s.0.abs_diff(g.0) as u32 + s.1.abs_diff(g.1) as u32) * h_mult;
        self.loc_heap.push(Reverse((h0, 0, 0, sidx)));

        while let Some(Reverse((_, _, curr_g, cur))) = self.loc_heap.pop() {
            if cur == gidx {
                let mut out = Vec::new();
                let mut k = cur;
                while k != u16::MAX {
                    let ku = k as usize;
                    out.push((x0 + (ku % bw) as u16, y0 + (ku / bw) as u16));
                    if k == sidx {
                        break;
                    }
                    k = self.loc_from[ku];
                }
                out.reverse();
                return Some(out);
            }
            if curr_g > self.loc_g[cur as usize] {
                continue;
            }
            let cx = x0 + ((cur as usize) % bw) as u16;
            let cy = y0 + ((cur as usize) / bw) as u16;
            for (dx, dy) in CARDINAL_DIRS {
                let nx = cx as i32 + dx;
                let ny = cy as i32 + dy;
                if nx < x0 as i32 || ny < y0 as i32 || nx >= x1 as i32 || ny >= y1 as i32 {
                    continue;
                }
                let (ux, uy) = (nx as u16, ny as u16);
                let widx = (uy as usize) * w + (ux as usize);
                if self.tile_node[widx] != node_id {
                    continue;
                }
                let step = if is_sea {
                    1
                } else {
                    land_tile_step_cost(world, widx)
                };
                let nidx = ((uy - y0) as usize) * bw + ((ux - x0) as usize);
                let ng = curr_g + step;
                let prev_g = if self.loc_seen[nidx] == stamp {
                    self.loc_g[nidx]
                } else {
                    u32::MAX
                };
                if ng < prev_g {
                    self.loc_seen[nidx] = stamp;
                    self.loc_g[nidx] = ng;
                    self.loc_from[nidx] = cur;
                    let heur = (ux.abs_diff(g.0) as u32 + uy.abs_diff(g.1) as u32) * h_mult;
                    let dev = line_deviation(s, g, (ux, uy));
                    self.loc_heap.push(Reverse((ng + heur, dev, ng, nidx as u16)));
                }
            }
        }
        None
    }
}

/// Finds a sea route strictly along contiguous `is_ocean` tiles around intervening islands
/// using exact Cluster-Component HPA* (0% false failures from Small through Titanic).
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

    if let Some(path) = HPA_CACHE.with(|c| c.borrow_mut().sea.find_path(world, s, g, true)) {
        return Some(smooth_cardinal_path(world, path, true, swid));
    }

    world.topology.route_cache.failed_searches =
        world.topology.route_cache.failed_searches.saturating_add(1);
    None
}

/// Finds an overland route strictly on the same landmass (never stepping on unbridged water
/// or solid wall tiles!). Uses fast exact flat A* on short unobstructed hops and exact
/// Cluster-Component HPA* on long continental, river-delta, and mountain-pass routes.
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

    let manhattan = s.0.abs_diff(g.0) as u32 + s.1.abs_diff(g.1) as u32;
    if manhattan <= 48 {
        if let Some(path) = flat_land_astar(world, s, g, sl, 3_500, 2) {
            return Some(smooth_cardinal_path(world, path, false, sl));
        }
    }

    if let Some(path) = HPA_CACHE.with(|c| c.borrow_mut().land.find_path(world, s, g, false)) {
        return Some(smooth_cardinal_path(world, path, false, sl));
    }

    world.topology.route_cache.failed_searches =
        world.topology.route_cache.failed_searches.saturating_add(1);
    None
}

fn flat_land_astar(
    world: &SimWorld,
    s: (u16, u16),
    g: (u16, u16),
    sl: u16,
    max_expansions: usize,
    h_mult: u32,
) -> Option<Vec<(u16, u16)>> {
    let w = world.width as usize;
    let h = world.height as usize;
    let n = w * h;
    let sidx = ((s.1 as usize) * w + (s.0 as usize)) as u32;
    let gidx = ((g.1 as usize) * w + (g.0 as usize)) as u32;

    ASTAR_SCRATCH.with(|cell| {
        let mut sc = cell.borrow_mut();
        let stamp = sc.begin(n);
        let AstarScratch {
            seen_gen,
            g_score,
            came_from,
            heap,
            ..
        } = &mut *sc;

        seen_gen[sidx as usize] = stamp;
        g_score[sidx as usize] = 0;
        came_from[sidx as usize] = u32::MAX;
        let h0 = (s.0.abs_diff(g.0) as u32 + s.1.abs_diff(g.1) as u32) * h_mult;
        heap.push(Reverse((h0, 0, 0, sidx)));

        let mut expansions = 0usize;
        while let Some(Reverse((_, _, curr_g, cur))) = heap.pop() {
            if cur == gidx {
                let mut out = Vec::new();
                let mut k = cur;
                while k != u32::MAX {
                    let ku = k as usize;
                    out.push(((ku % w) as u16, (ku / w) as u16));
                    if k == sidx {
                        break;
                    }
                    k = came_from[ku];
                }
                out.reverse();
                return Some(out);
            }
            if curr_g > g_score[cur as usize] {
                continue;
            }
            expansions += 1;
            if expansions > max_expansions {
                break;
            }
            let cx = ((cur as usize) % w) as u16;
            let cy = ((cur as usize) / w) as u16;

            for (dx, dy) in CARDINAL_DIRS {
                let nx = cx as i32 + dx;
                let ny = cy as i32 + dy;
                if nx < 0 || ny < 0 || nx >= w as i32 || ny >= h as i32 {
                    continue;
                }
                let (ux, uy) = (nx as u16, ny as u16);
                let nidx = (uy as usize) * w + (ux as usize);
                if world.topology.landmass_id[nidx] != sl {
                    continue;
                }
                if is_solid_wall(world.tiles[nidx].wall) {
                    continue;
                }
                let ng = curr_g + land_tile_step_cost(world, nidx);
                let prev_g = if seen_gen[nidx] == stamp {
                    g_score[nidx]
                } else {
                    u32::MAX
                };
                if ng < prev_g {
                    seen_gen[nidx] = stamp;
                    g_score[nidx] = ng;
                    came_from[nidx] = cur;
                    let heur = (ux.abs_diff(g.0) as u32 + uy.abs_diff(g.1) as u32) * h_mult;
                    let dev = line_deviation(s, g, (ux, uy));
                    heap.push(Reverse((ng + heur, dev, ng, nidx as u32)));
                }
            }
        }
        None
    })
}

/// Cached port-to-port sea route between two coastal towns (canonical `(lo, hi)` order for
/// 100% cache-order-independent Save -> Reload determinism).
pub fn find_town_sea_route(world: &mut SimWorld, a: TownId, b: TownId) -> Option<Vec<(u16, u16)>> {
    if a == b {
        return None;
    }
    let (lo, hi) = if a <= b { (a, b) } else { (b, a) };
    let key = (lo, hi);
    if let Some(cached) = world.topology.route_cache.sea_routes.get(&key) {
        if cached.is_empty() {
            return None;
        }
        let mut path = cached.clone();
        if a > b {
            path.reverse();
        }
        return Some(path);
    }
    let port_lo = world.town(lo).and_then(|t| t.port_tile)?;
    let port_hi = world.town(hi).and_then(|t| t.port_tile)?;
    let Some(canonical) = find_sea_route(world, port_lo, port_hi) else {
        world.topology.route_cache.sea_routes.insert(key, Vec::new());
        return None;
    };
    world
        .topology
        .route_cache
        .sea_routes
        .insert(key, canonical.clone());
    let mut out = canonical;
    if a > b {
        out.reverse();
    }
    Some(out)
}

/// Cached town-to-town overland route on the same landmass (canonical `(lo, hi)` order for
/// 100% cache-order-independent Save -> Reload determinism).
pub fn find_town_land_route(world: &mut SimWorld, a: TownId, b: TownId) -> Option<Vec<(u16, u16)>> {
    if a == b {
        return None;
    }
    let (lo, hi) = if a <= b { (a, b) } else { (b, a) };
    let key = (lo, hi);
    if let Some(cached) = world.topology.route_cache.land_routes.get(&key) {
        if cached.is_empty() {
            return None;
        }
        let mut path = cached.clone();
        if a > b {
            path.reverse();
        }
        return Some(path);
    }
    let (c_lo, l_lo) = world.town(lo).map(|t| (t.center, t.landmass_id))?;
    let (c_hi, l_hi) = world.town(hi).map(|t| (t.center, t.landmass_id))?;
    if l_lo == 0 || l_lo != l_hi {
        return None;
    }
    let Some(canonical) = find_land_route(world, c_lo, c_hi) else {
        world.topology.route_cache.land_routes.insert(key, Vec::new());
        return None;
    };
    world
        .topology
        .route_cache
        .land_routes
        .insert(key, canonical.clone());
    let mut out = canonical;
    if a > b {
        out.reverse();
    }
    Some(out)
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

#[cfg(test)]
mod wave4_port_persistence_tests {
    use super::*;
    use crate::types::{WorldPreset, WorldRules, WorldSize};

    #[test]
    fn territory_expanded_port_survives_topology_rebuild() {
        let mut rules = WorldRules::default();
        rules.map_size = WorldSize::Standard;
        rules.wanderer_start = false;

        let mut tested = false;
        'seed_loop: for seed in 1u64..=30 {
            let mut world =
                SimWorld::new_with_rules(seed, WorldPreset::TwinContinentsStrait, rules.clone());

            let inland_towns: Vec<(TownId, (u16, u16), u16)> = world
                .towns
                .iter()
                .filter(|t| t.alive && t.port_tile.is_none() && t.landmass_id != 0)
                .map(|t| (t.id, t.center, t.landmass_id))
                .collect();

            for (tid, center, land_id) in inland_towns {
                // Find an ocean tile touching `land_id` strictly OUTSIDE d2 <= 28 but within <= 12 tiles
                let mut far_ocean: Option<(u16, u16)> = None;
                'scan: for dy in -12i32..=12 {
                    for dx in -12i32..=12 {
                        let d2 = (dx * dx + dy * dy) as u32;
                        if d2 <= 28 {
                            continue;
                        }
                        let nx = center.0 as i32 + dx;
                        let ny = center.1 as i32 + dy;
                        if !world.in_bounds(nx, ny) {
                            continue;
                        }
                        let (ux, uy) = (nx as u16, ny as u16);
                        if is_ocean_tile(&world, ux, uy)
                            && tile_touches_landmass(&world, ux, uy, land_id)
                        {
                            far_ocean = Some((ux, uy));
                            break 'scan;
                        }
                    }
                }

                if let Some(port_xy) = far_ocean {
                    if let Some(t) = world.town_mut(tid) {
                        t.port_tile = Some(port_xy);
                        t.has_ocean_access = true;
                        t.dock_tier = 1;
                    }

                    invalidate_and_rebuild_incremental(&mut world);
                    assert_eq!(
                        world.town(tid).unwrap().port_tile,
                        Some(port_xy),
                        "Incremental topology rebuild wiped a valid territory-expanded port"
                    );
                    assert!(world.town(tid).unwrap().has_ocean_access);

                    rebuild_topology(&mut world);
                    assert_eq!(
                        world.town(tid).unwrap().port_tile,
                        Some(port_xy),
                        "Full topology rebuild wiped a valid territory-expanded port"
                    );
                    assert!(world.town(tid).unwrap().has_ocean_access);

                    let diag = crate::diagnostics::run_diagnostics(&world);
                    assert_eq!(diag.landlocked_trade_ports, 0);

                    tested = true;
                    break 'seed_loop;
                }
            }
        }

        assert!(
            tested,
            "Failed to find an inland town 6-12 tiles from coast across 30 seeds"
        );
    }
}
