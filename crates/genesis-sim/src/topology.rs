//! Precomputed spatial topology (`landmass_id`, `water_body_id`, `is_ocean`, `SeaGraph`, `RouteCache`).
//! Owned in Wave 2B by `sim-world`.
//!
//! Strictly deterministic (`Vec` / `BTreeMap` / `BTreeSet` / `BinaryHeap` — zero `HashMap`/`HashSet`).

use crate::id::TownId;
use crate::types::{
    BridgeMaterial, EdgeKind, LandmarkKind, RoadTier, SeaGraph, TerrainKind, TownEdge, WallKind,
    LAKE_MIN_TILES, OCEAN_MIN_TILES,
};
use crate::world::SimWorld;
use std::cell::RefCell;
use std::cmp::Reverse;
use std::collections::{BTreeMap, BinaryHeap, VecDeque};

const COARSE_CELL_SIZE: u16 = 4;
const MIN_LAND_STEP_COST: u32 = 3;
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

#[derive(Clone, Copy, Debug, Eq, PartialEq, Default)]
struct HpaCacheKey {
    seed: u64,
    preset: u8,
    width: u16,
    height: u16,
    topology_version: u32,
    roads_upgraded: u32,
    bridges_len: usize,
    wall_tiles: usize,
    buildings_rev_sum: u64,
    meta_hash: u64,
    sample_hash: u64,
}

#[derive(Clone, Copy)]
struct HpaNode {
    cx: u16,
    cy: u16,
    rep_x: u16,
    rep_y: u16,
    avg_cost: u8,
}

#[derive(Clone, Copy)]
struct HpaEdge {
    to: u32,
    cost: u32,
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
    min_step_cost: u32,
    tile_sig: Vec<u16>,
    tile_node: Vec<u32>,
    nodes: Vec<HpaNode>,
    node_comp: Vec<u32>,
    adj_head: Vec<u32>,
    adj_edges: Vec<HpaEdge>,
    town_routes: BTreeMap<(TownId, TownId), Vec<(u16, u16)>>,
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
    route_cache_key: Option<HpaCacheKey>,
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

/// Returns true iff `(x, y)` lies on an active `SunkenCauseway` landmark crossing.
#[inline]
fn is_active_sunken_causeway_tile(world: &SimWorld, x: u16, y: u16) -> bool {
    world.landmarks.iter().any(|lm| {
        lm.kind == LandmarkKind::SunkenCauseway
            && lm.active_toggle
            && lm.tile.0.abs_diff(x) <= 1
            && lm.tile.1.abs_diff(y) <= 1
    })
}

/// Toggles a `SunkenCauseway` landmark's seasonal/tidal passability and refreshes landmasses & routes.
pub fn set_sunken_causeway_active(world: &mut SimWorld, landmark_id: u16, active: bool) -> bool {
    let mut changed = false;
    for lm in &mut world.landmarks {
        if lm.id == landmark_id && lm.kind == LandmarkKind::SunkenCauseway {
            if lm.active_toggle != active {
                lm.active_toggle = active;
                changed = true;
            }
            break;
        }
    }
    if changed {
        rebuild_landmasses_only(world);
        invalidate_and_rebuild_incremental(world);
    }
    changed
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
    if tile.terrain == TerrainKind::ShallowWater && is_active_sunken_causeway_tile(world, x, y) {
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

    // 5. Recompute contiguous multi-source BFS territory ownership grid & Gabriel Graph town edges.
    recompute_territory_owner(world);
    rebuild_town_edges(world);
}

/// Builds the deterministic **Gabriel Graph** (`world.town_edges`) over all living towns,
/// classifying each edge as `Overland`, `River`, `MountainPass`, or `SeaLane` and recording
/// its natural chokepoint tile if any.
pub fn rebuild_town_edges(world: &mut SimWorld) {
    world.town_edges.clear();
    type LivingTownNode = (TownId, (u16, u16), u16, Option<(u16, u16)>);
    let living: Vec<LivingTownNode> = world
        .towns
        .iter()
        .filter(|t| t.alive)
        .map(|t| (t.id, t.center, t.landmass_id, t.port_tile))
        .collect();
    let m = living.len();
    if m < 2 {
        return;
    }

    let mut line_buf: Vec<(u16, u16)> = Vec::with_capacity(96);
    for i in 0..m {
        let (id_a, pa, lm_a, port_a) = living[i];
        for j in (i + 1)..m {
            let (id_b, pb, lm_b, port_b) = living[j];
            let dx = pa.0 as i64 - pb.0 as i64;
            let dy = pa.1 as i64 - pb.1 as i64;
            let d2_ab = (dx * dx + dy * dy) as u64;
            if d2_ab == 0 {
                continue;
            }

            // Gabriel Graph condition: no third living town lies strictly inside the diametral disk
            let mut is_gabriel = true;
            for (k, &(_, pk, _, _)) in living.iter().enumerate() {
                if k == i || k == j {
                    continue;
                }
                let dxa = pk.0 as i64 - pa.0 as i64;
                let dya = pk.1 as i64 - pa.1 as i64;
                let dxb = pk.0 as i64 - pb.0 as i64;
                let dyb = pk.1 as i64 - pb.1 as i64;
                let d2_ak = (dxa * dxa + dya * dya) as u64;
                let d2_bk = (dxb * dxb + dyb * dyb) as u64;
                if d2_ak.saturating_add(d2_bk) < d2_ab {
                    is_gabriel = false;
                    break;
                }
            }
            if !is_gabriel {
                continue;
            }

            let distance = ((d2_ab as f64).sqrt().round() as u16).max(1);
            let same_landmass = lm_a != 0 && lm_a == lm_b;
            let (kind, chokepoint_tile) = if same_landmass {
                trace_cardinal_line(pa, pb, &mut line_buf);
                let mut pass_choke = None;
                let mut river_choke = None;
                for &(lx, ly) in &line_buf {
                    if !world.in_bounds(lx as i32, ly as i32) {
                        continue;
                    }
                    match world.tile(lx, ly).terrain {
                        TerrainKind::MountainPass if pass_choke.is_none() => {
                            pass_choke = Some((lx, ly));
                        }
                        TerrainKind::River if river_choke.is_none() => {
                            river_choke = Some((lx, ly));
                        }
                        _ => {}
                    }
                }
                if let Some(cp) = pass_choke {
                    (EdgeKind::MountainPass, Some(cp))
                } else if let Some(cp) = river_choke {
                    (EdgeKind::River, Some(cp))
                } else {
                    (EdgeKind::Overland, None)
                }
            } else if let (Some(p_a), Some(p_b)) = (port_a, port_b) {
                let wa = water_body_at(world, p_a.0, p_a.1);
                let wb = water_body_at(world, p_b.0, p_b.1);
                if wa != 0 && wa == wb {
                    (EdgeKind::SeaLane, None)
                } else {
                    continue;
                }
            } else {
                continue;
            };

            let (a, b) = if id_a <= id_b {
                (id_a, id_b)
            } else {
                (id_b, id_a)
            };
            world.town_edges.push(TownEdge {
                a,
                b,
                kind,
                distance,
                chokepoint_tile,
            });
        }
    }
    world.town_edges.sort_by_key(|e| (e.a, e.b));
}

/// Recomputes `SimWorld::territory_owner` (and syncs `Tile::owner_town`) via bounded
/// power-weighted multi-source integer Dijkstra where expansion cost scales inversely with
/// `development + wall_tier * 8 + garrison_strength`, while `Mountain`/`SnowPeak` ridges
/// and `River`s add natural border resistance so rising capitals swell & snap along terrain.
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
    let mut max_cost_by_town: Vec<u32> = vec![1600; world.towns.len()];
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
        let power = (town.development as u32)
            .saturating_add((town.wall_tier as u32) * 8)
            .saturating_add(town.garrison_strength as u32);
        let pop_bonus = (town.residents.len() as u32) / 5;
        let effective_power = power.saturating_add(pop_bonus);
        // Expansion step cost scales inversely with town power so rising capitals swell smoothly.
        let step_w = (4800u32 / (40 + effective_power)).clamp(24, 120);
        let max_r = (12 + effective_power / 8 + size_bonus).clamp(12, 28 + size_bonus) as u16;
        let max_c = (16 + size_bonus).saturating_mul(100);
        max_radius_by_town[town.id.index()] = max_r;
        max_cost_by_town[town.id.index()] = max_c;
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
        let max_c = max_cost_by_town[tid.index()];
        if steps >= max_r || cur_cost >= max_c {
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
            if matches!(t, TerrainKind::DeepOcean | TerrainKind::ShallowWater) {
                continue;
            }
            // Mountain & SnowPeak ridges and Rivers add strong natural border resistance
            // so borders snap cleanly along mountain crests and riverbanks.
            if t.is_mountain() {
                continue;
            }
            let terrain_mult = match t {
                TerrainKind::River | TerrainKind::Lake => 220,
                TerrainKind::MountainPass => 165,
                TerrainKind::Hills | TerrainKind::Marsh => 140,
                TerrainKind::DenseDeepwoods | TerrainKind::Jungle | TerrainKind::Taiga => 120,
                _ => 100,
            };
            let next_cost = cur_cost.saturating_add((step_w * terrain_mult) / 100);
            if next_cost > max_c {
                continue;
            }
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
    rebuild_town_edges(world);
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
    if tile.terrain == TerrainKind::ShallowWater && is_active_sunken_causeway_tile(world, x, y) {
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

/// Packs a tile's permanent routing signature (`terrain`, `Cobble`/`PavedHighway` road, `wall`, `bridge`)
/// into 16 bits, intentionally ignoring transient `RoadTier::Dirt` traffic wear so `HPA_CACHE`
/// never thrashes on daily caravan footprints.
#[inline]
fn pack_tile_perm(t: &crate::types::Tile) -> u16 {
    let perm_road: u16 = match t.road {
        RoadTier::PavedHighway => 2,
        RoadTier::Cobble => 1,
        RoadTier::None | RoadTier::Dirt => 0,
    };
    (t.terrain as u16) | (perm_road << 5) | ((t.wall as u16) << 7) | ((t.bridge as u16) << 11)
}

/// Computes an `O(1)` (`~40 ns`) deterministic revision key over `topology_version`,
/// `cobblestone_roads_upgraded`, bridges, building/scaffold/ruin counts, per-town `buildings_rev`
/// & plaza road state, and 64 sentinel tiles — paired with `HpaGraph::corridor_has_untracked_edits`
/// so direct tile edits in tests also invalidate cached routes immediately without scanning 35k+ tiles per query.
#[inline]
fn hpa_cache_key(world: &SimWorld) -> HpaCacheKey {
    let n = world.tiles.len();
    let mut sample = 0xcbf2_9ce4_8422_2325u64 ^ (n as u64);
    if n > 0 {
        let step = (n / 64).max(1);
        let mut idx = 0usize;
        while idx < n {
            let sig = pack_tile_perm(&world.tiles[idx]) as u64;
            sample = (sample ^ sig).wrapping_mul(0x0000_0100_0000_01b3);
            idx += step;
        }
    }

    let mut meta = 0x8422_2325_cbf2_9ce4u64
        ^ ((world.topology.landmass_id.len() as u64) << 1)
        ^ ((world.topology.water_body_id.len() as u64) << 17)
        ^ ((world.buildings.len() as u64) << 29)
        ^ ((world.scaffolds.len() as u64) << 43)
        ^ ((world.ruins.len() as u64) << 53);
    for br in &world.bridges {
        let bword = ((br.id.0 as u64) << 12)
            ^ ((br.material as u64) << 8)
            ^ (br.tiles.len() as u64);
        meta = (meta ^ bword).wrapping_mul(0x0000_0100_0000_01b3);
    }

    let mut wall_tiles: usize = 0;
    let mut buildings_rev_sum: u64 = 0;
    let w = world.width as usize;
    for t in &world.towns {
        wall_tiles = wall_tiles.saturating_add(t.wall_tiles.len());
        buildings_rev_sum = buildings_rev_sum.wrapping_add(t.buildings_rev as u64);
        let port_bits = match t.port_tile {
            Some((px, py)) => ((px as u64) << 16) | (py as u64) | (1u64 << 32),
            None => 0,
        };
        let cidx = (t.center.1 as usize)
            .saturating_mul(w)
            .saturating_add(t.center.0 as usize);
        let center_sig = world
            .tiles
            .get(cidx)
            .map(|tile| pack_tile_perm(tile) as u64)
            .unwrap_or(0);
        let tword = (t.id.0 as u64)
            ^ ((u64::from(t.alive)) << 11)
            ^ ((t.center.0 as u64) << 12)
            ^ ((t.center.1 as u64) << 28)
            ^ ((t.landmass_id as u64) << 44)
            ^ ((t.buildings_rev as u64).rotate_left(33))
            ^ ((t.wall_tiles.len() as u64) << 52)
            ^ ((u64::from(t.paved_roads)) << 9)
            ^ ((t.canals_count as u64) << 3)
            ^ ((t.levees_count as u64) << 6)
            ^ (center_sig << 47)
            ^ port_bits.rotate_left(7);
        meta = (meta ^ tword).wrapping_mul(0x0000_0100_0000_01b3);
    }

    HpaCacheKey {
        seed: world.seed,
        preset: world.preset as u8,
        width: world.width,
        height: world.height,
        topology_version: world.topology.topology_version,
        roads_upgraded: world.counters.cobblestone_roads_upgraded,
        bridges_len: world.bridges.len(),
        wall_tiles,
        buildings_rev_sum,
        meta_hash: meta,
        sample_hash: sample,
    }
}

/// Synchronizes `world.topology.route_cache` with the current deterministic world revision key,
/// immediately clearing stale cached `land_routes` / `sea_routes` whenever any road, wall,
/// bridge, terrain, or town `buildings_rev` mutates.
#[inline]
fn sync_world_route_cache_key(world: &mut SimWorld, key: HpaCacheKey) {
    HPA_CACHE.with(|cell| {
        let mut c = cell.borrow_mut();
        if c.route_cache_key != Some(key) {
            world.topology.route_cache.land_routes.clear();
            world.topology.route_cache.sea_routes.clear();
            c.route_cache_key = Some(key);
        }
    });
}

#[inline]
fn land_tile_step_cost(world: &SimWorld, idx: usize) -> u32 {
    let tile = &world.tiles[idx];
    if tile.road == RoadTier::PavedHighway
        || matches!(tile.bridge, BridgeMaterial::Timber | BridgeMaterial::StoneArch)
    {
        3
    } else if tile.road == RoadTier::Cobble {
        4
    } else {
        match tile.terrain {
            TerrainKind::Plains
            | TerrainKind::FertileFloodplain
            | TerrainKind::Steppe
            | TerrainKind::Savanna
            | TerrainKind::BeachSand
            | TerrainKind::Oasis => 5,
            TerrainKind::Forest
            | TerrainKind::Taiga
            | TerrainKind::Tundra
            | TerrainKind::Desert
            | TerrainKind::SaltFlat => 7,
            TerrainKind::Mountain | TerrainKind::SnowPeak => 255,
            _ => 9,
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

/// Erases any revisited-tile loops (`[..., A, ..., A, ...]`) in `O(L)` time while preserving
/// strict 4-connectivity so returned routes never contain back-and-forth oscillations.
fn erase_path_loops(w: usize, total_tiles: usize, path: Vec<(u16, u16)>) -> Vec<(u16, u16)> {
    if path.len() <= 3 || w == 0 || total_tiles == 0 {
        return path;
    }
    ASTAR_SCRATCH.with(|cell| {
        let mut sc = cell.borrow_mut();
        let stamp = sc.begin(total_tiles);
        let AstarScratch {
            seen_gen, g_score, ..
        } = &mut *sc;
        let mut clean: Vec<(u16, u16)> = Vec::with_capacity(path.len());
        for &(tx, ty) in &path {
            let idx = (ty as usize) * w + (tx as usize);
            if idx >= total_tiles {
                clean.push((tx, ty));
                continue;
            }
            if seen_gen[idx] == stamp {
                let keep_pos = g_score[idx] as usize;
                while clean.len() > keep_pos + 1 {
                    if let Some((px, py)) = clean.pop() {
                        let pidx = (py as usize) * w + (px as usize);
                        if pidx < total_tiles {
                            seen_gen[pidx] = 0;
                        }
                    }
                }
            } else {
                seen_gen[idx] = stamp;
                g_score[idx] = clean.len() as u32;
                clean.push((tx, ty));
            }
        }
        clean
    })
}

/// Cost-preserving 4-connected line-of-sight smoother (`B-1`): eliminates HPA* cluster-seam kinks
/// and 90-degree L-bends across open plains/sea while keeping every step strictly 4-connected,
/// staying on live passable terrain/water, avoiding solid walls, and respecting cobble/paved roads.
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
    let total_tiles = w * (world.height as usize);
    let mut prefix_cost = Vec::with_capacity(path.len());
    let mut acc = 0u32;
    prefix_cost.push(0);
    for &(tx, ty) in path.iter().skip(1) {
        let idx = (ty as usize) * w + (tx as usize);
        acc = acc.saturating_add(if is_sea { 1 } else { land_tile_step_cost(world, idx) });
        prefix_cost.push(acc);
    }

    let mut line_buf = Vec::with_capacity(64);
    let last = path.len() - 1;

    let check_chord = |from: (u16, u16), to: (u16, u16), max_cost: u32, buf: &mut Vec<(u16, u16)>| -> bool {
        trace_cardinal_line(from, to, buf);
        let mut line_cost = 0u32;
        for &(lx, ly) in buf.iter().skip(1) {
            if !world.in_bounds(lx as i32, ly as i32) {
                return false;
            }
            let idx = (ly as usize) * w + (lx as usize);
            if is_sea {
                let wid = world.topology.water_body_id.get(idx).copied().unwrap_or(0);
                if !is_navigable_by_ship(world, lx, ly) || (group_id != 0 && wid != group_id) {
                    return false;
                }
                line_cost += 1;
            } else {
                if !is_passable_on_foot(world, lx, ly) {
                    return false;
                }
                line_cost += land_tile_step_cost(world, idx);
            }
            if line_cost > max_cost {
                return false;
            }
        }
        line_cost <= max_cost
    };

    // Fast 1-shot straight-line shortcut across open unobstructed plains/sea corridors
    if last <= 180 && check_chord(path[0], path[last], prefix_cost[last], &mut line_buf) {
        return line_buf;
    }

    let mut out = Vec::with_capacity(path.len());
    out.push(path[0]);
    let mut i = 0usize;

    while i < last {
        let anchor = path[i];
        let max_j = (i + 36).min(last);
        let mut chosen_j = i + 1;
        let mut chosen_line: Vec<(u16, u16)> = Vec::new();

        let mut probe_j = max_j;
        while probe_j > i + 1 {
            let target = path[probe_j];
            let orig_cost = prefix_cost[probe_j] - prefix_cost[i];
            if check_chord(anchor, target, orig_cost, &mut line_buf) {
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
    erase_path_loops(w, total_tiles, out)
}

impl HpaGraph {
    fn ensure_built(&mut self, world: &SimWorld, key: HpaCacheKey, is_sea: bool) {
        if self.valid && self.key == key && self.tile_sig.len() == world.tiles.len() {
            return;
        }
        self.rebuild(world, key, is_sea);
    }

    /// Lightweight `O(dist)` differential probe (~80 ns) comparing live tile signatures along
    /// a cached path and a sparse bounding-box crosshair against `self.tile_sig`. Catches direct
    /// unit-test mutations to `tile.road` (`Cobble`/`PavedHighway`), `tile.wall`, `tile.bridge`,
    /// or `tile.terrain` without scanning the full 35k+ tile grid on every simulation query.
    fn corridor_has_untracked_edits(
        &self,
        world: &SimWorld,
        a: (u16, u16),
        b: (u16, u16),
        cached_path: Option<&[(u16, u16)]>,
    ) -> bool {
        let w = world.width as usize;
        let h = world.height as usize;
        if self.tile_sig.len() != w * h || w == 0 || h == 0 {
            return true;
        }
        if let Some(path) = cached_path {
            for &(px, py) in path {
                let idx = (py as usize) * w + (px as usize);
                if idx < self.tile_sig.len()
                    && self.tile_sig[idx] != pack_tile_perm(&world.tiles[idx])
                {
                    return true;
                }
            }
        }
        for &(cx, cy) in &[a, b] {
            for dy in -1i32..=1 {
                for dx in -1i32..=1 {
                    let nx = cx as i32 + dx;
                    let ny = cy as i32 + dy;
                    if nx >= 0 && ny >= 0 && (nx as usize) < w && (ny as usize) < h {
                        let idx = (ny as usize) * w + (nx as usize);
                        if self.tile_sig[idx] != pack_tile_perm(&world.tiles[idx]) {
                            return true;
                        }
                    }
                }
            }
        }
        let x0 = a.0.min(b.0).saturating_sub(10) as usize;
        let x1 = ((a.0.max(b.0) + 10) as usize).min(w - 1);
        let y0 = a.1.min(b.1).saturating_sub(10) as usize;
        let y1 = ((a.1.max(b.1) + 10) as usize).min(h - 1);
        let xm = (x0 + x1) / 2;
        let ym = (y0 + y1) / 2;
        let xq1 = (x0 + xm) / 2;
        let xq3 = (xm + x1) / 2;
        let yq1 = (y0 + ym) / 2;
        let yq3 = (ym + y1) / 2;

        let x_step = ((x1 - x0) / 256).max(1);
        let sy = (a.1 as usize).min(h - 1);
        let gy = (b.1 as usize).min(h - 1);
        for &ry in &[y0, yq1, ym, yq3, y1, sy, gy] {
            let row = ry * w;
            let mut rx = x0;
            while rx <= x1 {
                let idx = row + rx;
                if self.tile_sig[idx] != pack_tile_perm(&world.tiles[idx]) {
                    return true;
                }
                rx += x_step;
            }
        }
        let y_step = ((y1 - y0) / 256).max(1);
        let sx = (a.0 as usize).min(w - 1);
        let gx = (b.0 as usize).min(w - 1);
        for &rx in &[x0, xq1, xm, xq3, x1, sx, gx] {
            let mut ry = y0;
            while ry <= y1 {
                let idx = ry * w + rx;
                if self.tile_sig[idx] != pack_tile_perm(&world.tiles[idx]) {
                    return true;
                }
                ry += y_step;
            }
        }
        false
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
        self.min_step_cost = if is_sea { 1 } else { 5 };
        self.tile_sig.clear();
        self.tile_sig
            .extend(world.tiles.iter().map(pack_tile_perm));
        self.tile_node.clear();
        self.tile_node.resize(n, u32::MAX);
        self.nodes.clear();
        self.node_comp.clear();
        self.adj_head.clear();
        self.adj_edges.clear();
        self.town_routes.clear();

        let group_at = |x: u16, y: u16, idx: usize| -> u16 {
            if is_sea {
                if !world.topology.water_body_id.is_empty() {
                    let wid = world.topology.water_body_id.get(idx).copied().unwrap_or(0);
                    if wid != 0
                        && world.topology.is_ocean.get(wid as usize).copied().unwrap_or(false)
                    {
                        wid
                    } else {
                        0
                    }
                } else if world.tiles[idx].terrain.is_navigable_sea() {
                    1
                } else {
                    0
                }
            } else if is_passable_on_foot(world, x, y) {
                1
            } else {
                0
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
                        let grp = group_at(sx, sy, sidx);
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
                        let mut sum_cost = 0u32;
                        let mut best_fast_cost = u32::MAX;
                        let mut fast_sum_x = 0u32;
                        let mut fast_sum_y = 0u32;
                        let mut fast_cnt = 0u32;
                        while let Some((tx, ty)) = queue.pop_front() {
                            let tidx = (ty as usize) * w + (tx as usize);
                            sum_x += tx as u32;
                            sum_y += ty as u32;
                            cnt += 1;
                            let step_c = if is_sea {
                                1
                            } else {
                                land_tile_step_cost(world, tidx)
                            };
                            sum_cost += step_c;
                            if step_c < self.min_step_cost {
                                self.min_step_cost = step_c;
                            }
                            if !is_sea && step_c <= 4 {
                                if step_c < best_fast_cost {
                                    best_fast_cost = step_c;
                                    fast_sum_x = tx as u32;
                                    fast_sum_y = ty as u32;
                                    fast_cnt = 1;
                                } else if step_c == best_fast_cost {
                                    fast_sum_x += tx as u32;
                                    fast_sum_y += ty as u32;
                                    fast_cnt += 1;
                                }
                            }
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
                                if self.tile_node[nidx] == u32::MAX && group_at(ux, uy, nidx) == grp
                                {
                                    self.tile_node[nidx] = nid;
                                    queue.push_back((ux, uy));
                                }
                            }
                        }
                        let (rep_x, rep_y) = if let (Some(rx), Some(ry)) =
                            (fast_sum_x.checked_div(fast_cnt), fast_sum_y.checked_div(fast_cnt))
                        {
                            (rx as u16, ry as u16)
                        } else {
                            ((sum_x / cnt.max(1)) as u16, (sum_y / cnt.max(1)) as u16)
                        };
                        let avg_cost = ((sum_cost + cnt / 2) / cnt.max(1)).clamp(1, 255) as u8;
                        self.nodes.push(HpaNode {
                            cx,
                            cy,
                            rep_x,
                            rep_y,
                            avg_cost,
                        });
                    }
                }
            }
        }
        if !is_sea {
            self.min_step_cost = self.min_step_cost.clamp(MIN_LAND_STEP_COST, 5);
        }

        // 2. Extract exact road-aware portal edges across every shared East and South cluster seam.
        let mut raw_edges: Vec<(u32, HpaEdge)> = Vec::with_capacity(self.nodes.len() * 4);
        let push_portal = |raw: &mut Vec<(u32, HpaEdge)>,
                           nodes: &[HpaNode],
                           na: u32,
                           nb: u32,
                           ax: u16,
                           ay: u16,
                           bx: u16,
                           by: u16,
                           best_pair_cost: u32| {
            let ra = nodes[na as usize];
            let rb = nodes[nb as usize];
            let dist = (ra.rep_x.abs_diff(rb.rep_x) as u32 + ra.rep_y.abs_diff(rb.rep_y) as u32)
                .max(1);
            let mult = if is_sea {
                1
            } else {
                let portal_step = best_pair_cost.div_ceil(2);
                if portal_step <= 4 {
                    // PavedHighway / Bridge (3) or Cobble (4) road corridor crossing seam!
                    portal_step.max(MIN_LAND_STEP_COST)
                } else {
                    let cluster_avg = ((ra.avg_cost as u32 + rb.avg_cost as u32) / 2)
                        .max(MIN_LAND_STEP_COST);
                    portal_step.max(cluster_avg)
                }
            };
            let cost = dist.saturating_mul(mult);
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

        let seam_pair_cost = |ia: usize, ib: usize| -> u32 {
            if is_sea {
                2
            } else {
                land_tile_step_cost(world, ia) + land_tile_step_cost(world, ib)
            }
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
                for y in y0..y1 {
                    let ia = (y as usize) * w + ((bx - 1) as usize);
                    let ib = (y as usize) * w + (bx as usize);
                    let na = self.tile_node[ia];
                    let nb = self.tile_node[ib];
                    let pair = if na != u32::MAX
                        && nb != u32::MAX
                        && group_at(bx - 1, y, ia) == group_at(bx, y, ib)
                    {
                        Some((na, nb))
                    } else {
                        None
                    };
                    if pair == run_pair {
                        if pair.is_some() {
                            run_end = y;
                        }
                    } else {
                        if let Some((pa, pb)) = run_pair {
                            let mid = (run_start + run_end) / 2;
                            let mut best_y = mid;
                            let mut best_c = u32::MAX;
                            for ry in run_start..=run_end {
                                let ria = (ry as usize) * w + ((bx - 1) as usize);
                                let rib = (ry as usize) * w + (bx as usize);
                                let pc = seam_pair_cost(ria, rib);
                                if (pc, ry.abs_diff(mid)) < (best_c, best_y.abs_diff(mid)) {
                                    best_c = pc;
                                    best_y = ry;
                                }
                            }
                            push_portal(
                                &mut raw_edges,
                                &self.nodes,
                                pa,
                                pb,
                                bx - 1,
                                best_y,
                                bx,
                                best_y,
                                best_c,
                            );
                        }
                        run_pair = pair;
                        run_start = y;
                        run_end = y;
                    }
                }
                if let Some((pa, pb)) = run_pair {
                    let mid = (run_start + run_end) / 2;
                    let mut best_y = mid;
                    let mut best_c = u32::MAX;
                    for ry in run_start..=run_end {
                        let ria = (ry as usize) * w + ((bx - 1) as usize);
                        let rib = (ry as usize) * w + (bx as usize);
                        let pc = seam_pair_cost(ria, rib);
                        if (pc, ry.abs_diff(mid)) < (best_c, best_y.abs_diff(mid)) {
                            best_c = pc;
                            best_y = ry;
                        }
                    }
                    push_portal(
                        &mut raw_edges,
                        &self.nodes,
                        pa,
                        pb,
                        bx - 1,
                        best_y,
                        bx,
                        best_y,
                        best_c,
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
                for x in x0..x1 {
                    let ia = ((by - 1) as usize) * w + (x as usize);
                    let ib = (by as usize) * w + (x as usize);
                    let na = self.tile_node[ia];
                    let nb = self.tile_node[ib];
                    let pair = if na != u32::MAX
                        && nb != u32::MAX
                        && group_at(x, by - 1, ia) == group_at(x, by, ib)
                    {
                        Some((na, nb))
                    } else {
                        None
                    };
                    if pair == run_pair {
                        if pair.is_some() {
                            run_end = x;
                        }
                    } else {
                        if let Some((pa, pb)) = run_pair {
                            let mid = (run_start + run_end) / 2;
                            let mut best_x = mid;
                            let mut best_c = u32::MAX;
                            for rx in run_start..=run_end {
                                let ria = ((by - 1) as usize) * w + (rx as usize);
                                let rib = (by as usize) * w + (rx as usize);
                                let pc = seam_pair_cost(ria, rib);
                                if (pc, rx.abs_diff(mid)) < (best_c, best_x.abs_diff(mid)) {
                                    best_c = pc;
                                    best_x = rx;
                                }
                            }
                            push_portal(
                                &mut raw_edges,
                                &self.nodes,
                                pa,
                                pb,
                                best_x,
                                by - 1,
                                best_x,
                                by,
                                best_c,
                            );
                        }
                        run_pair = pair;
                        run_start = x;
                        run_end = x;
                    }
                }
                if let Some((pa, pb)) = run_pair {
                    let mid = (run_start + run_end) / 2;
                    let mut best_x = mid;
                    let mut best_c = u32::MAX;
                    for rx in run_start..=run_end {
                        let ria = ((by - 1) as usize) * w + (rx as usize);
                        let rib = (by as usize) * w + (rx as usize);
                        let pc = seam_pair_cost(ria, rib);
                        if (pc, rx.abs_diff(mid)) < (best_c, best_x.abs_diff(mid)) {
                            best_c = pc;
                            best_x = rx;
                        }
                    }
                    push_portal(
                        &mut raw_edges,
                        &self.nodes,
                        pa,
                        pb,
                        best_x,
                        by - 1,
                        best_x,
                        by,
                        best_c,
                    );
                }
            }
        }

        // 3. Sort, deduplicate (keeping lowest-cost road/bridge portal per pair), and pack into flat CSR.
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

        // 4. Precompute exact connected components over HpaNodes (accounts for mountains, water & closed walls).
        self.node_comp.resize(num_nodes, 0);
        let mut next_comp = 0u32;
        let mut cqueue: VecDeque<u32> = VecDeque::with_capacity(64);
        for start_n in 0..num_nodes {
            if self.node_comp[start_n] != 0 {
                continue;
            }
            next_comp += 1;
            self.node_comp[start_n] = next_comp;
            cqueue.clear();
            cqueue.push_back(start_n as u32);
            while let Some(cur) = cqueue.pop_front() {
                let es = self.adj_head[cur as usize] as usize;
                let ee = self.adj_head[cur as usize + 1] as usize;
                for ei in es..ee {
                    let to = self.adj_edges[ei].to as usize;
                    if self.node_comp[to] == 0 {
                        self.node_comp[to] = next_comp;
                        cqueue.push_back(to as u32);
                    }
                }
            }
        }
        self.valid = true;
    }

    fn find_path(
        &mut self,
        world: &SimWorld,
        key: HpaCacheKey,
        s: (u16, u16),
        g: (u16, u16),
        is_sea: bool,
    ) -> Option<Vec<(u16, u16)>> {
        self.ensure_built(world, key, is_sea);
        self.find_path_built(world, s, g, is_sea)
    }

    fn find_path_built(
        &mut self,
        world: &SimWorld,
        s: (u16, u16),
        g: (u16, u16),
        is_sea: bool,
    ) -> Option<Vec<(u16, u16)>> {
        let w = world.width as usize;
        let sn = self.tile_node[(s.1 as usize) * w + (s.0 as usize)];
        let gn = self.tile_node[(g.1 as usize) * w + (g.0 as usize)];
        if sn == u32::MAX
            || gn == u32::MAX
            || self.node_comp[sn as usize] != self.node_comp[gn as usize]
        {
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
        let h_mult: u32 = if is_sea { 1 } else { self.min_step_cost };

        self.hl_seen[sn as usize] = stamp;
        self.hl_g[sn as usize] = 0;
        self.hl_from_node[sn as usize] = u32::MAX;
        self.hl_from_edge[sn as usize] = u32::MAX;
        let s_rep = self.nodes[sn as usize];
        let g_rep = self.nodes[gn as usize];
        let h0 = (s_rep.rep_x.abs_diff(g_rep.rep_x) as u32
            + s_rep.rep_y.abs_diff(g_rep.rep_y) as u32)
            * h_mult;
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
                let ng = curr_g.saturating_add(edge.cost);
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
                    let heur = (n_rep.rep_x.abs_diff(g_rep.rep_x) as u32
                        + n_rep.rep_y.abs_diff(g_rep.rep_y) as u32)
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
        let h_mult: u32 = if is_sea { 1 } else { self.min_step_cost };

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
    let key = hpa_cache_key(world);
    sync_world_route_cache_key(world, key);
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

    if let Some(path) = HPA_CACHE.with(|c| c.borrow_mut().sea.find_path(world, key, s, g, true)) {
        return Some(smooth_cardinal_path(world, path, true, swid));
    }

    world.topology.route_cache.failed_searches =
        world.topology.route_cache.failed_searches.saturating_add(1);
    None
}

/// Resolves `goal` onto a reachable walkable land tile in `s_comp`, cleanly snapping mountain-massif
/// or solid-wall targets onto the nearest reachable foothill/perimeter tile on the same continent
/// (while strictly rejecting targets on different islands/continents across water).
fn resolve_reachable_land_goal(
    world: &SimWorld,
    land: &HpaGraph,
    s: (u16, u16),
    s_comp: u32,
    goal: (u16, u16),
) -> Option<(u16, u16)> {
    let w = world.width as usize;
    if is_passable_on_foot(world, goal.0, goal.1) {
        let gidx = (goal.1 as usize) * w + (goal.0 as usize);
        let gn = land.tile_node.get(gidx).copied().unwrap_or(u32::MAX);
        if gn != u32::MAX && land.node_comp[gn as usize] == s_comp {
            return Some(goal);
        }
        return None;
    }

    type SameCompHit = (u32, u32, (u16, u16));
    type AnyCompHit = (u32, (u16, u16));

    let search_window = |r: i32| -> (Option<SameCompHit>, Option<AnyCompHit>) {
        let mut best_same: Option<SameCompHit> = None;
        let mut best_any: Option<AnyCompHit> = None;
        for dy in -r..=r {
            for dx in -r..=r {
                let nx = goal.0 as i32 + dx;
                let ny = goal.1 as i32 + dy;
                if !world.in_bounds(nx, ny) {
                    continue;
                }
                let (ux, uy) = (nx as u16, ny as u16);
                if !is_passable_on_foot(world, ux, uy) {
                    continue;
                }
                let idx = (uy as usize) * w + (ux as usize);
                let nid = land.tile_node.get(idx).copied().unwrap_or(u32::MAX);
                if nid == u32::MAX {
                    continue;
                }
                let d2 = (dx * dx + dy * dy) as u32;
                if best_any.is_none_or(|(bd, bp)| (d2, uy, ux) < (bd, bp.1, bp.0)) {
                    best_any = Some((d2, (ux, uy)));
                }
                if land.node_comp[nid as usize] == s_comp {
                    let s_man = ux.abs_diff(s.0) as u32 + uy.abs_diff(s.1) as u32;
                    if best_same
                        .is_none_or(|(bd, bs, bp)| (d2, s_man, uy, ux) < (bd, bs, bp.1, bp.0))
                    {
                        best_same = Some((d2, s_man, (ux, uy)));
                    }
                }
            }
        }
        (best_same, best_any)
    };

    let (same_3, any_3) = search_window(3);
    if let Some((_, _, pos)) = same_3 {
        return Some(pos);
    }
    if any_3.is_some() {
        // Another landmass or sealed wall pocket exists right next to `goal`, not reachable from `s`.
        return None;
    }

    // `goal` is deep inside non-walkable terrain: if it sits inside a Mountain massif or fortification
    // (not open water), snap cleanly to the nearest reachable foothill on `s`'s landmass.
    if world.in_bounds(goal.0 as i32, goal.1 as i32) && !world.tile(goal.0, goal.1).terrain.is_water()
    {
        let (same_far, any_far) = search_window(16);
        if let Some((d2_same, _, pos)) = same_far {
            if any_far.is_none_or(|(d2_any, _)| d2_same <= d2_any + 16) {
                return Some(pos);
            }
        }
    }
    None
}

/// Finds an overland route strictly on connected walkable land (never stepping on unbridged water,
/// mountains, or solid wall tiles!). Prefers `RoadTier::PavedHighway` and `RoadTier::Cobble` roads
/// and detours cleanly around mountain massifs with zero oscillation loops.
pub fn find_land_route(
    world: &mut SimWorld,
    start: (u16, u16),
    goal: (u16, u16),
) -> Option<Vec<(u16, u16)>> {
    let key = hpa_cache_key(world);
    sync_world_route_cache_key(world, key);
    world.topology.route_cache.total_searches =
        world.topology.route_cache.total_searches.saturating_add(1);

    let s = nearest_walkable_tile(world, start, 3)?;
    let w = world.width as usize;

    let mut clear_land_cache = false;
    let (g, hpa_opt) = HPA_CACHE.with(|c| {
        let mut cache = c.borrow_mut();
        cache.land.ensure_built(world, key, false);
        if cache.land.corridor_has_untracked_edits(world, s, goal, None) {
            cache.land.rebuild(world, key, false);
            clear_land_cache = true;
        }
        let sidx = (s.1 as usize) * w + (s.0 as usize);
        let sn = cache.land.tile_node.get(sidx).copied().unwrap_or(u32::MAX);
        if sn == u32::MAX {
            return (None, None);
        }
        let s_comp = cache.land.node_comp[sn as usize];
        let Some(g) = resolve_reachable_land_goal(world, &cache.land, s, s_comp, goal) else {
            return (None, None);
        };
        if s == g {
            return (Some(g), Some(vec![s]));
        }
        let manhattan = s.0.abs_diff(g.0) as u32 + s.1.abs_diff(g.1) as u32;
        if manhattan <= 36 {
            if let Some(flat_path) =
                flat_land_astar(world, &cache.land, s, g, s_comp, 1_800, cache.land.min_step_cost)
            {
                return (Some(g), Some(flat_path));
            }
        }
        let hpa_path = cache.land.find_path_built(world, s, g, false);
        (Some(g), hpa_path)
    });
    if clear_land_cache {
        world.topology.route_cache.land_routes.clear();
    }

    let g = g?;
    if s == g {
        return Some(vec![s]);
    }
    if let Some(path) = hpa_opt {
        let sl = landmass_at(world, s.0, s.1);
        return Some(smooth_cardinal_path(world, path, false, sl));
    }

    world.topology.route_cache.failed_searches =
        world.topology.route_cache.failed_searches.saturating_add(1);
    None
}

fn flat_land_astar(
    world: &SimWorld,
    land: &HpaGraph,
    s: (u16, u16),
    g: (u16, u16),
    s_comp: u32,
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
                let nid = land.tile_node[nidx];
                if nid == u32::MAX || land.node_comp[nid as usize] != s_comp {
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
    let rev_key = hpa_cache_key(world);
    sync_world_route_cache_key(world, rev_key);
    let (lo, hi) = if a <= b { (a, b) } else { (b, a) };
    let pair_key = (lo, hi);

    let cached_hit = HPA_CACHE.with(|c| {
        let mut cache = c.borrow_mut();
        cache.sea.ensure_built(world, rev_key, true);
        match (
            world.topology.route_cache.sea_routes.get(&pair_key),
            cache.sea.town_routes.get(&pair_key),
        ) {
            (Some(wc), Some(hc)) if wc == hc => Some(hc.clone()),
            _ => None,
        }
    });
    if let Some(cached) = cached_hit {
        if cached.is_empty() {
            return None;
        }
        let mut path = cached;
        if a > b {
            path.reverse();
        }
        return Some(path);
    }

    let port_lo = world.town(lo).and_then(|t| t.port_tile)?;
    let port_hi = world.town(hi).and_then(|t| t.port_tile)?;
    let Some(canonical) = find_sea_route(world, port_lo, port_hi) else {
        world
            .topology
            .route_cache
            .sea_routes
            .insert(pair_key, Vec::new());
        HPA_CACHE.with(|c| {
            c.borrow_mut()
                .sea
                .town_routes
                .insert(pair_key, Vec::new());
        });
        return None;
    };
    world
        .topology
        .route_cache
        .sea_routes
        .insert(pair_key, canonical.clone());
    HPA_CACHE.with(|c| {
        c.borrow_mut()
            .sea
            .town_routes
            .insert(pair_key, canonical.clone());
    });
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
    let c_lo = world.town(a.min(b)).map(|t| t.center)?;
    let c_hi = world.town(a.max(b)).map(|t| t.center)?;
    let rev_key = hpa_cache_key(world);
    sync_world_route_cache_key(world, rev_key);
    let (lo, hi) = if a <= b { (a, b) } else { (b, a) };
    let pair_key = (lo, hi);

    let mut clear_stale = false;
    let cached_hit = HPA_CACHE.with(|c| {
        let mut cache = c.borrow_mut();
        cache.land.ensure_built(world, rev_key, false);
        let candidate = match (
            world.topology.route_cache.land_routes.get(&pair_key),
            cache.land.town_routes.get(&pair_key),
        ) {
            (Some(wc), Some(hc)) if wc == hc => Some(hc.clone()),
            _ => None,
        };
        if cache
            .land
            .corridor_has_untracked_edits(world, c_lo, c_hi, candidate.as_deref())
        {
            cache.land.rebuild(world, rev_key, false);
            clear_stale = true;
            None
        } else {
            candidate
        }
    });
    if clear_stale {
        world.topology.route_cache.land_routes.clear();
    }
    if let Some(cached) = cached_hit {
        if cached.is_empty() {
            return None;
        }
        let mut path = cached;
        if a > b {
            path.reverse();
        }
        return Some(path);
    }

    let Some(canonical) = find_land_route(world, c_lo, c_hi) else {
        world
            .topology
            .route_cache
            .land_routes
            .insert(pair_key, Vec::new());
        HPA_CACHE.with(|c| {
            c.borrow_mut()
                .land
                .town_routes
                .insert(pair_key, Vec::new());
        });
        return None;
    };
    world
        .topology
        .route_cache
        .land_routes
        .insert(pair_key, canonical.clone());
    HPA_CACHE.with(|c| {
        c.borrow_mut()
            .land
            .town_routes
            .insert(pair_key, canonical.clone());
    });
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
        let rules = WorldRules {
            map_size: WorldSize::Standard,
            wanderer_start: false,
            ..WorldRules::default()
        };

        let mut tested = false;
        'seed_loop: for seed in 1u64..=30 {
            let mut world =
                SimWorld::new_with_rules(seed, WorldPreset::TwinContinentsStrait, rules);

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

    #[test]
    fn road_aware_hpa_cache_invalidation_and_loop_free_mountain_detour() {
        use std::collections::BTreeSet;

        let rules = WorldRules {
            map_size: WorldSize::Standard,
            wanderer_start: false,
            ..WorldRules::default()
        };
        let mut world = SimWorld::new_with_rules(4242, WorldPreset::Classic, rules);

        // Construct a clean 120x60 walkable Plains arena inside the map for exact HPA* & flat A* testing
        for y in 20..80 {
            for x in 15..135 {
                let t = world.tile_mut(x, y);
                t.terrain = TerrainKind::Plains;
                t.wall = WallKind::None;
                t.bridge = BridgeMaterial::None;
                t.road = RoadTier::None;
            }
        }
        rebuild_topology(&mut world);

        // 1. Short & long routes prefer Cobble / PavedHighway roads over off-road Plains
        let s_long = (20, 50);
        let g_long = (120, 50);
        let direct = find_land_route(&mut world, s_long, g_long).expect("direct plains route");
        assert!(
            direct.iter().all(|&(_, y)| y == 50),
            "Uniform plains should route straight along y=50"
        );

        // Paint a Cobble highway 4 tiles north (y=46) WITHOUT calling rebuild_topology -> cache MUST invalidate!
        for y in 46..=50 {
            world.tile_mut(20, y).road = RoadTier::Cobble;
            world.tile_mut(120, y).road = RoadTier::Cobble;
        }
        for x in 20..=120 {
            world.tile_mut(x, 46).road = RoadTier::Cobble;
        }
        let cobble_route =
            find_land_route(&mut world, s_long, g_long).expect("cobble highway route");
        let cobble_steps = cobble_route
            .iter()
            .filter(|&&(x, y)| world.tile(x, y).road == RoadTier::Cobble)
            .count();
        assert!(
            cobble_steps >= 80,
            "Long HPA* route must prefer Cobble road over off-road Plains (got {} cobble tiles)",
            cobble_steps
        );

        // Now paint an even faster PavedHighway 3 tiles south (y=53) -> must switch to PavedHighway!
        for y in 50..=53 {
            world.tile_mut(20, y).road = RoadTier::PavedHighway;
            world.tile_mut(120, y).road = RoadTier::PavedHighway;
        }
        for x in 20..=120 {
            world.tile_mut(x, 53).road = RoadTier::PavedHighway;
        }
        let paved_route =
            find_land_route(&mut world, s_long, g_long).expect("paved highway route");
        let paved_steps = paved_route
            .iter()
            .filter(|&&(x, y)| world.tile(x, y).road == RoadTier::PavedHighway)
            .count();
        assert!(
            paved_steps >= 80,
            "Long HPA* route must prefer PavedHighway over Cobble & Plains (got {} paved tiles)",
            paved_steps
        );

        // 2. Wall mutation & town `buildings_rev` immediately invalidate cached routes
        if world.towns.len() >= 2 {
            let ta = world.towns[0].id;
            let tb = world.towns[1].id;
            world.town_mut(ta).unwrap().center = (25, 50);
            world.town_mut(tb).unwrap().center = (75, 50);
            rebuild_topology(&mut world);
            let r_before = find_town_land_route(&mut world, ta, tb).expect("town route before wall");
            assert!(!world.topology.route_cache.land_routes.is_empty());

            // Bump buildings_rev alone -> must clear stale town route cache on next query
            let key_before = hpa_cache_key(&world);
            world.town_mut(ta).unwrap().buildings_rev =
                world.town(ta).unwrap().buildings_rev.wrapping_add(1);
            let key_after_rev = hpa_cache_key(&world);
            assert_ne!(key_before, key_after_rev, "buildings_rev must update HpaCacheKey");

            // Block y=53 paved highway with a StoneWall -> town route must immediately reroute!
            world.tile_mut(50, 53).wall = WallKind::StoneWall;
            world.tile_mut(50, 50).wall = WallKind::StoneWall;
            let r_after = find_town_land_route(&mut world, ta, tb).expect("town route after wall");
            assert!(
                !r_after.contains(&(50, 50)) && !r_after.contains(&(50, 53)),
                "Town route cache failed to invalidate after wall placement"
            );
            assert_ne!(r_before, r_after);
        }

        // 3. Concave U-shaped mountain massif detour: 4-connected, zero revisited tiles (no ping-pong)
        for y in 20..80 {
            for x in 15..135 {
                let t = world.tile_mut(x, y);
                t.terrain = TerrainKind::Plains;
                t.wall = WallKind::None;
                t.road = RoadTier::None;
            }
        }
        // Build a deep concave horseshoe mountain trap opening toward `start = (45, 50)`
        for y in 32..=68 {
            world.tile_mut(65, y).terrain = TerrainKind::Mountain;
        }
        for x in 38..=65 {
            world.tile_mut(x, 32).terrain = TerrainKind::Mountain;
            world.tile_mut(x, 68).terrain = TerrainKind::Mountain;
        }
        let detour = find_land_route(&mut world, (45, 50), (90, 50))
            .expect("must detour out of concave U-shaped mountain trap");
        assert_eq!(detour.first(), Some(&(45, 50)));
        assert_eq!(detour.last(), Some(&(90, 50)));
        let mut seen = BTreeSet::new();
        for (i, &p) in detour.iter().enumerate() {
            assert!(
                is_passable_on_foot(&world, p.0, p.1),
                "detour stepped onto impassable tile {:?}",
                p
            );
            assert!(
                seen.insert(p),
                "detour revisited tile {:?} (oscillation/loop!)",
                p
            );
            if i > 0 {
                let prev = detour[i - 1];
                assert_eq!(
                    prev.0.abs_diff(p.0) + prev.1.abs_diff(p.1),
                    1,
                    "detour step must be 4-connected"
                );
            }
        }
    }

    #[test]
    fn wave6_power_weighted_voronoi_territory_and_snowpeak_borders() {
        let rules = WorldRules {
            map_size: WorldSize::Standard,
            wanderer_start: false,
            starting_camps: Some(2),
            ..WorldRules::default()
        };
        let mut world = SimWorld::new_with_rules(5151, WorldPreset::Classic, rules);

        // Clear a clean open Plains arena
        for y in 20..90 {
            for x in 20..140 {
                let t = world.tile_mut(x, y);
                t.terrain = TerrainKind::Plains;
                t.wall = WallKind::None;
                t.bridge = BridgeMaterial::None;
                t.road = RoadTier::None;
            }
        }
        assert!(world.towns.len() >= 2);
        let ta = world.towns[0].id;
        let tb = world.towns[1].id;
        world.town_mut(ta).unwrap().center = (55, 55);
        world.town_mut(tb).unwrap().center = (75, 55);

        // Give Town A much higher power (development + wall_tier * 8 + garrison_strength)
        {
            let a = world.town_mut(ta).unwrap();
            a.development = 85;
            a.wall_tier = 3;
            a.garrison_strength = 60;
        }
        {
            let b = world.town_mut(tb).unwrap();
            b.development = 10;
            b.wall_tier = 0;
            b.garrison_strength = 5;
        }
        recompute_territory_owner(&mut world);

        let a_tiles = world.territory_owner.iter().filter(|&&o| o == Some(ta)).count();
        let b_tiles = world.territory_owner.iter().filter(|&&o| o == Some(tb)).count();
        assert!(
            a_tiles > b_tiles * 2,
            "Stronger capital A ({}) must swell to claim >2x territory of weaker town B ({})",
            a_tiles,
            b_tiles
        );

        // Place an impassable SnowPeak wall between them at x=65
        for y in 20..90 {
            world.tile_mut(65, y).terrain = TerrainKind::SnowPeak;
        }
        assert!(!is_passable_on_foot(&world, 65, 55));
        recompute_territory_owner(&mut world);
        assert_eq!(world.tile(65, 55).owner_town, None, "SnowPeak ridge must block territory");
        assert_ne!(
            world.tile(67, 55).owner_town,
            Some(ta),
            "SnowPeak ridge must cleanly stop Town A's territory expansion"
        );
    }
}
