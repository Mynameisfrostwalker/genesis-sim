//! 3-tier building multiplicity, visible Scaffolds requiring hauled Timber/Stone,
//! strict tech & ocean gates (ZERO stone walls without Masonry, ZERO Market without Mathematics,
//! ZERO landlocked ports!), 6 communal Great Works, organic Dirt -> Cobble -> Paved roads,
//! Timber & Stone Arch bridges, ecological timber/soil pressure, and Urban Decay -> HistoricalRuin.
//! Owned in Wave 2B by `sim-world`.

use crate::id::{BridgeId, BuildingId, PersonId, PropertyId, RuinId, ScaffoldId, TownId};
use crate::types::*;
use crate::world::SimWorld;

// ============================================================================
// Strict Tech, Geography & 3-Tier Multiplicity Gate
// ============================================================================

/// Validates whether `town_id` is legally permitted to construct `kind` at `target_tier`.
/// Strictly enforces:
/// - `Market` requires `TechId::Mathematics` (`unresearched_market_buildings == 0`)
/// - `Dock` requires `has_ocean_access && port_tile.is_some()` + `Sailing`/`Masonry`/`OceanNavigation`
/// - `Tier 1` buildings strictly unique (`<= 1` per town, upgraded in place)
/// - `Tier 2` (`FarmPlot`, `Pasture`) bounded by town size
/// - `Tier 3` (`Dwelling`) unlimited household-driven multiples
pub fn can_build(
    world: &SimWorld,
    town_id: TownId,
    kind: BuildingKind,
    target_tier: u8,
    is_upgrade: bool,
) -> Result<(), String> {
    let Some(town) = world.town(town_id) else {
        return Err("Unknown town.".to_string());
    };
    if !town.alive {
        return Err("Cannot build in a ruined town.".to_string());
    }

    // Strict tech gates
    match kind {
        BuildingKind::Market => {
            if !town.known_techs.contains(&TechId::Mathematics) {
                return Err("Market requires Mathematics technology.".to_string());
            }
        }
        BuildingKind::Dock => {
            if !town.has_ocean_access || town.port_tile.is_none() {
                return Err("Dock requires direct ocean access.".to_string());
            }
            if !town.known_techs.contains(&TechId::Sailing) {
                return Err("Wooden Pier requires Sailing technology.".to_string());
            }
            if target_tier >= 2 && !town.known_techs.contains(&TechId::Masonry) {
                return Err("Stone Harbour requires Masonry technology.".to_string());
            }
            if target_tier >= 3 && !town.known_techs.contains(&TechId::OceanNavigation) {
                return Err("Grand Port requires Ocean Navigation technology.".to_string());
            }
        }
        BuildingKind::Smithy => {
            if !town.known_techs.contains(&TechId::Metallurgy) {
                return Err("Smithy requires Metallurgy technology.".to_string());
            }
        }
        BuildingKind::Windmill => {
            if !town.known_techs.contains(&TechId::Milling) {
                return Err("Windmill requires Milling technology.".to_string());
            }
        }
        BuildingKind::Library => {
            if !town.known_techs.contains(&TechId::Writing) {
                return Err("Library requires Writing technology.".to_string());
            }
        }
        BuildingKind::Apothecary => {
            if !town.known_techs.contains(&TechId::Herbalism) {
                return Err("Apothecary requires Herbalism technology.".to_string());
            }
        }
        BuildingKind::Kiln | BuildingKind::Granary => {
            if !town.known_techs.contains(&TechId::Pottery) {
                return Err("Granary and Kiln require Pottery technology.".to_string());
            }
        }
        BuildingKind::FarmPlot => {
            if !town.known_techs.contains(&TechId::Agriculture) {
                return Err("Farm Plot requires Agriculture technology.".to_string());
            }
        }
        BuildingKind::Pasture => {
            if !town.known_techs.contains(&TechId::AnimalHusbandry) {
                return Err("Pasture requires Animal Husbandry technology.".to_string());
            }
        }
        BuildingKind::Dwelling => {
            if target_tier == 2 && !town.known_techs.contains(&TechId::Carpentry) {
                return Err("Timber Cottage requires Carpentry.".to_string());
            }
            if target_tier >= 3 && !town.known_techs.contains(&TechId::Masonry) {
                return Err("Stone Townhouse requires Masonry.".to_string());
            }
        }
        BuildingKind::TownHall | BuildingKind::Temple => {
            if target_tier >= 3 && !town.known_techs.contains(&TechId::Masonry) {
                return Err("Stone Keep/Abbey requires Masonry.".to_string());
            }
            if target_tier >= 4 && !town.known_techs.contains(&TechId::GrandArchitecture) {
                return Err("Grand Citadel/Cathedral requires Grand Architecture.".to_string());
            }
        }
        _ => {}
    }

    // 3-tier multiplicity checks for new builds
    if !is_upgrade {
        if kind.is_unique_per_town() {
            let exists = town.buildings.iter().any(|bid| {
                world
                    .buildings
                    .get(bid.index())
                    .is_some_and(|b| b.kind == kind)
            });
            let scaffold_exists = town.scaffolds.iter().any(|sid| {
                world
                    .scaffolds
                    .get(sid.index())
                    .is_some_and(|s| !s.is_wall && !s.is_bridge && s.kind == kind)
            });
            if exists || scaffold_exists {
                return Err("Unique Tier-1 building already exists or is under construction.".to_string());
            }
        } else {
            let pop = town.residents.len();
            let cur_count = town
                .buildings
                .iter()
                .filter(|bid| {
                    world
                        .buildings
                        .get(bid.index())
                        .is_some_and(|b| b.kind == kind)
                })
                .count()
                + town
                    .scaffolds
                    .iter()
                    .filter(|sid| {
                        world
                            .scaffolds
                            .get(sid.index())
                            .is_some_and(|s| !s.is_wall && !s.is_bridge && s.kind == kind)
                    })
                    .count();
            match kind {
                BuildingKind::FarmPlot => {
                    let farm_max = match world.rules.map_size {
                        WorldSize::Small | WorldSize::Standard | WorldSize::Grand => 38,
                        WorldSize::Vast => 52,
                        WorldSize::Colossal | WorldSize::Titanic => 64,
                    };
                    let cap = ((pop * 3) / 5).max(4).min(farm_max);
                    if cur_count >= cap {
                        return Err("Farm plot limit reached for town population.".to_string());
                    }
                }
                BuildingKind::Pasture => {
                    let cap = (1 + pop / 16).min(8);
                    if cur_count >= cap {
                        return Err("Pasture limit reached for town population.".to_string());
                    }
                }
                BuildingKind::Dwelling => {
                    let cap = (pop / 3 + 5).max(3);
                    if cur_count >= cap {
                        return Err("Sufficient dwellings exist for current population.".to_string());
                    }
                }
                BuildingKind::Smithy
                | BuildingKind::Weaver
                | BuildingKind::Windmill
                | BuildingKind::Tavern
                | BuildingKind::Kiln => {
                    let cap = (1 + pop / 24).min(5);
                    if cur_count >= cap {
                        return Err("Workshop limit reached for town population.".to_string());
                    }
                }
                BuildingKind::Apothecary | BuildingKind::Guardhouse => {
                    let cap = (1 + pop / 35).min(3);
                    if cur_count >= cap {
                        return Err("Civic outpost limit reached for town population.".to_string());
                    }
                }
                _ => {}
            }
        }
    }

    Ok(())
}

/// Queues a visible `Scaffold` for a new building or in-place Tier upgrade.
pub fn queue_scaffold(
    world: &mut SimWorld,
    town_id: TownId,
    kind: BuildingKind,
    target_tier: u8,
    target_building: Option<BuildingId>,
) -> Result<ScaffoldId, String> {
    can_build(world, town_id, kind, target_tier, target_building.is_some())?;

    let (timber_need, stone_need) = material_cost(kind, target_tier);
    let tile = if let Some(bid) = target_building {
        world
            .buildings
            .get(bid.index())
            .map(|b| b.tile)
            .ok_or_else(|| "Target building missing.".to_string())?
    } else if kind == BuildingKind::Dock {
        find_dock_land_tile(world, town_id)
            .ok_or_else(|| "No coastal land tile adjacent to ocean port.".to_string())?
    } else {
        find_build_tile_for_kind(world, town_id, kind)
            .ok_or_else(|| "No free buildable tile near town.".to_string())?
    };

    // Realistic medieval coin cost for Tier 2+ upgrades & stone civic/industrial works (Tier 1 huts/farms/palisades stay 0g!)
    let coin_cost: u32 = if target_tier >= 2 {
        12 * (target_tier as u32)
    } else if matches!(
        kind,
        BuildingKind::Market | BuildingKind::Library | BuildingKind::Smithy | BuildingKind::Windmill | BuildingKind::Kiln
    ) {
        15
    } else {
        0
    };
    if coin_cost > 0 {
        let avail = world.town(town_id).map(|t| t.treasury).unwrap_or(0);
        if avail < coin_cost {
            return Err(format!("Requires {}g in treasury to commission.", coin_cost));
        }
        crate::economy::destroy_gold_from_town(world, town_id, coin_cost);
    }

    let sid = ScaffoldId(world.scaffolds.len() as u32);
    world.scaffolds.push(Scaffold {
        id: sid,
        town_id,
        kind,
        target_tier,
        target_building,
        tile,
        timber_needed: timber_need,
        timber_delivered: 0,
        stone_needed: stone_need,
        stone_delivered: 0,
        progress: 0,
        is_wall: false,
        is_bridge: false,
    });
    if let Some(t) = world.town_mut(town_id) {
        t.scaffolds.push(sid);
        t.buildings_rev = t.buildings_rev.wrapping_add(1);
    }
    Ok(sid)
}

/// Deterministic biome-matched crop variety selector for `FarmPlot`s.
pub fn pick_crop_kind_for_tile(world: &SimWorld, town_id: TownId, tile: (u16, u16)) -> CropKind {
    let terrain = if world.in_bounds(tile.0 as i32, tile.1 as i32) {
        world.tile(tile.0, tile.1).terrain
    } else {
        TerrainKind::Plains
    };
    let h = (town_id.0.wrapping_mul(31)) ^ (tile.0 as u32 * 17) ^ (tile.1 as u32 * 23);
    match terrain {
        TerrainKind::FertileFloodplain => {
            if h.is_multiple_of(2) {
                CropKind::Rice
            } else {
                CropKind::Wheat
            }
        }
        TerrainKind::Jungle => CropKind::Rice,
        TerrainKind::Taiga => CropKind::Rye,
        TerrainKind::Savanna => {
            if h.is_multiple_of(2) {
                CropKind::Wheat
            } else {
                CropKind::Barley
            }
        }
        TerrainKind::Plains => match h % 3 {
            0 => CropKind::Wheat,
            1 => CropKind::Barley,
            _ => CropKind::Flax,
        },
        TerrainKind::Steppe | TerrainKind::Hills => {
            if h.is_multiple_of(2) {
                CropKind::Rye
            } else {
                CropKind::Barley
            }
        }
        _ => CropKind::Wheat,
    }
}

/// Immediately constructs a starter `Wooden Pier` (`Dock` tier 1) for a coastal town
/// (used by overseas colony founding so `overseas_colony_zero_tech_or_no_pier == 0`!).
pub fn build_wooden_pier_immediate(world: &mut SimWorld, town_id: TownId) -> Option<BuildingId> {
    let town = world.town(town_id)?;
    if !town.has_ocean_access || town.port_tile.is_none() {
        return None;
    }
    if let Some(existing) = town.buildings.iter().copied().find(|bid| {
        world
            .buildings
            .get(bid.index())
            .is_some_and(|b| b.kind == BuildingKind::Dock)
    }) {
        if let Some(t) = world.town_mut(town_id) {
            t.dock_tier = t.dock_tier.max(1);
        }
        return Some(existing);
    }
    let tile = find_dock_land_tile(world, town_id)?;
    let bid = BuildingId(world.buildings.len() as u32);
    world.buildings.push(Building {
        id: bid,
        town_id,
        kind: BuildingKind::Dock,
        tier: 1,
        tile,
        condition: 100,
        property_id: None,
        crop_kind: CropKind::Wheat,
        crop_growth: 0,
        soil_health: 100,
        abandoned_years: 0,
        great_work: None,
    });
    let wt = world.tile_mut(tile.0, tile.1);
    wt.building = Some(bid);
    let mut cleared_wall = false;
    if wt.wall != WallKind::None {
        wt.wall = WallKind::None;
        wt.wall_owner_town = None;
        cleared_wall = true;
    }
    let mut reseal_wall_stone: Option<bool> = None;
    if let Some(t) = world.town_mut(town_id) {
        t.buildings.push(bid);
        t.dock_tier = t.dock_tier.max(1);
        t.wall_tiles.retain(|&wpos| wpos != tile);
        t.buildings_rev = t.buildings_rev.wrapping_add(1);
        if cleared_wall && t.wall_tier > 0 {
            reseal_wall_stone = Some(t.wall_tier >= 2);
        }
    }
    if let Some(stone) = reseal_wall_stone {
        apply_wall_ring(world, town_id, stone);
    }
    Some(bid)
}

/// Queues a fortification ring scaffold (`stone = false` => Timber Palisades requiring `Palisades`;
/// `stone = true` => Stone Walls requiring `Masonry`!).
pub fn upgrade_town_walls(world: &mut SimWorld, town_id: TownId, stone: bool) -> Result<ScaffoldId, String> {
    let Some(town) = world.town(town_id) else {
        return Err("Unknown town.".to_string());
    };
    if !town.alive {
        return Err("Town is not alive.".to_string());
    }
    if stone {
        if !town.known_techs.contains(&TechId::Masonry) {
            return Err("Stone Walls strictly require Masonry technology.".to_string());
        }
        if town.wall_tier >= 2 {
            return Err("Town already has Stone Walls.".to_string());
        }
    } else {
        if !town.known_techs.contains(&TechId::Palisades) {
            return Err("Timber Palisades strictly require Palisades technology.".to_string());
        }
        if town.wall_tier >= 1 {
            return Err("Town already has fortifications.".to_string());
        }
    }
    let already_wall_scaffold = town.scaffolds.iter().any(|sid| {
        world
            .scaffolds
            .get(sid.index())
            .is_some_and(|s| s.is_wall && s.progress < 100)
    });
    if already_wall_scaffold {
        return Err("Walls are already under construction.".to_string());
    }

    let center = town.center;
    // Place wall scaffold on a cardinal perimeter/gate tile (r=4), NEVER directly on town.center!
    let mut wall_sc_tile = center;
    'find_gate: for r in [4i32, 3, 5, 2] {
        for (dx, dy) in [(0, -r), (r, 0), (0, r), (-r, 0)] {
            let nx = center.0 as i32 + dx;
            let ny = center.1 as i32 + dy;
            if world.in_bounds(nx, ny) {
                let cand = (nx as u16, ny as u16);
                if crate::topology::is_passable_on_foot(world, cand.0, cand.1)
                    && world.tile(cand.0, cand.1).building.is_none()
                {
                    wall_sc_tile = cand;
                    break 'find_gate;
                }
            }
        }
    }
    let wall_gold_cost: u32 = if stone { 15 } else { 0 };
    if wall_gold_cost > 0 {
        let avail = world.town(town_id).map(|t| t.treasury).unwrap_or(0);
        if avail < wall_gold_cost {
            return Err("Stone Walls require 15g for mortar, quarrying, and masons.".to_string());
        }
        crate::economy::destroy_gold_from_town(world, town_id, wall_gold_cost);
    }

    let sid = ScaffoldId(world.scaffolds.len() as u32);
    world.scaffolds.push(Scaffold {
        id: sid,
        town_id,
        kind: BuildingKind::Guardhouse,
        target_tier: if stone { 2 } else { 1 },
        target_building: None,
        tile: wall_sc_tile,
        timber_needed: if stone { 12 } else { 28 },
        timber_delivered: 0,
        stone_needed: if stone { 20 } else { 0 },
        stone_delivered: 0,
        progress: 0,
        is_wall: true,
        is_bridge: false,
    });
    if let Some(t) = world.town_mut(town_id) {
        t.scaffolds.push(sid);
        t.buildings_rev = t.buildings_rev.wrapping_add(1);
    }
    Ok(sid)
}

/// Queues a real `Scaffold` (with hauled Timber/Stone) for a 1-4 tile Timber (`Carpentry`)
/// or Stone Arch (`Masonry`) bridge across a nearby river/narrow water.
pub fn build_bridge_near_town(
    world: &mut SimWorld,
    town_id: TownId,
    stone: bool,
) -> Result<ScaffoldId, String> {
    let Some(town) = world.town(town_id) else {
        return Err("Unknown town.".to_string());
    };
    if !town.alive {
        return Err("Town is not alive.".to_string());
    }
    if stone && !town.known_techs.contains(&TechId::Masonry) {
        return Err("Stone Arch Bridges require Masonry.".to_string());
    }
    if !stone && !town.known_techs.contains(&TechId::Carpentry) {
        return Err("Timber Bridges require Carpentry.".to_string());
    }
    let already_bridge_scaffold = town.scaffolds.iter().any(|sid| {
        world
            .scaffolds
            .get(sid.index())
            .is_some_and(|s| s.is_bridge && s.progress < 100)
    });
    if already_bridge_scaffold {
        return Err("A bridge scaffold is already under construction.".to_string());
    }
    let center = town.center;
    let span = find_bridge_span(world, center, 10)
        .ok_or_else(|| "No suitable 1-4 tile river or channel crossing nearby.".to_string())?;
    let anchor_tile = span[0];
    let span_len = (span.len() as u16).max(1);

    let sid = ScaffoldId(world.scaffolds.len() as u32);
    world.scaffolds.push(Scaffold {
        id: sid,
        town_id,
        kind: BuildingKind::Guardhouse,
        target_tier: if stone { 2 } else { 1 },
        target_building: None,
        tile: anchor_tile,
        timber_needed: if stone { 8 + span_len * 4 } else { 14 + span_len * 6 },
        timber_delivered: 0,
        stone_needed: if stone { 16 + span_len * 8 } else { 0 },
        stone_delivered: 0,
        progress: 0,
        is_wall: false,
        is_bridge: true,
    });
    if let Some(t) = world.town_mut(town_id) {
        t.scaffolds.push(sid);
        t.buildings_rev = t.buildings_rev.wrapping_add(1);
    }
    Ok(sid)
}

/// Instantiates a completed Timber or Stone Arch bridge onto the map after its `Scaffold` finishes.
fn instantiate_bridge_near_town(
    world: &mut SimWorld,
    town_id: TownId,
    stone: bool,
) -> Result<BridgeId, String> {
    let Some(town) = world.town(town_id) else {
        return Err("Unknown town.".to_string());
    };
    if stone && !town.known_techs.contains(&TechId::Masonry) {
        return Err("Stone Arch Bridges require Masonry.".to_string());
    }
    if !stone && !town.known_techs.contains(&TechId::Carpentry) {
        return Err("Timber Bridges require Carpentry.".to_string());
    }
    let center = town.center;
    let span = find_bridge_span(world, center, 10)
        .ok_or_else(|| "No suitable 1-4 tile river or channel crossing nearby.".to_string())?;

    let material = if stone {
        BridgeMaterial::StoneArch
    } else {
        BridgeMaterial::Timber
    };
    for &(bx, by) in &span {
        world.tile_mut(bx, by).bridge = material;
        if world.tile(bx, by).road == RoadTier::None {
            world.tile_mut(bx, by).road = RoadTier::Dirt;
        }
    }
    let bid = BridgeId(world.bridges.len() as u32);
    world.bridges.push(Bridge {
        id: bid,
        town_id,
        tiles: span,
        material,
        tolls_this_year: 0,
        tolls_last_year: 0,
    });
    if let Some(t) = world.town_mut(town_id) {
        t.bridges.push(bid);
    }
    crate::topology::invalidate_and_rebuild_incremental(world);
    Ok(bid)
}

// ============================================================================
// Daily Scaffold Hauling & Completion (`step_day_scaffolds`)
// ============================================================================

pub fn step_day_scaffolds(world: &mut SimWorld) {
    // O(active): iterate ONLY living towns' active scaffold lists instead of scanning historical scaffolds!
    let active_sids: Vec<ScaffoldId> = world
        .towns
        .iter()
        .filter(|t| t.alive && !t.scaffolds.is_empty())
        .flat_map(|t| t.scaffolds.iter().copied())
        .collect();

    let mut completed_scaffolds: Vec<ScaffoldId> = Vec::new();
    for sid in active_sids {
        let i = sid.index();
        if i >= world.scaffolds.len() {
            continue;
        }
        let (tid, progress, t_need, t_del, s_need, s_del, sc_tile) = {
            let s = &world.scaffolds[i];
            if s.progress >= 100 {
                continue;
            }
            (
                s.town_id,
                s.progress,
                s.timber_needed,
                s.timber_delivered,
                s.stone_needed,
                s.stone_delivered,
                s.tile,
            )
        };
        let Some((alive, under_siege, guild_strike, has_tools, pop, has_nearby_builder, mason_eff)) =
            world.town(tid).map(|t| {
                let mut nearby = false;
                let mut m_eff = 0u32;
                for &pid in &t.residents {
                    if let Some(p) = world.person(pid) {
                        if !p.alive || p.age < 16 {
                            continue;
                        }
                        if matches!(
                            p.activity,
                            ActivityMode::InTown {
                                task: TownTask::Hauling | TownTask::Working(_)
                            }
                        ) && p.tile.0.abs_diff(sc_tile.0).max(p.tile.1.abs_diff(sc_tile.1)) <= 2
                        {
                            nearby = true;
                        }
                        if matches!(p.activity, ActivityMode::InTown { .. })
                            && matches!(
                                p.role,
                                SocialRole::Burgher {
                                    craft: CraftKind::MasonBuilder,
                                    ..
                                }
                            )
                        {
                            let skill_f = 70 + ((p.skills.crafting as u32) * 60) / 100;
                            let mood_f = (((100u32.saturating_sub((p.stress / 2) as u32))
                                * (60 + ((p.health as u32) * 40) / 100))
                                / 100)
                                .clamp(55, 115);
                            m_eff = m_eff.saturating_add((skill_f * mood_f) / 100);
                        }
                    }
                }
                (
                    t.alive,
                    t.under_siege.is_some(),
                    t.guild_strike_active,
                    t.stockpiles[GoodKind::Tools as usize] > 0,
                    t.residents.len(),
                    nearby,
                    m_eff,
                )
            })
        else {
            continue;
        };
        if !alive || under_siege || guild_strike {
            continue;
        }

        // Haul needed Timber & Stone from town stockpiles
        let mut add_t = 0u16;
        let mut add_s = 0u16;
        if let Some(town) = world.town_mut(tid) {
            if t_del < t_need {
                let want = (t_need - t_del).min(6) as u32;
                let avail = town.stockpiles[GoodKind::Timber as usize];
                let take = want.min(avail);
                town.stockpiles[GoodKind::Timber as usize] -= take;
                add_t = take as u16;
            }
            if s_del < s_need {
                let want = (s_need - s_del).min(6) as u32;
                let avail = town.stockpiles[GoodKind::Stone as usize];
                let take = want.min(avail);
                town.stockpiles[GoodKind::Stone as usize] -= take;
                add_s = take as u16;
            }
        }

        let steward_pct: u32 = world
            .town(tid)
            .map(|t| {
                let top = crate::titles::top_liege(world, t.barony_title);
                (100 + crate::politics::council_seat_bonus_pct(world, top, CouncilSeat::Steward))
                    .clamp(85, 130) as u32
            })
            .unwrap_or(100);
        let sc = &mut world.scaffolds[i];
        sc.timber_delivered = (sc.timber_delivered + add_t).min(sc.timber_needed);
        sc.stone_delivered = (sc.stone_delivered + add_s).min(sc.stone_needed);

        let materials_ready =
            sc.timber_delivered >= sc.timber_needed && sc.stone_delivered >= sc.stone_needed;
        if materials_ready {
            // Worker-coupled MasonBuilder progress (skill * mood * tools * Steward bonus); Y1 tiny camp bootstrap fallback
            let tools_mult = if has_tools { 120u32 } else { 100u32 };
            let raw_step: u32 = if mason_eff > 0 {
                let base = 14 + (mason_eff * 12) / 100 + if has_nearby_builder { 6 } else { 0 };
                (base * tools_mult) / 100
            } else if has_nearby_builder || pop <= 8 {
                if has_tools { 24 } else { 18 }
            } else {
                4
            };
            let step: u8 = ((raw_step * steward_pct) / 100).clamp(4, 46) as u8;
            sc.progress = progress.saturating_add(step).min(100);
            if sc.progress >= 100 {
                completed_scaffolds.push(sc.id);
            }
        } else {
            // Partial site prep up to 35% while hauling materials
            if sc.progress < 35 && (add_t > 0 || add_s > 0) {
                sc.progress = (sc.progress + 5).min(35);
            }
        }
    }

    let mut topology_dirty = false;
    for sid in completed_scaffolds {
        if finalize_scaffold(world, sid) {
            topology_dirty = true;
        }
    }
    if topology_dirty {
        crate::topology::invalidate_and_rebuild_incremental(world);
    }
}

/// Finalizes a finished scaffold into a real Building/Upgrade, Wall Ring, or Bridge.
/// Returns `true` if world topology needs incremental rebuild.
fn finalize_scaffold(world: &mut SimWorld, scaffold_id: ScaffoldId) -> bool {
    let Some(sc) = world.scaffolds.get(scaffold_id.index()).cloned() else {
        return false;
    };
    if let Some(t) = world.town_mut(sc.town_id) {
        t.scaffolds.retain(|&id| id != scaffold_id);
        t.buildings_rev = t.buildings_rev.wrapping_add(1);
    }

    // Re-check strict tech gates at completion (defense-in-depth!)
    if sc.is_wall {
        let stone = sc.target_tier >= 2;
        let tech_ok = world.town(sc.town_id).is_some_and(|t| {
            if stone {
                t.known_techs.contains(&TechId::Masonry)
            } else {
                t.known_techs.contains(&TechId::Palisades)
            }
        });
        if !tech_ok {
            return false;
        }
        apply_wall_ring(world, sc.town_id, stone);
        return true;
    }

    if sc.is_bridge {
        let stone = sc.target_tier >= 2;
        let _ = instantiate_bridge_near_town(world, sc.town_id, stone);
        return true;
    }

    // Re-verify strict Market & Dock gates before instantiating building
    if sc.kind == BuildingKind::Market
        && !world
            .town(sc.town_id)
            .is_some_and(|t| t.known_techs.contains(&TechId::Mathematics))
    {
        return false;
    }
    if sc.kind == BuildingKind::Dock
        && !world
            .town(sc.town_id)
            .is_some_and(|t| t.has_ocean_access && t.port_tile.is_some())
    {
        return false;
    }

    if let Some(bid) = sc.target_building {
        if let Some(b) = world.buildings.get_mut(bid.index()) {
            b.tier = sc.target_tier.max(b.tier);
            b.condition = 100;
        }
        if sc.kind == BuildingKind::Dock {
            if let Some(t) = world.town_mut(sc.town_id) {
                t.dock_tier = t.dock_tier.max(sc.target_tier);
            }
        }
        if let Some(t) = world.town_mut(sc.town_id) {
            t.development = t.development.saturating_add(4);
            t.buildings_rev = t.buildings_rev.wrapping_add(1);
        }
        return false;
    }

    // Track authentic early-game milestone flags (`first_hut_built` / `first_field_sown`)
    // Strictly gated to founding Y1 camps in early years (`late_first_field_spam == 0`)!
    if sc.kind == BuildingKind::Dwelling {
        let should_log = world.town(sc.town_id).is_some_and(|t| {
            !t.first_hut_built && t.founded_year == 1 && world.clock.year <= 10
        });
        if let Some(t) = world.town_mut(sc.town_id) {
            t.first_hut_built = true;
        }
        if should_log {
            let tn = world.town(sc.town_id).map(|t| t.name.clone()).unwrap_or_default();
            crate::chronicle::log_chronicle(
                world,
                ChronicleCategory::Economy,
                false,
                format!("The first timber roof rose in {}", tn),
                "Families moved from the open campfire beneath sturdy rafters.".to_string(),
                Some(sc.town_id),
                Some(sc.tile),
                Vec::new(),
                None,
            );
        }
    } else if sc.kind == BuildingKind::FarmPlot {
        let should_log = world.town(sc.town_id).is_some_and(|t| {
            !t.first_field_sown && t.founded_year == 1 && world.clock.year <= 5
        });
        if let Some(t) = world.town_mut(sc.town_id) {
            t.first_field_sown = true;
        }
        if should_log {
            let tn = world.town(sc.town_id).map(|t| t.name.clone()).unwrap_or_default();
            crate::chronicle::log_chronicle(
                world,
                ChronicleCategory::Economy,
                false,
                format!("{} sowed its first tilled field", tn),
                "Fresh furrows promised the hamlet's first autumn harvest.".to_string(),
                Some(sc.town_id),
                Some(sc.tile),
                Vec::new(),
                None,
            );
        }
    }

    // New building creation — guard against a wall or other building claiming `sc.tile` mid-construction!
    let build_tile = if world.in_bounds(sc.tile.0 as i32, sc.tile.1 as i32)
        && world.tile(sc.tile.0, sc.tile.1).building.is_none()
        && (sc.kind == BuildingKind::Dock || world.tile(sc.tile.0, sc.tile.1).wall == WallKind::None)
    {
        sc.tile
    } else if sc.kind == BuildingKind::Dock {
        let Some(alt) = find_dock_land_tile(world, sc.town_id) else {
            return false;
        };
        alt
    } else {
        let Some(alt) = find_build_tile_for_kind(world, sc.town_id, sc.kind) else {
            return false;
        };
        alt
    };

    let bid = BuildingId(world.buildings.len() as u32);
    let mut prop_id_opt = None;
    let needs_prop = matches!(
        sc.kind,
        BuildingKind::Dwelling
            | BuildingKind::FarmPlot
            | BuildingKind::Pasture
            | BuildingKind::Smithy
            | BuildingKind::Weaver
            | BuildingKind::Windmill
            | BuildingKind::Tavern
            | BuildingKind::Kiln
    );
    if needs_prop {
        // NO free handouts! New AI dwellings/workshops start as Town Commons (`owner_id: None`)
        // unless a wealthy resident or local Guild pays conserved gold to acquire ownership.
        let (dev, food_bp) = world
            .town(sc.town_id)
            .map(|t| (t.development as u32, t.food_price_bp as u32))
            .unwrap_or((0, 100));
        let est_value = ((18 + dev / 4) * (sc.target_tier as u32)).clamp(16, 120);
        let init_rent = (((2 * sc.target_tier as u32) * (100 + food_bp.saturating_sub(100) / 4)) / 100)
            .clamp(1, 12);

        let mut owner: Option<PersonId> = None;
        if let Some(buyer) = pick_solvent_property_buyer(world, sc.town_id, sc.kind, est_value) {
            let paid = crate::economy::transfer_person_town_gold(world, buyer, sc.town_id, est_value, true);
            if paid >= est_value {
                owner = Some(buyer);
            }
        } else if !matches!(sc.kind, BuildingKind::FarmPlot | BuildingKind::Pasture) {
            // Try a solvent local Guild purchasing the workshop/dwelling with conserved guild gold
            let guild_buyer = world
                .guilds
                .iter()
                .find(|g| g.chapters.contains(&sc.town_id) && g.treasury >= est_value + 20)
                .map(|g| (g.id, g.guildmaster));
            if let Some((gid, gm_opt)) = guild_buyer {
                let paid = crate::economy::transfer_town_guild_gold(world, sc.town_id, gid, est_value, false);
                if paid >= est_value {
                    owner = gm_opt.filter(|&gm| world.person(gm).is_some_and(|p| p.alive));
                }
            }
        }

        let is_noble = owner.is_some_and(|oid| {
            world.person(oid).is_some_and(|p| {
                matches!(p.role, SocialRole::Ruler { .. } | SocialRole::LandedNoble { .. })
            })
        }) && sc.kind == BuildingKind::FarmPlot;

        let pid = PropertyId(world.properties.len() as u32);
        world.properties.push(Property {
            id: pid,
            town_id: sc.town_id,
            building_id: bid,
            kind: sc.kind,
            owner_id: owner,
            tenants: Vec::new(),
            apprentices: Vec::new(),
            estimated_value: est_value,
            rent_per_season: init_rent,
            is_noble_estate: is_noble,
        });
        if let Some(oid) = owner {
            if let Some(p) = world.person_mut(oid) {
                p.owned_properties.push(pid);
                if sc.kind == BuildingKind::Dwelling && p.home_property.is_none() {
                    p.home_property = Some(pid);
                }
            }
        }
        if let Some(t) = world.town_mut(sc.town_id) {
            t.properties.push(pid);
        }
        prop_id_opt = Some(pid);
    }

    let had_kind_before = world.town(sc.town_id).is_some_and(|t| {
        t.buildings.iter().any(|b_id| {
            world
                .buildings
                .get(b_id.index())
                .is_some_and(|b| b.kind == sc.kind)
        })
    });
    let initial_crop = if sc.kind == BuildingKind::FarmPlot && world.clock.season != Season::Winter
    {
        25
    } else {
        0
    };

    let crop_kind = if sc.kind == BuildingKind::FarmPlot {
        pick_crop_kind_for_tile(world, sc.town_id, build_tile)
    } else {
        CropKind::Wheat
    };

    world.buildings.push(Building {
        id: bid,
        town_id: sc.town_id,
        kind: sc.kind,
        tier: sc.target_tier,
        tile: build_tile,
        condition: 100,
        property_id: prop_id_opt,
        crop_kind,
        crop_growth: initial_crop,
        soil_health: 100,
        abandoned_years: 0,
        great_work: None,
    });
    if world.in_bounds(build_tile.0 as i32, build_tile.1 as i32) {
        world.tile_mut(build_tile.0, build_tile.1).building = Some(bid);
    }
    let mut reseal_wall_stone: Option<bool> = None;
    if let Some(t) = world.town_mut(sc.town_id) {
        t.buildings.push(bid);
        t.development = t.development.saturating_add(3);
        t.buildings_rev = t.buildings_rev.wrapping_add(1);
        if sc.kind == BuildingKind::Dock {
            t.dock_tier = t.dock_tier.max(sc.target_tier);
            t.wall_tiles.retain(|&wt| wt != build_tile);
            let wall_tier = t.wall_tier;
            // Guarantee shoreline dock is never trapped behind a wall!
            if world.in_bounds(build_tile.0 as i32, build_tile.1 as i32) {
                let wtile = world.tile_mut(build_tile.0, build_tile.1);
                if wtile.wall != WallKind::None {
                    wtile.wall = WallKind::None;
                    wtile.wall_owner_town = None;
                    if wall_tier > 0 {
                        reseal_wall_stone = Some(wall_tier >= 2);
                    }
                }
            }
        }
    }
    if let Some(stone) = reseal_wall_stone {
        apply_wall_ring(world, sc.town_id, stone);
    }
    if sc.kind == BuildingKind::Dwelling {
        sync_household_housing(world, sc.town_id);
    }
    if needs_prop {
        sync_property_workers_and_tenants(world, sc.town_id);
    }
    if sc.kind == BuildingKind::TownHall {
        paint_central_plaza(world, sc.town_id);
    }

    // Log authentic early personal milestones when first hut or first field is completed!
    if !had_kind_before && matches!(sc.kind, BuildingKind::Dwelling | BuildingKind::FarmPlot) {
        let tname = world
            .town(sc.town_id)
            .map(|t| t.name.clone())
            .unwrap_or_else(|| "a settlement".to_string());
        let builder_id = prop_id_opt
            .and_then(|pid| world.properties.get(pid.index()).and_then(|pr| pr.owner_id))
            .or_else(|| {
                world
                    .town(sc.town_id)
                    .and_then(|t| t.residents.first().copied())
            });
        let builder_name = builder_id
            .map(|pid| world.full_name(pid))
            .unwrap_or_else(|| "The settlers".to_string());
        let headline = match sc.kind {
            BuildingKind::Dwelling => format!("{} raised the first hut of {}", builder_name, tname),
            BuildingKind::FarmPlot => {
                format!("{} sowed the first field of {}", builder_name, tname)
            }
            _ => String::new(),
        };
        if !headline.is_empty() {
            crate::chronicle::log_chronicle(
                world,
                ChronicleCategory::Founding,
                false,
                headline,
                format!("The fledgling camp of {} took root in the wilderness.", tname),
                Some(sc.town_id),
                Some(sc.tile),
                builder_id.into_iter().collect(),
                None,
            );
        }
    }
    false
}

/// Re-expands a walled town's fortification ring when `>= 4` living urban buildings
/// (dwellings, workshops, markets, temples, libraries — excluding outer farms/pastures/docks)
/// have grown outside the current wall radius (up to `max_wall_r`).
fn maybe_expand_town_walls(world: &mut SimWorld, town_id: TownId) {
    let Some((center, wall_tier, under_siege, cur_wall_r, outside_urban)) =
        world.town(town_id).map(|t| {
            let max_r: u16 = match world.rules.map_size {
                WorldSize::Small | WorldSize::Standard | WorldSize::Grand => 12,
                WorldSize::Vast => 15,
                WorldSize::Colossal | WorldSize::Titanic => 18,
            };
            let cur_r: u16 = t
                .wall_tiles
                .iter()
                .map(|&(wx, wy)| wx.abs_diff(t.center.0).max(wy.abs_diff(t.center.1)))
                .max()
                .unwrap_or(0);
            let outside = t
                .buildings
                .iter()
                .filter_map(|bid| world.buildings.get(bid.index()))
                .filter(|b| {
                    b.condition > 0
                        && !matches!(
                            b.kind,
                            BuildingKind::FarmPlot | BuildingKind::Pasture | BuildingKind::Dock
                        )
                })
                .filter(|b| {
                    let d = b.tile.0.abs_diff(t.center.0).max(b.tile.1.abs_diff(t.center.1));
                    d >= cur_r && d < max_r
                })
                .count();
            (t.center, t.wall_tier, t.under_siege.is_some(), cur_r, outside)
        })
    else {
        return;
    };
    let _ = center;
    if wall_tier == 0 || under_siege || cur_wall_r == 0 || outside_urban < 4 {
        return;
    }
    apply_wall_ring(world, town_id, wall_tier >= 2);
    crate::topology::invalidate_and_rebuild_incremental(world);
}

fn apply_wall_ring(world: &mut SimWorld, town_id: TownId, stone: bool) {
    let Some((center, land_id, prev_tier, already_expanded, tname, inner_buildings)) =
        world.town(town_id).map(|t| {
            let b_tiles: Vec<(u16, u16)> = t
                .buildings
                .iter()
                .filter_map(|bid| world.buildings.get(bid.index()))
                .filter(|b| {
                    !matches!(
                        b.kind,
                        BuildingKind::FarmPlot | BuildingKind::Pasture | BuildingKind::Dock
                    )
                })
                .map(|b| b.tile)
                .collect();
            (
                t.center,
                t.landmass_id,
                t.wall_tier,
                t.wall_expanded_once,
                t.name.clone(),
                b_tiles,
            )
        })
    else {
        return;
    };

    if let Some(old_tiles) = world.town(town_id).map(|t| t.wall_tiles.clone()) {
        for (wx, wy) in old_tiles {
            if world.in_bounds(wx as i32, wy as i32) {
                let tile = world.tile_mut(wx, wy);
                if tile.wall_owner_town == Some(town_id) {
                    tile.wall = WallKind::None;
                    tile.wall_owner_town = None;
                }
            }
        }
    }

    // 100% CLOSED continuous wall ring via bounded envelope around inner buildings
    // (explicitly excluding FarmPlot, Pasture, Dock, MythicSite, DeepOcean, ShallowWater, Mountain!).
    // Guarantees ZERO gaps, ZERO wall_on_mythic_site, and matching Timber vs Stone material!
    let max_b_dist = inner_buildings
        .iter()
        .map(|&(bx, by)| bx.abs_diff(center.0).max(by.abs_diff(center.1)) as i32)
        .max()
        .unwrap_or(3);
    let max_wall_r = match world.rules.map_size {
        WorldSize::Small | WorldSize::Standard | WorldSize::Grand => 12,
        WorldSize::Vast => 15,
        WorldSize::Colossal | WorldSize::Titanic => 18,
    };
    let radius: i32 = if stone && !already_expanded {
        (max_b_dist + 2).clamp(4, max_wall_r)
    } else {
        (max_b_dist + 1).clamp(4, max_wall_r)
    };

    let dock_tile = world.town(town_id).and_then(|t| {
        t.buildings.iter().find_map(|bid| {
            world.buildings.get(bid.index()).and_then(|b| {
                if b.kind == BuildingKind::Dock {
                    Some(b.tile)
                } else {
                    None
                }
            })
        })
    });

    // Hard terrain/ownership/site exclusions shared by interior and wall tiles (never wall water, mountains, mythic sites, docks, or another town's wall).
    let is_hard_excluded = |ux: u16, uy: u16| -> bool {
        let tile = world.tile(ux, uy);
        if matches!(
            tile.terrain,
            TerrainKind::DeepOcean
                | TerrainKind::ShallowWater
                | TerrainKind::Mountain
                | TerrainKind::SnowPeak
        ) {
            return true;
        }
        if tile.site.is_some() || world.landmarks.iter().any(|lm| lm.tile == (ux, uy)) {
            return true; // NEVER place a wall on or enclose a MythicSite or WorldLandmark!
        }
        if tile.wall != WallKind::None && tile.wall_owner_town.is_some_and(|ot| ot != town_id) {
            return true; // NEVER overwrite a neighbouring town's wall ring!
        }
        if let Some(bid) = tile.building {
            if world.buildings.get(bid.index()).is_some_and(|b| {
                b.town_id != town_id
                    || matches!(
                        b.kind,
                        BuildingKind::FarmPlot | BuildingKind::Pasture | BuildingKind::Dock
                    )
            }) {
                return true;
            }
        }
        if tile.terrain != TerrainKind::River && land_id != 0 {
            let l = crate::topology::landmass_at(world, ux, uy);
            if l != 0 && l != land_id {
                return true;
            }
        }
        false
    };

    // Soft neighbor-corridor margin for `interior` ONLY so the wall ring closes cleanly on our side
    // of the Voronoi midline without prematurely crushing wall radius on growing towns!
    let is_excluded_interior = |ux: u16, uy: u16| -> bool {
        if is_hard_excluded(ux, uy) {
            return true;
        }
        let my_d2 = (ux.abs_diff(center.0) as u32).pow(2) + (uy.abs_diff(center.1) as u32).pow(2);
        world.towns.iter().any(|ot| {
            ot.alive && ot.id != town_id && {
                let od2 = (ux.abs_diff(ot.center.0) as u32).pow(2)
                    + (uy.abs_diff(ot.center.1) as u32).pow(2);
                od2 <= my_d2.saturating_add(18)
            }
        })
    };

    // Organic curved fortification footprint: rounded circular core + rounded halos around inner buildings
    // (curves gracefully around docks, farms & mythic sites instead of forcing rigid squares!)
    let inner_r = (radius - 1).max(3);
    let r2_limit = inner_r * inner_r + inner_r;
    let mut interior: std::collections::BTreeSet<(u16, u16)> = std::collections::BTreeSet::new();
    for dy in -inner_r..=inner_r {
        for dx in -inner_r..=inner_r {
            if dx * dx + dy * dy > r2_limit {
                continue; // Chamfer square corners into a clean curved perimeter!
            }
            let wx = center.0 as i32 + dx;
            let wy = center.1 as i32 + dy;
            if !world.in_bounds(wx, wy) {
                continue;
            }
            let (ux, uy) = (wx as u16, wy as u16);
            if !is_excluded_interior(ux, uy) {
                interior.insert((ux, uy));
            }
        }
    }
    let outer_r2 = radius * radius + radius;
    for &(bx, by) in &inner_buildings {
        // Connect each urban building back to `center` along a 1-tile spine so the organic
        // polygon contour ALWAYS encloses the full town core (fixes center-square wall bug!).
        let mut cur_x = bx as i32;
        let mut cur_y = by as i32;
        let cx = center.0 as i32;
        let cy = center.1 as i32;
        for _ in 0..=(max_wall_r * 2) {
            if world.in_bounds(cur_x, cur_y) {
                let (ux, uy) = (cur_x as u16, cur_y as u16);
                if !is_excluded_interior(ux, uy) {
                    interior.insert((ux, uy));
                }
            }
            if cur_x == cx && cur_y == cy {
                break;
            }
            if (cur_x - cx).abs() >= (cur_y - cy).abs() {
                cur_x += (cx - cur_x).signum();
            } else {
                cur_y += (cy - cur_y).signum();
            }
        }
        for (dx, dy) in [(0i32, 0), (1, 0), (-1, 0), (0, 1), (0, -1)] {
            let wx = bx as i32 + dx;
            let wy = by as i32 + dy;
            if !world.in_bounds(wx, wy) {
                continue;
            }
            let cdx = wx - center.0 as i32;
            let cdy = wy - center.1 as i32;
            if cdx * cdx + cdy * cdy > outer_r2 {
                continue;
            }
            let (ux, uy) = (wx as u16, wy as u16);
            if !is_excluded_interior(ux, uy) {
                interior.insert((ux, uy));
            }
        }
    }

    // Step 1: Keep `interior` strictly 4-connected from `center` so detached pockets never spawn floating walls!
    let mut connected_interior: std::collections::BTreeSet<(u16, u16)> =
        std::collections::BTreeSet::new();
    let mut q = std::collections::VecDeque::new();
    if interior.contains(&center) {
        connected_interior.insert(center);
        q.push_back(center);
    } else if let Some(&first) = interior.iter().next() {
        connected_interior.insert(first);
        q.push_back(first);
    }
    while let Some((cx, cy)) = q.pop_front() {
        for (ox, oy) in [(1i32, 0), (-1, 0), (0, 1), (0, -1)] {
            let nx = cx as i32 + ox;
            let ny = cy as i32 + oy;
            if world.in_bounds(nx, ny) {
                let np = (nx as u16, ny as u16);
                if interior.contains(&np) && connected_interior.insert(np) {
                    q.push_back(np);
                }
            }
        }
    }
    // Step 2: Absorb any non-rural building tile sitting right on the perimeter into `connected_interior`
    // so the wall wraps cleanly OUTSIDE it instead of leaving a 1-2 tile gap!
    let mut absorb: Vec<(u16, u16)> = Vec::new();
    for &(ix, iy) in &connected_interior {
        for dy in -1i32..=1 {
            for dx in -1i32..=1 {
                let wx = ix as i32 + dx;
                let wy = iy as i32 + dy;
                if !world.in_bounds(wx, wy) {
                    continue;
                }
                let pos = (wx as u16, wy as u16);
                if connected_interior.contains(&pos) || is_excluded_interior(pos.0, pos.1) {
                    continue;
                }
                if world.tile(pos.0, pos.1).building.is_some() {
                    absorb.push(pos);
                }
            }
        }
    }
    for pos in absorb {
        connected_interior.insert(pos);
    }

    let active_scaffold_tiles: std::collections::BTreeSet<(u16, u16)> = world
        .scaffolds
        .iter()
        .filter(|s| s.town_id == town_id && !s.is_wall && !s.is_bridge && s.progress < 100)
        .map(|s| s.tile)
        .collect();

    // Step 3: Build strictly 4-connected outer wall ring around `connected_interior` (`B-7`).
    // Notice we allow boundary tiles up to the Voronoi midline (`od2 >= my_d2`) so neighbor corridors
    // never carve C-shaped dry-land breaches!
    let can_wall_tile = |interior_set: &std::collections::BTreeSet<(u16, u16)>,
                         pos: (u16, u16)|
     -> bool {
        if interior_set.contains(&pos)
            || is_hard_excluded(pos.0, pos.1)
            || world.tile(pos.0, pos.1).building.is_some()
            || active_scaffold_tiles.contains(&pos)
        {
            return false;
        }
        let my_d2 =
            (pos.0.abs_diff(center.0) as u32).pow(2) + (pos.1.abs_diff(center.1) as u32).pow(2);
        !world.towns.iter().any(|ot| {
            ot.alive && ot.id != town_id && {
                let od2 = (pos.0.abs_diff(ot.center.0) as u32).pow(2)
                    + (pos.1.abs_diff(ot.center.1) as u32).pow(2);
                od2 < my_d2
            }
        })
    };

    // Unified fixed-point wall ring builder:
    // Guarantees BOTH:
    //   (1) ZERO isolated 0-cardinal-neighbor wall stubs (`wave4_closed_walls_no_stubs_no_building_clip_and_valid_exits`)
    //   (2) ZERO open dry-land C-shaped breaches from `connected_interior` to unwallable passable dry land
    //   (3) ZERO walls on mythic sites, docks, water, mountains, buildings, scaffolds, or neighbor towns
    let mut boundary_set: std::collections::BTreeSet<(u16, u16)> = std::collections::BTreeSet::new();
    for _iter in 0..24 {
        boundary_set.clear();
        for &(ix, iy) in &connected_interior {
            for dy in -1i32..=1 {
                for dx in -1i32..=1 {
                    if dx == 0 && dy == 0 {
                        continue;
                    }
                    let wx = ix as i32 + dx;
                    let wy = iy as i32 + dy;
                    if !world.in_bounds(wx, wy) {
                        continue;
                    }
                    let pos = (wx as u16, wy as u16);
                    if can_wall_tile(&connected_interior, pos) {
                        boundary_set.insert(pos);
                    }
                }
            }
        }

        // Seal diagonal staircase steps with orthogonal elbow tiles so N/E/S/W walls never leave gaps!
        // If neither elbow is currently wallable (e.g. outer elbow is a FarmPlot/Dock and inner elbow
        // is in `connected_interior`), peel the inner elbow from `connected_interior` so the next iteration
        // seals the corner cleanly with a 4-connected wall tile!
        let mut elbows: Vec<(u16, u16)> = Vec::new();
        let mut diag_peel: Vec<(u16, u16)> = Vec::new();
        for &(ux, uy) in &boundary_set {
            for (dx, dy) in [(1i32, 1), (1, -1), (-1, 1), (-1, -1)] {
                let nx = ux as i32 + dx;
                let ny = uy as i32 + dy;
                if !world.in_bounds(nx, ny) {
                    continue;
                }
                let diag = (nx as u16, ny as u16);
                if !boundary_set.contains(&diag) {
                    continue;
                }
                let e1 = (nx as u16, uy);
                let e2 = (ux, ny as u16);
                if boundary_set.contains(&e1) || boundary_set.contains(&e2) {
                    continue;
                }
                if can_wall_tile(&connected_interior, e1) {
                    elbows.push(e1);
                } else if can_wall_tile(&connected_interior, e2) {
                    elbows.push(e2);
                } else if e1 != center
                    && connected_interior.contains(&e1)
                    && world.tile(e1.0, e1.1).building.is_none()
                    && !active_scaffold_tiles.contains(&e1)
                {
                    diag_peel.push(e1);
                } else if e2 != center
                    && connected_interior.contains(&e2)
                    && world.tile(e2.0, e2.1).building.is_none()
                    && !active_scaffold_tiles.contains(&e2)
                {
                    diag_peel.push(e2);
                }
            }
        }
        for e in elbows {
            boundary_set.insert(e);
        }

        // Identify isolated 0-cardinal-neighbor wall stubs and remove them from `boundary_set`.
        let stubs: Vec<(u16, u16)> = boundary_set
            .iter()
            .copied()
            .filter(|&(ux, uy)| {
                ![(1i32, 0), (-1, 0), (0, 1), (0, -1)].iter().any(|&(dx, dy)| {
                    let nx = ux as i32 + dx;
                    let ny = uy as i32 + dy;
                    world.in_bounds(nx, ny) && boundary_set.contains(&(nx as u16, ny as u16))
                })
            })
            .collect();
        for s in &stubs {
            boundary_set.remove(s);
        }

        // Peel any `connected_interior` tile (other than `center`) that borders a non-water tile
        // (dry land OR mountain foothill edge) outside BOTH `connected_interior` and `boundary_set`.
        let mut peel: Vec<(u16, u16)> = diag_peel;
        for &(ix, iy) in &connected_interior {
            if (ix, iy) == center {
                continue;
            }
            let has_open_land_breach =
                [(1i32, 0), (-1, 0), (0, 1), (0, -1)].iter().any(|&(dx, dy)| {
                    let nx = ix as i32 + dx;
                    let ny = iy as i32 + dy;
                    if !world.in_bounds(nx, ny) {
                        return false;
                    }
                    let np = (nx as u16, ny as u16);
                    !connected_interior.contains(&np)
                        && !boundary_set.contains(&np)
                        && !world.tile(np.0, np.1).terrain.is_water()
                });
            if has_open_land_breach {
                peel.push((ix, iy));
            }
        }
        if peel.is_empty() {
            break;
        }
        // Only peel if there is another iteration to rebuild `boundary_set` cleanly!
        if _iter == 23 {
            break;
        }
        for pos in peel {
            connected_interior.remove(&pos);
        }
        // Keep only the 4-connected component containing `center` after peeling.
        if connected_interior.contains(&center) {
            let mut kept: std::collections::BTreeSet<(u16, u16)> = std::collections::BTreeSet::new();
            let mut rq = std::collections::VecDeque::new();
            kept.insert(center);
            rq.push_back(center);
            while let Some((cx, cy)) = rq.pop_front() {
                for (ox, oy) in [(1i32, 0), (-1, 0), (0, 1), (0, -1)] {
                    let nx = cx as i32 + ox;
                    let ny = cy as i32 + oy;
                    if world.in_bounds(nx, ny) {
                        let np = (nx as u16, ny as u16);
                        if connected_interior.contains(&np) && kept.insert(np) {
                            rq.push_back(np);
                        }
                    }
                }
            }
            connected_interior = kept;
        }
    }

    // Final guarantee: prune any remaining 0-cardinal-neighbor wall stubs cleanly.
    let boundary_set: std::collections::BTreeSet<(u16, u16)> = boundary_set
        .iter()
        .copied()
        .filter(|&(ux, uy)| {
            [(1i32, 0), (-1, 0), (0, 1), (0, -1)].iter().any(|&(dx, dy)| {
                let nx = ux as i32 + dx;
                let ny = uy as i32 + dy;
                world.in_bounds(nx, ny) && boundary_set.contains(&(nx as u16, ny as u16))
            })
        })
        .collect();

    // Verify 4-connected dry-land closure from `center` before committing walls: if `center` itself
    // still leaks past `max_wall_r + 2` (unwallable terrain/site directly adjacent to center),
    // do not commit a broken C-shaped wall fragment.
    let max_enclosed_r = boundary_set
        .iter()
        .map(|&(wx, wy)| wx.abs_diff(center.0).max(wy.abs_diff(center.1)))
        .max()
        .unwrap_or(0)
        .saturating_add(2);
    let mut bfs_vis = std::collections::BTreeSet::new();
    let mut bfs_q = std::collections::VecDeque::new();
    bfs_vis.insert(center);
    bfs_q.push_back(center);
    let mut ring_leaks = false;
    while let Some((x, y)) = bfs_q.pop_front() {
        if x.abs_diff(center.0).max(y.abs_diff(center.1)) > max_enclosed_r {
            ring_leaks = true;
            break;
        }
        for (dx, dy) in [(1i32, 0), (-1, 0), (0, 1), (0, -1)] {
            let nx = x as i32 + dx;
            let ny = y as i32 + dy;
            if !world.in_bounds(nx, ny) {
                continue;
            }
            let np = (nx as u16, ny as u16);
            if bfs_vis.contains(&np) || boundary_set.contains(&np) {
                continue;
            }
            let tile = world.tile(np.0, np.1);
            if tile.wall != WallKind::None || tile.terrain.is_water() {
                continue;
            }
            bfs_vis.insert(np);
            bfs_q.push_back(np);
        }
    }
    if ring_leaks || boundary_set.is_empty() {
        if let Some(t) = world.town_mut(town_id) {
            t.wall_tiles.clear();
            t.wall_tier = 0;
            t.buildings_rev = t.buildings_rev.wrapping_add(1);
        }
        return;
    }

    let boundary_tiles: Vec<(u16, u16)> = boundary_set.iter().copied().collect();
    let mut new_walls = Vec::new();
    let mut gate_count = 0usize;
    let mut placed_gates: Vec<(u16, u16)> = Vec::new();
    let mut placed_towers: Vec<(u16, u16)> = Vec::new();
    let gate_kind = if stone {
        WallKind::Gatehouse
    } else {
        WallKind::TimberGate
    };
    let tower_kind = if stone {
        WallKind::Watchtower
    } else {
        WallKind::TimberTower
    };
    let wall_kind = if stone {
        WallKind::StoneWall
    } else {
        WallKind::TimberPalisade
    };

    // Pre-pick a guaranteed 4-connected land exit gate so narrow coastal/delta peninsulas never seal shut!
    let forced_exit_tile: Option<(u16, u16)> = boundary_tiles
        .iter()
        .copied()
        .filter(|&(ux, uy)| {
            if world.tile(ux, uy).terrain == TerrainKind::River {
                return false;
            }
            let touches_in = [(1i32, 0), (-1, 0), (0, 1), (0, -1)].iter().any(|&(ox, oy)| {
                let nx = ux as i32 + ox;
                let ny = uy as i32 + oy;
                world.in_bounds(nx, ny) && connected_interior.contains(&(nx as u16, ny as u16))
            });
            let touches_out = [(1i32, 0), (-1, 0), (0, 1), (0, -1)].iter().any(|&(ox, oy)| {
                let nx = ux as i32 + ox;
                let ny = uy as i32 + oy;
                if !world.in_bounds(nx, ny) {
                    return false;
                }
                let np = (nx as u16, ny as u16);
                !connected_interior.contains(&np)
                    && !boundary_set.contains(&np)
                    && crate::topology::is_passable_on_foot(world, np.0, np.1)
            });
            touches_in && touches_out
        })
        .min_by_key(|&(ux, uy)| {
            let road_prio = if world.tile(ux, uy).road != RoadTier::None { 0u8 } else { 1 };
            let d = ux.abs_diff(center.0) + uy.abs_diff(center.1);
            (road_prio, d, ux, uy)
        });

    for &(ux, uy) in &boundary_tiles {
        let terrain = world.tile(ux, uy).terrain;
        let dx = ux as i32 - center.0 as i32;
        let dy = uy as i32 - center.1 as i32;
        let has_n = uy > 0 && boundary_set.contains(&(ux, uy - 1));
        let has_s = boundary_set.contains(&(ux, uy + 1));
        let has_w = ux > 0 && boundary_set.contains(&(ux - 1, uy));
        let has_e = boundary_set.contains(&(ux + 1, uy));
        let cardinal_deg = (has_n as u8) + (has_s as u8) + (has_w as u8) + (has_e as u8);
        let is_bend_corner =
            (has_n || has_s) && (has_e || has_w) && !(has_n && has_s && has_e && has_w);
        let is_coastal_end = cardinal_deg <= 1;
        let has_road = world.tile(ux, uy).road != RoadTier::None;
        let near_dock =
            dock_tile.is_some_and(|dt| dt.0.abs_diff(ux) <= 1 && dt.1.abs_diff(uy) <= 1);
        let near_existing_gate = placed_gates
            .iter()
            .any(|&(gx, gy)| gx.abs_diff(ux).max(gy.abs_diff(uy)) <= 2);
        let kind = if terrain == TerrainKind::River {
            WallKind::WaterGate
        } else if has_road
            || forced_exit_tile == Some((ux, uy))
            || (!is_coastal_end && !near_existing_gate && (near_dock || dx == 0 || dy == 0))
        {
            gate_count += 1;
            placed_gates.push((ux, uy));
            gate_kind
        } else if is_coastal_end
            || (is_bend_corner
                && !placed_towers
                    .iter()
                    .any(|&(tx, ty)| tx.abs_diff(ux).max(ty.abs_diff(uy)) <= 3))
        {
            placed_towers.push((ux, uy));
            tower_kind
        } else {
            wall_kind
        };
        let tile = world.tile_mut(ux, uy);
        tile.wall = kind;
        tile.wall_owner_town = Some(town_id);
        new_walls.push((ux, uy));
    }

    // Guarantee at least 1 walkable Gate (matching wall material!) so solid walls never trap villagers inside!
    if gate_count == 0 {
        if let Some(&(gx, gy)) = new_walls.iter().find(|&&(wx, wy)| {
            world.tile(wx, wy).terrain.is_walkable_land()
                && matches!(
                    world.tile(wx, wy).wall,
                    WallKind::TimberPalisade
                        | WallKind::StoneWall
                        | WallKind::TimberTower
                        | WallKind::Watchtower
                )
        }) {
            world.tile_mut(gx, gy).wall = gate_kind;
        }
    }

    if let Some(t) = world.town_mut(town_id) {
        t.wall_tiles = new_walls;
        t.wall_tier = if stone { 2 } else { 1 };
        t.buildings_rev = t.buildings_rev.wrapping_add(1);
        if stone {
            t.wall_expanded_once = true;
            t.development = t.development.saturating_add(6);
        } else {
            t.development = t.development.saturating_add(3);
        }
    }

    if stone {
        let headline = if prev_tier == 1 {
            format!("{} rebuilt its timber palisade in stone", tname)
        } else {
            format!("{} raised Stone Walls", tname)
        };
        crate::chronicle::log_chronicle(
            world,
            ChronicleCategory::Economy,
            true,
            headline,
            "Master masons ringed the settlement with beveled stone ramparts, gatehouses, and watchtowers."
                .to_string(),
            Some(town_id),
            Some(center),
            Vec::new(),
            None,
        );
    }
}

// ============================================================================
// Seasonal Autonomous Town Construction, Great Works & Road Evolution
// ============================================================================

pub fn step_season_buildings_and_works(world: &mut SimWorld) {
    let town_ids: Vec<TownId> = world
        .towns
        .iter()
        .filter(|t| t.alive)
        .map(|t| t.id)
        .collect();

    // 0. Wealthy Crown Capitals issue conserved Infrastructure Grants to developing vassals/colonies
    issue_crown_infrastructure_grants(world, &town_ids);

    // 1. Advance 4 seasonal crop growth stages & soil health on all FarmPlots
    step_seasonal_crop_stages(world);

    let is_spring = world.clock.season == Season::Spring;
    for tid in town_ids {
        // 1b. Keep household housing & real property tenant/worker rosters strictly accurate!
        if is_spring {
            sync_household_housing(world, tid);
            // Re-expand existing walls when >= 4 living urban buildings have grown outside the current wall ring!
            maybe_expand_town_walls(world, tid);
        }
        sync_property_workers_and_tenants(world, tid);
        if world.town(tid).is_some_and(|t| {
            t.residents.len() >= 12
                && world.tile(t.center.0, t.center.1).road != RoadTier::Cobble
                && world.tile(t.center.0, t.center.1).road != RoadTier::PavedHighway
                && (t.known_techs.contains(&TechId::Carpentry)
                    || t.known_techs.contains(&TechId::Masonry))
        }) {
            paint_central_plaza(world, tid);
        }

        // 2. Advance active Great Work
        advance_great_work(world, tid);

        // 3. Plan autonomous construction / upgrades (stone-checked so scaffolds NEVER deadlock!)
        plan_town_construction(world, tid);

        // 4. Organic Road Evolution (Dirt -> Cobble -> PavedHighway) & Canals/Levees
        evolve_local_roads_and_engineering(world, tid);
    }
}

/// Paints a clean 3x3 cobble civic plaza around `town.center` once established.
pub fn paint_central_plaza(world: &mut SimWorld, town_id: TownId) {
    let Some(center) = world.town(town_id).map(|t| t.center) else {
        return;
    };
    for dy in -1i32..=1 {
        for dx in -1i32..=1 {
            let nx = center.0 as i32 + dx;
            let ny = center.1 as i32 + dy;
            if !world.in_bounds(nx, ny) {
                continue;
            }
            let (ux, uy) = (nx as u16, ny as u16);
            if !crate::topology::is_passable_on_foot(world, ux, uy) {
                continue;
            }
            let is_farm = world.tile(ux, uy).building.is_some_and(|bid| {
                world
                    .buildings
                    .get(bid.index())
                    .is_some_and(|b| matches!(b.kind, BuildingKind::FarmPlot | BuildingKind::Pasture))
            });
            if is_farm {
                continue;
            }
            let tile = world.tile_mut(ux, uy);
            if tile.road == RoadTier::None || tile.road == RoadTier::Dirt {
                tile.road = RoadTier::Cobble;
            }
        }
    }
}

/// Synchronizes `home_property` across all living residents of `town_id` so families share homes,
/// dwellings hold real multi-person capacity (`t1=4, t2=6, t3+=8`), and occupied cottages NEVER
/// falsely decay as overgrown ruins (`abandoned_years = 0`).
pub fn sync_household_housing(world: &mut SimWorld, town_id: TownId) {
    let Some((residents, building_ids)) = world
        .town(town_id)
        .map(|t| (t.residents.clone(), t.buildings.clone()))
    else {
        return;
    };

    let mut dwellings: Vec<(PropertyId, BuildingId, usize, usize)> = Vec::new();
    for bid in building_ids {
        if let Some(b) = world.buildings.get(bid.index()) {
            if b.kind == BuildingKind::Dwelling && b.condition > 0 {
                if let Some(prid) = b.property_id {
                    let cap = match b.tier {
                        1 => 3,
                        2 => 4,
                        3 => 5,
                        _ => 6,
                    };
                    dwellings.push((prid, bid, cap, 0));
                }
            }
        }
    }
    if dwellings.is_empty() {
        return;
    }

    let find_slot = |dwellings: &[(PropertyId, BuildingId, usize, usize)], prid: PropertyId| {
        dwellings.iter().position(|d| d.0 == prid)
    };

    for &pid in &residents {
        let Some((alive, home_opt, is_outcast)) = world.person(pid).map(|p| {
            (
                p.alive,
                p.home_property,
                matches!(p.role, SocialRole::Outcast { .. })
                    || matches!(p.activity, ActivityMode::WildernessExile { .. })
                    || p.exiled_from.is_some(),
            )
        }) else {
            continue;
        };
        if !alive {
            continue;
        }
        if is_outcast {
            if home_opt.is_some() {
                if let Some(p) = world.person_mut(pid) {
                    p.home_property = None;
                }
            }
            continue;
        }
        if let Some(prid) = home_opt {
            if let Some(slot) = find_slot(&dwellings, prid) {
                if dwellings[slot].3 < dwellings[slot].2 {
                    dwellings[slot].3 += 1;
                    continue;
                }
            }
            if let Some(p) = world.person_mut(pid) {
                p.home_property = None;
            }
        }
    }

    for &pid in &residents {
        let Some((alive, home_opt, spouse, father, mother, is_outcast)) = world
            .person(pid)
            .map(|p| {
                (
                    p.alive,
                    p.home_property,
                    p.spouse,
                    p.father,
                    p.mother,
                    matches!(p.role, SocialRole::Outcast { .. })
                        || matches!(p.activity, ActivityMode::WildernessExile { .. })
                        || p.exiled_from.is_some(),
                )
            })
        else {
            continue;
        };
        if !alive || is_outcast || home_opt.is_some() {
            continue;
        }
        let family_home = spouse
            .and_then(|s| world.person(s).and_then(|p| p.home_property))
            .or_else(|| father.and_then(|f| world.person(f).and_then(|p| p.home_property)))
            .or_else(|| mother.and_then(|m| world.person(m).and_then(|p| p.home_property)));
        if let Some(prid) = family_home {
            if let Some(slot) = find_slot(&dwellings, prid) {
                if dwellings[slot].3 < dwellings[slot].2 {
                    dwellings[slot].3 += 1;
                    if let Some(p) = world.person_mut(pid) {
                        p.home_property = Some(prid);
                    }
                }
            }
        }
    }

    for &pid in &residents {
        let Some((alive, home_opt, is_outcast)) = world.person(pid).map(|p| {
            (
                p.alive,
                p.home_property,
                matches!(p.role, SocialRole::Outcast { .. })
                    || matches!(p.activity, ActivityMode::WildernessExile { .. })
                    || p.exiled_from.is_some(),
            )
        }) else {
            continue;
        };
        if !alive || is_outcast || home_opt.is_some() {
            continue;
        }
        if let Some(slot) = dwellings.iter().position(|d| d.3 < d.2) {
            let prid = dwellings[slot].0;
            dwellings[slot].3 += 1;
            if let Some(p) = world.person_mut(pid) {
                p.home_property = Some(prid);
            }
        }
    }

    for &(_, bid, _, occ) in &dwellings {
        if occ > 0 {
            if let Some(b) = world.buildings.get_mut(bid.index()) {
                b.abandoned_years = 0;
            }
        }
    }
}

/// Synchronizes real `Property::tenants` & `Property::apprentices` across all properties in `town_id`:
/// - Strictly scrubs dead, non-resident, underage, or exempt (`Ruler`/`Clergy`/`LandedNoble`/`Regent`/`HeadOfFaith`) people.
/// - Dwellings list non-owner living non-exempt adult occupants as paying tenants.
/// - Farms, Pastures & Workshops (especially Noble Estates) assign landless non-exempt adult workers as tenants
///   so production and rents reflect real local labor!
pub fn sync_property_workers_and_tenants(world: &mut SimWorld, town_id: TownId) {
    let Some((residents, prop_ids)) = world
        .town(town_id)
        .map(|t| (t.residents.clone(), t.properties.clone()))
    else {
        return;
    };
    if prop_ids.is_empty() {
        return;
    }

    // Pre-index sitting rulers, active regents & heads of faith ONCE per town (O(titles), not O(pop * titles)!)
    let mut exempt_officials = std::collections::BTreeSet::new();
    for t in &world.titles {
        if t.dissolved_year.is_none() {
            if let Some(h) = t.holder {
                exempt_officials.insert(h);
            }
            if let Some(ref reg) = t.regent {
                exempt_officials.insert(reg.regent_id);
            }
        }
    }
    for f in &world.faiths {
        if let Some(hof) = f.head_of_faith {
            exempt_officials.insert(hof);
        }
    }

    let mut eligible_set = std::collections::BTreeSet::new();
    let mut eligible_adults: Vec<PersonId> = Vec::with_capacity(residents.len());
    let mut youth_candidates: Vec<PersonId> = Vec::new();
    let mut home_occupants: std::collections::BTreeMap<PropertyId, Vec<PersonId>> =
        std::collections::BTreeMap::new();

    for &pid in &residents {
        let Some(p) = world.person(pid) else {
            continue;
        };
        if !p.alive
            || matches!(p.role, SocialRole::Outcast { .. })
            || matches!(p.activity, ActivityMode::WildernessExile { .. })
            || p.exiled_from.is_some()
        {
            continue;
        }
        let exempt = p.role.is_exempt_from_menial_labor() || exempt_officials.contains(&pid);
        if p.age >= 16 && !exempt {
            eligible_set.insert(pid);
            eligible_adults.push(pid);
            if let Some(hp) = p.home_property {
                home_occupants.entry(hp).or_default().push(pid);
            }
        } else if (11..=15).contains(&p.age) && !exempt {
            youth_candidates.push(pid);
        }
    }

    // 0. Scrub any dangling properties whose underlying building was sacked, razed, or decayed (`condition == 0`).
    let mut dead_props: Vec<PropertyId> = Vec::new();
    for &prid in &prop_ids {
        let dead = world.properties.get(prid.index()).is_none_or(|pr| {
            world
                .buildings
                .get(pr.building_id.index())
                .is_none_or(|b| b.condition == 0 || b.town_id != town_id)
        });
        if dead {
            dead_props.push(prid);
        }
    }
    if !dead_props.is_empty() {
        for &prid in &dead_props {
            let owner_opt = world.properties.get(prid.index()).and_then(|pr| pr.owner_id);
            if let Some(oid) = owner_opt {
                if let Some(op) = world.person_mut(oid) {
                    op.owned_properties.retain(|&id| id != prid);
                    if op.home_property == Some(prid) {
                        op.home_property = None;
                    }
                }
            }
            if let Some(pr) = world.properties.get_mut(prid.index()) {
                pr.owner_id = None;
                pr.tenants.clear();
                pr.apprentices.clear();
            }
        }
        for &pid in &residents {
            if let Some(p) = world.person_mut(pid) {
                if p.home_property.is_some_and(|hp| dead_props.contains(&hp)) {
                    p.home_property = None;
                }
            }
        }
        if let Some(t) = world.town_mut(town_id) {
            t.properties.retain(|id| !dead_props.contains(id));
            t.buildings_rev = t.buildings_rev.wrapping_add(1);
        }
    }
    let prop_ids: Vec<PropertyId> = prop_ids
        .into_iter()
        .filter(|id| !dead_props.contains(id))
        .collect();

    // 1. Scrub invalid/dead/exempt entries from all properties in town & count existing workloads
    let mut work_load: std::collections::BTreeMap<PersonId, u8> = std::collections::BTreeMap::new();
    let mut apprenticed: std::collections::BTreeSet<PersonId> = std::collections::BTreeSet::new();

    for &prid in &prop_ids {
        let Some(pr) = world.properties.get_mut(prid.index()) else {
            continue;
        };
        if pr.kind == BuildingKind::Dwelling {
            // 2. Sync Dwelling tenants in O(1) from pre-grouped `home_occupants`!
            let owner_opt = pr.owner_id;
            pr.tenants.clear();
            if let Some(occ) = home_occupants.get(&prid) {
                for &pid in occ {
                    if owner_opt != Some(pid) {
                        pr.tenants.push(pid);
                        if pr.tenants.len() >= 4 {
                            break;
                        }
                    }
                }
            }
            pr.apprentices.clear();
            continue;
        }
        pr.tenants.retain(|pid| eligible_set.contains(pid));
        pr.apprentices.retain(|&pid| youth_candidates.contains(&pid));
        for &a in &pr.apprentices {
            apprenticed.insert(a);
        }
        if let Some(oid) = pr.owner_id {
            if eligible_set.contains(&oid) {
                *work_load.entry(oid).or_insert(0) += 1;
            }
        }
        for &tid in &pr.tenants {
            *work_load.entry(tid).or_insert(0) += 1;
        }
    }

    // 3. Assign real adult workers to unstaffed Farms, Pastures & Workshops (up to 3 plots/worker)
    for &prid in &prop_ids {
        let Some((kind, owner_opt, is_estate, cur_tenants_len)) =
            world.properties.get(prid.index()).map(|pr| {
                (pr.kind, pr.owner_id, pr.is_noble_estate, pr.tenants.len())
            })
        else {
            continue;
        };
        if kind == BuildingKind::Dwelling {
            continue;
        }
        let owner_works = owner_opt.is_some_and(|o| eligible_set.contains(&o));
        let _ = is_estate;
        let target_tenants: usize = usize::from(!owner_works);

        if cur_tenants_len < target_tenants {
            let need = target_tenants - cur_tenants_len;
            for _ in 0..need {
                let best = eligible_adults
                    .iter()
                    .copied()
                    .filter(|&pid| {
                        owner_opt != Some(pid)
                            && !world.properties[prid.index()].tenants.contains(&pid)
                            && work_load.get(&pid).copied().unwrap_or(0) < 3
                    })
                    .min_by_key(|&pid| {
                        let load = work_load.get(&pid).copied().unwrap_or(0);
                        let role_pen: u8 = match (kind, world.person(pid).map(|p| p.role)) {
                            (
                                BuildingKind::FarmPlot | BuildingKind::Pasture,
                                Some(SocialRole::Commoner { .. }),
                            ) => 0,
                            (
                                BuildingKind::Smithy
                                | BuildingKind::Weaver
                                | BuildingKind::Windmill
                                | BuildingKind::Tavern
                                | BuildingKind::Kiln,
                                Some(SocialRole::Burgher { .. }),
                            ) => 0,
                            _ => 1,
                        };
                        (load, role_pen, pid.0)
                    });
                if let Some(worker) = best {
                    world.properties[prid.index()].tenants.push(worker);
                    *work_load.entry(worker).or_insert(0) += 1;
                } else {
                    break;
                }
            }
        }

        // 4. Assign 1 local youth apprentice to staffed craft workshops
        let is_workshop = matches!(
            kind,
            BuildingKind::Smithy | BuildingKind::Weaver | BuildingKind::Windmill | BuildingKind::Kiln
        );
        if is_workshop && world.properties[prid.index()].apprentices.is_empty() && owner_opt.is_some() {
            if let Some(&youth) = youth_candidates.iter().find(|y| !apprenticed.contains(y)) {
                world.properties[prid.index()].apprentices.push(youth);
                apprenticed.insert(youth);
            }
        }
    }
}

/// Drives 4 distinct seasonal crop stages (`crop_growth 0..=100`) & `soil_health`:
/// Spring sowing, Summer growing, Autumn harvest (protecting unripened crops), Winter fallow rest.
fn step_seasonal_crop_stages(world: &mut SimWorld) {
    let season = world.clock.season;
    let active_farms: Vec<(BuildingId, TownId, bool, bool)> = world
        .towns
        .iter()
        .filter(|t| t.alive)
        .flat_map(|t| {
            let under_siege = t.under_siege.is_some();
            let has_rot = t.known_techs.contains(&TechId::CropRotation);
            t.buildings
                .iter()
                .copied()
                .filter(|bid| {
                    world
                        .buildings
                        .get(bid.index())
                        .is_some_and(|b| b.kind == BuildingKind::FarmPlot)
                })
                .map(move |bid| (bid, t.id, under_siege, has_rot))
        })
        .collect();

    for (bid, tid, under_siege, has_rot) in active_farms {
        let Some(b) = world.buildings.get_mut(bid.index()) else {
            continue;
        };
        let mut harvest_bonus = 0u32;
        match season {
            Season::Spring => {
                if !under_siege {
                    if !has_rot && b.soil_health <= 38 {
                        // Exhausted soil rests fallow for the year instead of sowing a failing crop.
                        b.crop_growth = 0;
                        b.soil_health = b.soil_health.saturating_add(6).min(100);
                    } else {
                        b.crop_growth = b.crop_growth.max(30);
                    }
                }
            }
            Season::Summer => {
                if !under_siege {
                    if b.crop_growth == 0 {
                        // Fallow summer recovery
                        b.soil_health = b.soil_health.saturating_add(6).min(100);
                    } else {
                        let boost = if b.soil_health >= 60 { 40 } else { 28 };
                        b.crop_growth = b.crop_growth.saturating_add(boost).min(85);
                    }
                }
            }
            Season::Autumn => {
                if !under_siege && b.crop_growth > 0 {
                    b.crop_growth = b.crop_growth.saturating_add(30).min(100);
                    if b.crop_growth >= 95 {
                        harvest_bonus = 6 + (b.soil_health as u32 / 15);
                        if !has_rot {
                            // True soil fatigue: Autumn drain >= 6 net negative monoculture degradation without CropRotation!
                            let drain = match b.crop_kind {
                                CropKind::Flax => 12,
                                CropKind::Wheat | CropKind::Rice => 10,
                                CropKind::Barley | CropKind::Rye => 8,
                            };
                            b.soil_health = b.soil_health.saturating_sub(drain).max(20);
                        } else {
                            // Crop rotation softens depletion so winter rest keeps soil fertile
                            b.soil_health = b.soil_health.saturating_sub(4).max(45);
                        }
                    }
                }
            }
            Season::Winter => {
                let was_fallow = b.crop_growth < 50;
                b.crop_growth = 0;
                let recover = if was_fallow {
                    12
                } else if has_rot {
                    6
                } else {
                    2
                };
                b.soil_health = b.soil_health.saturating_add(recover).min(100);
            }
        }
        if harvest_bonus > 0 {
            if let Some(t) = world.town_mut(tid) {
                let to_granary = harvest_bonus / 2;
                t.granary_food = t.granary_food.saturating_add(to_granary);
                t.stockpiles[GoodKind::Grain as usize] =
                    t.stockpiles[GoodKind::Grain as usize].saturating_add(harvest_bonus - to_granary);
                t.seasonal_ledger.food_produced =
                    t.seasonal_ledger.food_produced.saturating_add(harvest_bonus as i32);
            }
        }
    }
}

/// Wealthy independent Dukes/Kings/Emperors invest conserved coin into developing vassal towns
/// and overseas colonies so infrastructure & fortifications bloom across large realms.
fn issue_crown_infrastructure_grants(world: &mut SimWorld, living_towns: &[TownId]) {
    let mut realm_capitals: Vec<(crate::id::TitleId, TownId)> = Vec::new();
    for t in &world.titles {
        if t.dissolved_year.is_none()
            && t.de_facto_liege.is_none()
            && t.tier >= TitleTier::Duchy
        {
            if let Some(cap) = t.capital_town {
                if world
                    .town(cap)
                    .is_some_and(|tw| tw.alive && tw.under_siege.is_none() && tw.treasury >= 240)
                {
                    realm_capitals.push((t.id, cap));
                }
            }
        }
    }

    for (realm_id, cap_id) in realm_capitals {
        // Pick the most needy non-capital town in the same top realm
        let target = living_towns
            .iter()
            .copied()
            .filter(|&tid| {
                tid != cap_id
                    && world.town(tid).is_some_and(|tw| {
                        tw.alive
                            && tw.under_siege.is_none()
                            && tw.treasury < 90
                            && crate::titles::top_liege(world, tw.barony_title) == realm_id
                    })
            })
            .min_by_key(|&tid| world.town(tid).map(|t| (t.treasury, t.development)).unwrap_or((u32::MAX, u16::MAX)));

        if let Some(dest) = target {
            let grant = crate::economy::transfer_town_gold(world, cap_id, dest, 45);
            if grant >= 20 {
                world.counters.crown_infra_grants =
                    world.counters.crown_infra_grants.saturating_add(1);
                if let Some(dt) = world.town_mut(dest) {
                    dt.stockpiles[GoodKind::Timber as usize] =
                        dt.stockpiles[GoodKind::Timber as usize].saturating_add(12);
                    dt.development = dt.development.saturating_add(1);
                }
            }
        }
    }
}

pub fn start_great_work(
    world: &mut SimWorld,
    town_id: TownId,
    kind: GreatWorkKind,
) -> Result<(), String> {
    let Some(town) = world.town(town_id) else {
        return Err("Unknown town.".to_string());
    };
    if !town.alive {
        return Err("Cannot start a Great Work in a fallen town.".to_string());
    }
    if town.active_great_work.is_some() {
        return Err("Town already has an active Great Work.".to_string());
    }
    if town.completed_great_works.contains(&kind) {
        return Err("This Great Work has already been completed here.".to_string());
    }
    if town.treasury < 60 {
        return Err("Requires at least 60g in treasury to begin a Great Work.".to_string());
    }
    match kind {
        GreatWorkKind::GreatCathedral => {
            if !town.known_techs.contains(&TechId::Masonry) {
                return Err("Great Cathedral requires Masonry.".to_string());
            }
        }
        GreatWorkKind::GreatTollBridge => {
            if !town.known_techs.contains(&TechId::Masonry) {
                return Err("Great Toll Bridge requires Masonry.".to_string());
            }
        }
        GreatWorkKind::DrainMarsh
            if !town.known_techs.contains(&TechId::Agriculture) => {
                return Err("Draining marshlands requires Agriculture.".to_string());
            }
        _ => {}
    }

    let year = world.clock.year;
    if let Some(t) = world.town_mut(town_id) {
        t.active_great_work = Some(GreatWork {
            kind,
            town_id,
            progress: 0,
            completed: false,
            started_year: year,
            completed_year: None,
        });
    }
    Ok(())
}

fn advance_great_work(world: &mut SimWorld, town_id: TownId) {
    let Some((under_siege, treasury, gw_opt, tname, center)) = world.town(town_id).map(|t| {
        (
            t.under_siege.is_some(),
            t.treasury,
            t.active_great_work.clone(),
            t.name.clone(),
            t.center,
        )
    }) else {
        return;
    };
    let Some(mut gw) = gw_opt else {
        // AI starts a communal Great Work organically in thriving Era II+ towns
        if !under_siege && treasury >= 140 && world.rng.chance_pct(10) {
            let pop = world.town(town_id).map(|t| t.residents.len()).unwrap_or(0);
            let era = world.town(town_id).map(|t| t.era).unwrap_or(Era::Era1);
            if pop >= 22 && era >= Era::Era2 {
                let preferred = pick_ai_great_work(world, town_id);
                if let Some(kind) = preferred {
                    let _ = start_great_work(world, town_id, kind);
                }
            }
        }
        return;
    };

    if under_siege || treasury < 12 {
        return;
    }

    let hearth_bonus = crate::climate::town_holds_artifact(
        world,
        town_id,
        ArtifactKind::HeartOfTheHearthStone,
    );
    let (mason_eff, has_tools) = world
        .town(town_id)
        .map(|t| {
            let mut m_eff = 0u32;
            for &pid in &t.residents {
                if let Some(p) = world.person(pid) {
                    if p.alive
                        && p.age >= 16
                        && matches!(p.activity, ActivityMode::InTown { .. })
                        && matches!(
                            p.role,
                            SocialRole::Burgher {
                                craft: CraftKind::MasonBuilder,
                                ..
                            }
                        )
                    {
                        let skill_f = 70 + ((p.skills.crafting as u32) * 60) / 100;
                        let mood_f = (((100u32.saturating_sub((p.stress / 2) as u32))
                            * (60 + ((p.health as u32) * 40) / 100))
                            / 100)
                            .clamp(55, 115);
                        m_eff = m_eff.saturating_add((skill_f * mood_f) / 100);
                    }
                }
            }
            (m_eff, t.stockpiles[GoodKind::Tools as usize] > 0)
        })
        .unwrap_or((0, false));
    let base_step: u32 = if mason_eff > 0 {
        (8 + (mason_eff * 6) / 100).clamp(10, 20)
    } else {
        6
    };
    let step: u8 = ((base_step
        * if has_tools { 115 } else { 100 }
        / 100)
        + if hearth_bonus { 4 } else { 0 })
    .clamp(6, 24) as u8;
    gw.progress = gw.progress.saturating_add(step).min(100);

    // Real Great Work seasonal material sink (6g) + mason wage (4g) paid to an actual builder/commoner
    crate::economy::destroy_gold_from_town(world, town_id, 6);
    let mason = world.town(town_id).and_then(|t| {
        t.residents
            .iter()
            .copied()
            .find(|&pid| {
                world.person(pid).is_some_and(|p| {
                    p.alive
                        && matches!(
                            p.role,
                            SocialRole::Burgher {
                                craft: CraftKind::MasonBuilder,
                                ..
                            }
                        )
                })
            })
            .or_else(|| {
                t.residents.iter().copied().find(|&pid| {
                    world
                        .person(pid)
                        .is_some_and(|p| p.alive && p.age >= 16 && !p.role.is_exempt_from_menial_labor())
                })
            })
    });
    if let Some(worker) = mason {
        crate::economy::transfer_person_town_gold(world, worker, town_id, 4, false);
    }

    if gw.progress >= 100 {
        gw.completed = true;
        gw.completed_year = Some(world.clock.year);
        let kind = gw.kind;
        if let Some(t) = world.town_mut(town_id) {
            t.active_great_work = None;
            t.completed_great_works.push(kind);
            t.development = t.development.saturating_add(10);
        }
        apply_great_work_reward(world, town_id, kind);
        crate::chronicle::log_chronicle(
            world,
            ChronicleCategory::Economy,
            true,
            format!("{} completed the {}", tname, kind.label()),
            format!(
                "Years of communal stonecraft and civic devotion crowned {} with a lasting monument.",
                tname
            ),
            Some(town_id),
            Some(center),
            Vec::new(),
            None,
        );
    } else if let Some(t) = world.town_mut(town_id) {
        t.active_great_work = Some(gw);
    }
}

fn pick_ai_great_work(world: &SimWorld, town_id: TownId) -> Option<GreatWorkKind> {
    let town = world.town(town_id)?;
    let has_masonry = town.known_techs.contains(&TechId::Masonry);
    let pop = town
        .residents
        .iter()
        .filter(|&&id| world.person(id).is_some_and(|p| p.alive))
        .count();
    let era3_ready = town.era >= Era::Era3
        && has_masonry
        && pop >= 32
        && town.treasury >= 350
        && town.stockpiles[GoodKind::Stone as usize] >= 40;
    let candidates = [
        GreatWorkKind::GreatCathedral,
        GreatWorkKind::GrandMonument,
        GreatWorkKind::DeepCistern,
        GreatWorkKind::GreatTollBridge,
        GreatWorkKind::DrainMarsh,
        GreatWorkKind::ClearAncientRuins,
    ];
    for kind in candidates {
        if town.completed_great_works.contains(&kind) {
            continue;
        }
        match kind {
            GreatWorkKind::GreatCathedral if era3_ready && town.faith_id.is_some() => {
                return Some(kind);
            }
            GreatWorkKind::GreatTollBridge
                if has_masonry && pop >= 24 && find_bridge_span(world, town.center, 10).is_some() =>
            {
                return Some(kind);
            }
            GreatWorkKind::DrainMarsh
                if pop >= 18 && world.tile(town.center.0, town.center.1).terrain == TerrainKind::Marsh =>
            {
                return Some(kind);
            }
            GreatWorkKind::GrandMonument if era3_ready => return Some(kind),
            GreatWorkKind::DeepCistern if has_masonry && pop >= 24 => return Some(kind),
            GreatWorkKind::ClearAncientRuins if pop >= 20 && !world.ruins.is_empty() => {
                return Some(kind);
            }
            _ => {}
        }
    }
    None
}

fn apply_great_work_reward(world: &mut SimWorld, town_id: TownId, kind: GreatWorkKind) {
    let Some(center) = world.town(town_id).map(|t| t.center) else {
        return;
    };
    match kind {
        GreatWorkKind::DrainMarsh => {
            for dy in -4i32..=4 {
                for dx in -4i32..=4 {
                    let nx = center.0 as i32 + dx;
                    let ny = center.1 as i32 + dy;
                    if world.in_bounds(nx, ny) {
                        let tile = world.tile_mut(nx as u16, ny as u16);
                        if tile.terrain == TerrainKind::Marsh {
                            tile.terrain = TerrainKind::FertileFloodplain;
                            tile.fertility = 90;
                        }
                    }
                }
            }
        }
        GreatWorkKind::ClearAncientRuins => {
            crate::economy::mint_gold_to_town(world, town_id, 70);
            if let Some(t) = world.town_mut(town_id) {
                t.stockpiles[GoodKind::Stone as usize] += 30;
            }
        }
        GreatWorkKind::DeepCistern => {
            if let Some(t) = world.town_mut(town_id) {
                t.granary_food = t.granary_food.saturating_add(90);
            }
            place_great_work_landmark(world, town_id, BuildingKind::Well, kind);
        }
        GreatWorkKind::GrandMonument => {
            if let Some(barony) = world.town(town_id).map(|t| t.barony_title) {
                if let Some(title) = world.title_mut(barony) {
                    title.legitimacy = title.legitimacy.saturating_add(15).min(100);
                }
            }
            place_great_work_landmark(world, town_id, BuildingKind::TownHall, kind);
        }
        GreatWorkKind::GreatCathedral => {
            if let Some(t) = world.town_mut(town_id) {
                t.unrest = t.unrest.saturating_sub(15);
            }
            place_great_work_landmark(world, town_id, BuildingKind::Temple, kind);
        }
        GreatWorkKind::GreatTollBridge => {
            let _ = instantiate_bridge_near_town(world, town_id, true);
        }
    }
}

/// Places or upgrades a real physical landmark `Building` tile tagged with `great_work: Some(kind)`.
fn place_great_work_landmark(
    world: &mut SimWorld,
    town_id: TownId,
    anchor_kind: BuildingKind,
    gw: GreatWorkKind,
) {
    let existing = world.town(town_id).and_then(|t| {
        t.buildings.iter().copied().find(|bid| {
            world
                .buildings
                .get(bid.index())
                .is_some_and(|b| b.kind == anchor_kind)
        })
    });
    if let Some(bid) = existing {
        if let Some(b) = world.buildings.get_mut(bid.index()) {
            b.tier = 4;
            b.great_work = Some(gw);
            b.condition = 100;
        }
        return;
    }
    if let Some(tile) = find_build_tile_for_kind(world, town_id, anchor_kind) {
        let bid = BuildingId(world.buildings.len() as u32);
        world.buildings.push(Building {
            id: bid,
            town_id,
            kind: anchor_kind,
            tier: 4,
            tile,
            condition: 100,
            property_id: None,
            crop_kind: CropKind::Wheat,
            crop_growth: 0,
            soil_health: 100,
            abandoned_years: 0,
            great_work: Some(gw),
        });
        world.tile_mut(tile.0, tile.1).building = Some(bid);
        if let Some(t) = world.town_mut(town_id) {
            t.buildings.push(bid);
        }
    }
}

fn plan_town_construction(world: &mut SimWorld, town_id: TownId) {
    let Some((
        pop,
        scaffolds_len,
        under_siege,
        has_ocean,
        dock_tier,
        wall_tier,
        known_techs,
        buildings,
        timber,
        stone,
    )) = world.town(town_id).map(|t| {
        (
            t.residents.len(),
            t.scaffolds.len(),
            t.under_siege.is_some(),
            t.has_ocean_access,
            t.dock_tier,
            t.wall_tier,
            t.known_techs.clone(),
            t.buildings.clone(),
            t.stockpiles[GoodKind::Timber as usize],
            t.stockpiles[GoodKind::Stone as usize],
        )
    })
    else {
        return;
    };
    let max_scaffolds = if pop < 14 {
        1
    } else if pop < 40 {
        2
    } else {
        3
    };
    if under_siege || scaffolds_len >= max_scaffolds || timber < 12 {
        return;
    }

    let building_kinds: Vec<BuildingKind> = buildings
        .iter()
        .filter_map(|bid| world.buildings.get(bid.index()).map(|b| b.kind))
        .collect();
    let count_kind = |k: BuildingKind| -> usize {
        building_kinds.iter().filter(|&&bk| bk == k).count()
    };

    let can_afford_stone = |k: BuildingKind, tier: u8| -> bool {
        stone >= (material_cost(k, tier).1 as u32)
    };

    let dwellings = count_kind(BuildingKind::Dwelling);
    let farm_cnt = count_kind(BuildingKind::FarmPlot);
    let roofless_cnt = world
        .town(town_id)
        .map(|t| {
            t.residents
                .iter()
                .filter(|&&pid| {
                    world
                        .person(pid)
                        .is_some_and(|p| p.alive && p.home_property.is_none())
                })
                .count()
        })
        .unwrap_or(0);
    let critical_homelessness = pop >= 10 && roofless_cnt * 100 >= pop * 25;

    // Priority 0: Critical Homelessness Emergency — build OR upgrade Dwellings first so riots don't erupt!
    if critical_homelessness {
        // First try upgrading an existing Mud Hut / Timber Cottage in-place (+1 capacity each!)
        let upgrade_cand = buildings.iter().copied().find_map(|bid| {
            let b = world.buildings.get(bid.index())?;
            if b.kind != BuildingKind::Dwelling || b.condition == 0 {
                return None;
            }
            if b.tier == 1 && known_techs.contains(&TechId::Carpentry) {
                Some((bid, 2u8))
            } else if b.tier == 2
                && known_techs.contains(&TechId::Masonry)
                && can_afford_stone(BuildingKind::Dwelling, 3)
            {
                Some((bid, 3u8))
            } else {
                None
            }
        });
        if let Some((bid, next_t)) = upgrade_cand {
            if queue_scaffold(world, town_id, BuildingKind::Dwelling, next_t, Some(bid)).is_ok() {
                return;
            }
        }
        // Otherwise queue a fresh dwelling immediately
        let tier = if known_techs.contains(&TechId::Masonry) && can_afford_stone(BuildingKind::Dwelling, 3) {
            3
        } else if known_techs.contains(&TechId::Carpentry) && dwellings >= 1 {
            2
        } else {
            1
        };
        if can_afford_stone(BuildingKind::Dwelling, tier)
            && queue_scaffold(world, town_id, BuildingKind::Dwelling, tier, None).is_ok()
        {
            return;
        }
    }

    // Priority 0.4: Once Masonry is unlocked and basic 2 dwellings + 2 farms exist, prioritize
    // Stone Walls or first stone civic/industrial works (Market/Smithy/Library) before Tier-3 dwellings drain stone!
    if known_techs.contains(&TechId::Masonry) && dwellings >= 2 && farm_cnt >= 2 {
        let treasury_now = world.town(town_id).map(|t| t.treasury).unwrap_or(0);
        if wall_tier <= 1
            && pop >= 12
            && stone >= 20
            && treasury_now >= 15
            && upgrade_town_walls(world, town_id, true).is_ok()
        {
            return;
        }
        if treasury_now >= 15 {
            for (kind, req) in [
                (BuildingKind::Smithy, TechId::Metallurgy),
                (BuildingKind::Market, TechId::Mathematics),
                (BuildingKind::Library, TechId::Writing),
            ] {
                if count_kind(kind) == 0
                    && known_techs.contains(&req)
                    && can_afford_stone(kind, 1)
                    && queue_scaffold(world, town_id, kind, 1, None).is_ok()
                {
                    return;
                }
            }
        }
    }

    // Priority 0.5: Coastal Dock T1 (Wooden Pier = 0 stone!) once town has basic 2 dwellings & 2 farms
    // so coastal ports reliably launch ships, trade cogs & colonies instead of building farms endlessly!
    if has_ocean
        && dock_tier == 0
        && dwellings >= 2
        && farm_cnt >= 2
        && known_techs.contains(&TechId::Sailing)
        && queue_scaffold(world, town_id, BuildingKind::Dock, 1, None).is_ok() {
            return;
        }

    // Priority 1: First shelter / housing for growing population (0 stone for Mud Hut & Timber Cottage!)
    if dwellings == 0 || dwellings * 3 < pop + 2 || roofless_cnt >= 4 {
        let tier = if known_techs.contains(&TechId::Masonry) && can_afford_stone(BuildingKind::Dwelling, 3) {
            3
        } else if known_techs.contains(&TechId::Carpentry) && dwellings >= 1 {
            2
        } else {
            1
        };
        if can_afford_stone(BuildingKind::Dwelling, tier)
            && queue_scaffold(world, town_id, BuildingKind::Dwelling, tier, None).is_ok()
        {
            return;
        }
    }

    // Priority 2: BiomeArchetype-divergent production & sprawling FarmPlots/Pastures!
    let biome_arch = world
        .town(town_id)
        .map(|t| t.biome_archetype)
        .unwrap_or(BiomeArchetype::Floodplain);
    let pasture_target = match biome_arch {
        BiomeArchetype::Steppe => (2 + pop / 14).min(6),
        BiomeArchetype::Highland | BiomeArchetype::Tundra => (1 + pop / 18).min(4),
        _ => (1 + pop / 20).min(4),
    };
    if biome_arch == BiomeArchetype::Steppe
        && count_kind(BuildingKind::Pasture) < pasture_target
        && known_techs.contains(&TechId::AnimalHusbandry)
        && can_afford_stone(BuildingKind::Pasture, 1)
        && queue_scaffold(world, town_id, BuildingKind::Pasture, 1, None).is_ok()
    {
        return;
    }
    let farms_target = match biome_arch {
        BiomeArchetype::Floodplain => ((pop * 3) / 5).clamp(5, 38),
        BiomeArchetype::Steppe | BiomeArchetype::Tundra => ((pop * 2) / 5).clamp(3, 28),
        _ => ((pop * 3) / 5).clamp(4, 38),
    };
    if farm_cnt < farms_target
        && known_techs.contains(&TechId::Agriculture)
        && can_afford_stone(BuildingKind::FarmPlot, 1)
        && queue_scaffold(world, town_id, BuildingKind::FarmPlot, 1, None).is_ok() {
            return;
        }
    if count_kind(BuildingKind::Pasture) < pasture_target
        && known_techs.contains(&TechId::AnimalHusbandry)
        && can_afford_stone(BuildingKind::Pasture, 1)
        && queue_scaffold(world, town_id, BuildingKind::Pasture, 1, None).is_ok() {
            return;
        }

    // Priority 2b: Timber Palisades & Stone Walls/Keep priority once Masonry is unlocked!
    if wall_tier == 0
        && pop >= 12
        && dwellings >= 2
        && farm_cnt >= 3
        && known_techs.contains(&TechId::Palisades)
        && timber >= 16
    {
        let _ = upgrade_town_walls(world, town_id, false);
        return;
    }
    if wall_tier <= 1
        && pop >= 14
        && known_techs.contains(&TechId::Masonry)
        && stone >= 30
        && world.town(town_id).is_some_and(|t| t.treasury >= 30)
    {
        let _ = upgrade_town_walls(world, town_id, true);
        return;
    }
    if known_techs.contains(&TechId::Masonry)
        && stone >= 28
        && world.town(town_id).is_some_and(|t| t.treasury >= 24)
    {
        if let Some(th_bid) = buildings.iter().copied().find(|bid| {
            world
                .buildings
                .get(bid.index())
                .is_some_and(|b| b.kind == BuildingKind::TownHall && b.tier == 1)
        }) {
            if queue_scaffold(world, town_id, BuildingKind::TownHall, 2, Some(th_bid)).is_ok() {
                return;
            }
        }
    }

    // Debt Austerity Gate: heavily indebted or credit-frozen towns halt non-essential civic/luxury builds
    // (essential Dwellings & FarmPlots above still proceed so the town can recover!).
    let under_debt_austerity = world.town(town_id).is_some_and(|t| {
        t.debt_total > 150 || world.clock.year < t.credit_frozen_until_year
    });
    if under_debt_austerity {
        return;
    }

    // Priority 3: Coastal Dock T1 (Wooden Pier = 0 stone!) RIGHT after basic housing/farm so
    // coastal Old World & Archipelago towns build ports, launch ships, and colonize reliably!
    if has_ocean && dock_tier == 0 && known_techs.contains(&TechId::Sailing)
        && queue_scaffold(world, town_id, BuildingKind::Dock, 1, None).is_ok() {
            return;
        }

    // Priority 4: Moot Hall (TownHall T1 = 0 stone) & Granary T1 (0 stone)
    if count_kind(BuildingKind::TownHall) == 0 && pop >= 8
        && queue_scaffold(world, town_id, BuildingKind::TownHall, 1, None).is_ok() {
            return;
        }
    if count_kind(BuildingKind::Granary) == 0
        && known_techs.contains(&TechId::Pottery)
        && can_afford_stone(BuildingKind::Granary, 1)
        && queue_scaffold(world, town_id, BuildingKind::Granary, 1, None).is_ok() {
            return;
        }
    if count_kind(BuildingKind::Windmill) == 0
        && known_techs.contains(&TechId::Milling)
        && can_afford_stone(BuildingKind::Windmill, 1)
        && queue_scaffold(world, town_id, BuildingKind::Windmill, 1, None).is_ok() {
            return;
        }

    // Harbour upgrades (strictly stone-checked!)
    if has_ocean
        && dock_tier == 1
        && known_techs.contains(&TechId::Masonry)
        && can_afford_stone(BuildingKind::Dock, 2)
    {
        if let Some(dock_bid) = buildings.iter().copied().find(|bid| {
            world
                .buildings
                .get(bid.index())
                .is_some_and(|b| b.kind == BuildingKind::Dock)
        }) {
            if queue_scaffold(world, town_id, BuildingKind::Dock, 2, Some(dock_bid)).is_ok() {
                return;
            }
        }
    } else if has_ocean
        && dock_tier == 2
        && known_techs.contains(&TechId::OceanNavigation)
        && can_afford_stone(BuildingKind::Dock, 3)
    {
        if let Some(dock_bid) = buildings.iter().copied().find(|bid| {
            world
                .buildings
                .get(bid.index())
                .is_some_and(|b| b.kind == BuildingKind::Dock)
        }) {
            if queue_scaffold(world, town_id, BuildingKind::Dock, 3, Some(dock_bid)).is_ok() {
                return;
            }
        }
    }

    // Priority 5: Strict Tech-Gated Fortifications (Palisades = 0 stone; Stone Walls >= 36 stone!)
    if wall_tier == 0 && pop >= 12 && known_techs.contains(&TechId::Palisades) && timber >= 28 {
        let _ = upgrade_town_walls(world, town_id, false);
        return;
    }
    if wall_tier <= 1 && pop >= 18 && known_techs.contains(&TechId::Masonry) && stone >= 36 {
        let _ = upgrade_town_walls(world, town_id, true);
        return;
    }

    // Priority 6: Strict Tech-Gated & Stone-Checked Civic & Craft Buildings
    // (Prioritize Market, Smithy, Library, Windmill early once techs unlock!)
    let tier1_queue = [
        (BuildingKind::Market, Some(TechId::Mathematics), 14usize), // STRICT Mathematics gate!
        (BuildingKind::Smithy, Some(TechId::Metallurgy), 12),
        (BuildingKind::Library, Some(TechId::Writing), 12),
        (BuildingKind::Well, None, 8),
        (BuildingKind::Temple, None, 12),
        (BuildingKind::Weaver, None, 14),
        (BuildingKind::Tavern, None, 14),
        (BuildingKind::Apothecary, Some(TechId::Herbalism), 12),
        (BuildingKind::Guardhouse, Some(TechId::Palisades), 14),
        (BuildingKind::Graveyard, None, 14),
        (BuildingKind::Kiln, Some(TechId::Pottery), 14),
    ];
    for (kind, req, min_pop) in tier1_queue {
        let max_ws = match world.rules.map_size {
            WorldSize::Small | WorldSize::Standard | WorldSize::Grand => 2,
            WorldSize::Vast => 3,
            WorldSize::Colossal | WorldSize::Titanic => 4,
        };
        let target_cnt = if kind.is_unique_per_town() {
            1
        } else if matches!(kind, BuildingKind::Apothecary | BuildingKind::Guardhouse) {
            (1 + pop / 40).min(max_ws.min(3))
        } else {
            (1 + pop / 28).min(max_ws)
        };
        if pop >= min_pop
            && count_kind(kind) < target_cnt
            && req.is_none_or(|t| known_techs.contains(&t))
            && can_afford_stone(kind, 1)
            && queue_scaffold(world, town_id, kind, 1, None).is_ok() {
                return;
            }
    }

    // Priority 7: In-place Civic Heart upgrades (Hall->Keep->Citadel, Shrine->Chapel->Cathedral) & Bridges
    for civic_kind in [BuildingKind::TownHall, BuildingKind::Temple] {
        if let Some(cbid) = buildings.iter().copied().find(|bid| {
            world
                .buildings
                .get(bid.index())
                .is_some_and(|b| b.kind == civic_kind && b.tier < 4)
        }) {
            let next_t = world.buildings[cbid.index()].tier + 1;
            if can_afford_stone(civic_kind, next_t)
                && queue_scaffold(world, town_id, civic_kind, next_t, Some(cbid)).is_ok()
            {
                return;
            }
        }
    }
    if world.town(town_id).is_some_and(|t| t.bridges.is_empty())
        && known_techs.contains(&TechId::Carpentry)
        && world.rng.chance_pct(25)
    {
        let stone_b = known_techs.contains(&TechId::Masonry) && stone >= 24;
        let _ = build_bridge_near_town(world, town_id, stone_b);
    }
}

fn evolve_local_roads_and_engineering(world: &mut SimWorld, town_id: TownId) {
    // Run twice a year (Spring & Autumn) for crisp perf over 500-year sims!
    if !matches!(world.clock.season, Season::Spring | Season::Autumn) {
        return;
    }
    let Some((center, era, has_masonry, has_eng, has_canals, has_levees)) = world.town(town_id).map(|t| {
        (
            t.center,
            t.era,
            t.known_techs.contains(&TechId::Masonry),
            t.known_techs.contains(&TechId::Engineering),
            t.canals_count,
            t.levees_count,
        )
    }) else {
        return;
    };

    let mut paved_any = false;
    let mut upgraded_count = 0u32;
    for dy in -4i32..=4 {
        for dx in -4i32..=4 {
            let nx = center.0 as i32 + dx;
            let ny = center.1 as i32 + dy;
            if !world.in_bounds(nx, ny) {
                continue;
            }
            let (ux, uy) = (nx as u16, ny as u16);
            if !crate::topology::is_passable_on_foot(world, ux, uy) {
                continue;
            }
            let tidx = world.tile_idx(ux, uy);
            let is_farm = world.tiles[tidx].building.is_some_and(|bid| {
                world
                    .buildings
                    .get(bid.index())
                    .is_some_and(|b| b.kind == BuildingKind::FarmPlot)
            });
            if is_farm {
                continue;
            }
            // Only baseline traffic on town center (0,0) and 4 cardinal 1-tile street spokes (NO 5x5 slab!)
            if (dx == 0 && dy.abs() <= 4) || (dy == 0 && dx.abs() <= 4) {
                world.tiles[tidx].road_traffic = world.tiles[tidx].road_traffic.saturating_add(3);
                if tidx < world.road_wear.len() {
                    world.road_wear[tidx] = world.road_wear[tidx].saturating_add(6);
                }
            }
            let tile = &mut world.tiles[tidx];
            if tile.road == RoadTier::None && tile.road_traffic >= 8 {
                tile.road = RoadTier::Dirt;
            } else if tile.road == RoadTier::Dirt && era >= Era::Era2 && has_masonry && tile.road_traffic >= 20 {
                tile.road = RoadTier::Cobble;
                upgraded_count += 1;
            } else if tile.road == RoadTier::Cobble && has_eng && tile.road_traffic >= 42 {
                tile.road = RoadTier::PavedHighway;
                paved_any = true;
                upgraded_count += 1;
            }
        }
    }
    if upgraded_count > 0 {
        world.counters.cobblestone_roads_upgraded =
            world.counters.cobblestone_roads_upgraded.saturating_add(upgraded_count);
    }

    // Engineering unlocks Canals & River Levees
    if has_eng && (has_canals < 2 || has_levees < 2) && world.rng.chance_pct(22) {
        let mut built_canal = false;
        let mut built_levee = false;
        for dy in -3i32..=3 {
            for dx in -3i32..=3 {
                let nx = center.0 as i32 + dx;
                let ny = center.1 as i32 + dy;
                if !world.in_bounds(nx, ny) {
                    continue;
                }
                let tile = world.tile_mut(nx as u16, ny as u16);
                if !built_canal && has_canals < 2 && matches!(tile.terrain, TerrainKind::Plains | TerrainKind::FertileFloodplain) && !tile.has_canal {
                    tile.has_canal = true;
                    tile.fertility = tile.fertility.saturating_add(8).min(100);
                    built_canal = true;
                } else if !built_levee && has_levees < 2 && matches!(tile.terrain, TerrainKind::FertileFloodplain | TerrainKind::Marsh) && !tile.has_levee {
                    tile.has_levee = true;
                    built_levee = true;
                }
            }
        }
        if let Some(t) = world.town_mut(town_id) {
            if built_canal {
                t.canals_count = t.canals_count.saturating_add(1);
            }
            if built_levee {
                t.levees_count = t.levees_count.saturating_add(1);
            }
        }
    }

    if paved_any {
        if let Some(t) = world.town_mut(town_id) {
            t.paved_roads = true;
        }
    }
}

// ============================================================================
// Annual Ecological Pressure & Urban Decay -> Persistent HistoricalRuin
// ============================================================================

pub fn step_year_ecology_and_ruins(world: &mut SimWorld) {
    // Rotate annual bridge tolls
    for b in &mut world.bridges {
        b.tolls_last_year = b.tolls_this_year;
        b.tolls_this_year = 0;
    }

    // 1. Ecological timber & soil pressure around living towns
    let town_ids: Vec<TownId> = world.towns.iter().map(|t| t.id).collect();
    for tid in town_ids {
        let Some((alive, center, pop, has_rot, canals)) = world.town(tid).map(|t| {
            (
                t.alive,
                t.center,
                t.residents.len(),
                t.known_techs.contains(&TechId::CropRotation),
                t.canals_count,
            )
        }) else {
            continue;
        };
        if !alive {
            continue;
        }

        // Check Urban Decay -> HistoricalRuin:
        // At any year if living pop == 0, OR post-Y25 when devastated towns drop to <= 3 survivors!
        let living_res_ids: Vec<PersonId> = world
            .town(tid)
            .map(|t| {
                t.residents
                    .iter()
                    .copied()
                    .filter(|&pid| world.person(pid).is_some_and(|p| p.alive))
                    .collect()
            })
            .unwrap_or_default();
        let living_res = living_res_ids.len();
        let devastated_post_y25 = world.clock.year >= 25
            && world.town(tid).is_some_and(|t| {
                let total_food = t.granary_food
                    + t.stockpiles[GoodKind::Grain as usize]
                    + t.stockpiles[GoodKind::Bread as usize]
                    + t.stockpiles[GoodKind::Fish as usize];
                (living_res <= 3
                    && (t.war_scar_seasons > 0
                        || t.plague_severity > 0
                        || t.consecutive_starve_seasons >= 3
                        || t.in_revolt
                        || t.under_siege.is_some()))
                    || (living_res <= 5 && t.consecutive_starve_seasons >= 4 && total_food == 0)
            });
        if living_res == 0 || devastated_post_y25 {
            if !living_res_ids.is_empty() {
                evacuate_last_survivors(world, tid, &living_res_ids);
            }
            let cause = honest_ruin_fall_cause(world, tid);
            decay_town_into_ruin(world, tid, &cause);
            continue;
        }

        // Timber logging thinning, edge Forest/Taiga clearing to Plains, `TileEcology` scars (clamped <= 100), & soil fatigue
        let heavy_pop = pop >= 35;
        let has_coppicing = world
            .town(tid)
            .is_some_and(|t| t.known_techs.contains(&TechId::CharcoalCoppicing));
        let has_eco = world.tile_ecology.len() == world.tiles.len();
        for dy in -4i32..=4 {
            for dx in -4i32..=4 {
                let nx = center.0 as i32 + dx;
                let ny = center.1 as i32 + dy;
                if !world.in_bounds(nx, ny) {
                    continue;
                }
                let tidx = world.tile_idx(nx as u16, ny as u16);
                let tile = &mut world.tiles[tidx];
                if heavy_pop && tile.forest_density > 0 {
                    let cut = if has_coppicing { 1 } else { 2 };
                    tile.forest_density = tile.forest_density.saturating_sub(cut);
                    if has_eco {
                        let scar_add = if has_coppicing { 1 } else { 2 };
                        world.tile_ecology[tidx].forest_scar =
                            world.tile_ecology[tidx].forest_scar.saturating_add(scar_add).min(100);
                    }
                    if matches!(tile.terrain, TerrainKind::Forest | TerrainKind::Taiga)
                        && tile.forest_density < 15
                        && tile.building.is_none()
                        && tile.site.is_none()
                    {
                        tile.terrain = TerrainKind::Plains;
                    }
                } else if !heavy_pop
                    && matches!(
                        tile.terrain,
                        TerrainKind::Forest | TerrainKind::DenseDeepwoods | TerrainKind::Taiga
                    )
                    && tile.forest_density < 95
                {
                    tile.forest_density = tile.forest_density.saturating_add(1);
                    if has_eco {
                        world.tile_ecology[tidx].forest_scar =
                            world.tile_ecology[tidx].forest_scar.saturating_sub(1);
                    }
                }

                if heavy_pop && !has_rot && canals == 0 && tile.fertility > 32 {
                    tile.fertility = tile.fertility.saturating_sub(1);
                    if has_eco {
                        world.tile_ecology[tidx].soil_scar =
                            world.tile_ecology[tidx].soil_scar.saturating_add(2).min(100);
                    }
                } else if (has_rot || canals > 0)
                    && matches!(tile.terrain, TerrainKind::Plains | TerrainKind::FertileFloodplain)
                    && tile.fertility < 88
                {
                    tile.fertility = tile.fertility.saturating_add(1);
                    if has_eco {
                        world.tile_ecology[tidx].soil_scar =
                            world.tile_ecology[tidx].soil_scar.saturating_sub(2);
                    }
                }
            }
        }
        // Recompute `wild_food_base` after annual ecological thinning/regrowth/scarring!
        let new_wild_base = crate::demography::compute_town_wild_food_base(world, center);
        if let Some(t) = world.town_mut(tid) {
            t.wild_food_base = new_wild_base;
        }
    }

    // Annual natural ash_cover wash-off (from VolcanicWinter)
    for ec in &mut world.tile_ecology {
        if ec.ash_cover > 0 {
            ec.ash_cover = ec.ash_cover.saturating_sub(12);
        }
    }

    // 1b. Annual map-wide road pass: upgrade traveled inter-city `road_wear` corridors
    // (`Dirt -> Cobble -> PavedHighway`) and decay dead routes back to wilderness/ruins!
    step_year_map_wide_roads(world);

    // 2. Track abandoned overgrown cottages in living towns (checking adults AND children!) & decay after 40 yrs
    let living_dwellings: Vec<(BuildingId, TownId, Option<PropertyId>)> = world
        .towns
        .iter()
        .filter(|t| t.alive)
        .flat_map(|t| {
            t.buildings.iter().copied().filter_map(|bid| {
                world.buildings.get(bid.index()).and_then(|b| {
                    if b.kind == BuildingKind::Dwelling && b.condition > 0 {
                        Some((bid, t.id, b.property_id))
                    } else {
                        None
                    }
                })
            })
        })
        .collect();
    for (bid, tid, prop_opt) in living_dwellings {
        let occupied = prop_opt.is_some_and(|prid| {
            world.town(tid).is_some_and(|t| {
                t.residents.iter().any(|&pid| {
                    world
                        .person(pid)
                        .is_some_and(|p| p.alive && p.home_property == Some(prid))
                })
            })
        });
        if occupied {
            world.buildings[bid.index()].abandoned_years = 0;
        } else {
            let next_ab = world.buildings[bid.index()]
                .abandoned_years
                .saturating_add(1);
            world.buildings[bid.index()].abandoned_years = next_ab;
            if next_ab >= 40 {
                let (bx, by) = world.buildings[bid.index()].tile;
                if world.in_bounds(bx as i32, by as i32)
                    && world.tile(bx, by).building == Some(bid)
                {
                    world.tile_mut(bx, by).building = None;
                }
                world.buildings[bid.index()].condition = 0;
                if let Some(prid) = prop_opt {
                    let owner_opt = world.properties.get(prid.index()).and_then(|pr| pr.owner_id);
                    if let Some(oid) = owner_opt {
                        if let Some(op) = world.person_mut(oid) {
                            op.owned_properties.retain(|&id| id != prid);
                            if op.home_property == Some(prid) {
                                op.home_property = None;
                            }
                        }
                    }
                    if let Some(pr) = world.properties.get_mut(prid.index()) {
                        pr.owner_id = None;
                        pr.tenants.clear();
                        pr.apprentices.clear();
                    }
                }
                if let Some(t) = world.town_mut(tid) {
                    t.buildings.retain(|&id| id != bid);
                    if let Some(prid) = prop_opt {
                        t.properties.retain(|&id| id != prid);
                    }
                    t.buildings_rev = t.buildings_rev.wrapping_add(1);
                }
            }
        }
    }

    // 3. Recompute contiguous BFS territory grid every 5 years (plus immediately on ruin/founding/walls)
    if world.clock.year.is_multiple_of(5) {
        crate::topology::recompute_territory_owner(world);
    }
}

/// Converts a depopulated town into a persistent `HistoricalRuin` preserving buried gold,
/// cut stonework, lost tech fragments, and unowned heirlooms for future delves/resettlement.
pub fn decay_town_into_ruin(world: &mut SimWorld, town_id: TownId, cause: &str) {
    let Some((
        name,
        center,
        founded,
        treasury,
        stone,
        techs,
        barony,
        old_buildings,
        old_walls,
        old_props,
        old_residents,
    )) = world.town(town_id).map(|t| {
        (
            t.name.clone(),
            t.center,
            t.founded_year,
            t.treasury,
            t.stockpiles[GoodKind::Stone as usize],
            t.known_techs.clone(),
            t.barony_title,
            t.buildings.clone(),
            t.wall_tiles.clone(),
            t.properties.clone(),
            t.residents.clone(),
        )
    }) else {
        return;
    };

    // Clear all dead building footprints & wall ownership so future settlers can resettle cleanly
    for bid in old_buildings {
        if let Some(b) = world.buildings.get_mut(bid.index()) {
            let (bx, by) = b.tile;
            b.condition = 0;
            if world.in_bounds(bx as i32, by as i32)
                && world.tile(bx, by).building == Some(bid)
            {
                world.tile_mut(bx, by).building = None;
            }
        }
    }
    if world.in_bounds(center.0 as i32, center.1 as i32) {
        world.tile_mut(center.0, center.1).building = None;
    }
    for (wx, wy) in old_walls {
        if world.in_bounds(wx as i32, wy as i32) {
            let tile = world.tile_mut(wx, wy);
            if tile.wall_owner_town == Some(town_id) {
                tile.wall = WallKind::None;
                tile.wall_owner_town = None;
            }
        }
    }
    for prid in old_props {
        let owner_opt = world.properties.get(prid.index()).and_then(|pr| pr.owner_id);
        if let Some(oid) = owner_opt {
            if let Some(op) = world.person_mut(oid) {
                op.owned_properties.retain(|&id| id != prid);
                if op.home_property == Some(prid) {
                    op.home_property = None;
                }
            }
        }
        if let Some(pr) = world.properties.get_mut(prid.index()) {
            pr.owner_id = None;
            pr.tenants.clear();
            pr.apprentices.clear();
        }
    }

    let year = world.clock.year;
    if let Some(t) = world.town_mut(town_id) {
        t.alive = false;
        t.treasury = 0;
        t.under_siege = None;
        t.blockaded_by = None;
        t.residents.clear();
        t.buildings.clear();
        t.wall_tiles.clear();
        t.scaffolds.clear();
        t.properties.clear();
        t.wall_tier = 0;
        t.buildings_rev = t.buildings_rev.wrapping_add(1);
    }
    if let Some(ti) = world.title_mut(barony) {
        ti.dissolved_year = Some(year);
        ti.holder = None;
        ti.fall_cause = Some(cause.to_string());
    }

    let lost_techs: Vec<TechId> = techs.into_iter().rev().take(4).collect();
    let rid = RuinId(world.ruins.len() as u32);
    let old_res_set: std::collections::BTreeSet<PersonId> = old_residents.into_iter().collect();
    let mut buried_artifacts = Vec::new();
    let dead_town_owners: std::collections::BTreeSet<PersonId> = world
        .people
        .iter()
        .filter(|p| !p.alive && p.home_town == town_id)
        .map(|p| p.id)
        .collect();
    for art in &mut world.artifacts {
        if art.buried_in_ruin.is_some() {
            continue;
        }
        let belongs_to_fallen = art
            .owner_id
            .is_some_and(|oid| old_res_set.contains(&oid) || dead_town_owners.contains(&oid));
        if belongs_to_fallen {
            art.owner_id = None;
            art.buried_in_ruin = Some(rid);
            buried_artifacts.push(art.id);
        }
    }
    world.ruins.push(HistoricalRuin {
        id: rid,
        old_town_name: name.clone(),
        tile: center,
        founded_year: founded,
        fell_year: year,
        fall_cause: cause.to_string(),
        buried_gold: treasury,
        buried_stone: (stone as u16).saturating_add(15),
        lost_techs,
        buried_artifacts,
        delved_count: 0,
        resettled: false,
    });
    if world.in_bounds(center.0 as i32, center.1 as i32) {
        world.tile_mut(center.0, center.1).ruin = Some(rid);
    }
    crate::arcs::reconcile_on_death_or_ruin(world);

    crate::chronicle::log_chronicle(
        world,
        ChronicleCategory::Economy,
        true,
        format!("{} fell into ruin", name),
        format!(
            "Founded in Year {}, {} decayed into overgrown ruins after {}; its stonework and lore remain for bold delvers.",
            founded, name, cause
        ),
        Some(town_id),
        Some(center),
        Vec::new(),
        None,
    );
}

// ============================================================================
// Geometry & Cost Helpers
// ============================================================================

fn material_cost(kind: BuildingKind, tier: u8) -> (u16, u16) {
    let t = tier.max(1) as u16;
    match kind {
        // Early Tier-1 timber-frame buildings require 0 stone (kills stone scaffold deadlock!)
        BuildingKind::Dwelling => (10 * t, if tier >= 3 { 12 * t } else { 0 }),
        BuildingKind::FarmPlot | BuildingKind::Pasture => (8, 0),
        BuildingKind::Dock => (16 * t, if tier >= 2 { 18 * t } else { 0 }),
        BuildingKind::Granary => (14 * t, if tier >= 2 { 10 * t } else { 0 }),
        BuildingKind::Well
        | BuildingKind::Tavern
        | BuildingKind::Weaver
        | BuildingKind::Graveyard
        | BuildingKind::Apothecary
        | BuildingKind::Guardhouse => (12 * t, if tier >= 2 { 10 * t } else { 0 }),
        BuildingKind::TownHall | BuildingKind::Temple => (14 * t, if tier >= 2 { 14 * t } else { 0 }),
        // Stone-masonry & industrial workshops require real quarried/fieldstone
        BuildingKind::Kiln | BuildingKind::Smithy | BuildingKind::Windmill => (14 * t, 6 * t),
        BuildingKind::Market | BuildingKind::Library => (14 * t, 8 * t),
        BuildingKind::Campfire => (4, 0),
    }
}

/// Concentric organic sprawl placement (no rigid brick/square stamps!):
/// - Inner homes & civic workshops sit in breathing lanes around the cobble square (`r = 2..=7`),
///   strongly preferring tiles with open grass/dirt neighbors and natural deterministic jitter.
/// - Outer farms & pastures form irregular fertile pockets (`r = 4..=12`) hugging rivers/meadows.
fn find_build_tile_for_kind(
    world: &SimWorld,
    town_id: TownId,
    kind: BuildingKind,
) -> Option<(u16, u16)> {
    let town = world.town(town_id)?;
    let center = town.center;
    let land_id = town.landmass_id;
    let pop = town.residents.len();
    let is_rural = matches!(kind, BuildingKind::FarmPlot | BuildingKind::Pasture);
    let wall_radius: i32 = if town.wall_tiles.is_empty() {
        0
    } else {
        town.wall_tiles
            .iter()
            .map(|&(wx, wy)| wx.abs_diff(center.0).max(wy.abs_diff(center.1)) as i32)
            .max()
            .unwrap_or(0)
    };
    let (urban_cap, rural_cap) = match world.rules.map_size {
        WorldSize::Small | WorldSize::Standard | WorldSize::Grand => (12i32, 18i32),
        WorldSize::Vast => (15, 22),
        WorldSize::Colossal | WorldSize::Titanic => (18, 28),
    };
    let (r_min, r_max) = if is_rural {
        (
            if wall_radius > 0 { wall_radius + 1 } else { 3 },
            (8 + (pop / 6) as i32).clamp(8, rural_cap),
        )
    } else {
        (2i32, (5 + (pop / 10) as i32).clamp(5, urban_cap))
    };

    // O(active): pre-collect ONLY this town's active scaffold tiles
    let active_sc_tiles: Vec<(u16, u16)> = town
        .scaffolds
        .iter()
        .filter_map(|sid| {
            world.scaffolds.get(sid.index()).and_then(|s| {
                if s.progress < 100 && !s.is_wall {
                    Some(s.tile)
                } else {
                    None
                }
            })
        })
        .collect();

    let count_open_cardinal = |ux: u16, uy: u16| -> i32 {
        let mut open = 0i32;
        for (ox, oy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
            let ax = ux as i32 + ox;
            let ay = uy as i32 + oy;
            if world.in_bounds(ax, ay) {
                let at = world.tile(ax as u16, ay as u16);
                if at.building.is_none() && crate::topology::is_passable_on_foot(world, ax as u16, ay as u16) {
                    open += 1;
                }
            }
        }
        open
    };

    let mut best: Option<(i32, (u16, u16))> = None;
    let seed_salt = (town_id.0.wrapping_mul(131)) ^ (world.buildings.len() as u32 * 37) ^ (kind as u32 * 97);

    for r in r_min..=r_max {
        for dy in -r..=r {
            for dx in -r..=r {
                let cheb = dx.abs().max(dy.abs());
                if cheb != r {
                    continue;
                }
                let nx = center.0 as i32 + dx;
                let ny = center.1 as i32 + dy;
                if !world.in_bounds(nx, ny) {
                    continue;
                }
                let (ux, uy) = (nx as u16, ny as u16);
                let tile = world.tile(ux, uy);
                if !crate::topology::is_passable_on_foot(world, ux, uy)
                    || (land_id != 0 && crate::topology::landmass_at(world, ux, uy) != land_id)
                    || tile.building.is_some()
                    || tile.site.is_some()
                    || world.landmarks.iter().any(|lm| lm.tile == (ux, uy))
                    || tile.wall != WallKind::None
                    || active_sc_tiles.contains(&(ux, uy))
                {
                    continue;
                }
                let jitter = (crate::people::vis_hash_u32(
                    seed_salt
                        ^ (ux as u32).wrapping_mul(73856093)
                        ^ (uy as u32).wrapping_mul(19349663),
                ) % 14) as i32;
                let score = if is_rural {
                    let near_river = has_adjacent_water_for_farm(world, ux, uy);
                    let mut adj_farms = 0i32;
                    for (ox, oy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                        let ax = ux as i32 + ox;
                        let ay = uy as i32 + oy;
                        if world.in_bounds(ax, ay) {
                            if let Some(bid) = world.tile(ax as u16, ay as u16).building {
                                if world
                                    .buildings
                                    .get(bid.index())
                                    .is_some_and(|b| matches!(b.kind, BuildingKind::FarmPlot | BuildingKind::Pasture))
                                {
                                    adj_farms += 1;
                                }
                            }
                        }
                    }
                    let dist_pen = ((dx * dx + dy * dy) as f32).sqrt() as i32 * 2;
                    tile.fertility as i32
                        + if near_river { 22 } else { 0 }
                        + (adj_farms * 8).min(20)
                        - dist_pen
                        + jitter
                } else {
                    // Strongly reward open green space & road-adjacent (NOT on road!) organic sprawl
                    let open = count_open_cardinal(ux, uy);
                    let lane_bonus = match open {
                        4 => 28,
                        3 => 22,
                        2 => 8,
                        1 => -18,
                        _ => -40,
                    };
                    let radial_dist = ((dx * dx + dy * dy) as f32).sqrt() as i32 * 2;
                    let on_road_pen = if tile.road != RoadTier::None { -14 } else { 0 };
                    // Ribbon building sprawl: strongly reward road-adjacent & river-ribbon plots (NOT on the road!)
                    let adj_road = [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().any(|&(ox, oy)| {
                        let ax = ux as i32 + ox;
                        let ay = uy as i32 + oy;
                        world.in_bounds(ax, ay) && world.tile(ax as u16, ay as u16).road != RoadTier::None
                    });
                    let adj_river = [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().any(|&(ox, oy)| {
                        let ax = ux as i32 + ox;
                        let ay = uy as i32 + oy;
                        world.in_bounds(ax, ay) && world.tile(ax as u16, ay as u16).terrain == TerrainKind::River
                    });
                    let road_adj_bonus = if tile.road == RoadTier::None && adj_road {
                        22
                    } else if tile.road == RoadTier::None && adj_river {
                        12
                    } else {
                        0
                    };
                    40 + lane_bonus + road_adj_bonus + on_road_pen - radial_dist + jitter
                };
                if best.is_none_or(|(bs, _)| score > bs) {
                    best = Some((score, (ux, uy)));
                }
            }
        }
    }
    if let Some((_, pos)) = best {
        return Some(pos);
    }
    if !is_rural {
        for r in [1i32, 8, 9, 10] {
            for dy in -r..=r {
                for dx in -r..=r {
                    if dx.abs() != r && dy.abs() != r {
                        continue;
                    }
                    let nx = center.0 as i32 + dx;
                    let ny = center.1 as i32 + dy;
                    if !world.in_bounds(nx, ny) {
                        continue;
                    }
                    let (ux, uy) = (nx as u16, ny as u16);
                    let tile = world.tile(ux, uy);
                    if crate::topology::is_passable_on_foot(world, ux, uy)
                        && (land_id == 0 || crate::topology::landmass_at(world, ux, uy) == land_id)
                        && tile.building.is_none()
                        && tile.site.is_none()
                        && tile.wall == WallKind::None
                        && !active_sc_tiles.contains(&(ux, uy))
                    {
                        return Some((ux, uy));
                    }
                }
            }
        }
    }
    None
}

fn has_adjacent_water_for_farm(world: &SimWorld, x: u16, y: u16) -> bool {
    for dy in -2..=2i32 {
        for dx in -2..=2i32 {
            let nx = x as i32 + dx;
            let ny = y as i32 + dy;
            if world.in_bounds(nx, ny) {
                let t = world.tile(nx as u16, ny as u16).terrain;
                if matches!(t, TerrainKind::River | TerrainKind::Lake) {
                    return true;
                }
            }
        }
    }
    false
}

fn find_dock_land_tile(world: &SimWorld, town_id: TownId) -> Option<(u16, u16)> {
    let town = world.town(town_id)?;
    let (px, py) = town.port_tile?;
    let land_id = town.landmass_id;
    for (dx, dy) in [(0, -1), (1, 0), (0, 1), (-1, 0)] {
        let nx = px as i32 + dx;
        let ny = py as i32 + dy;
        if world.in_bounds(nx, ny) {
            let (ux, uy) = (nx as u16, ny as u16);
            let tile = world.tile(ux, uy);
            if crate::topology::is_passable_on_foot(world, ux, uy)
                && (land_id == 0 || crate::topology::landmass_at(world, ux, uy) == land_id)
                && tile.building.is_none()
            {
                return Some((ux, uy));
            }
        }
    }
    None
}

fn find_bridge_span(world: &SimWorld, center: (u16, u16), radius: i32) -> Option<Vec<(u16, u16)>> {
    // Look for a 1-4 tile straight cardinal river/water crossing anchored by walkable land on both ends.
    for dy in -radius..=radius {
        for dx in -radius..=radius {
            let sx = center.0 as i32 + dx;
            let sy = center.1 as i32 + dy;
            if !world.in_bounds(sx, sy)
                || !crate::topology::is_passable_on_foot(world, sx as u16, sy as u16)
            {
                continue;
            }
            for (dir_x, dir_y) in [(1, 0), (0, 1)] {
                let mut water_tiles = Vec::new();
                for step in 1..=5 {
                    let tx = sx + dir_x * step;
                    let ty = sy + dir_y * step;
                    if !world.in_bounds(tx, ty) {
                        water_tiles.clear();
                        break;
                    }
                    let (ux, uy) = (tx as u16, ty as u16);
                    let t = world.tile(ux, uy);
                    if t.bridge != BridgeMaterial::None {
                        water_tiles.clear();
                        break;
                    }
                    if matches!(t.terrain, TerrainKind::River | TerrainKind::ShallowWater) {
                        if water_tiles.len() < 4 {
                            water_tiles.push((ux, uy));
                        } else {
                            water_tiles.clear();
                            break;
                        }
                    } else if crate::topology::is_passable_on_foot(world, ux, uy) {
                        if !water_tiles.is_empty() {
                            return Some(water_tiles);
                        }
                        break;
                    } else {
                        water_tiles.clear();
                        break;
                    }
                }
            }
        }
    }
    None
}

/// Determines the honest, concrete historical cause of a town's fall into ruin
/// (never generic boilerplate when Volcanic Winter, Red Death, a named sacking realm, or famine caused it).
fn honest_ruin_fall_cause(world: &SimWorld, town_id: TownId) -> String {
    let Some(t) = world.town(town_id) else {
        return "Gradual abandonment".to_string();
    };
    let total_food = t.granary_food
        + t.stockpiles[GoodKind::Grain as usize]
        + t.stockpiles[GoodKind::Bread as usize]
        + t.stockpiles[GoodKind::Fish as usize];
    if world.director.has_volcanic_winter() && (total_food == 0 || t.consecutive_starve_seasons > 0)
    {
        return "Volcanic Winter famine".to_string();
    }
    if let Some(pid) = t.plague_id {
        if let Some(w) = world.plagues.get(pid.index()) {
            if w.name.contains("Red Death") {
                return "Red Death pestilence".to_string();
            }
            return format!("{} pestilence", w.name);
        }
    }
    if t.plague_severity > 0 {
        return "Pestilence and depopulation".to_string();
    }
    if let Some(wid) = t.under_siege {
        let my_top = crate::titles::top_liege(world, t.barony_title);
        if let Some(war) = world.active_wars.iter().find(|w| w.id == wid) {
            let enemy_title = if war.attackers.contains(&my_top) {
                war.defenders.first().copied()
            } else {
                war.attackers.first().copied()
            };
            if let Some(et) = enemy_title.and_then(|id| world.title(id)) {
                return format!("Sacked by {}", et.name);
            }
        }
        return "Sacked during siege".to_string();
    }
    if t.war_scar_seasons > 0 {
        if let Some(lb) = &t.last_battle {
            if !lb.attacker_name.is_empty() {
                return format!("Sacked by {}", lb.attacker_name);
            }
        }
        return "War devastation".to_string();
    }
    if t.consecutive_starve_seasons >= 2 || total_food == 0 {
        return "Prolonged famine".to_string();
    }
    "Gradual abandonment".to_string()
}

/// Evacuates the final `1..=3` living survivors of a collapsing town to the nearest known
/// living town on the same landmass (preserving all personal wealth 100% conserved!).
fn evacuate_last_survivors(world: &mut SimWorld, from_town: TownId, survivors: &[PersonId]) {
    let Some((from_center, from_lm, known)) = world
        .town(from_town)
        .map(|t| (t.center, t.landmass_id, t.known_towns.clone()))
    else {
        return;
    };
    let dest = known
        .into_iter()
        .filter(|&other| {
            other != from_town
                && world.town(other).is_some_and(|ot| {
                    ot.alive && (from_lm == 0 || ot.landmass_id == from_lm)
                })
        })
        .min_by_key(|&other| {
            world.town(other).map_or(u32::MAX, |ot| {
                ot.center.0.abs_diff(from_center.0) as u32
                    + ot.center.1.abs_diff(from_center.1) as u32
            })
        })
        .or_else(|| {
            world
                .towns
                .iter()
                .filter(|ot| {
                    ot.id != from_town
                        && ot.alive
                        && (from_lm == 0 || ot.landmass_id == from_lm)
                })
                .min_by_key(|ot| {
                    ot.center.0.abs_diff(from_center.0) as u32
                        + ot.center.1.abs_diff(from_center.1) as u32
                })
                .map(|ot| ot.id)
        });
    let Some(dest_id) = dest else {
        return;
    };
    let dest_center = world.town(dest_id).map(|t| t.center).unwrap_or(from_center);
    for &pid in survivors {
        if let Some(t) = world.town_mut(from_town) {
            t.residents.retain(|&id| id != pid);
        }
        if let Some(p) = world.person_mut(pid) {
            p.home_town = dest_id;
            p.home_property = None;
            p.workplace = None;
            p.prev_tile = p.tile;
            p.tile = dest_center;
            p.walk_target = None;
            p.walk_path.clear();
            if matches!(p.activity, ActivityMode::InTown { .. }) {
                p.activity = ActivityMode::InTown {
                    task: TownTask::Idle,
                };
            }
        }
        if let Some(dt) = world.town_mut(dest_id) {
            if !dt.residents.contains(&pid) {
                dt.residents.push(pid);
            }
        }
    }
}

/// Annual map-wide road pass: upgrades traveled inter-city `road_wear` corridors
/// (`None -> Dirt -> Cobble -> PavedHighway`) and decays abandoned dead routes back to ruins/wilderness.
fn step_year_map_wide_roads(world: &mut SimWorld) {
    if world.road_wear.len() != world.tiles.len() {
        return;
    }
    let highest_era = world.highest_era();
    let living_centers: Vec<(u16, u16)> = world
        .towns
        .iter()
        .filter(|t| t.alive)
        .map(|t| t.center)
        .collect();
    let width = world.width as usize;
    let year = world.clock.year;
    let mut upgraded = 0u32;

    for i in 0..world.tiles.len() {
        let wear = world.road_wear[i];
        let tile_road = world.tiles[i].road;
        if wear == 0 && tile_road == RoadTier::None {
            continue;
        }
        let tile = &mut world.tiles[i];
        if tile.terrain.is_water() || tile.terrain.is_mountain() || tile.building.is_some() {
            continue;
        }
        if wear >= 24 && tile.road == RoadTier::None {
            tile.road = RoadTier::Dirt;
        } else if wear >= 80 && highest_era >= Era::Era2 && tile.road == RoadTier::Dirt {
            tile.road = RoadTier::Cobble;
            upgraded += 1;
        } else if wear >= 150 && highest_era >= Era::Era3 && tile.road == RoadTier::Cobble {
            tile.road = RoadTier::PavedHighway;
            upgraded += 1;
        } else if wear == 0 && tile.road_traffic == 0 && tile.bridge == BridgeMaterial::None {
            let x = (i % width) as u16;
            let y = (i / width) as u16;
            let near_living_core = living_centers
                .iter()
                .any(|&(cx, cy)| cx.abs_diff(x).max(cy.abs_diff(y)) <= 5);
            if !near_living_core && (i as u32).wrapping_add(year).is_multiple_of(6) {
                tile.road = match tile.road {
                    RoadTier::PavedHighway => RoadTier::Cobble,
                    RoadTier::Cobble => RoadTier::Dirt,
                    RoadTier::Dirt | RoadTier::None => RoadTier::None,
                };
            }
        }
        // Gentle annual wear evaporation so only actively traveled corridors stay high-wear
        if wear > 0 {
            world.road_wear[i] = wear.saturating_sub(4);
        }
    }

    if upgraded > 0 {
        world.counters.cobblestone_roads_upgraded = world
            .counters
            .cobblestone_roads_upgraded
            .saturating_add(upgraded);
    }
}

/// Picks a solvent adult resident (`wealth >= price + 6`) able to purchase a newly built property
/// with conserved coin; returns `None` if nobody can afford it (starts as Town Commons).
fn pick_solvent_property_buyer(
    world: &SimWorld,
    town_id: TownId,
    kind: BuildingKind,
    price: u32,
) -> Option<PersonId> {
    let town = world.town(town_id)?;
    let mut best: Option<(usize, PersonId)> = None;
    for &pid in &town.residents {
        let Some(p) = world.person(pid) else {
            continue;
        };
        if !p.alive
            || p.age < 16
            || p.wealth < price.saturating_add(6)
            || matches!(p.role, SocialRole::Child | SocialRole::Outcast { .. })
            || matches!(p.activity, ActivityMode::WildernessExile { .. })
            || p.exiled_from.is_some()
        {
            continue;
        }
        let bonus = match (kind, p.role) {
            (BuildingKind::FarmPlot | BuildingKind::Pasture, SocialRole::Commoner { .. }) => 0,
            (
                BuildingKind::Smithy
                | BuildingKind::Weaver
                | BuildingKind::Windmill
                | BuildingKind::Tavern
                | BuildingKind::Kiln,
                SocialRole::Burgher { .. },
            ) => 0,
            (BuildingKind::Dwelling, _) if p.home_property.is_none() => 0,
            _ => 2,
        };
        let score = p.owned_properties.len() * 3 + bonus;
        if best.is_none_or(|(bs, _)| score < bs) {
            best = Some((score, pid));
        }
    }
    best.map(|(_, pid)| pid)
}
