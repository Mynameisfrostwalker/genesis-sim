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
                    let cap = ((pop * 3) / 5).max(4).min(38);
                    if cur_count >= cap {
                        return Err("Farm plot limit reached for town population.".to_string());
                    }
                }
                BuildingKind::Pasture => {
                    let cap = (1 + pop / 16).min(6);
                    if cur_count >= cap {
                        return Err("Pasture limit reached for town population.".to_string());
                    }
                }
                BuildingKind::Dwelling => {
                    let cap = (pop / 3 + 4).max(3);
                    if cur_count >= cap {
                        return Err("Sufficient dwellings exist for current population.".to_string());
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
            if h % 2 == 0 {
                CropKind::Rice
            } else {
                CropKind::Wheat
            }
        }
        TerrainKind::Plains => match h % 3 {
            0 => CropKind::Wheat,
            1 => CropKind::Barley,
            _ => CropKind::Flax,
        },
        TerrainKind::Steppe | TerrainKind::Hills => {
            if h % 2 == 0 {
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
    if wt.wall != WallKind::None {
        wt.wall = WallKind::None;
        wt.wall_owner_town = None;
    }
    if let Some(t) = world.town_mut(town_id) {
        t.buildings.push(bid);
        t.dock_tier = t.dock_tier.max(1);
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
    let sid = ScaffoldId(world.scaffolds.len() as u32);
    world.scaffolds.push(Scaffold {
        id: sid,
        town_id,
        kind: BuildingKind::Guardhouse,
        target_tier: if stone { 2 } else { 1 },
        target_building: None,
        tile: wall_sc_tile,
        timber_needed: if stone { 16 } else { 32 },
        timber_delivered: 0,
        stone_needed: if stone { 36 } else { 0 },
        stone_delivered: 0,
        progress: 0,
        is_wall: true,
        is_bridge: false,
    });
    if let Some(t) = world.town_mut(town_id) {
        t.scaffolds.push(sid);
    }
    Ok(sid)
}

/// Builds a 1-4 tile Timber (`Carpentry`) or Stone Arch (`Masonry`) bridge across a nearby river/narrow water.
pub fn build_bridge_near_town(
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
        let Some((alive, under_siege, guild_strike, has_tools, pop, has_nearby_builder)) =
            world.town(tid).map(|t| {
                let nearby = t.residents.iter().any(|&pid| {
                    world.person(pid).is_some_and(|p| {
                        p.alive
                            && matches!(
                                p.activity,
                                ActivityMode::InTown {
                                    task: TownTask::Hauling | TownTask::Working(_)
                                }
                            )
                            && p.tile.0.abs_diff(sc_tile.0).max(p.tile.1.abs_diff(sc_tile.1)) <= 2
                    })
                });
                (
                    t.alive,
                    t.under_siege.is_some(),
                    t.guild_strike_active,
                    t.stockpiles[GoodKind::Tools as usize] > 0,
                    t.residents.len(),
                    nearby,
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

        let sc = &mut world.scaffolds[i];
        sc.timber_delivered = (sc.timber_delivered + add_t).min(sc.timber_needed);
        sc.stone_delivered = (sc.stone_delivered + add_s).min(sc.stone_needed);

        let materials_ready =
            sc.timber_delivered >= sc.timber_needed && sc.stone_delivered >= sc.stone_needed;
        if materials_ready {
            // Physical builders within 2 tiles drive +28..36%/day; Y1 bootstrap (pop<=6) full rate; unattended trickle +5%/day
            let step = if has_nearby_builder || pop <= 8 {
                if has_tools { 36 } else { 28 }
            } else {
                5
            };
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
        let _ = build_bridge_near_town(world, sc.town_id, stone);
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

    // New building creation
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
        // Assign owner from town's adult residents cleanly (never adding exempt roles as tenants!)
        let owner = pick_property_owner(world, sc.town_id, sc.kind);
        let is_noble = owner.is_some_and(|oid| {
            world.person(oid).is_some_and(|p| {
                matches!(p.role, SocialRole::Ruler { .. } | SocialRole::LandedNoble { .. })
            })
        }) && sc.kind == BuildingKind::Dwelling
            && sc.target_tier >= 3;

        let pid = PropertyId(world.properties.len() as u32);
        world.properties.push(Property {
            id: pid,
            town_id: sc.town_id,
            building_id: bid,
            kind: sc.kind,
            owner_id: owner,
            tenants: Vec::new(),
            apprentices: Vec::new(),
            estimated_value: 25 * (sc.target_tier as u32),
            rent_per_season: 2 * (sc.target_tier as u32),
            is_noble_estate: is_noble && sc.kind == BuildingKind::FarmPlot,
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
        pick_crop_kind_for_tile(world, sc.town_id, sc.tile)
    } else {
        CropKind::Wheat
    };

    world.buildings.push(Building {
        id: bid,
        town_id: sc.town_id,
        kind: sc.kind,
        tier: sc.target_tier,
        tile: sc.tile,
        condition: 100,
        property_id: prop_id_opt,
        crop_kind,
        crop_growth: initial_crop,
        soil_health: 100,
        abandoned_years: 0,
        great_work: None,
    });
    if world.in_bounds(sc.tile.0 as i32, sc.tile.1 as i32) {
        world.tile_mut(sc.tile.0, sc.tile.1).building = Some(bid);
    }
    if let Some(t) = world.town_mut(sc.town_id) {
        t.buildings.push(bid);
        t.development = t.development.saturating_add(3);
        if sc.kind == BuildingKind::Dock {
            t.dock_tier = t.dock_tier.max(sc.target_tier);
            // Guarantee shoreline dock is never trapped behind a wall!
            if world.in_bounds(sc.tile.0 as i32, sc.tile.1 as i32) {
                let wtile = world.tile_mut(sc.tile.0, sc.tile.1);
                if wtile.wall != WallKind::None {
                    wtile.wall = WallKind::None;
                    wtile.wall_owner_town = None;
                }
            }
        }
    }
    if sc.kind == BuildingKind::Dwelling {
        sync_household_housing(world, sc.town_id);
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

    // Tight hugging wall perimeter around actual inner town buildings + 1 tile (min 4, max 11)!
    // Never places disconnected floating watchtowers in open ocean!
    let max_b_dist = inner_buildings
        .iter()
        .map(|&(bx, by)| bx.abs_diff(center.0).max(by.abs_diff(center.1)) as i32)
        .max()
        .unwrap_or(3);
    let radius: i32 = if stone && !already_expanded {
        (max_b_dist + 2).clamp(4, 11)
    } else {
        (max_b_dist + 1).clamp(4, 11)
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

    let is_interior = |wx: i32, wy: i32| -> bool {
        if !world.in_bounds(wx, wy) {
            return false;
        }
        let dx = (wx - center.0 as i32).abs();
        let dy = (wy - center.1 as i32).abs();
        if dx > radius || dy > radius {
            return false;
        }
        let ux = wx as u16;
        let uy = wy as u16;
        let terr = world.tile(ux, uy).terrain;
        if matches!(
            terr,
            TerrainKind::DeepOcean | TerrainKind::ShallowWater | TerrainKind::Mountain
        ) {
            return false;
        }
        if terr != TerrainKind::River && land_id != 0 {
            let l = crate::topology::landmass_at(world, ux, uy);
            if l != 0 && l != land_id {
                return false;
            }
        }
        true
    };

    let mut boundary_tiles: Vec<(u16, u16)> = Vec::new();
    for dy in -radius..=radius {
        for dx in -radius..=radius {
            let wx = center.0 as i32 + dx;
            let wy = center.1 as i32 + dy;
            if !is_interior(wx, wy) {
                continue;
            }
            let ux = wx as u16;
            let uy = wy as u16;
            if world.tile(ux, uy).building.is_some() {
                continue;
            }
            // Place wall ONLY on tiles bordering non-interior walkable land or rivers (clean contour hugging coastlines!)
            let borders_outer_land = [(0, -1), (1, 0), (0, 1), (-1, 0)].iter().any(|&(ox, oy)| {
                let nx = wx + ox;
                let ny = wy + oy;
                world.in_bounds(nx, ny)
                    && !is_interior(nx, ny)
                    && !matches!(
                        world.tile(nx as u16, ny as u16).terrain,
                        TerrainKind::DeepOcean | TerrainKind::ShallowWater
                    )
            });
            let is_square_edge_on_land = (dx.abs() == radius || dy.abs() == radius)
                && ![(0, -1), (1, 0), (0, 1), (-1, 0)].iter().all(|&(ox, oy)| {
                    let nx = wx + ox;
                    let ny = wy + oy;
                    !world.in_bounds(nx, ny)
                        || matches!(
                            world.tile(nx as u16, ny as u16).terrain,
                            TerrainKind::DeepOcean | TerrainKind::ShallowWater
                        )
                });
            if borders_outer_land || is_square_edge_on_land {
                boundary_tiles.push((ux, uy));
            }
        }
    }

    // Prune isolated peninsula/water-edge wall stubs (2 passes: must bridge >= 2 wall neighbors
    // OR directly protect an adjacent inner building!)
    let mut boundary_set: std::collections::BTreeSet<(u16, u16)> =
        boundary_tiles.iter().copied().collect();
    let inner_b_set: std::collections::BTreeSet<(u16, u16)> =
        inner_buildings.iter().copied().collect();
    for _ in 0..2 {
        let to_drop: Vec<(u16, u16)> = boundary_set
            .iter()
            .copied()
            .filter(|&(ux, uy)| {
                let adj_wall = [(0, -1), (1, 0), (0, 1), (-1, 0)]
                    .iter()
                    .filter(|&&(ox, oy)| {
                        let nx = ux as i32 + ox;
                        let ny = uy as i32 + oy;
                        nx >= 0 && ny >= 0 && boundary_set.contains(&(nx as u16, ny as u16))
                    })
                    .count();
                let adj_inner_b = [(0, -1), (1, 0), (0, 1), (-1, 0)]
                    .iter()
                    .any(|&(ox, oy)| {
                        let nx = ux as i32 + ox;
                        let ny = uy as i32 + oy;
                        nx >= 0 && ny >= 0 && inner_b_set.contains(&(nx as u16, ny as u16))
                    });
                adj_wall == 0 || (adj_wall == 1 && !adj_inner_b)
            })
            .collect();
        if to_drop.is_empty() {
            break;
        }
        for pos in to_drop {
            boundary_set.remove(&pos);
        }
    }
    boundary_tiles.retain(|pos| boundary_set.contains(pos));

    let mut new_walls = Vec::new();
    let mut gate_count = 0usize;
    for &(ux, uy) in &boundary_tiles {
        let terrain = world.tile(ux, uy).terrain;
        let dx = ux as i32 - center.0 as i32;
        let dy = uy as i32 - center.1 as i32;
        let adj_wall_cnt = [(0, -1), (1, 0), (0, 1), (-1, 0)]
            .iter()
            .filter(|&&(ox, oy)| {
                let nx = ux as i32 + ox;
                let ny = uy as i32 + oy;
                nx >= 0 && ny >= 0 && boundary_set.contains(&(nx as u16, ny as u16))
            })
            .count();
        if adj_wall_cnt == 0 {
            continue;
        }
        let has_road = world.tile(ux, uy).road != RoadTier::None;
        let near_dock =
            dock_tile.is_some_and(|dt| dt.0.abs_diff(ux) <= 1 && dt.1.abs_diff(uy) <= 1);
        let is_corner = dx.abs() == radius && dy.abs() == radius && adj_wall_cnt >= 2;
        let kind = if terrain == TerrainKind::River {
            WallKind::WaterGate
        } else if near_dock || dx == 0 || dy == 0 || has_road {
            gate_count += 1;
            WallKind::Gatehouse
        } else if is_corner {
            WallKind::Watchtower
        } else if stone {
            WallKind::StoneWall
        } else {
            WallKind::TimberPalisade
        };
        let tile = world.tile_mut(ux, uy);
        tile.wall = kind;
        tile.wall_owner_town = Some(town_id);
        new_walls.push((ux, uy));
    }

    // Guarantee at least 1 walkable Gatehouse so solid walls never trap villagers inside!
    if gate_count == 0 {
        if let Some(&(gx, gy)) = new_walls.iter().find(|&&(wx, wy)| {
            world.tile(wx, wy).terrain.is_walkable_land()
                && matches!(
                    world.tile(wx, wy).wall,
                    WallKind::TimberPalisade | WallKind::StoneWall
                )
        }) {
            world.tile_mut(gx, gy).wall = WallKind::Gatehouse;
        }
    }

    if let Some(t) = world.town_mut(town_id) {
        t.wall_tiles = new_walls;
        t.wall_tier = if stone { 2 } else { 1 };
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
        // 1b. Keep household housing occupancy strictly accurate (once/yr on Spring + on Dwelling completion!)
        if is_spring {
            sync_household_housing(world, tid);
        }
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
        let Some((alive, home_opt)) = world.person(pid).map(|p| (p.alive, p.home_property)) else {
            continue;
        };
        if !alive {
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
        let Some((alive, home_opt, spouse, father, mother)) = world
            .person(pid)
            .map(|p| (p.alive, p.home_property, p.spouse, p.father, p.mother))
        else {
            continue;
        };
        if !alive || home_opt.is_some() {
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
        let Some((alive, home_opt)) = world.person(pid).map(|p| (p.alive, p.home_property)) else {
            continue;
        };
        if !alive || home_opt.is_some() {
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
                    b.crop_growth = b.crop_growth.max(30);
                }
            }
            Season::Summer => {
                if !under_siege {
                    let boost = if b.soil_health >= 60 { 40 } else { 28 };
                    b.crop_growth = b.crop_growth.saturating_add(boost).min(85);
                }
            }
            Season::Autumn => {
                if !under_siege {
                    b.crop_growth = b.crop_growth.saturating_add(30).min(100);
                    if b.crop_growth >= 95 {
                        harvest_bonus = 6 + (b.soil_health as u32 / 15);
                        if !has_rot {
                            b.soil_health = b.soil_health.saturating_sub(4).max(35);
                        }
                    }
                }
            }
            Season::Winter => {
                b.crop_growth = 0;
                b.soil_health = b.soil_health.saturating_add(if has_rot { 8 } else { 4 }).min(100);
            }
        }
        if harvest_bonus > 0 {
            if let Some(t) = world.town_mut(tid) {
                t.stockpiles[GoodKind::Grain as usize] =
                    t.stockpiles[GoodKind::Grain as usize].saturating_add(harvest_bonus);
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
        GreatWorkKind::DrainMarsh => {
            if !town.known_techs.contains(&TechId::Agriculture) {
                return Err("Draining marshlands requires Agriculture.".to_string());
            }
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
    let step = if hearth_bonus { 18 } else { 14 };
    gw.progress = gw.progress.saturating_add(step).min(100);

    // Pay small conserved mason wages into resident pool
    if let Some(worker) = world
        .town(town_id)
        .and_then(|t| t.residents.first().copied())
    {
        crate::economy::transfer_person_town_gold(world, worker, town_id, 10, false);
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
            let _ = build_bridge_near_town(world, town_id, true);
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

    // Priority 0.5: Coastal Dock T1 (Wooden Pier = 0 stone!) once town has basic 2 dwellings & 2 farms
    // so coastal ports reliably launch ships, trade cogs & colonies instead of building farms endlessly!
    let dwellings = count_kind(BuildingKind::Dwelling);
    let farm_cnt = count_kind(BuildingKind::FarmPlot);
    if has_ocean
        && dock_tier == 0
        && dwellings >= 2
        && farm_cnt >= 2
        && known_techs.contains(&TechId::Sailing)
    {
        if queue_scaffold(world, town_id, BuildingKind::Dock, 1, None).is_ok() {
            return;
        }
    }

    // Priority 1: First shelter / housing for growing population (0 stone for Mud Hut & Timber Cottage!)
    if dwellings == 0 || dwellings * 3 < pop + 2 {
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

    // Priority 2: Sprawling FarmPlots & Pastures scaling organically with population (12-38 farms!)
    let farms_target = ((pop * 3) / 5).max(4).min(38);
    if farm_cnt < farms_target
        && known_techs.contains(&TechId::Agriculture)
        && can_afford_stone(BuildingKind::FarmPlot, 1)
    {
        if queue_scaffold(world, town_id, BuildingKind::FarmPlot, 1, None).is_ok() {
            return;
        }
    }
    if count_kind(BuildingKind::Pasture) < (1 + pop / 20).min(4)
        && known_techs.contains(&TechId::AnimalHusbandry)
        && can_afford_stone(BuildingKind::Pasture, 1)
    {
        if queue_scaffold(world, town_id, BuildingKind::Pasture, 1, None).is_ok() {
            return;
        }
    }

    // Priority 3: Coastal Dock T1 (Wooden Pier = 0 stone!) RIGHT after basic housing/farm so
    // coastal Old World & Archipelago towns build ports, launch ships, and colonize reliably!
    if has_ocean && dock_tier == 0 && known_techs.contains(&TechId::Sailing) {
        if queue_scaffold(world, town_id, BuildingKind::Dock, 1, None).is_ok() {
            return;
        }
    }

    // Priority 4: Moot Hall (TownHall T1 = 0 stone) & Granary T1 (0 stone)
    if count_kind(BuildingKind::TownHall) == 0 && pop >= 8 {
        if queue_scaffold(world, town_id, BuildingKind::TownHall, 1, None).is_ok() {
            return;
        }
    }
    if count_kind(BuildingKind::Granary) == 0
        && known_techs.contains(&TechId::Pottery)
        && can_afford_stone(BuildingKind::Granary, 1)
    {
        if queue_scaffold(world, town_id, BuildingKind::Granary, 1, None).is_ok() {
            return;
        }
    }
    if count_kind(BuildingKind::Windmill) == 0
        && known_techs.contains(&TechId::Milling)
        && can_afford_stone(BuildingKind::Windmill, 1)
    {
        if queue_scaffold(world, town_id, BuildingKind::Windmill, 1, None).is_ok() {
            return;
        }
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
        if pop >= min_pop
            && count_kind(kind) == 0
            && req.is_none_or(|t| known_techs.contains(&t))
            && can_afford_stone(kind, 1)
        {
            if queue_scaffold(world, town_id, kind, 1, None).is_ok() {
                return;
            }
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

        // Check Urban Decay -> HistoricalRuin if living population fell to 0!
        let living_res = world
            .town(tid)
            .map(|t| {
                t.residents
                    .iter()
                    .filter(|&&pid| world.person(pid).is_some_and(|p| p.alive))
                    .count()
            })
            .unwrap_or(0);
        if living_res == 0 {
            decay_town_into_ruin(world, tid, "depopulation and ruin");
            continue;
        }

        // Timber logging thinning & soil fatigue (mitigated by CropRotation & Canals)
        let heavy_pop = pop >= 35;
        for dy in -4i32..=4 {
            for dx in -4i32..=4 {
                let nx = center.0 as i32 + dx;
                let ny = center.1 as i32 + dy;
                if !world.in_bounds(nx, ny) {
                    continue;
                }
                let tile = world.tile_mut(nx as u16, ny as u16);
                if heavy_pop && tile.forest_density > 15 {
                    tile.forest_density = tile.forest_density.saturating_sub(1);
                } else if !heavy_pop
                    && matches!(tile.terrain, TerrainKind::Forest | TerrainKind::DenseDeepwoods)
                    && tile.forest_density < 95
                {
                    tile.forest_density = tile.forest_density.saturating_add(1);
                }

                if heavy_pop && !has_rot && canals == 0 && tile.fertility > 32 {
                    tile.fertility = tile.fertility.saturating_sub(1);
                } else if (has_rot || canals > 0)
                    && matches!(tile.terrain, TerrainKind::Plains | TerrainKind::FertileFloodplain)
                    && tile.fertility < 88
                {
                    tile.fertility = tile.fertility.saturating_add(1);
                }
            }
        }
    }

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
            }
        }
    }

    // 3. Recompute contiguous BFS territory grid every 5 years (plus immediately on ruin/founding/walls)
    if world.clock.year % 5 == 0 {
        crate::topology::recompute_territory_owner(world);
    }
}

/// Converts a depopulated town into a persistent `HistoricalRuin` preserving buried gold,
/// cut stonework, lost tech fragments, and unowned heirlooms for future delves/resettlement.
pub fn decay_town_into_ruin(world: &mut SimWorld, town_id: TownId, cause: &str) {
    let Some((name, center, founded, treasury, stone, techs, barony)) = world.town(town_id).map(|t| {
        (
            t.name.clone(),
            t.center,
            t.founded_year,
            t.treasury,
            t.stockpiles[GoodKind::Stone as usize],
            t.known_techs.clone(),
            t.barony_title,
        )
    }) else {
        return;
    };

    let year = world.clock.year;
    if let Some(t) = world.town_mut(town_id) {
        t.alive = false;
        t.treasury = 0;
        t.under_siege = None;
        t.blockaded_by = None;
        t.residents.clear();
    }
    if let Some(ti) = world.title_mut(barony) {
        ti.dissolved_year = Some(year);
        ti.holder = None;
        ti.fall_cause = Some(cause.to_string());
    }

    let lost_techs: Vec<TechId> = techs.into_iter().rev().take(4).collect();
    let rid = RuinId(world.ruins.len() as u32);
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
        buried_artifacts: Vec::new(),
        delved_count: 0,
        resettled: false,
    });
    if world.in_bounds(center.0 as i32, center.1 as i32) {
        world.tile_mut(center.0, center.1).ruin = Some(rid);
    }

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
    let (r_min, r_max) = if is_rural {
        (
            if wall_radius > 0 { wall_radius + 1 } else { 3 },
            (8 + (pop / 6) as i32).clamp(8, 17),
        )
    } else {
        (2i32, (5 + (pop / 12) as i32).clamp(5, 11))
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
                    let adj_road = [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().any(|&(ox, oy)| {
                        let ax = ux as i32 + ox;
                        let ay = uy as i32 + oy;
                        world.in_bounds(ax, ay) && world.tile(ax as u16, ay as u16).road != RoadTier::None
                    });
                    let road_adj_bonus = if tile.road == RoadTier::None && adj_road { 12 } else { 0 };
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

fn pick_property_owner(world: &SimWorld, town_id: TownId, kind: BuildingKind) -> Option<PersonId> {
    let town = world.town(town_id)?;
    // Prefer adults without many properties matching workshop/dwelling role
    let mut best: Option<(usize, PersonId)> = None;
    for &pid in &town.residents {
        let Some(p) = world.person(pid) else {
            continue;
        };
        if !p.alive || matches!(p.role, SocialRole::Child) {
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
            _ => 2,
        };
        let score = p.owned_properties.len() * 3 + bonus;
        if best.is_none_or(|(bs, _)| score < bs) {
            best = Some((score, pid));
        }
    }
    best.map(|(_, pid)| pid)
}
