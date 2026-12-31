//! Self-Sufficient Field Travelers (packed rations, field camps, wilderness foraging, foreign
//! town hospitality, zero walk-home aborts, zero water-walking), Skilled Refugee Brain Drain,
//! and True Exile Banishment.
//! Owned in Wave 2B by `sim-war-mystic`.

use crate::id::{PersonId, TownId};
use crate::types::{
    ActivityMode, CarryKind, ChronicleCategory, DayPhase, DeathCause, FieldMission,
    FieldMissionKind, FoundingOrigin, GoodKind, IntelRecord, OutcastKind, Season, SocialRole,
    TechId, TerrainKind, TownTask, VisualScene, VisualSceneKind, WeatherKind,
};
use crate::world::SimWorld;

/// Chebyshev tile distance between two map coordinates.
#[inline]
pub fn chebyshev_dist(a: (u16, u16), b: (u16, u16)) -> u16 {
    a.0.abs_diff(b.0).max(a.1.abs_diff(b.1))
}

/// Returns `true` if `tile` lies inside `town_id`'s fortification ring (or immediate core radius 3).
/// Used to enforce hard siege perimeters, outside-wall amphibious landings, and true exile exclusion.
pub fn is_inside_town_perimeter(world: &SimWorld, town_id: TownId, tile: (u16, u16)) -> bool {
    let Some(town) = world.town(town_id) else {
        return false;
    };
    let radius = if town.wall_tiles.is_empty() {
        3u16
    } else {
        town.wall_tiles
            .iter()
            .map(|&wt| chebyshev_dist(town.center, wt))
            .max()
            .unwrap_or(4)
            .clamp(3, 9)
    };
    chebyshev_dist(town.center, tile) <= radius
}

/// Strict foot-walkable tile check matching `diagnostics::is_walkable_tile`:
/// walkable land OR an explicit Timber/StoneArch bridge (never unbridged water or flooded causeway!).
#[inline]
fn is_strictly_walkable(world: &SimWorld, x: u16, y: u16) -> bool {
    if !world.in_bounds(x as i32, y as i32) {
        return false;
    }
    let tile = world.tile(x, y);
    (tile.terrain.is_walkable_land()
        || matches!(
            tile.bridge,
            crate::types::BridgeMaterial::Timber | crate::types::BridgeMaterial::StoneArch
        ))
        && crate::topology::is_passable_on_foot(world, x, y)
}

/// Returns a guaranteed foot-passable land tile (`is_strictly_walkable == true`),
/// scanning outward from `preferred`, then falling back to any living town center, then any
/// walkable land tile on the map. NEVER returns an ocean/water tile!
pub fn find_nearest_walkable_land(world: &SimWorld, preferred: (u16, u16)) -> (u16, u16) {
    if is_strictly_walkable(world, preferred.0, preferred.1) {
        return preferred;
    }
    for r in 1..=24i32 {
        for dy in -r..=r {
            for dx in -r..=r {
                if dx.abs().max(dy.abs()) != r {
                    continue;
                }
                let nx = preferred.0 as i32 + dx;
                let ny = preferred.1 as i32 + dy;
                if world.in_bounds(nx, ny) && is_strictly_walkable(world, nx as u16, ny as u16) {
                    return (nx as u16, ny as u16);
                }
            }
        }
    }
    if let Some(t) = world
        .towns
        .iter()
        .find(|t| t.alive && is_strictly_walkable(world, t.center.0, t.center.1))
    {
        return t.center;
    }
    for y in 0..world.height {
        for x in 0..world.width {
            if is_strictly_walkable(world, x, y) {
                return (x, y);
            }
        }
    }
    preferred
}

/// Returns a guaranteed walkable land tile for `town_id` (falling back safely if town is dead).
pub fn safe_town_tile(world: &SimWorld, town_id: TownId) -> (u16, u16) {
    if let Some(t) = world.town(town_id) {
        if crate::topology::is_passable_on_foot(world, t.center.0, t.center.1) {
            return t.center;
        }
        return find_nearest_walkable_land(world, t.center);
    }
    find_nearest_walkable_land(world, (world.width / 2, world.height / 2))
}

/// Returns a guaranteed walkable land tile strictly OUTSIDE `town_id`'s walls/core perimeter.
pub fn find_outside_town_walkable_tile(
    world: &SimWorld,
    town_id: TownId,
    min_extra_dist: u16,
) -> (u16, u16) {
    let center = safe_town_tile(world, town_id);
    let town_landmass = world.town(town_id).map(|t| t.landmass_id).unwrap_or(0);
    let base_r = world
        .town(town_id)
        .map(|t| crate::politics::town_camp_exclusion_radius(t).saturating_sub(2).max(4))
        .unwrap_or(4);

    let start_r = base_r.saturating_add(min_extra_dist.max(1));
    for r in start_r..=(start_r + 14) {
        for dy in -(r as i32)..=(r as i32) {
            for dx in -(r as i32)..=(r as i32) {
                if dx.abs().max(dy.abs()) != r as i32 {
                    continue;
                }
                let nx = center.0 as i32 + dx;
                let ny = center.1 as i32 + dy;
                if !world.in_bounds(nx, ny) {
                    continue;
                }
                let ux = nx as u16;
                let uy = ny as u16;
                if !crate::topology::is_passable_on_foot(world, ux, uy) {
                    continue;
                }
                if is_inside_town_perimeter(world, town_id, (ux, uy)) {
                    continue;
                }
                let lm = world
                    .topology
                    .landmass_id
                    .get(world.tile_idx(ux, uy))
                    .copied()
                    .unwrap_or(0);
                if town_landmass != 0 && lm != 0 && lm != town_landmass {
                    continue;
                }
                return (ux, uy);
            }
        }
    }

    // Fallback 1: scan outward on the SAME landmass for any walkable land tile outside perimeter.
    for r in 4..=40i32 {
        for dy in -r..=r {
            for dx in -r..=r {
                if dx.abs().max(dy.abs()) != r {
                    continue;
                }
                let nx = center.0 as i32 + dx;
                let ny = center.1 as i32 + dy;
                if world.in_bounds(nx, ny) {
                    let ux = nx as u16;
                    let uy = ny as u16;
                    let lm = world
                        .topology
                        .landmass_id
                        .get(world.tile_idx(ux, uy))
                        .copied()
                        .unwrap_or(0);
                    if (town_landmass == 0 || lm == town_landmass)
                        && crate::topology::is_passable_on_foot(world, ux, uy)
                        && !is_inside_town_perimeter(world, town_id, (ux, uy))
                    {
                        return (ux, uy);
                    }
                }
            }
        }
    }
    // Fallback 2: on tiny islands with no room outside walls, allow any KNOWN reachable town
    // (same landmass OR overseas via sea contact), never an undiscovered town!
    for other in &world.towns {
        if other.alive
            && other.id != town_id
            && crate::diplomacy::can_towns_interact(world, town_id, other.id, true, false)
        {
            let oc = find_nearest_walkable_land(world, other.center);
            if chebyshev_dist(oc, center) >= 5 && !is_inside_town_perimeter(world, town_id, oc) {
                return oc;
            }
        }
    }
    // Fallback 3: any remaining dry walkable tile on the SAME landmass >= 4 tiles away.
    for y in 0..world.height {
        for x in 0..world.width {
            let lm = world
                .topology
                .landmass_id
                .get(world.tile_idx(x, y))
                .copied()
                .unwrap_or(0);
            if (town_landmass == 0 || lm == town_landmass)
                && chebyshev_dist((x, y), center) >= 4
                && crate::topology::is_passable_on_foot(world, x, y)
                && !is_inside_town_perimeter(world, town_id, (x, y))
            {
                return (x, y);
            }
        }
    }
    // Fallback 4 (tiny-island archipelago safety): if the entire home islet lies within radius 3
    // of `center`, place the exile on the nearest walkable land tile strictly >= 5 tiles away
    // (never returning `town.center`, which trips `exiled_inside_banishing_town`!).
    let mut nearest_remote: Option<(u16, (u16, u16))> = None;
    for y in 0..world.height {
        for x in 0..world.width {
            let d = chebyshev_dist((x, y), center);
            if d >= 5
                && crate::topology::is_passable_on_foot(world, x, y)
                && !is_inside_town_perimeter(world, town_id, (x, y))
                && nearest_remote.is_none_or(|(bd, _)| d < bd)
            {
                nearest_remote = Some((d, (x, y)));
            }
        }
    }
    if let Some((_, xy)) = nearest_remote {
        return xy;
    }
    find_nearest_walkable_land(world, center)
}

/// Takes 1 deterministic step from `from` toward `goal` strictly on foot-passable land tiles
/// (NEVER stepping onto unbridged water, NEVER crossing besieged walls for civilians, and
/// NEVER entering `forbidden_town` for exiled travelers).
pub fn step_one_land_tile(
    world: &SimWorld,
    from: (u16, u16),
    goal: (u16, u16),
    allow_siege_crossing: bool,
    forbidden_town: Option<TownId>,
) -> Option<(u16, u16)> {
    step_one_land_tile_avoiding(world, from, goal, allow_siege_crossing, forbidden_town, &[])
}

/// Detour-aware 1-tile land stepper that penalizes recently visited tiles so travelers NEVER
/// ping-pong back and forth against mountain ridges or lakes.
pub fn step_one_land_tile_avoiding(
    world: &SimWorld,
    from: (u16, u16),
    goal: (u16, u16),
    allow_siege_crossing: bool,
    forbidden_town: Option<TownId>,
    recent_tiles: &[(u16, u16)],
) -> Option<(u16, u16)> {
    if from == goal {
        return Some(from);
    }

    let mut candidates: Vec<((u16, u16), i32)> = Vec::with_capacity(8);
    let gx = goal.0 as i32;
    let gy = goal.1 as i32;

    for dy in -1i32..=1 {
        for dx in -1i32..=1 {
            if dx == 0 && dy == 0 {
                continue;
            }
            let nx = from.0 as i32 + dx;
            let ny = from.1 as i32 + dy;
            if !world.in_bounds(nx, ny) {
                continue;
            }
            let ux = nx as u16;
            let uy = ny as u16;
            if !is_strictly_walkable(world, ux, uy) {
                continue;
            }
            if let Some(bt) = forbidden_town {
                if is_inside_town_perimeter(world, bt, (ux, uy)) {
                    continue;
                }
            }
            if !allow_siege_crossing && !world.sieges.is_empty() {
                let crosses_siege = world.sieges.iter().any(|s| {
                    is_inside_town_perimeter(world, s.town_id, (ux, uy))
                        != is_inside_town_perimeter(world, s.town_id, from)
                });
                if crosses_siege {
                    continue;
                }
            }
            let dist_sq = (gx - nx) * (gx - nx) + (gy - ny) * (gy - ny);
            let road_bonus = match world.tile(ux, uy).road {
                crate::types::RoadTier::PavedHighway => -4,
                crate::types::RoadTier::Cobble => -2,
                crate::types::RoadTier::Dirt => -1,
                crate::types::RoadTier::None => 0,
            };
            let revisit_penalty = if recent_tiles.contains(&(ux, uy)) { 600 } else { 0 };
            candidates.push(((ux, uy), dist_sq + road_bonus + revisit_penalty));
        }
    }

    candidates.sort_by_key(|&((ux, uy), score)| (score, uy, ux));
    candidates.first().map(|&(pos, _)| pos)
}

/// Dispatches `person_id` on a self-sufficient `InFieldMission` with `12..=25` days of packed rations.
pub fn start_field_mission(
    world: &mut SimWorld,
    person_id: PersonId,
    kind: FieldMissionKind,
    origin_town: TownId,
    target_tile: (u16, u16),
    sponsor_id: Option<PersonId>,
) -> bool {
    let Some(p) = world.person(person_id) else {
        return false;
    };
    if !p.alive || matches!(p.activity, ActivityMode::Imprisoned { .. } | ActivityMode::Dead { .. }) {
        return false;
    }
    // Hard siege lockdown: civilians cannot depart on foot through a besieged town's locked gates.
    if let Some(ot) = world.town(origin_town) {
        if ot.under_siege.is_some() && !matches!(kind, FieldMissionKind::RefugeeFlight(_)) {
            return false;
        }
    }

    let exploration = p.skills.exploration as u16;
    let has_town_food = world
        .town(origin_town)
        .is_some_and(|t| t.granary_food >= 15 || t.stockpiles[GoodKind::Grain as usize] >= 4);
    // Pack 20-day provisions/waterskins baseline (`20..=25` days) so travelers stay self-sufficient.
    let packed_rations = (20 + (exploration / 25) + if has_town_food { 2 } else { 0 }).clamp(20, 25);

    let mut start_tile = p.tile;
    if !crate::topology::is_passable_on_foot(world, start_tile.0, start_tile.1) {
        start_tile = safe_town_tile(world, origin_town);
    }
    let target_tile = if matches!(kind, FieldMissionKind::SeaExplore) {
        target_tile
    } else {
        find_nearest_walkable_land(world, target_tile)
    };
    let path = crate::topology::find_land_route(world, start_tile, target_tile).unwrap_or_default();

    // Outfit AI scouts, envoys & settler leaders with a real Horse from town stables (depleted!).
    // Inhabited player `WalkToTile` (`LandExplore`) travels on foot so short expeditions don't
    // round-trip back to origin in 1.5 days and steal town horses unexpectedly.
    let is_player_walk =
        world.inhabited_person == Some(person_id) && kind == FieldMissionKind::LandExplore;
    let wants_mount = !is_player_walk
        && matches!(
            kind,
            FieldMissionKind::LandExplore
                | FieldMissionKind::DiplomaticEnvoy
                | FieldMissionKind::SettlerExpedition
        );
    let mounted = wants_mount
        && world.town_mut(origin_town).is_some_and(|t| {
            if t.stockpiles[GoodKind::Horses as usize] >= 1 {
                t.stockpiles[GoodKind::Horses as usize] -= 1;
                true
            } else {
                false
            }
        });
    let mount_until = world.clock.total_days.saturating_add(3650);

    // Optional Hired Escort: wealthy travelers (or wealthy patrons) can pay 8g conserved to a
    // MercenaryCompany or local Watchman for road protection — poorer folk travel unescorted!
    let escort_worthy = matches!(
        kind,
        FieldMissionKind::Pilgrimage(_)
            | FieldMissionKind::DiplomaticEnvoy
            | FieldMissionKind::MythicDelve(_)
            | FieldMissionKind::RuinDelve(_)
            | FieldMissionKind::SettlerExpedition
            | FieldMissionKind::Tournament(_)
    );
    let payer_id = sponsor_id
        .filter(|&sid| world.person(sid).is_some_and(|p| p.alive && p.wealth >= 45))
        .or_else(|| {
            world
                .person(person_id)
                .filter(|p| p.wealth >= 35)
                .map(|_| person_id)
        });
    let mut hired_escort = false;
    if escort_worthy {
        if let Some(payer) = payer_id {
            let camp_start = world.first_active_camp.min(world.camps.len());
            let merc_idx = world.camps[camp_start..]
                .iter()
                .position(|c| {
                    c.active
                        && c.kind == crate::types::CampKind::MercenaryCompany
                        && chebyshev_dist(c.tile, start_tile) <= 36
                })
                .map(|off| camp_start + off);
            if let Some(ci) = merc_idx {
                if let Some(pp) = world.person_mut(payer) {
                    if pp.wealth >= 8 {
                        pp.wealth -= 8;
                        world.camps[ci].treasury = world.camps[ci].treasury.saturating_add(8);
                        hired_escort = true;
                    }
                }
            } else {
                let guard = world.town(origin_town).and_then(|t| {
                    t.residents.iter().copied().find(|&gpid| {
                        gpid != payer
                            && gpid != person_id
                            && world.person(gpid).is_some_and(|gp| {
                                gp.alive
                                    && (matches!(
                                        gp.role,
                                        SocialRole::Commoner {
                                            work: crate::types::CommonerWork::Watchman
                                        }
                                    ) || gp.is_knight)
                            })
                    })
                });
                if let Some(gpid) = guard {
                    let paid = crate::economy::transfer_person_person_gold(world, payer, gpid, 8);
                    if paid == 8 {
                        hired_escort = true;
                    }
                }
            }
        }
    }

    if let Some(pm) = world.person_mut(person_id) {
        pm.tile = start_tile;
        pm.walk_path.clear();
        pm.walk_path.push(start_tile);
        if mounted {
            pm.cooldowns.insert("mounted_steed".to_string(), mount_until);
        } else {
            pm.cooldowns.remove("mounted_steed");
        }
        if hired_escort {
            pm.cooldowns.insert("hired_escort".to_string(), mount_until);
        } else {
            pm.cooldowns.remove("hired_escort");
        }
        pm.hunger = pm.hunger.max(85);
        pm.thirst = pm.thirst.max(85);
        pm.energy = pm.energy.max(85);
        pm.activity = ActivityMode::InFieldMission {
            mission: FieldMission {
                kind,
                origin_town,
                target_tile,
                rations_days: packed_rations,
                camped_tonight: false,
                sponsor_id,
                returning_home: false,
                path,
                discovered_towns: Vec::new(),
        pending_proposal: None,
        target_realm: None,
            },
        };
        register_field_traveler(world, person_id);
        true
    } else {
        false
    }
}

/// Inserts `person_id` into `world.field_traveler_cache` in canonical sorted ascending order
/// without invalidating the whole cache (O(log N) & 100% Save -> Reload bit-exact!).
#[inline]
pub fn register_field_traveler(world: &mut SimWorld, person_id: PersonId) {
    if world.field_cache_synced_day == Some(world.clock.total_days) {
        let idx = person_id.index();
        if let Err(pos) = world.field_traveler_cache.binary_search(&idx) {
            world.field_traveler_cache.insert(pos, idx);
        }
    }
}

/// Per-phase movement and self-sufficiency tick for all `ActivityMode::InFieldMission`,
/// `ActivityMode::WildernessExile`, and moving `LandlessCamp` groups.
pub fn step_phase_travelers(world: &mut SimWorld) {
    let phase = world.clock.phase;
    let is_winter = world.clock.season == Season::Winter;
    let is_blizzard = world.climate.global_weather == WeatherKind::Blizzard;

    // On Dawn: step partial-nomad Year-1 bands (tracking deer herds, raiding frontier settlements, transitioning to farming)
    if phase == DayPhase::Dawn {
        step_nomadic_wanderer_bands(world);
    }

    // On Day 2 of each season (starting Year 1 Summer / Year 2 Spring), dispatch visible land explorers,
    // physical Watchman/Knight bounty patrols, and causal outlaw breakoffs from desperate towns.
    if phase == DayPhase::Dawn && world.clock.day_in_season == 2 {
        step_season_land_explorers(world);
        step_season_bounty_patrols_and_causal_bandits(world);
    }

    // 1. Advance active LandlessCamp marches on Dawn so captain + band walk together strictly on land.
    if phase == DayPhase::Dawn {
    let camp_count = world.camps.len();
    for ci in 0..camp_count {
        let (active, tile, target, leader_id, members) = {
            let c = &world.camps[ci];
            (c.active, c.tile, c.target_tile, c.leader_id, c.members.clone())
        };
        if !active {
            continue;
        }
        // Guarantee camp never sits on water (`water_walking_entities == 0`)!
        let mut camp_tile = tile;
        if !is_strictly_walkable(world, camp_tile.0, camp_tile.1) {
            camp_tile = find_nearest_walkable_land(world, camp_tile);
            world.camps[ci].tile = camp_tile;
            for pid in std::iter::once(leader_id).chain(members.iter().copied()) {
                if let Some(p) = world.person_mut(pid) {
                    if p.alive {
                        p.tile = camp_tile;
                    }
                }
            }
        }
        if camp_tile != target && phase != DayPhase::Night {
            if let Some(next) = step_one_land_tile(world, camp_tile, target, true, None) {
                let enters_town_exclusion = world.towns.iter().any(|tw| {
                    tw.alive
                        && chebyshev_dist(tw.center, next)
                            < crate::politics::town_camp_exclusion_radius(tw)
                });
                let on_road_or_bldg = {
                    let nt = world.tile(next.0, next.1);
                    nt.road != crate::types::RoadTier::None
                        || nt.building.is_some()
                        || nt.wall != crate::types::WallKind::None
                        || nt.site.is_some()
                };
                if enters_town_exclusion || on_road_or_bldg {
                    // Never walk a camp onto a road, building, wall, or inside town exclusion radius!
                    world.camps[ci].target_tile = camp_tile;
                } else {
                    world.camps[ci].tile = next;
                    for pid in std::iter::once(leader_id).chain(members) {
                        if let Some(p) = world.person_mut(pid) {
                            if p.alive {
                                p.prev_tile = p.tile;
                                p.tile = next;
                            }
                        }
                    }
                }
            } else {
                // Reached water/mountain barrier; stop cleanly at current valid land tile.
                world.camps[ci].target_tile = camp_tile;
            }
        }
        if phase == DayPhase::Dawn {
            if world.camps[ci].rations_days > 1 {
                world.camps[ci].rations_days -= 1;
            } else {
                // Camp forages to stay self-sufficient in the field.
                world.camps[ci].rations_days = 10;
            }
        }

        // Active camp behaviors: OutlawBand raids passing caravans/outer farms; AdventurerBand delves sites/ruins!
        let (c_kind, c_tile, c_target, c_leader) = {
            let c = &world.camps[ci];
            (c.kind, c.tile, c.target_tile, c.leader_id)
        };
        if c_tile == c_target {
            if c_kind == crate::types::CampKind::OutlawBand && world.rng.chance_pct(15) {
                let cid = world.camps[ci].id;
                let raid_ready = world
                    .town_locks
                    .camp_raid_cooldown
                    .get(&cid)
                    .copied()
                    .unwrap_or(0)
                    <= world.clock.total_days;
                let raid_target = world
                    .caravans
                    .iter()
                    .filter(|cv| {
                        cv.active
                            && chebyshev_dist(cv.tile, c_tile) <= 18
                            && world.towns.iter().all(|t| {
                                !t.alive
                                    || chebyshev_dist(t.center, cv.tile)
                                        >= crate::politics::town_camp_exclusion_radius(t)
                            })
                    })
                    .min_by_key(|cv| chebyshev_dist(cv.tile, c_tile))
                    .map(|cv| cv.tile)
                    .or_else(|| {
                        if !raid_ready {
                            return None;
                        }
                        world
                            .towns
                            .iter()
                            .filter(|t| {
                                let excl = crate::politics::town_camp_exclusion_radius(t);
                                let d = chebyshev_dist(t.center, c_tile);
                                t.alive && t.garrison_strength < 8 && d >= excl && d <= excl.saturating_add(16)
                            })
                            .min_by_key(|t| chebyshev_dist(t.center, c_tile))
                            .map(|t| find_outside_town_walkable_tile(world, t.id, 3))
                    });
                if let Some(rt) = raid_target {
                    world.camps[ci].target_tile = rt;
                }
            } else if c_kind == crate::types::CampKind::AdventurerBand && world.rng.chance_pct(12) {
                let delve_target = world
                    .mythic_sites
                    .iter()
                    .find(|s| s.discovered && chebyshev_dist(s.tile, c_tile) <= 24)
                    .map(|s| (FieldMissionKind::MythicDelve(s.id), s.tile))
                    .or_else(|| {
                        world
                            .ruins
                            .iter()
                            .find(|r| chebyshev_dist(r.tile, c_tile) <= 24)
                            .map(|r| (FieldMissionKind::RuinDelve(r.id), r.tile))
                    });
                if let Some((dkind, dtile)) = delve_target {
                    let origin_t = world
                        .person(c_leader)
                        .map(|p| p.home_town)
                        .unwrap_or(TownId(0));
                    if world
                        .person(c_leader)
                        .is_some_and(|p| p.alive && matches!(p.activity, ActivityMode::InTown { .. }))
                    {
                        let _ = start_field_mission(world, c_leader, dkind, origin_t, dtile, None);
                    }
                }
            }
        } else if c_kind == crate::types::CampKind::OutlawBand {
            // If outlaws/raiders reach a settlement perimeter: weak towns get raided for Grain/Horses/Gold, defended towns repel them!
            if let Some((tid, gar, tname)) = world.towns.iter().find_map(|t| {
                if t.alive
                    && chebyshev_dist(t.center, c_tile)
                        <= crate::politics::town_camp_exclusion_radius(t).saturating_add(1)
                {
                    Some((t.id, t.garrison_strength, t.name.clone()))
                } else {
                    None
                }
            }) {
                let cid = world.camps[ci].id;
                world
                    .town_locks
                    .camp_raid_cooldown
                    .insert(cid, world.clock.total_days.saturating_add(16));
                let retreat = find_outside_town_walkable_tile(world, tid, 10);
                world.camps[ci].target_tile = retreat;
                let cname = world.camps[ci].name.clone();
                if gar < 7 {
                    let (grain_stole, gold_stole, horse_stole) = world
                        .town_mut(tid)
                        .map(|t| {
                            let gr = 12u32.min(t.stockpiles[GoodKind::Grain as usize] / 3);
                            t.stockpiles[GoodKind::Grain as usize] -= gr;
                            let go = 14u32.min(t.treasury / 6);
                            t.treasury -= go;
                            let ho = if t.stockpiles[GoodKind::Horses as usize] >= 2 {
                                t.stockpiles[GoodKind::Horses as usize] -= 1;
                                1u32
                            } else {
                                0
                            };
                            t.unrest = t.unrest.saturating_add(5).min(100);
                            (gr, go, ho)
                        })
                        .unwrap_or((0, 0, 0));
                    world.camps[ci].treasury = world.camps[ci].treasury.saturating_add(gold_stole);
                    world.push_visual_scene(crate::types::VisualScene {
                        kind: crate::types::VisualSceneKind::FieldClash,
                        tile: c_tile,
                        secondary_tile: world.town(tid).map(|t| t.center),
                        realm_color: 1,
                        participants: vec![c_leader],
                        ttl_subticks: 8,
                        label: format!("Raid on {}", tname),
                    });
                    if grain_stole > 0 || gold_stole > 0 || horse_stole > 0 {
                        crate::chronicle::log_chronicle(
                            world,
                            ChronicleCategory::War,
                            false,
                            format!("{} raided the outskirts of {}", cname, tname),
                            format!(
                                "Raiders carried off {}g, {} grain{}.",
                                gold_stole,
                                grain_stole,
                                if horse_stole > 0 { " and a horse" } else { "" }
                            ),
                            Some(tid),
                            Some(c_tile),
                            vec![c_leader],
                            None,
                        );
                    }
                } else {
                    world.push_visual_scene(crate::types::VisualScene {
                        kind: crate::types::VisualSceneKind::FieldClash,
                        tile: c_tile,
                        secondary_tile: world.town(tid).map(|t| t.center),
                        realm_color: 1,
                        participants: vec![c_leader],
                        ttl_subticks: 8,
                        label: "Town watch drove off raiders".to_string(),
                    });
                }
            }
        }
    }
    }

    // 2. Advance every individual `InFieldMission` and `WildernessExile` traveler.
    // Refresh the compact field/exile index list once per day (on Dawn or whenever invalidated),
    // so Day/Dusk/Night only touch the ~20 active travelers instead of streaming 4,000+ Person structs!
    let person_count = world.people.len();
    if world.field_cache_synced_day != Some(world.clock.total_days) {
        world.field_traveler_cache.clear();
        let start_idx = world.first_alive_person.min(person_count);
        for idx in start_idx..person_count {
            let p = &world.people[idx];
            if !p.alive {
                continue;
            }
            if p.exiled_from.is_some()
                || matches!(
                    p.role,
                    SocialRole::Outcast {
                        kind: OutcastKind::Outlaw
                    }
                )
                || matches!(
                    p.activity,
                    ActivityMode::InFieldMission { .. } | ActivityMode::WildernessExile { .. }
                )
            {
                world.field_traveler_cache.push(idx);
            }
        }
        world.field_cache_synced_day = Some(world.clock.total_days);
    }

    let active_indices = std::mem::take(&mut world.field_traveler_cache);
    let mut exile_checks: Vec<(PersonId, TownId)> = Vec::new();
    let mut outlaw_prop_strips: Vec<PersonId> = Vec::new();
    for &idx in &active_indices {
        if idx >= world.people.len() {
            continue;
        }
        let pid = PersonId(idx as u32);
        let (alive, tile, exiled_from, exploration, foraging, activity) = {
            let p = &world.people[idx];
            if !p.alive {
                continue;
            }
            if matches!(
                p.role,
                SocialRole::Outcast {
                    kind: OutcastKind::Outlaw
                }
            ) && (p.home_property.is_some() || !p.owned_properties.is_empty())
            {
                outlaw_prop_strips.push(pid);
            }
            if let Some(bt) = p.exiled_from.or(match p.activity {
                ActivityMode::WildernessExile { banished_from, .. } => Some(banished_from),
                _ => None,
            }) {
                exile_checks.push((pid, bt));
            }
            match &p.activity {
                ActivityMode::InFieldMission { .. } | ActivityMode::WildernessExile { .. } => (
                    p.alive,
                    p.tile,
                    p.exiled_from,
                    p.skills.exploration,
                    p.skills.foraging,
                    p.activity.clone(),
                ),
                _ => continue,
            }
        };
        if !alive {
            continue;
        }

        match activity {
            ActivityMode::InFieldMission { mut mission } => {
                // Guarantee EVERY InFieldMission traveler (including TradeCaravan, RefugeeExodus, EconomicMigrant!)
                // stands strictly on walkable land or an explicit bridge (zero water-walking even on SunkenCauseway!).
                let mut cur_tile = tile;
                if !is_strictly_walkable(world, cur_tile.0, cur_tile.1) {
                    cur_tile = find_nearest_walkable_land(world, cur_tile);
                    if let Some(p) = world.person_mut(pid) {
                        p.tile = cur_tile;
                    }
                }

                // Caravan traders are driven and settled by `trade.rs` — never override or teleport them here.
                if mission.kind == FieldMissionKind::TradeCaravan {
                    continue;
                }

                // Night: pitch visible Field Camp & draw from packed rations (NEVER walk home!).
                if phase == DayPhase::Night {
                    mission.camped_tonight = true;
                    // Exploration skill cuts ration burn by up to 40%.
                    let save_pct = ((exploration as u32) * 40) / 100;
                    let consume = !world.rng.chance_pct(save_pct);
                    if consume && mission.rations_days > 0 {
                        mission.rations_days -= 1;
                    }
                    let is_inhabited = world.inhabited_person == Some(pid);
                    let night_terrain = world.tile(cur_tile.0, cur_tile.1).terrain;
                    let harsh_biome = matches!(
                        night_terrain,
                        TerrainKind::Tundra
                            | TerrainKind::Desert
                            | TerrainKind::SaltFlat
                            | TerrainKind::MountainPass
                            | TerrainKind::SnowPeak
                    ) || (is_winter && night_terrain == TerrainKind::Taiga);
                    if let Some(p) = world.person_mut(pid) {
                        p.energy = p.energy.saturating_add(38).min(100);
                        if mission.rations_days > 0 {
                            p.hunger = p.hunger.max(85);
                            p.thirst = p.thirst.max(85);
                            if p.health < 95 && !is_blizzard {
                                p.health = p.health.saturating_add(2).min(100);
                            }
                        } else {
                            p.hunger = p.hunger.saturating_sub(16);
                            p.thirst = p.thirst.saturating_sub(16);
                            let exposure_dmg: u8 = if is_winter && is_blizzard {
                                10
                            } else if is_winter || harsh_biome {
                                6
                            } else if p.hunger == 0 || p.thirst == 0 {
                                5
                            } else {
                                2
                            };
                            let floor = if is_inhabited { 5 } else { 0 };
                            p.health = p.health.saturating_sub(exposure_dmg).max(floor);
                        }
                        p.activity = ActivityMode::InFieldMission { mission };
                    }
                    if world.person(pid).is_some_and(|p| p.health == 0) {
                        if let Some(p) = world.person_mut(pid) {
                            p.cooldowns.remove("mounted_steed");
                            p.cooldowns.remove("hired_escort");
                        }
                        crate::people::on_person_died(world, pid, DeathCause::WinterExposure);
                    }
                    continue;
                }

                // Daytime phases: strike camp, resupply if low (hospitality or wild foraging), move!
                mission.camped_tonight = false;

                if mission.rations_days <= 4 && matches!(phase, DayPhase::Dawn | DayPhase::Dusk) {
                    // Check Foreign Town Hospitality first!
                    let host_town = find_nearby_hospitable_town(world, cur_tile, exiled_from);
                    if let Some(ht) = host_town {
                        mission.rations_days = 16;
                        exchange_carrier_intel(world, mission.origin_town, ht);
                        if let Some(p) = world.person_mut(pid) {
                            p.hunger = 100;
                            p.thirst = 100;
                            p.energy = p.energy.max(85);
                        }
                    } else {
                        // Wild Foraging scaled genuinely by terrain, Foraging skill, deer herds & season!
                        let t_kind = world.tile(cur_tile.0, cur_tile.1).terrain;
                        let terrain_bonus: u16 = match t_kind {
                            TerrainKind::FertileFloodplain
                            | TerrainKind::Forest
                            | TerrainKind::DenseDeepwoods
                            | TerrainKind::Jungle
                            | TerrainKind::Oasis => 4,
                            TerrainKind::Plains
                            | TerrainKind::Steppe
                            | TerrainKind::Savanna
                            | TerrainKind::Hills => 3,
                            TerrainKind::Marsh | TerrainKind::BeachSand | TerrainKind::Taiga => 2,
                            TerrainKind::Tundra | TerrainKind::MountainPass => 1,
                            _ => 0, // Desert, SaltFlat & SnowPeak yield 0 natural forage unless skilled!
                        };
                        let winter_penalty: u16 = if is_winter && is_blizzard {
                            3
                        } else if is_winter {
                            2
                        } else {
                            0
                        };
                        let deer_bonus = if world
                            .deer_herds
                            .iter()
                            .any(|d| chebyshev_dist(d.tile, cur_tile) <= 4)
                        {
                            3
                        } else {
                            0
                        };
                        let yield_days = (terrain_bonus + (foraging as u16 / 22) + deer_bonus)
                            .saturating_sub(winter_penalty);
                        if yield_days > 0 {
                            mission.rations_days = mission.rations_days.saturating_add(yield_days).min(20);
                            let gain_foraging = world.rng.chance_pct(18);
                            if let Some(p) = world.person_mut(pid) {
                                p.hunger = p.hunger.max(80);
                                p.thirst = p.thirst.max(80);
                                if gain_foraging {
                                    p.skills.foraging = p.skills.foraging.saturating_add(1).min(100);
                                }
                            }
                        }
                    }
                }

                // Mounted travelers & Cobblestone/Paved Highways travel much faster (essential on Vast/Colossal maps!)
                let is_mounted = world
                    .person(pid)
                    .is_some_and(|p| p.cooldowns.contains_key("mounted_steed"));
                let cur_terrain = world.tile(cur_tile.0, cur_tile.1).terrain;
                let road_tier = world.tile(cur_tile.0, cur_tile.1).road;
                let base_steps: usize = match road_tier {
                    crate::types::RoadTier::PavedHighway => 2,
                    crate::types::RoadTier::Cobble if matches!(phase, DayPhase::Dawn | DayPhase::Day) => 2,
                    _ => 1,
                };
                let max_steps: usize = if cur_terrain == TerrainKind::Jungle
                    && road_tier == crate::types::RoadTier::None
                {
                    1
                } else if is_mounted {
                    (base_steps + 1 + if world.width >= 512 { 1 } else { 0 }).min(4)
                } else {
                    base_steps
                };
                let mut recent = world
                    .person(pid)
                    .map(|p| p.walk_path.clone())
                    .unwrap_or_default();
                let prev_dist = chebyshev_dist(cur_tile, mission.target_tile);
                let mut stepped = false;
                let mut replanned_this_tick = false;
                for _ in 0..max_steps {
                    if chebyshev_dist(cur_tile, mission.target_tile) <= 1 {
                        break;
                    }
                    let mut step_ok = false;
                    while let Some(&next_wp) = mission.path.first() {
                        if next_wp == cur_tile {
                            mission.path.remove(0);
                            continue;
                        }
                        if chebyshev_dist(cur_tile, next_wp) <= 1
                            && is_strictly_walkable(world, next_wp.0, next_wp.1)
                            && exiled_from.is_none_or(|bf| !is_inside_town_perimeter(world, bf, next_wp))
                        {
                            cur_tile = mission.path.remove(0);
                            step_ok = true;
                        } else {
                            mission.path.clear();
                        }
                        break;
                    }
                    if !step_ok {
                        // Immediately replan road-aware A* on a fresh pathless mission (`recent.is_empty()`)
                        // or every 4 Dawns (avoiding per-phase A* spam on unreachable targets)!
                        if !replanned_this_tick
                            && mission.path.is_empty()
                            && chebyshev_dist(cur_tile, mission.target_tile) > 2
                            && (recent.is_empty()
                                || (phase == DayPhase::Dawn && world.clock.total_days.is_multiple_of(4)))
                        {
                            replanned_this_tick = true;
                            if let Some(replan) =
                                crate::topology::find_land_route(world, cur_tile, mission.target_tile)
                            {
                                if replan.len() >= 2 {
                                    mission.path = replan;
                                    if mission.path.first() == Some(&cur_tile) {
                                        mission.path.remove(0);
                                    }
                                    if let Some(&wp) = mission.path.first() {
                                        if chebyshev_dist(cur_tile, wp) <= 1
                                            && is_strictly_walkable(world, wp.0, wp.1)
                                            && exiled_from.is_none_or(|bf| !is_inside_town_perimeter(world, bf, wp))
                                        {
                                            cur_tile = mission.path.remove(0);
                                            step_ok = true;
                                        }
                                    }
                                }
                            }
                        }
                        if !step_ok {
                            if let Some(next) = step_one_land_tile_avoiding(
                                world,
                                cur_tile,
                                mission.target_tile,
                                false,
                                exiled_from,
                                &recent,
                            ) {
                                cur_tile = next;
                                step_ok = true;
                            }
                        }
                    }
                    if step_ok {
                        stepped = true;
                        if recent.last() != Some(&cur_tile) {
                            if recent.len() >= 24 {
                                recent.remove(0);
                            }
                            recent.push(cur_tile);
                        }
                    } else {
                        break;
                    }
                }
                if let Some(p) = world.person_mut(pid) {
                    p.walk_path = recent;
                }

                // Real Road Bandit Ambush & Robbery Risk for traveling pilgrims, scholars, envoys & delvers!
                if phase == DayPhase::Day && maybe_bandit_ambush_traveler(world, pid, cur_tile, &mut mission) {
                    continue;
                }

                let new_dist = chebyshev_dist(cur_tile, mission.target_tile);

                // En-route discoveries: LandExplore scouts record spotted towns locally and MUST
                // walk home before origin_town.known_towns is updated (no telepathic caravans!).
                let mut discovered_first_contact = false;
                if phase == DayPhase::Dawn || (stepped && mission.kind == FieldMissionKind::LandExplore) {
                    let defer_contact = mission.kind == FieldMissionKind::LandExplore;
                    discovered_first_contact = record_en_route_discoveries(
                        world,
                        pid,
                        mission.origin_town,
                        cur_tile,
                        defer_contact,
                        &mut mission.discovered_towns,
                    );
                }

                // If an outbound AI LandExplore scout made first contact, flip them to walk home with word!
                // Never hijack an inhabited player's explicit `WalkToTile` destination mid-journey.
                if discovered_first_contact
                    && mission.kind == FieldMissionKind::LandExplore
                    && !mission.returning_home
                    && world.inhabited_person != Some(pid)
                {
                    let origin_center = world
                        .town(mission.origin_town)
                        .filter(|t| t.alive)
                        .map(|t| find_nearest_walkable_land(world, t.center))
                        .unwrap_or(cur_tile);
                    mission.returning_home = true;
                    mission.target_tile = origin_center;
                    mission.path =
                        crate::topology::find_land_route(world, cur_tile, origin_center)
                            .unwrap_or_default();
                }

                // Bounded mission & delve safeguard (4-12 days on site): NEVER freeze on a river/site tile!
                let stuck_against_barrier = new_dist >= prev_dist && prev_dist > 2 && !stepped;
                let is_delve = matches!(
                    mission.kind,
                    FieldMissionKind::MythicDelve(_) | FieldMissionKind::RuinDelve(_)
                );
                let timed_out_delve = is_delve && !mission.returning_home && mission.rations_days <= 12;

                if let Some(p) = world.person_mut(pid) {
                    p.prev_tile = p.tile;
                    p.tile = cur_tile;
                    p.activity = ActivityMode::InFieldMission {
                        mission: mission.clone(),
                    };
                }

                // Arrival handling: returning_home only finishes upon physically reaching origin_town (<= 2 tiles)!
                if mission.returning_home {
                    let origin_alive = world.town(mission.origin_town).is_some_and(|t| t.alive);
                    if new_dist <= 2 || !origin_alive || (stuck_against_barrier && mission.rations_days <= 4) {
                        if origin_alive && !mission.discovered_towns.is_empty() {
                            for other in &mission.discovered_towns {
                                if *other != mission.origin_town
                                    && world.town(*other).is_some_and(|t| t.alive)
                                {
                                    let already_known = world
                                        .town(mission.origin_town)
                                        .is_some_and(|t| t.known_towns.contains(other));
                                    if !already_known {
                                        crate::diplomacy::handle_first_contact(
                                            world,
                                            mission.origin_town,
                                            *other,
                                            Some(pid),
                                        );
                                        world.counters.physical_first_contacts =
                                            world.counters.physical_first_contacts.saturating_add(1);
                                    }
                                    exchange_carrier_intel(world, mission.origin_town, *other);
                                }
                            }
                        }
                        let returned_mount = world.person_mut(pid).is_some_and(|p| {
                            p.cooldowns.remove("hired_escort");
                            p.cooldowns.remove("mounted_steed").is_some()
                        });
                        if returned_mount {
                            if let Some(ot) = world.town_mut(mission.origin_town) {
                                if ot.alive {
                                    ot.stockpiles[GoodKind::Horses as usize] =
                                        ot.stockpiles[GoodKind::Horses as usize].saturating_add(1);
                                }
                            }
                        }
                        let safe = safe_town_tile(world, mission.origin_town);
                        if let Some(p) = world.person_mut(pid) {
                            p.prev_tile = p.tile;
                            p.tile = if new_dist <= 2 { cur_tile } else { safe };
                            p.walk_path.clear();
                            p.carrying = CarryKind::None;
                            p.activity = ActivityMode::InTown {
                                task: TownTask::Idle,
                            };
                        }
                    }
                } else if (if world.inhabited_person == Some(pid)
                    && mission.kind == FieldMissionKind::LandExplore
                {
                    new_dist == 0
                } else {
                    new_dist <= 2
                }) || timed_out_delve
                    || (stuck_against_barrier && mission.rations_days <= 15)
                {
                    handle_mission_arrival(world, pid, mission);
                }
            }
            ActivityMode::WildernessExile {
                banished_from,
                mut camp_tile,
            } => {
                // Guarantee exile is never in banishing town's resident list and stays strictly outside its walls/core.
                if let Some(bt) = world.town_mut(banished_from) {
                    bt.residents.retain(|&id| id != pid);
                }
                let too_close = world.town(banished_from).is_some_and(|t| {
                    t.alive
                        && chebyshev_dist(camp_tile, t.center)
                            < crate::politics::town_camp_exclusion_radius(t)
                });
                if too_close
                    || is_inside_town_perimeter(world, banished_from, camp_tile)
                    || !is_strictly_walkable(world, camp_tile.0, camp_tile.1)
                {
                    camp_tile = find_outside_town_walkable_tile(world, banished_from, 3);
                }

                // Real wilderness survival: foraging scales with Foraging skill, terrain & season.
                let t_kind = world.tile(camp_tile.0, camp_tile.1).terrain;
                let forage_chance: u32 = match t_kind {
                    TerrainKind::FertileFloodplain
                    | TerrainKind::Forest
                    | TerrainKind::DenseDeepwoods
                    | TerrainKind::Jungle
                    | TerrainKind::Oasis => 72u32,
                    TerrainKind::Plains
                    | TerrainKind::Steppe
                    | TerrainKind::Savanna
                    | TerrainKind::Hills => 58u32,
                    TerrainKind::Taiga => 50u32,
                    _ => 42u32,
                }
                .saturating_add((foraging as u32) / 3)
                .saturating_sub(if is_winter { 18u32 } else { 0u32 })
                .clamp(25, 95);
                let forage_ok = phase == DayPhase::Day && world.rng.chance_pct(forage_chance);
                let gain_forage_skill = forage_ok && world.rng.chance_pct(15);

               let inhabited_person = world.inhabited_person;
let mut died_of_exposure = false;
if let Some(p) = world.person_mut(pid) {
                    p.tile = camp_tile;
                    match phase {
                        DayPhase::Night => {
                            p.energy = p.energy.saturating_add(30).min(95);
                            p.hunger = p.hunger.saturating_sub(5);
                            p.thirst = p.thirst.saturating_sub(5);
                        }
                        DayPhase::Day => {
                            p.energy = p.energy.saturating_sub(10).max(20);
                            if forage_ok {
                                p.hunger = p.hunger.saturating_add(28).min(95);
                                p.thirst = p.thirst.saturating_add(28).min(95);
                                if gain_forage_skill {
                                    p.skills.foraging = p.skills.foraging.saturating_add(1).min(100);
                                }
                            } else {
                                p.hunger = p.hunger.saturating_sub(8);
                                p.thirst = p.thirst.saturating_sub(8);
                            }
                        }
                        _ => {
                            p.hunger = p.hunger.saturating_sub(3);
                            p.thirst = p.thirst.saturating_sub(3);
                        }
                    }
                    if (is_winter && is_blizzard && p.hunger < 30) || p.hunger == 0 || p.thirst == 0 {
                        p.health = p.health.saturating_sub(if is_blizzard { 6 } else { 3 });
                       if p.health == 0 && Some(pid) != inhabited_person {
                            died_of_exposure = true;
                        }
                    } else if p.hunger >= 60 && p.thirst >= 60 {
                        p.health = p.health.saturating_add(1).min(100);
                    }
                    p.activity = ActivityMode::WildernessExile {
                        banished_from,
                        camp_tile,
                    };
                }
                if died_of_exposure {
                    crate::people::on_person_died(world, pid, DeathCause::WinterExposure);
                    continue;
                }

                // Periodically check if another reachable known town exists on the same landmass to seek refuge.
                if phase == DayPhase::Dawn && world.rng.chance_pct(10) {
                    let my_lm = world
                        .topology
                        .landmass_id
                        .get(world.tile_idx(camp_tile.0, camp_tile.1))
                        .copied()
                        .unwrap_or(0);
                    let banned_realm = world.town_locks.realm_exiles.get(&pid).copied();
                    let refuge = world.towns.iter().find(|t| {
                        t.alive
                            && t.id != banished_from
                            && banned_realm.is_none_or(|br| {
                                crate::titles::top_liege(world, t.barony_title) != br
                            })
                            && t.under_siege.is_none()
                            && !t.gates_quarantined
                            && (my_lm == 0 || t.landmass_id == my_lm)
                            && world
                                .town(banished_from)
                                .is_some_and(|bt| bt.known_towns.contains(&t.id))
                    });
                    if let Some(dest) = refuge {
                        let dest_id = dest.id;
                        let dest_center = dest.center;
                        start_field_mission(
                            world,
                            pid,
                            FieldMissionKind::ExileRefuge(dest_id),
                            banished_from,
                            dest_center,
                            None,
                        );
                    }
                }
            }
            _ => {}
        }
    }

    world.field_traveler_cache = active_indices;

    // 3. Authoritative Exile & Outlaw Property Integrity Guard (reuses the single pass above!).
    for oid in outlaw_prop_strips {
        crate::politics::strip_outlaw_properties(world, oid);
    }
    for (pid, bt) in exile_checks {
        enforce_exile_integrity_for_person(world, pid, bt);
    }
}

/// Guarantees a living exiled person is never in `banished_from.residents`,
/// `InTown` at `banished_from`, retaining properties in the banishing town/realm,
/// or standing within `town_camp_exclusion_radius(banished_from)`.
pub(crate) fn enforce_exile_integrity_for_person(world: &mut SimWorld, pid: PersonId, bt: TownId) {
    let Some((alive, is_outlaw, has_any_prop)) = world.person(pid).map(|p| {
        (
            p.alive,
            matches!(
                p.role,
                SocialRole::Outcast {
                    kind: OutcastKind::Outlaw
                }
            ),
            p.home_property.is_some() || !p.owned_properties.is_empty(),
        )
    }) else {
        return;
    };
    if !alive {
        return;
    }
    if has_any_prop {
        if is_outlaw {
            crate::politics::strip_outlaw_properties(world, pid);
        } else {
            let banned_realm = crate::titles::town_top_realm(world, bt);
            let mut banned_towns: Vec<TownId> = banned_realm
                .map(|r| crate::titles::realm_towns(world, r))
                .unwrap_or_default();
            if !banned_towns.contains(&bt) {
                banned_towns.push(bt);
            }
            let mut forfeit: Vec<crate::id::PropertyId> = Vec::new();
            for prop in &mut world.properties {
                if banned_towns.contains(&prop.town_id) {
                    prop.tenants.retain(|&id| id != pid);
                    prop.apprentices.retain(|&id| id != pid);
                    if prop.owner_id == Some(pid) {
                        prop.owner_id = None;
                        forfeit.push(prop.id);
                    }
                }
            }
            let drop_home = world
                .person(pid)
                .and_then(|p| p.home_property)
                .is_some_and(|hp| {
                    world
                        .properties
                        .get(hp.index())
                        .is_none_or(|pr| banned_towns.contains(&pr.town_id))
                });
            if let Some(p) = world.person_mut(pid) {
                if !forfeit.is_empty() {
                    p.owned_properties.retain(|id| !forfeit.contains(id));
                }
                if drop_home {
                    p.home_property = None;
                }
            }
        }
    }
    if let Some(t) = world.town_mut(bt) {
        t.residents.retain(|&id| id != pid);
    }
    if let Some(ActivityMode::WildernessExile { banished_from, .. }) =
        world.person(pid).map(|p| p.activity.clone())
    {
        if banished_from != bt {
            if let Some(t) = world.town_mut(banished_from) {
                t.residents.retain(|&id| id != pid);
            }
        }
    }
    let needs_relocate = world.person(pid).is_some_and(|p| {
        let in_banished_town =
            matches!(p.activity, ActivityMode::InTown { .. }) && p.home_town == bt;
        let too_close = world.town(bt).is_some_and(|t| {
            t.alive && chebyshev_dist(p.tile, t.center) < crate::politics::town_camp_exclusion_radius(t)
        });
        in_banished_town || too_close
    });
    if needs_relocate {
        let mut camp = find_outside_town_walkable_tile(world, bt, 4);
        let is_too_close_to_bt = |world: &SimWorld, pos: (u16, u16)| -> bool {
            world.town(bt).is_some_and(|t| {
                t.alive && chebyshev_dist(pos, t.center) < crate::politics::town_camp_exclusion_radius(t)
            })
        };
        if is_too_close_to_bt(world, camp) {
            let alt_ids: Vec<TownId> = world
                .towns
                .iter()
                .filter(|t| t.alive && t.id != bt)
                .map(|t| t.id)
                .collect();
            for alt_id in alt_ids {
                let cand = find_outside_town_walkable_tile(world, alt_id, 2);
                if !is_too_close_to_bt(world, cand) {
                    camp = cand;
                    break;
                }
            }
        }
        // Final tiny-island safety: guarantee `camp` is NEVER within `<= 3` tiles of `bt.center`
        if world
            .town(bt)
            .is_some_and(|t| t.alive && chebyshev_dist(camp, t.center) <= 3)
        {
            if let Some(bt_center) = world.town(bt).map(|t| t.center) {
                'scan: for y in 0..world.height {
                    for x in 0..world.width {
                        if chebyshev_dist((x, y), bt_center) >= 6
                            && crate::topology::is_passable_on_foot(world, x, y)
                        {
                            camp = (x, y);
                            break 'scan;
                        }
                    }
                }
            }
        }
        let mut needs_cache_reg = false;
        if let Some(p) = world.person_mut(pid) {
            p.prev_tile = camp;
            p.tile = camp;
            p.walk_path.clear();
            p.walk_target = None;
            if matches!(p.activity, ActivityMode::InTown { .. }) && p.home_town == bt {
                p.activity = ActivityMode::WildernessExile {
                    banished_from: bt,
                    camp_tile: camp,
                };
                needs_cache_reg = true;
            } else if let ActivityMode::WildernessExile { camp_tile, .. } = &mut p.activity {
                *camp_tile = camp;
                needs_cache_reg = true;
            }
        }
        if needs_cache_reg {
            register_field_traveler(world, pid);
        }
    }
}

fn find_nearby_hospitable_town(
    world: &SimWorld,
    tile: (u16, u16),
    exiled_from: Option<TownId>,
) -> Option<TownId> {
    world
        .towns
        .iter()
        .find(|t| {
            t.alive
                && Some(t.id) != exiled_from
                && t.under_siege.is_none()
                && !t.gates_quarantined
                && chebyshev_dist(t.center, tile) <= 6
        })
        .map(|t| t.id)
}

/// Carrier-driven bidirectional town intelligence & contact exchange when a physical traveler arrives.
pub fn exchange_carrier_intel(world: &mut SimWorld, town_a: TownId, town_b: TownId) {
    if town_a == town_b {
        return;
    }
    let (Some(a_alive), Some(b_alive)) = (
        world.town(town_a).map(|t| t.alive),
        world.town(town_b).map(|t| t.alive),
    ) else {
        return;
    };
    if !a_alive || !b_alive {
        return;
    }

    let year = world.clock.year;
    let a_realm = world
        .town(town_a)
        .map(|t| crate::titles::top_liege(world, t.barony_title));
    let b_realm = world
        .town(town_b)
        .map(|t| crate::titles::top_liege(world, t.barony_title));
    let a_ruler = a_realm.and_then(|r| world.title(r)).and_then(|t| t.holder);
    let b_ruler = b_realm.and_then(|r| world.title(r)).and_then(|t| t.holder);
    let a_war = a_realm.is_some_and(|r| world.active_wars.iter().any(|w| w.involves(r)));
    let b_war = b_realm.is_some_and(|r| world.active_wars.iter().any(|w| w.involves(r)));
    let a_plague = world.town(town_a).is_some_and(|t| t.plague_id.is_some());
    let b_plague = world.town(town_b).is_some_and(|t| t.plague_id.is_some());

    if let Some(ta) = world.town_mut(town_a) {
        ta.known_towns.insert(town_b);
        ta.intel.insert(
            town_b,
            IntelRecord {
                target_town: town_b,
                last_updated_year: year,
                last_known_ruler: b_ruler,
                last_known_realm: b_realm,
                last_known_at_war: b_war,
                last_known_plague: b_plague,
                is_rumor_only: false,
            },
        );
    }
    if let Some(tb) = world.town_mut(town_b) {
        tb.known_towns.insert(town_a);
        tb.intel.insert(
            town_a,
            IntelRecord {
                target_town: town_a,
                last_updated_year: year,
                last_known_ruler: a_ruler,
                last_known_realm: a_realm,
                last_known_at_war: a_war,
                last_known_plague: a_plague,
                is_rumor_only: false,
            },
        );
    }
}

fn record_en_route_discoveries(
    world: &mut SimWorld,
    person_id: PersonId,
    origin_town: TownId,
    tile: (u16, u16),
    defer_contact: bool,
    discovered_towns: &mut Vec<TownId>,
) -> bool {
    // First-sighting terrain discovery chronicle (shared with `people.rs`).
    crate::people::record_terrain_discovery(world, person_id, tile);

    // Region first-discovery chronicle alert.
    let region_id = world.tile(tile.0, tile.1).region_id;
    if let Some(region) = world.regions.get_mut(region_id.index()) {
        if region.discovered_year.is_none() {
            region.discovered_year = Some(world.clock.year);
            region.discovered_by = Some(person_id);
            let rname = region.name.clone();
            let pname = world.full_name(person_id);
            crate::chronicle::log_chronicle(
                world,
                ChronicleCategory::Founding,
                false,
                format!("{} charted {}", pname, rname),
                "Field explorers mapped a previously uncharted geographic region.".to_string(),
                Some(origin_town),
                Some(tile),
                vec![person_id],
                None,
            );
        }
    }

    // Nearby town discovery -> Physical First Contact + bidirectional carrier intel + visited_towns!
    let mut made_first_contact = false;
    let nearby_towns: Vec<TownId> = world
        .towns
        .iter()
        .filter(|t| t.alive && chebyshev_dist(t.center, tile) <= 6)
        .map(|t| t.id)
        .collect();
    for other in nearby_towns {
        if let Some(ot) = world.town(other) {
            if chebyshev_dist(ot.center, tile) <= 4 {
                if let Some(p) = world.person_mut(person_id) {
                    p.visited_towns.insert(other);
                }
            }
        }
        if other == origin_town {
            continue;
        }
        let already_known = world
            .town(origin_town)
            .is_some_and(|t| t.known_towns.contains(&other));
        if defer_contact {
            if !already_known && !discovered_towns.contains(&other) {
                discovered_towns.push(other);
                made_first_contact = true;
            }
        } else {
            if !already_known {
                crate::diplomacy::handle_first_contact(world, origin_town, other, Some(person_id));
                world.counters.physical_first_contacts =
                    world.counters.physical_first_contacts.saturating_add(1);
                made_first_contact = true;
            }
            exchange_carrier_intel(world, origin_town, other);
        }
    }

    // Chart promising inland colony/outpost sites (prioritizing missing Iron/Salt/Horses; Border Fortresses strictly inland!)
    if world.in_bounds(tile.0 as i32, tile.1 as i32) && world.tile(tile.0, tile.1).terrain.is_habitable() {
        let chart_cap = if world.width >= 512 { 10 } else { 6 };
        let min_sp = world.rules.map_size.min_town_spacing().max(crate::types::MIN_TOWN_SPACING);
        let can_chart_more = world
            .town(origin_town)
            .is_some_and(|t| t.charted_inland_sites.len() < chart_cap);
        let far_from_towns = can_chart_more
            && world.towns.iter().all(|t| {
                !t.alive || chebyshev_dist(t.center, tile) >= min_sp
            });
        if far_from_towns {
            let mut near_ocean = false;
            let mut near_river = false;
            let mut near_pass = false;
            for dy in -5i32..=5 {
                for dx in -5i32..=5 {
                    let nx = tile.0 as i32 + dx;
                    let ny = tile.1 as i32 + dy;
                    if !world.in_bounds(nx, ny) {
                        continue;
                    }
                    let tt = world.tile(nx as u16, ny as u16).terrain;
                    if matches!(tt, TerrainKind::DeepOcean | TerrainKind::ShallowWater) {
                        near_ocean = true;
                    } else if dx.abs() <= 2 && dy.abs() <= 2 {
                        if tt == TerrainKind::River {
                            near_river = true;
                        } else if tt == TerrainKind::MountainPass {
                            near_pass = true;
                        }
                    }
                }
            }
            let already_charted = world.town(origin_town).is_some_and(|t| {
                t.charted_inland_sites
                    .iter()
                    .any(|&(sx, sy, _)| chebyshev_dist((sx, sy), tile) < 10)
            });
            if !already_charted {
                let tinfo = world.tile(tile.0, tile.1);
                let near_mythic = world
                    .mythic_sites
                    .iter()
                    .any(|s| chebyshev_dist(s.tile, tile) <= 8);
                let origin_realm = world
                    .town(origin_town)
                    .map(|t| crate::titles::top_liege(world, t.barony_title));
                let origin_has_faith = world.town(origin_town).is_some_and(|t| t.faith_id.is_some());
                let near_foreign_border = origin_realm.is_some_and(|my_r| {
                    world.towns.iter().any(|t| {
                        t.alive
                            && crate::titles::top_liege(world, t.barony_title) != my_r
                            && chebyshev_dist(t.center, tile) <= 30
                    })
                });
                let (needs_iron, needs_salt, needs_horses) = world
                    .town(origin_town)
                    .map(|t| {
                        (
                            !t.regional_goods.contains(&GoodKind::IronOre),
                            !t.regional_goods.contains(&GoodKind::Salt),
                            !t.regional_goods.contains(&GoodKind::Horses),
                        )
                    })
                    .unwrap_or((false, false, false));
                let supplies_missing_good = (needs_iron
                    && (tinfo.ore_richness >= 40 || tinfo.terrain == TerrainKind::Hills))
                    || (needs_salt
                        && matches!(tinfo.terrain, TerrainKind::SaltFlat | TerrainKind::Marsh))
                    || (needs_horses
                        && matches!(
                            tinfo.terrain,
                            TerrainKind::Steppe | TerrainKind::Oasis | TerrainKind::Savanna
                        ));
                let site_hash = (tile.0 as u32 * 31) ^ (tile.1 as u32 * 17) ^ origin_town.0;
                let site_origin = if supplies_missing_good {
                    FoundingOrigin::ResourceOutpost
                } else if !near_ocean && (near_pass || near_foreign_border) {
                    // Royal Border Fortresses stay strictly inland (never coastal!)
                    FoundingOrigin::RoyalBorderFortress
                } else if near_ocean || near_river || tinfo.road != crate::types::RoadTier::None {
                    FoundingOrigin::TradeOutpost
                } else if near_mythic
                    || (origin_has_faith
                        && matches!(
                            tinfo.terrain,
                            TerrainKind::Hills | TerrainKind::Forest | TerrainKind::DenseDeepwoods
                        )
                        && site_hash.is_multiple_of(3))
                {
                    FoundingOrigin::MonasticShrine
                } else if tinfo.ore_richness >= 35
                    || matches!(
                        tinfo.terrain,
                        TerrainKind::Hills
                            | TerrainKind::DenseDeepwoods
                            | TerrainKind::Taiga
                            | TerrainKind::Jungle
                    )
                {
                    FoundingOrigin::ResourceOutpost
                } else {
                    FoundingOrigin::OvercrowdedColony
                };
                if let Some(ot) = world.town_mut(origin_town) {
                    ot.charted_inland_sites.push((tile.0, tile.1, site_origin));
                }
            }
        }
    }

    // Nearby Mythic Site discovery + causal Chronicle log!
    let mut discovered_sites: Vec<(String, (u16, u16))> = Vec::new();
    for site in &mut world.mythic_sites {
        if !site.discovered && chebyshev_dist(site.tile, tile) <= 6 {
            site.discovered = true;
            discovered_sites.push((site.kind.name().to_string(), site.tile));
        }
    }
    if !discovered_sites.is_empty() {
        let pname = world.full_name(person_id);
        let tname = world
            .town(origin_town)
            .map(|t| t.name.clone())
            .unwrap_or_else(|| "the frontier".to_string());
        for (sname, stile) in discovered_sites {
            let rname = world
                .regions
                .get(world.tile(stile.0, stile.1).region_id.index())
                .map(|r| r.name.clone())
                .unwrap_or_else(|| "the wilds".to_string());
            crate::chronicle::log_chronicle(
                world,
                ChronicleCategory::Mystic,
                true,
                format!("{} of {} discovered {} in {}", pname, tname, sname, rname),
                "Physical field scouts came upon an ancient site of power.".to_string(),
                Some(origin_town),
                Some(stile),
                vec![person_id],
                None,
            );
        }
    }
    made_first_contact
}

fn handle_mission_arrival(world: &mut SimWorld, pid: PersonId, mission: FieldMission) {
    match mission.kind {
        FieldMissionKind::MythicDelve(site_id) => {
            crate::mystic::resolve_site_delve(world, pid, site_id, mission.sponsor_id);
            return_traveler_home(world, pid, mission.origin_town);
        }
        FieldMissionKind::RuinDelve(ruin_id) => {
            crate::mystic::resolve_ruin_delve(world, pid, ruin_id, mission.sponsor_id);
            return_traveler_home(world, pid, mission.origin_town);
        }
        FieldMissionKind::Pilgrimage(dest_town) => {
            exchange_carrier_intel(world, mission.origin_town, dest_town);
            // Conserved pilgrim offering transferred directly into the host Faith's treasury!
            if let Some(dest_faith) = world.town(dest_town).and_then(|t| t.faith_id) {
                let donated = world
                    .person_mut(pid)
                    .map(|p| {
                        let give = (p.wealth / 4).min(12);
                        if p.wealth >= 6 && give >= 2 {
                            p.wealth -= give;
                            give
                        } else {
                            0
                        }
                    })
                    .unwrap_or(0);
                if donated > 0 {
                    let e = world
                        .economy_ledger
                        .faith_treasuries
                        .entry(dest_faith)
                        .or_insert(0);
                    *e = (*e).saturating_add(donated);
                }
            }
            if let Some(p) = world.person_mut(pid) {
                p.stress = p.stress.saturating_sub(20);
                p.prestige += 8;
            }
            // Missionary / Pilgrim arrival hook: clergy pilgrims can warm/spread faith & nudge ProphetSchism arcs
            if world.person(pid).is_some_and(|p| matches!(p.role, SocialRole::Clergy { .. })) {
                crate::arcs::arc_action_nudge(
                    world,
                    pid,
                    crate::types::StoryArcKind::ProphetSchism,
                    10,
                );
            }
            // Penitent pilgrimage can lift a bloodline curse!
            let has_curse = world
                .person(pid)
                .and_then(|p| p.bloodline)
                .and_then(|bid| world.bloodlines.get(bid.index()))
                .is_some_and(|b| b.kind.is_curse() && b.lifted_year.is_none());
            if has_curse {
                crate::mystic::lift_bloodline_curse(world, pid, "a Penitent Pilgrimage");
            }
            return_traveler_home(world, pid, mission.origin_town);
        }
        FieldMissionKind::Tournament(dest_town) => {
            exchange_carrier_intel(world, mission.origin_town, dest_town);
            if let Some(p) = world.person_mut(pid) {
                p.skills.combat = p.skills.combat.saturating_add(2).min(100);
                p.prestige += 12;
                p.stress = p.stress.saturating_sub(12);
            }
            crate::arcs::arc_action_nudge(
                world,
                pid,
                crate::types::StoryArcKind::BorderWarden,
                8,
            );
            return_traveler_home(world, pid, mission.origin_town);
        }
        FieldMissionKind::DiplomaticEnvoy => {
            // Check if this traveler is a Physical Traveling Scholar carrying a tech manuscript!
            if let Some((tech, manuscript_dest)) =
                world.economy_ledger.scholar_manuscripts.remove(&pid)
            {
                if world.town(manuscript_dest).is_some_and(|t| t.alive) {
                    exchange_carrier_intel(world, mission.origin_town, manuscript_dest);
                    crate::tech::grant_experiential_tech_progress(world, manuscript_dest, tech, 240);
                    if let Some(p) = world.person_mut(pid) {
                        p.skills.scholarship = p.skills.scholarship.saturating_add(2).min(100);
                        p.prestige += 10;
                    }
                    let sname = world.full_name(pid);
                    let dname = world
                        .town(manuscript_dest)
                        .map(|t| t.name.clone())
                        .unwrap_or_default();
                    let dtile = world.town(manuscript_dest).map(|t| t.center);
                    crate::chronicle::log_chronicle(
                        world,
                        ChronicleCategory::Tech,
                        false,
                        format!(
                            "Scholar {} delivered the {} manuscript to {}",
                            sname,
                            tech.label(),
                            dname
                        ),
                        "Physical scholarly exchange accelerated research at the host town.".to_string(),
                        Some(manuscript_dest),
                        dtile,
                        vec![pid],
                        None,
                    );
                }
                return_traveler_home(world, pid, mission.origin_town);
                return;
            }
            let target_town = world
                .towns
                .iter()
                .filter(|t| t.alive && chebyshev_dist(t.center, mission.target_tile) <= 5)
                .map(|t| t.id)
                .next();
            if let Some(dt) = target_town {
                exchange_carrier_intel(world, mission.origin_town, dt);
                // Wave 6 PendingProposal envoy hook: resolve real diplomatic proposal on physical arrival!
                if let (Some(proposal), Some(target_realm)) =
                    (mission.pending_proposal, mission.target_realm)
                {
                    let _ = crate::diplomacy::resolve_envoy_proposal(
                        world,
                        pid,
                        mission.origin_town,
                        dt,
                        proposal,
                        target_realm,
                    );
                }
                // Envoy warms relations between the two towns' barony/realm rulers.
                let r_a = world
                    .town(mission.origin_town)
                    .map(|t| crate::titles::top_liege(world, t.barony_title))
                    .and_then(|tid| world.title(tid))
                    .and_then(|t| t.holder);
                let r_b = world
                    .town(dt)
                    .map(|t| crate::titles::top_liege(world, t.barony_title))
                    .and_then(|tid| world.title(tid))
                    .and_then(|t| t.holder);
                if let (Some(ra), Some(rb)) = (r_a, r_b) {
                    if ra != rb {
                        let expires = Some(world.clock.year + 10);
                        if let Some(pb) = world.person_mut(rb) {
                            pb.opinion_modifiers.entry(ra).or_default().push(
                                crate::types::OpinionModifier {
                                    label: "Diplomatic Envoy".to_string(),
                                    value: 10,
                                    expires_year: expires,
                                },
                            );
                        }
                    }
                }
            }
            return_traveler_home(world, pid, mission.origin_town);
        }
        FieldMissionKind::RefugeeFlight(dest_town) | FieldMissionKind::ExileRefuge(dest_town) => {
            let exiled_from = world.person(pid).and_then(|p| p.exiled_from);
            let can_settle = Some(dest_town) != exiled_from
                && world
                    .town(dest_town)
                    .is_some_and(|t| t.alive && t.under_siege.is_none());
            if can_settle {
                // Carrier plague check from origin town!
                if let Some(plague_id) = world.town(mission.origin_town).and_then(|t| t.plague_id) {
                    crate::plague::expose_town_to_plague(world, dest_town, plague_id, "fleeing refugees");
                }
                // Skilled Refugee Brain Drain: transfer up to 2 techs from origin town!
                let brain_drain_techs: Vec<TechId> = {
                    let is_skilled = world.person(pid).is_some_and(|p| {
                        matches!(p.role, SocialRole::Burgher { .. })
                            || p.skills.crafting >= 35
                            || p.skills.scholarship >= 35
                    });
                    if is_skilled {
                        let orig = world.town(mission.origin_town).map(|t| t.known_techs.clone());
                        let dest = world.town(dest_town).map(|t| t.known_techs.clone());
                        if let (Some(o), Some(d)) = (orig, dest) {
                            o.difference(&d).copied().take(2).collect()
                        } else {
                            Vec::new()
                        }
                    } else {
                        Vec::new()
                    }
                };
                if !brain_drain_techs.is_empty() {
                    let dest_name = world
                        .town(dest_town)
                        .map(|t| t.name.clone())
                        .unwrap_or_else(|| "a sanctuary town".to_string());
                    let person_name = world.full_name(pid);
                    let tech_labels: Vec<&str> =
                        brain_drain_techs.iter().map(|t| t.label()).collect();
                    if let Some(dt) = world.town_mut(dest_town) {
                        for tech in &brain_drain_techs {
                            dt.known_techs.insert(*tech);
                            dt.tech_progress.insert(*tech, 1000);
                        }
                    }
                    // Spark Refugee Renaissance in host town!
                    crate::tech::spark_refugee_renaissance(world, dest_town, pid);
                    crate::chronicle::log_chronicle(
                        world,
                        ChronicleCategory::Tech,
                        false,
                        format!(
                            "Refugee {} brought {} to {}",
                            person_name,
                            tech_labels.join(" & "),
                            dest_name
                        ),
                        "Skilled artisans and scholars fleeing upheaval carried their lore to welcoming gates.".to_string(),
                        Some(dest_town),
                        None,
                        vec![pid],
                        None,
                    );
                }

                // Carrier tech exposure from refugees & exiles arriving at host town!
                crate::tech::grant_carrier_tech_exposure(world, mission.origin_town, dest_town, 60);
                if matches!(mission.kind, FieldMissionKind::ExileRefuge(_)) {
                    crate::arcs::arc_action_nudge(
                        world,
                        pid,
                        crate::types::StoryArcKind::ExiledPretender,
                        14,
                    );
                } else if world.person(pid).is_some_and(|p| matches!(p.role, SocialRole::Burgher { .. })) {
                    crate::arcs::arc_action_nudge(
                        world,
                        pid,
                        crate::types::StoryArcKind::MasterDefection,
                        14,
                    );
                }
                // Relocate person cleanly into destination town's resident bucket.
                if let Some(old_town) = world.person(pid).map(|p| p.home_town) {
                    if let Some(ot) = world.town_mut(old_town) {
                        ot.residents.retain(|&id| id != pid);
                    }
                }
                let dest_center = safe_town_tile(world, dest_town);
                if let Some(dt) = world.town_mut(dest_town) {
                    if !dt.residents.contains(&pid) {
                        dt.residents.push(pid);
                    }
                }
                if let Some(p) = world.person_mut(pid) {
                    p.home_town = dest_town;
                    p.workplace = None;
                    p.tile = dest_center;
                    p.activity = ActivityMode::InTown {
                        task: TownTask::Idle,
                    };
                }
                exchange_carrier_intel(world, mission.origin_town, dest_town);
            } else if let Some(bf) = exiled_from {
                let camp = find_outside_town_walkable_tile(world, bf, 3);
                if let Some(p) = world.person_mut(pid) {
                    p.tile = camp;
                    p.activity = ActivityMode::WildernessExile {
                        banished_from: bf,
                        camp_tile: camp,
                    };
                }
                register_field_traveler(world, pid);
            } else {
                return_traveler_home(world, pid, mission.origin_town);
            }
        }
        FieldMissionKind::SettlerExpedition => {
            // Attempt to found an inland colony/outpost (honoring charted FoundingOrigin) if spacing & habitability allow!
            let tile = mission.target_tile;
            let min_sp = world.rules.map_size.min_town_spacing().max(crate::types::MIN_TOWN_SPACING);
            let max_towns = match world.rules.map_size {
                crate::types::WorldSize::Small => 16,
                crate::types::WorldSize::Standard => 26,
                crate::types::WorldSize::Grand => 42,
                crate::types::WorldSize::Vast => 64,
                crate::types::WorldSize::Colossal => 90,
                crate::types::WorldSize::Titanic => 120,
            };
            let spacing_ok = world.towns.iter().all(|t| {
                !t.alive || chebyshev_dist(t.center, tile) >= min_sp
            });
            let habitable = world.in_bounds(tile.0 as i32, tile.1 as i32)
                && world.tile(tile.0, tile.1).terrain.is_habitable();
            if spacing_ok && habitable && world.living_town_count() < max_towns {
                let chosen_origin = world
                    .town(mission.origin_town)
                    .and_then(|t| {
                        t.charted_inland_sites
                            .iter()
                            .find(|&&(sx, sy, _)| chebyshev_dist((sx, sy), tile) <= 4)
                            .map(|&(_, _, orig)| orig)
                    })
                    .unwrap_or(FoundingOrigin::OvercrowdedColony);
                // Gather any co-traveling SettlerExpedition members marching to this same site!
                let mut settlers = vec![pid];
                for p in &world.people {
                    if p.alive
                        && p.id != pid
                        && matches!(
                            &p.activity,
                            ActivityMode::InFieldMission { mission: m }
                                if m.kind == FieldMissionKind::SettlerExpedition
                                    && chebyshev_dist(m.target_tile, tile) <= 3
                        )
                    {
                        settlers.push(p.id);
                    }
                }
                if let Some(ot) = world.town_mut(mission.origin_town) {
                    ot.charted_inland_sites
                        .retain(|&(sx, sy, _)| chebyshev_dist((sx, sy), tile) > 4);
                }
                if let Some(new_tid) = crate::maritime::found_settlement_from_expedition(
                    world,
                    mission.origin_town,
                    tile,
                    settlers,
                    chosen_origin,
                    false,
                ) {
                    let had_mount = world
                        .person_mut(pid)
                        .is_some_and(|p| p.cooldowns.remove("mounted_steed").is_some());
                    if had_mount {
                        if let Some(nt) = world.town_mut(new_tid) {
                            nt.stockpiles[GoodKind::Horses as usize] =
                                nt.stockpiles[GoodKind::Horses as usize].saturating_add(1);
                        }
                    }
                    world.counters.inland_colonies_founded =
                        world.counters.inland_colonies_founded.saturating_add(1);
                }
            } else {
                return_traveler_home(world, pid, mission.origin_town);
            }
        }
        FieldMissionKind::CampMarch(camp_id) => {
            let is_member = world
                .camps
                .get(camp_id.index())
                .is_some_and(|c| c.leader_id == pid || c.members.contains(&pid));
            let is_active_outlaw = world
                .camps
                .get(camp_id.index())
                .is_some_and(|c| c.active && c.kind == crate::types::CampKind::OutlawBand);

            if !is_member && is_active_outlaw {
                // Physical Watchman / Knight Bounty Patrol arrival at an active OutlawBand!
                let (band_name, band_tile, band_loot, band_leader, band_members) = {
                    let c = &world.camps[camp_id.index()];
                    (c.name.clone(), c.tile, c.treasury, c.leader_id, c.members.clone())
                };
                let hunter_power = world
                    .person(pid)
                    .map(|p| {
                        (p.skills.combat as u32)
                            + if p.is_knight { 24 } else { 12 }
                            + (p.mind.brave_vs_cautious.max(0) as u32) / 3
                    })
                    .unwrap_or(20)
                    + world
                        .town(mission.origin_town)
                        .map(|t| t.garrison_strength as u32)
                        .unwrap_or(4);
                let outlaw_power = world
                    .person(band_leader)
                    .map(|p| p.skills.combat as u32)
                    .unwrap_or(20)
                    + (band_members.len() as u32 * 5);

                let hunter_name = world.full_name(pid);
                if hunter_power + world.rng.gen_range_u32(0, 22)
                    >= outlaw_power + world.rng.gen_range_u32(0, 18)
                {
                    // Patrol broke the outlaw camp! Conserved gold split 50% town / 50% bounty hunter.
                    world.camps[camp_id.index()].treasury = 0;
                    world.camps[camp_id.index()].active = false;
                    world.camps[camp_id.index()].members.clear();
                    let town_cut = band_loot / 2;
                    let hunter_cut = band_loot.saturating_sub(town_cut);
                    if let Some(tw) = world.town_mut(mission.origin_town) {
                        tw.treasury = tw.treasury.saturating_add(town_cut);
                    }
                    if let Some(p) = world.person_mut(pid) {
                        p.wealth = p.wealth.saturating_add(hunter_cut);
                        p.prestige += 16;
                        p.skills.combat = p.skills.combat.saturating_add(3).min(100);
                    }
                    crate::arcs::arc_action_nudge(
                        world,
                        pid,
                        crate::types::StoryArcKind::BorderWarden,
                        15,
                    );
                    for mid in std::iter::once(band_leader).chain(band_members) {
                        if world.person(mid).is_some_and(|m| m.alive) {
                            if world.rng.chance_pct(35) {
                                crate::people::on_person_died(world, mid, DeathCause::Battle);
                            } else if let Some(mp) = world.person_mut(mid) {
                                mp.activity = ActivityMode::WildernessExile {
                                    banished_from: mission.origin_town,
                                    camp_tile: band_tile,
                                };
                            }
                        }
                    }
                    world.push_visual_scene(VisualScene {
                        kind: VisualSceneKind::FieldClash,
                        tile: band_tile,
                        secondary_tile: world.town(mission.origin_town).map(|t| t.center),
                        realm_color: 2,
                        participants: vec![pid],
                        ttl_subticks: 10,
                        label: format!("{} broke {}", hunter_name, band_name),
                    });
                    crate::chronicle::log_chronicle(
                        world,
                        ChronicleCategory::War,
                        false,
                        format!("{} routed the outlaw band {}", hunter_name, band_name),
                        format!(
                            "A physical watch patrol cleared the bandit camp, recovering {}g.",
                            band_loot
                        ),
                        Some(mission.origin_town),
                        Some(band_tile),
                        vec![pid],
                        None,
                    );
                } else {
                    if let Some(p) = world.person_mut(pid) {
                        p.health = p.health.saturating_sub(14).max(15);
                        p.stress = p.stress.saturating_add(8).min(100);
                        p.skills.combat = p.skills.combat.saturating_add(1).min(100);
                    }
                }
                return_traveler_home(world, pid, mission.origin_town);
            } else {
                if let Some(c) = world.camps.get_mut(camp_id.index()) {
                    c.tile = mission.target_tile;
                    c.target_tile = mission.target_tile;
                }
                if let Some(p) = world.person_mut(pid) {
                    p.tile = mission.target_tile;
                    p.activity = ActivityMode::InTown {
                        task: TownTask::Idle,
                    };
                }
            }
        }
        FieldMissionKind::LandExplore => {
            let mut disc = mission.discovered_towns;
            record_en_route_discoveries(world, pid, mission.origin_town, mission.target_tile, true, &mut disc);
            if let Some(p) = world.person_mut(pid) {
                if let ActivityMode::InFieldMission { mission: m } = &mut p.activity {
                    m.discovered_towns = disc;
                }
                p.skills.exploration = p.skills.exploration.saturating_add(2).min(100);
                p.carrying = CarryKind::None;
            }
            return_traveler_home(world, pid, mission.origin_town);
        }
        FieldMissionKind::SeaExplore => {
            if let Some(p) = world.person_mut(pid) {
                p.skills.exploration = p.skills.exploration.saturating_add(2).min(100);
            }
            return_traveler_home(world, pid, mission.origin_town);
        }
        FieldMissionKind::TradeCaravan => {}
        FieldMissionKind::EconomicMigrant | FieldMissionKind::RefugeeExodus => {
            let exiled_from = world.person(pid).and_then(|p| p.exiled_from);
            let dest_opt = world
                .towns
                .iter()
                .filter(|t| {
                    t.alive
                        && t.under_siege.is_none()
                        && Some(t.id) != exiled_from
                        && chebyshev_dist(t.center, mission.target_tile) <= 6
                })
                .min_by_key(|t| chebyshev_dist(t.center, mission.target_tile))
                .map(|t| t.id);

            if let Some(dest_town) = dest_opt {
                if let Some(plague_id) = world.town(mission.origin_town).and_then(|t| t.plague_id) {
                    crate::plague::expose_town_to_plague(
                        world,
                        dest_town,
                        plague_id,
                        "arriving migrants and refugees",
                    );
                }
                crate::tech::grant_carrier_tech_exposure(world, mission.origin_town, dest_town, 45);
                exchange_carrier_intel(world, mission.origin_town, dest_town);

                // Relocate cleanly into destination town
                if let Some(old_town) = world.person(pid).map(|p| p.home_town) {
                    if let Some(ot) = world.town_mut(old_town) {
                        ot.residents.retain(|&id| id != pid);
                    }
                }
                let dest_center = safe_town_tile(world, dest_town);
                if let Some(dt) = world.town_mut(dest_town) {
                    if !dt.residents.contains(&pid) {
                        dt.residents.push(pid);
                    }
                }

                // 2nd-Order Ruler/Property Realism: NEVER usurp rulership of host town!
                // Keep LandedNoble/Burgher only if owning property in dest_town, else ImpoverishedGentry/Commoner!
                let owns_in_dest = world.person(pid).is_some_and(|p| {
                    p.owned_properties.iter().any(|&prid| {
                        world
                            .properties
                            .get(prid.index())
                            .is_some_and(|pr| pr.town_id == dest_town)
                    })
                });
                let dest_ruler = world
                    .town(dest_town)
                    .and_then(|t| world.title(t.barony_title))
                    .and_then(|ti| ti.holder);

                if let Some(p) = world.person_mut(pid) {
                    p.home_town = dest_town;
                    p.workplace = None;
                    p.tile = dest_center;
                    p.prev_tile = dest_center;
                    p.workplace = None;
                    p.walk_target = None;
                    p.walk_path.clear();
                    p.visited_towns.insert(dest_town);
                    if matches!(p.role, SocialRole::Ruler { .. }) && dest_ruler != Some(pid) {
                        let h = p.house_id;
                        p.role = if owns_in_dest {
                            SocialRole::LandedNoble { house: h }
                        } else {
                            SocialRole::ImpoverishedGentry { house: h }
                        };
                    } else if matches!(mission.kind, FieldMissionKind::RefugeeExodus)
                        && !owns_in_dest
                        && matches!(p.role, SocialRole::LandedNoble { .. })
                    {
                        let h = p.house_id;
                        p.role = SocialRole::ImpoverishedGentry { house: h };
                    }
                    p.activity = ActivityMode::InTown {
                        task: TownTask::Idle,
                    };
                }
            } else if world.town(mission.origin_town).is_some_and(|t| t.alive) {
                return_traveler_home(world, pid, mission.origin_town);
            } else {
                // Destination and origin both gone: join nearest living town on same landmass or safe WandererBand
                let cur = world
                    .person(pid)
                    .map(|p| find_nearest_walkable_land(world, p.tile))
                    .unwrap_or_else(|| find_nearest_walkable_land(world, mission.target_tile));
                let lm = crate::topology::landmass_at(world, cur.0, cur.1);
                let fallback_town = world
                    .towns
                    .iter()
                    .filter(|t| {
                        t.alive
                            && t.under_siege.is_none()
                            && Some(t.id) != exiled_from
                            && (lm == 0 || t.landmass_id == lm)
                    })
                    .min_by_key(|t| chebyshev_dist(cur, t.center))
                    .map(|t| (t.id, safe_town_tile(world, t.id)));
                if let Some((ftid, fcenter)) = fallback_town {
                    let _ = start_field_mission(
                        world,
                        pid,
                        mission.kind,
                        ftid,
                        fcenter,
                        None,
                    );
                } else {
                    let cid = world
                        .person(pid)
                        .map(|p| p.culture_id)
                        .unwrap_or(crate::id::CultureId(0));
                    if let Some(p) = world.person_mut(pid) {
                        p.tile = cur;
                        p.prev_tile = cur;
                        p.walk_target = None;
                        p.walk_path.clear();
                        p.activity = ActivityMode::InTown {
                            task: TownTask::Foraging,
                        };
                    }
                    world.wanderer_bands.push(crate::types::WandererBand {
                        id: world.wanderer_bands.len() as u16,
                        town_name: "Displaced Refugees".to_string(),
                        culture_id: cid,
                        leader: pid,
                        members: vec![pid],
                        tile: cur,
                        target_site: cur,
                        campfire_lit: true,
                        camp_days: 0,
                        founded_town: None,
                        is_nomadic: true,
                        nomad_migrations_left: 3,
                        nomad_raid_cooldown: 8,
                    });
                }
            }
        }
    }
}

/// Dispatches real visible land explorers (`FieldMissionKind::LandExplore`, `CarryKind::Scroll`)
/// from every living town that has not yet discovered all living same-landmass towns.
pub fn step_season_land_explorers(world: &mut SimWorld) {
    // Begin proactive foot exploration from Year 1 Summer / Year 2 Spring onward.
    if world.clock.year == 1 && world.clock.season == Season::Spring {
        return;
    }
    let town_ids: Vec<TownId> = world
        .towns
        .iter()
        .filter(|t| t.alive && t.under_siege.is_none() && t.residents.len() >= 6)
        .map(|t| t.id)
        .collect();

    let start_p = world.first_alive_person.min(world.people.len());
    let mut towns_with_scout: std::collections::BTreeSet<TownId> = std::collections::BTreeSet::new();
    for p in &world.people[start_p..] {
        if p.alive {
            if let ActivityMode::InFieldMission { mission } = &p.activity {
                if mission.kind == FieldMissionKind::LandExplore {
                    towns_with_scout.insert(mission.origin_town);
                }
            }
        }
    }

    let mut dispatched_this_season = 0usize;
    let season_cap = if world.clock.year <= 6 { 4 } else { 3 };
    for tid in town_ids {
        if dispatched_this_season >= season_cap {
            break;
        }
        // Skip if this town already has an active LandExplore scout out in the field.
        if towns_with_scout.contains(&tid) {
            continue;
        }
        if world.clock.year > 6 && !(tid.0 + world.clock.year + world.clock.season as u32).is_multiple_of(2) {
            continue;
        }

        let Some((origin_center, origin_lm, known)) = world
            .town(tid)
            .map(|t| (t.center, t.landmass_id, t.known_towns.clone()))
        else {
            continue;
        };

        // Target rumor lead (from diplomacy.rs), else nearest unknown living town on the same landmass!
        let target_tile = crate::diplomacy::pick_rumor_lead_target(world, tid)
            .or_else(|| {
                world
                    .towns
                    .iter()
                    .filter(|t| {
                        t.alive
                            && t.id != tid
                            && !known.contains(&t.id)
                            && (origin_lm == 0 || t.landmass_id == origin_lm)
                    })
                    .min_by_key(|t| chebyshev_dist(t.center, origin_center))
                    .map(|t| t.center)
            })
            .or_else(|| {
                if world.clock.year <= 20 {
                    world
                        .regions
                        .iter()
                        .filter(|r| {
                            r.discovered_year.is_none()
                                && crate::topology::is_passable_on_foot(world, r.center.0, r.center.1)
                                && (origin_lm == 0
                                    || world
                                        .topology
                                        .landmass_id
                                        .get(world.tile_idx(r.center.0, r.center.1))
                                        .copied()
                                        .unwrap_or(0)
                                        == origin_lm)
                        })
                        .min_by_key(|r| chebyshev_dist(r.center, origin_center))
                        .map(|r| r.center)
                } else {
                    None
                }
            })
            .or_else(|| {
                world
                    .mythic_sites
                    .iter()
                    .filter(|s| {
                        !s.discovered
                            && crate::topology::is_passable_on_foot(world, s.tile.0, s.tile.1)
                            && (origin_lm == 0
                                || world
                                    .topology
                                    .landmass_id
                                    .get(world.tile_idx(s.tile.0, s.tile.1))
                                    .copied()
                                    .unwrap_or(0)
                                    == origin_lm)
                    })
                    .min_by_key(|s| chebyshev_dist(s.tile, origin_center))
                    .map(|s| s.tile)
            });
        let Some(dest_tile) = target_tile else {
            continue;
        };

        // Pick a healthy non-ruler adult resident (keep at least 3 civilians at home).
        let Some(residents) = world.town(tid).map(|t| t.residents.clone()) else {
            continue;
        };
        if residents.len() <= 3 {
            continue;
        }
        let scout = residents
            .iter()
            .copied()
            .filter(|&pid| {
                Some(pid) != world.inhabited_person
                    && !crate::titles::is_sitting_ruler(world, pid)
                    && world.person(pid).is_some_and(|p| {
                        p.alive
                            && (16..=58).contains(&p.age)
                            && matches!(p.activity, ActivityMode::InTown { .. })
                    })
            })
            .max_by_key(|&pid| {
                world
                    .person(pid)
                    .map(|p| (p.skills.exploration as u32) * 2 + p.skills.foraging as u32)
                    .unwrap_or(0)
            });

        if let Some(scout_id) = scout {
            if start_field_mission(
                world,
                scout_id,
                FieldMissionKind::LandExplore,
                tid,
                dest_tile,
                None,
            ) {
                dispatched_this_season += 1;
                if let Some(p) = world.person_mut(scout_id) {
                    p.carrying = CarryKind::Scroll;
                }
                let sname = world.full_name(scout_id);
                let tname = world
                    .town(tid)
                    .map(|t| t.name.clone())
                    .unwrap_or_else(|| "a settlement".to_string());
                crate::chronicle::log_chronicle(
                    world,
                    ChronicleCategory::Founding,
                    false,
                    format!("{} set out from {} on foot to explore unknown country", sname, tname),
                    "Townfolk dispatched a scout to chart neighboring lands and find distant settlements.".to_string(),
                    Some(tid),
                    Some(origin_center),
                    vec![scout_id],
                    None,
                );
            }
        }
    }
}

fn return_traveler_home(world: &mut SimWorld, pid: PersonId, origin_town: TownId) {
    let exiled_from = world.person(pid).and_then(|p| p.exiled_from);
    if exiled_from == Some(origin_town) {
        let camp = find_outside_town_walkable_tile(world, origin_town, 3);
        if let Some(p) = world.person_mut(pid) {
            p.tile = camp;
            p.activity = ActivityMode::WildernessExile {
                banished_from: origin_town,
                camp_tile: camp,
            };
        }
        register_field_traveler(world, pid);
        return;
    }

    let home_center = world
        .town(origin_town)
        .filter(|t| t.alive)
        .map(|t| find_nearest_walkable_land(world, t.center))
        .or_else(|| {
            world
                .towns
                .iter()
                .find(|t| t.alive && Some(t.id) != exiled_from)
                .map(|t| find_nearest_walkable_land(world, t.center))
        })
        .unwrap_or_else(|| find_nearest_walkable_land(world, (world.width / 2, world.height / 2)));
    let safe_tile = if world
        .town(origin_town)
        .is_some_and(|t| t.under_siege.is_some())
    {
        find_outside_town_walkable_tile(world, origin_town, 2)
    } else {
        home_center
    };

    let (cur_tile, cur_kind, cur_sponsor, cur_discovered) = match world.person(pid) {
        Some(p) => match &p.activity {
            ActivityMode::InFieldMission { mission } => (
                p.tile,
                mission.kind,
                mission.sponsor_id,
                mission.discovered_towns.clone(),
            ),
            _ => (p.tile, FieldMissionKind::LandExplore, None, Vec::new()),
        },
        None => return,
    };
    let origin_alive = world.town(origin_town).is_some_and(|t| t.alive);
    let cur_lm = world
        .topology
        .landmass_id
        .get(world.tile_idx(cur_tile.0, cur_tile.1))
        .copied()
        .unwrap_or(0);
    let home_lm = world
        .topology
        .landmass_id
        .get(world.tile_idx(safe_tile.0, safe_tile.1))
        .copied()
        .unwrap_or(0);
    let same_landmass = cur_lm == 0 || home_lm == 0 || cur_lm == home_lm;

    // Physically walk home tile-by-tile! Only settle immediately if already within <= 2 tiles
    // or if the home town was destroyed / unreachable across open ocean.
    if origin_alive && same_landmass && chebyshev_dist(cur_tile, safe_tile) > 2 {
        let return_path =
            crate::topology::find_land_route(world, cur_tile, safe_tile).unwrap_or_default();
        if let Some(p) = world.person_mut(pid) {
            p.activity = ActivityMode::InFieldMission {
                mission: FieldMission {
                    kind: cur_kind,
                    origin_town,
                    target_tile: safe_tile,
                    rations_days: 22,
                    camped_tonight: false,
                    sponsor_id: cur_sponsor,
                    returning_home: true,
                    path: return_path,
                    discovered_towns: cur_discovered,
        pending_proposal: None,
        target_realm: None,
                },
            };
        }
        register_field_traveler(world, pid);
        return;
    }

    let returned_mount = world.person_mut(pid).is_some_and(|p| {
        p.cooldowns.remove("hired_escort");
        p.cooldowns.remove("mounted_steed").is_some()
    });
    if returned_mount {
        if let Some(ot) = world.town_mut(origin_town) {
            if ot.alive {
                ot.stockpiles[GoodKind::Horses as usize] =
                    ot.stockpiles[GoodKind::Horses as usize].saturating_add(1);
            }
        }
    }
    if let Some(p) = world.person_mut(pid) {
        p.prev_tile = p.tile;
        p.tile = safe_tile;
        p.walk_path.clear();
        p.carrying = CarryKind::None;
        p.activity = ActivityMode::InTown {
            task: TownTask::Idle,
        };
    }
}

/// Banishes `person_id` from `from_town`: atomically removes them from residents, properties,
/// and council seats, relocates them strictly outside the banishing town's walls (`WildernessExile`
/// or `ExileRefuge` walk to another known reachable town), and records `exiled_from`.
pub fn banish_person(world: &mut SimWorld, person_id: PersonId, from_town: TownId) {
    register_field_traveler(world, person_id);
    world.economy_ledger.scholar_manuscripts.remove(&person_id);

    // Expand banishment scope across the entire banishing realm (Town / Duchy / Kingdom / Empire)!
    let banishing_realm = world
        .town(from_town)
        .map(|t| crate::titles::top_liege(world, t.barony_title));
    let mut banned_towns: Vec<TownId> = banishing_realm
        .map(|r| crate::titles::realm_towns(world, r))
        .unwrap_or_else(|| vec![from_town]);
    if !banned_towns.contains(&from_town) {
        banned_towns.push(from_town);
    }
    if let Some(br) = banishing_realm {
        world.town_locks.realm_exiles.insert(person_id, br);
    }

    for &bt in &banned_towns {
        if let Some(t) = world.town_mut(bt) {
            t.residents.retain(|&id| id != person_id);
        }
    }
    let mut forfeited_props: Vec<crate::id::PropertyId> = Vec::new();
    for prop in &mut world.properties {
        prop.tenants.retain(|&id| id != person_id);
        prop.apprentices.retain(|&id| id != person_id);
        if banned_towns.contains(&prop.town_id) && prop.owner_id == Some(person_id) {
            prop.owner_id = None;
            forfeited_props.push(prop.id);
        }
    }
    let home_property_belongs_to_realm = world
        .person(person_id)
        .and_then(|p| p.home_property)
        .and_then(|hp| world.properties.get(hp.index()))
        .is_some_and(|pr| banned_towns.contains(&pr.town_id));

    if let Some(p) = world.person_mut(person_id) {
        if !forfeited_props.is_empty() {
            p.owned_properties
                .retain(|id| !forfeited_props.contains(id));
        }
        if home_property_belongs_to_realm {
            p.home_property = None;
        }
    }
    for title in &mut world.titles {
        title.council.remove_person(person_id);
        if title.regent.as_ref().is_some_and(|r| r.regent_id == person_id) {
            title.regent = None;
        }
    }

    let camp_tile = find_outside_town_walkable_tile(world, from_town, 5);
    let from_lm = world.town(from_town).map(|t| t.landmass_id).unwrap_or(0);

    // Smart Exiles: check known FRIENDLY/NEUTRAL towns FIRST (preferring visited/nearest outside
    // banishing realm and not at war); ONLY flip to OutcastKind::Outlaw when NO known refuge exists!
    let mut candidate_towns: std::collections::BTreeSet<TownId> = std::collections::BTreeSet::new();
    if let Some(bt) = world.town(from_town) {
        for &kt in &bt.known_towns {
            candidate_towns.insert(kt);
        }
    }
    if let Some(p) = world.person(person_id) {
        for &vt in &p.visited_towns {
            candidate_towns.insert(vt);
        }
    }
    let from_center = safe_town_tile(world, from_town);
    let refuge_target = candidate_towns
        .into_iter()
        .filter(|&other| {
            !banned_towns.contains(&other)
                && world.town(other).is_some_and(|ot| {
                    let other_realm = crate::titles::top_liege(world, ot.barony_title);
                    let at_war = banishing_realm.is_some_and(|br| {
                        world.active_wars.iter().any(|w| {
                            ((w.attackers.contains(&br) || w.allies_atk.contains(&br))
                                && (w.defenders.contains(&other_realm) || w.allies_def.contains(&other_realm)))
                                || ((w.attackers.contains(&other_realm) || w.allies_atk.contains(&other_realm))
                                    && (w.defenders.contains(&br) || w.allies_def.contains(&br)))
                        })
                    });
                    ot.alive
                        && ot.under_siege.is_none()
                        && !ot.gates_quarantined
                        && !at_war
                        && (from_lm == 0 || ot.landmass_id == from_lm)
                })
        })
        .min_by_key(|&other| {
            world
                .town(other)
                .map(|ot| chebyshev_dist(from_center, ot.center))
                .unwrap_or(u16::MAX)
        });

    let outcast_kind = if refuge_target.is_some() {
        OutcastKind::Exile
    } else {
        OutcastKind::Outlaw
    };

    let bitter_exp = world.clock.total_days.saturating_add(365 * 4);
    if let Some(p) = world.person_mut(person_id) {
        p.exiled_from = Some(from_town);
        p.workplace = None;
        p.role = SocialRole::Outcast { kind: outcast_kind };
        p.prev_tile = camp_tile;
        p.tile = camp_tile;
        p.walk_target = None;
        p.walk_path.clear();
        p.cooldowns.insert("mod_bitter".to_string(), bitter_exp);
        p.activity = ActivityMode::WildernessExile {
            banished_from: from_town,
            camp_tile,
        };
    }

    if let Some(dest) = refuge_target {
        if let Some(dest_center) = world.town(dest).map(|t| t.center) {
            start_field_mission(
                world,
                person_id,
                FieldMissionKind::ExileRefuge(dest),
                from_town,
                dest_center,
                None,
            );
        }
    }
    crate::titles::reconcile_all_titles(world);

    let name = world.full_name(person_id);
    let tname = banishing_realm
        .and_then(|r| world.title(r))
        .map(|ti| ti.name.clone())
        .or_else(|| world.town(from_town).map(|t| t.name.clone()))
        .unwrap_or_else(|| "the realm".to_string());
    crate::people::add_memory_dedup(
        world,
        person_id,
        format!("exiled_{}_{}", from_town.0, world.clock.year),
        format!("Was banished beyond the walls of {}", tname),
        None,
    );
    world.push_visual_scene(VisualScene {
        kind: VisualSceneKind::PublicExile,
        tile: camp_tile,
        secondary_tile: world.town(from_town).map(|t| t.center),
        realm_color: 0,
        participants: vec![person_id],
        ttl_subticks: 16,
        label: format!("{} banished from {}", name, tname),
    });
    crate::chronicle::log_chronicle(
        world,
        ChronicleCategory::Politics,
        false,
        format!("{} was banished from {}", name, tname),
        "Expelled beyond the town gates as an exile.".to_string(),
        Some(from_town),
        Some(camp_tile),
        vec![person_id],
        None,
    );
}

/// Steps partial-nomad Year-1 bands (`is_nomadic == true`): tracks nearby deer herds, depletes
/// local wild game, launches visible Nomad Raids on settled neighbor towns, and transitions to
/// permanent agrarian settlement after migrating through the wilds.
fn step_nomadic_wanderer_bands(world: &mut SimWorld) {
    if !world
        .wanderer_bands
        .iter()
        .any(|b| b.is_nomadic && b.founded_town.is_none())
    {
        return;
    }
    let band_len = world.wanderer_bands.len();
    for bi in 0..band_len {
        let (is_nomadic, founded, tile, target, migrations, raid_cd, leader, members) = {
            let b = &world.wanderer_bands[bi];
            (
                b.is_nomadic,
                b.founded_town,
                b.tile,
                b.target_site,
                b.nomad_migrations_left,
                b.nomad_raid_cooldown,
                b.leader,
                b.members.clone(),
            )
        };
        if !is_nomadic || founded.is_some() {
            continue;
        }
        if raid_cd > 0 {
            world.wanderer_bands[bi].nomad_raid_cooldown -= 1;
        }
        // Prune any deceased members from the roaming band & keep leader alive
        let alive_members: Vec<PersonId> = members
            .into_iter()
            .filter(|&pid| world.person(pid).is_some_and(|p| p.alive))
            .collect();
        world.wanderer_bands[bi].members = alive_members.clone();
        if alive_members.is_empty() {
            continue;
        }
        let leader = if alive_members.contains(&leader) {
            leader
        } else {
            world.wanderer_bands[bi].leader = alive_members[0];
            alive_members[0]
        };
        let members = alive_members;

        // Keep camp_days reset while nomadic so bands roam visibly before settling!
        world.wanderer_bands[bi].camp_days = 0;

        let band_lm = crate::topology::landmass_at(world, tile.0, tile.1);
        // Follow exact A* land route around rivers & ridges; never ping-pong on unreachable targets!
        let mut cur_tile = tile;
        let leader_prev = world.person(leader).map(|p| p.prev_tile);
        if cur_tile != target {
            let route_next = crate::topology::find_land_route(world, cur_tile, target)
                .and_then(|r| r.get(1).copied());
            let next_opt = route_next.or_else(|| {
                let avoid = leader_prev.into_iter().collect::<Vec<_>>();
                step_one_land_tile_avoiding(world, cur_tile, target, true, None, &avoid)
            });
            let valid_step = next_opt.filter(|&nx| {
                let same_lm = band_lm == 0
                    || crate::topology::landmass_at(world, nx.0, nx.1) == band_lm;
                let not_bouncing = route_next.is_some() || Some(nx) != leader_prev;
                let outside_walls = world
                    .towns
                    .iter()
                    .all(|t| !t.alive || !is_inside_town_perimeter(world, t.id, nx));
                same_lm && not_bouncing && outside_walls
            });
            if let Some(next) = valid_step {
                cur_tile = next;
                world.wanderer_bands[bi].tile = cur_tile;
                let w_max = world.width as i32 - 1;
                let h_max = world.height as i32 - 1;
                const SPREAD_OFFSETS: [(i32, i32); 9] = [
                    (0, 0), (1, 0), (-1, 0), (0, 1), (0, -1), (1, 1), (-1, 1), (1, -1), (-1, -1),
                ];
                for (mi, &pid) in members.iter().enumerate() {
                    let (ox, oy) = SPREAD_OFFSETS[mi % SPREAD_OFFSETS.len()];
                    let sx = (cur_tile.0 as i32 + ox).clamp(0, w_max) as u16;
                    let sy = (cur_tile.1 as i32 + oy).clamp(0, h_max) as u16;
                    let member_tile = if is_strictly_walkable(world, sx, sy) {
                        (sx, sy)
                    } else {
                        cur_tile
                    };
                    if let Some(p) = world.person_mut(pid) {
                        if p.alive {
                            p.prev_tile = p.tile;
                            p.tile = member_tile;
                            p.walk_target = None;
                            p.walk_path.clear();
                        }
                    }
                }
            } else {
                // Target was unreachable or caused oscillation; retarget immediately!
                world.wanderer_bands[bi].target_site = cur_tile;
            }
        }

        // Check for Nomad Raid if near a settled living town!
        if world.wanderer_bands[bi].nomad_raid_cooldown == 0 {
            let raid_town = world.towns.iter().find_map(|t| {
                if t.alive
                    && (band_lm == 0 || t.landmass_id == band_lm)
                    && chebyshev_dist(t.center, cur_tile)
                        <= crate::politics::town_camp_exclusion_radius(t).saturating_add(1)
                {
                    Some((t.id, t.name.clone(), t.garrison_strength))
                } else {
                    None
                }
            });
            if let Some((tid, tname, gar)) = raid_town {
                world.wanderer_bands[bi].nomad_raid_cooldown = 10;
                let lname = world.full_name(leader);
                let (stole_grain, stole_gold, stole_horse) = if gar < 8 {
                    world
                        .town_mut(tid)
                        .map(|t| {
                            let gr = 10u32.min(t.stockpiles[GoodKind::Grain as usize] / 3);
                            t.stockpiles[GoodKind::Grain as usize] -= gr;
                            let go = 10u32.min(t.treasury / 6);
                            t.treasury -= go;
                            let ho = if t.stockpiles[GoodKind::Horses as usize] >= 2 {
                                t.stockpiles[GoodKind::Horses as usize] -= 1;
                                1u32
                            } else {
                                0
                            };
                            t.unrest = t.unrest.saturating_add(4).min(100);
                            (gr, go, ho)
                        })
                        .unwrap_or((0, 0, 0))
                } else {
                    (0, 0, 0)
                };
                if stole_gold > 0 {
                    if let Some(lp) = world.person_mut(leader) {
                        lp.wealth = lp.wealth.saturating_add(stole_gold);
                    }
                }
                world.push_visual_scene(VisualScene {
                    kind: VisualSceneKind::FieldClash,
                    tile: cur_tile,
                    secondary_tile: world.town(tid).map(|t| t.center),
                    realm_color: 5,
                    participants: vec![leader],
                    ttl_subticks: 8,
                    label: format!("Nomad raid on {}", tname),
                });
                crate::chronicle::log_chronicle(
                    world,
                    ChronicleCategory::War,
                    false,
                    if stole_grain + stole_gold + stole_horse > 0 {
                        format!("Nomadic band of {} raided {}", lname, tname)
                    } else {
                        format!("{} drove off a nomadic raid led by {}", tname, lname)
                    },
                    if stole_grain + stole_gold + stole_horse > 0 {
                        format!(
                            "Nomads seized {} grain, {}g{} before vanishing into the wilds.",
                            stole_grain,
                            stole_gold,
                            if stole_horse > 0 { " and a horse" } else { "" }
                        )
                    } else {
                        "Local watchmen repelled the nomadic raiders at the perimeter.".to_string()
                    },
                    Some(tid),
                    Some(cur_tile),
                    vec![leader],
                    None,
                );
                // Retreat away from raided town
                let retreat = find_outside_town_walkable_tile(world, tid, 9);
                world.wanderer_bands[bi].target_site = retreat;
                continue;
            }
        }

        // Keep nomads roaming, hunting & raiding frontier towns for 8–10 years before adopting agriculture!
        // Allow 1–2 enduring Steppe/Tundra nomadic bands to stay permanently nomadic across the frontier!
        let cur_biome = world.tile(cur_tile.0, cur_tile.1).terrain;
        let in_enduring_biome = matches!(
            cur_biome,
            TerrainKind::Steppe | TerrainKind::Tundra | TerrainKind::Savanna | TerrainKind::Taiga
        );
        let enduring_nomad_rank = world
            .wanderer_bands
            .iter()
            .take(bi)
            .filter(|b| b.is_nomadic && b.founded_town.is_none())
            .count();
        let stay_enduring_nomad = in_enduring_biome && enduring_nomad_rank < 2;

        if migrations == 0 && (world.clock.year < 8 || stay_enduring_nomad) {
            world.wanderer_bands[bi].nomad_migrations_left = 3;
        }
        if !stay_enduring_nomad && (world.clock.year >= 10 || (migrations == 0 && world.clock.year >= 8)) {
            let min_sp = world.rules.map_size.min_town_spacing().max(crate::types::MIN_TOWN_SPACING);
            let is_valid_settle = |cand: (u16, u16)| -> Option<i32> {
                if !crate::topology::is_passable_on_foot(world, cand.0, cand.1)
                    || (band_lm != 0 && crate::topology::landmass_at(world, cand.0, cand.1) != band_lm)
                {
                    return None;
                }
                let t = world.tile(cand.0, cand.1);
                if !t.terrain.is_habitable()
                    || t.terrain == TerrainKind::River
                    || t.building.is_some()
                    || t.wall != crate::types::WallKind::None
                    || t.site.is_some()
                {
                    return None;
                }
                let spaced = world
                    .towns
                    .iter()
                    .all(|tw| !tw.alive || chebyshev_dist(tw.center, cand) >= min_sp);
                if !spaced {
                    return None;
                }
                let sc = t.fertility as i32
                    + if matches!(t.terrain, TerrainKind::FertileFloodplain | TerrainKind::Oasis) {
                        30
                    } else {
                        0
                    };
                Some(sc)
            };
            let mut best_valley: Option<(i32, (u16, u16))> = None;
            for radius in [14i32, 30i32] {
                for dy in -radius..=radius {
                    for dx in -radius..=radius {
                        if (dx + dy).abs() % 2 != 0 {
                            continue;
                        }
                        let nx = cur_tile.0 as i32 + dx;
                        let ny = cur_tile.1 as i32 + dy;
                        if !world.in_bounds(nx, ny) {
                            continue;
                        }
                        let cand = (nx as u16, ny as u16);
                        if let Some(sc) = is_valid_settle(cand) {
                            if best_valley.is_none_or(|(bs, _)| sc > bs) {
                                best_valley = Some((sc, cand));
                            }
                        }
                    }
                }
                if best_valley.is_some() {
                    break;
                }
            }
            // Broad landmass fallback scan before ever falling back!
            if best_valley.is_none() {
                for y in (2..world.height.saturating_sub(2)).step_by(3) {
                    for x in (2..world.width.saturating_sub(2)).step_by(3) {
                        if let Some(sc) = is_valid_settle((x, y)) {
                            if best_valley.is_none_or(|(bs, _)| sc > bs) {
                                best_valley = Some((sc, (x, y)));
                            }
                        }
                    }
                }
            }
            if let Some((_, settle_xy)) = best_valley {
                world.wanderer_bands[bi].target_site = settle_xy;
                world.wanderer_bands[bi].is_nomadic = false;
                world.wanderer_bands[bi].campfire_lit = true;
                let lname = world.full_name(leader);
                let tname = world.wanderer_bands[bi].town_name.clone();
                crate::chronicle::log_chronicle(
                    world,
                    ChronicleCategory::Founding,
                    false,
                    format!("Nomadic band of {} adopted agriculture to settle {}", lname, tname),
                    "After tracking wild herds across the frontier, the band chose a fertile valley for permanent hearths.".to_string(),
                    None,
                    Some(cur_tile),
                    vec![leader],
                    None,
                );
                continue;
            }
            // No valid spaced valley exists yet: stay nomadic cleanly instead of settling illegally on cur_tile!
        }

        // Arrived near current deer/forage target (or retargeted after blockage) -> pick next target cleanly!
        let active_target = world.wanderer_bands[bi].target_site;
        if chebyshev_dist(cur_tile, active_target) <= 2 {
            world.wanderer_bands[bi].campfire_lit = true;
            world.wanderer_bands[bi].nomad_migrations_left = migrations.saturating_sub(1);
            // Deplete nearby deer herd & drive it onward
            if let Some(hi) = world
                .deer_herds
                .iter()
                .position(|h| chebyshev_dist(h.tile, cur_tile) <= 4)
            {
                world.deer_herds[hi].count = world.deer_herds[hi].count.saturating_sub(2).max(2);
            }
            // Prefer raiding a nearby settled town (within 18 tiles) if cooldown == 0, else trail another deer herd!
            let next_raid = if world.wanderer_bands[bi].nomad_raid_cooldown == 0 {
                world
                    .towns
                    .iter()
                    .filter(|t| {
                        let excl = crate::politics::town_camp_exclusion_radius(t);
                        let d = chebyshev_dist(t.center, cur_tile);
                        t.alive
                            && (band_lm == 0 || t.landmass_id == band_lm)
                            && d > excl
                            && d <= excl.saturating_add(16)
                    })
                    .min_by_key(|t| chebyshev_dist(t.center, cur_tile))
                    .map(|t| find_outside_town_walkable_tile(world, t.id, 3))
            } else {
                None
            };
            let next_herd = world
                .deer_herds
                .iter()
                .filter(|h| {
                    chebyshev_dist(h.tile, cur_tile) >= 5
                        && chebyshev_dist(h.tile, cur_tile) <= 28
                        && crate::topology::is_passable_on_foot(world, h.tile.0, h.tile.1)
                        && (band_lm == 0
                            || crate::topology::landmass_at(world, h.tile.0, h.tile.1) == band_lm)
                })
                .min_by_key(|h| chebyshev_dist(h.tile, cur_tile))
                .map(|h| h.tile);
            let wild_fallback = || -> Option<(u16, u16)> {
                let offsets = [(12i32, 0), (-12, 0), (0, 12), (0, -12), (10, 10), (-10, 10), (10, -10), (-10, -10)];
                let start = ((world.clock.total_days as usize) + bi) % offsets.len();
                for k in 0..offsets.len() {
                    let (dx, dy) = offsets[(start + k) % offsets.len()];
                    let nx = cur_tile.0 as i32 + dx;
                    let ny = cur_tile.1 as i32 + dy;
                    if !world.in_bounds(nx, ny) {
                        continue;
                    }
                    let cand = (nx as u16, ny as u16);
                    if crate::topology::is_passable_on_foot(world, cand.0, cand.1)
                        && (band_lm == 0
                            || crate::topology::landmass_at(world, cand.0, cand.1) == band_lm)
                        && world
                            .towns
                            .iter()
                            .all(|t| !t.alive || !is_inside_town_perimeter(world, t.id, cand))
                    {
                        return Some(cand);
                    }
                }
                None
            };
            if let Some(next_goal) = next_raid.or(next_herd).or_else(wild_fallback) {
                world.wanderer_bands[bi].target_site = next_goal;
            }
        }
    }
}

/// Evaluates road bandit ambush & conserved robbery risk for an `InFieldMission` traveler
/// outside settlement walls. Returns `true` iff the traveler was killed in the ambush.
fn maybe_bandit_ambush_traveler(
    world: &mut SimWorld,
    pid: PersonId,
    pos: (u16, u16),
    mission: &mut FieldMission,
) -> bool {
    // Only ambush in open country strictly outside every living town's camp exclusion radius
    if world.towns.iter().any(|t| {
        t.alive && chebyshev_dist(t.center, pos) < crate::politics::town_camp_exclusion_radius(t)
    }) {
        return false;
    }

    let camp_start = world.first_active_camp.min(world.camps.len());
    let nearby_band = world.camps[camp_start..]
        .iter()
        .enumerate()
        .find(|(_, c)| {
            c.active
                && c.kind == crate::types::CampKind::OutlawBand
                && chebyshev_dist(c.tile, pos) <= 6
        })
        .map(|(off, _)| camp_start + off);

    let bandit_camp_idx = if let Some(ci) = nearby_band {
        if !world.rng.chance_pct(22) {
            return false;
        }
        ci
    } else {
        if !world.rng.chance_bp(45) {
            return false;
        }
        let pos_lm = crate::topology::landmass_at(world, pos.0, pos.1);
        let Some(ci) = world.camps[camp_start..]
            .iter()
            .enumerate()
            .find(|(_, c)| {
                c.active
                    && c.kind == crate::types::CampKind::OutlawBand
                    && (pos_lm == 0
                        || crate::topology::landmass_at(world, c.tile.0, c.tile.1) == pos_lm)
            })
            .map(|(off, _)| camp_start + off)
        else {
            return false;
        };
        ci
    };

    let (has_escort, combat, is_knight, wealth) = match world.person(pid) {
        Some(p) if p.alive => (
            p.cooldowns.contains_key("hired_escort"),
            p.skills.combat,
            p.is_knight,
            p.wealth,
        ),
        _ => return false,
    };

    // 1. Hired Escort defends the traveler (82% repel rate)!
    if has_escort && world.rng.chance_pct(82) {
        if world.rng.chance_pct(20) {
            if let Some(p) = world.person_mut(pid) {
                p.cooldowns.remove("hired_escort");
            }
        }
        world.push_visual_scene(VisualScene {
            kind: VisualSceneKind::FieldClash,
            tile: pos,
            secondary_tile: None,
            realm_color: 2,
            participants: vec![pid],
            ttl_subticks: 6,
            label: "Escort drove off road bandits".to_string(),
        });
        return false;
    }

    // 2. Skilled fighter or knight can fight free (50% chance)
    if (is_knight || combat >= 55) && world.rng.chance_pct(50) {
        if let Some(p) = world.person_mut(pid) {
            p.health = p.health.saturating_sub(8).max(12);
            p.skills.combat = p.skills.combat.saturating_add(1).min(100);
        }
        world.push_visual_scene(VisualScene {
            kind: VisualSceneKind::FieldClash,
            tile: pos,
            secondary_tile: None,
            realm_color: 1,
            participants: vec![pid],
            ttl_subticks: 6,
            label: "Traveler fought off bandits".to_string(),
        });
        return false;
    }

    // 3. Robbed! Conserved coin flows directly into the OutlawBand's treasury + rations lost + injury!
    let stolen_gold = if wealth >= 4 {
        (wealth / 3).clamp(4, 30).min(wealth)
    } else {
        0
    };
    let stolen_rations = mission.rations_days.min(3);
    mission.rations_days = mission.rations_days.saturating_sub(stolen_rations);
    let dmg = world.rng.gen_range_u32(8, 19) as u8;
    let is_inhabited = world.inhabited_person == Some(pid);
    let floor = if is_inhabited { 5 } else { 0 };

    let mut died = false;
    if let Some(p) = world.person_mut(pid) {
        p.wealth -= stolen_gold;
        p.stress = p.stress.saturating_add(12).min(100);
        p.health = p.health.saturating_sub(dmg).max(floor);
        p.cooldowns.remove("hired_escort");
        if p.health == 0 {
            p.cooldowns.remove("mounted_steed");
            died = true;
        }
    }
    world.camps[bandit_camp_idx].treasury =
        world.camps[bandit_camp_idx].treasury.saturating_add(stolen_gold);
    world.camps[bandit_camp_idx].rations_days = world.camps[bandit_camp_idx]
        .rations_days
        .saturating_add(stolen_rations)
        .min(40);
    world.counters.route_linked_bandits_and_pirates =
        world.counters.route_linked_bandits_and_pirates.saturating_add(1);

    let cname = world.camps[bandit_camp_idx].name.clone();
    let pname = world.full_name(pid);
    world.push_visual_scene(VisualScene {
        kind: VisualSceneKind::FieldClash,
        tile: pos,
        secondary_tile: None,
        realm_color: 1,
        participants: vec![pid],
        ttl_subticks: 6,
        label: "Bandit ambush on traveler".to_string(),
    });

    if died {
        world.economy_ledger.scholar_manuscripts.remove(&pid);
        crate::chronicle::log_chronicle(
            world,
            ChronicleCategory::War,
            false,
            format!("{} slew {} on the road", cname, pname),
            format!(
                "Highwaymen ambushed an unescorted traveler and took {}g and {}d of rations.",
                stolen_gold, stolen_rations
            ),
            Some(mission.origin_town),
            Some(pos),
            vec![pid],
            None,
        );
        crate::people::on_person_died(world, pid, DeathCause::Battle);
        return true;
    }

    if stolen_gold >= 8 {
        crate::chronicle::log_chronicle(
            world,
            ChronicleCategory::Economy,
            false,
            format!("{} robbed {} of {}g on the road", cname, pname, stolen_gold),
            format!(
                "Bandits waylaid an unescorted traveler, seizing {}g and {}d of provisions.",
                stolen_gold, stolen_rations
            ),
            Some(mission.origin_town),
            Some(pos),
            vec![pid],
            None,
        );
    }
    false
}

/// Seasonal physical Watchman/Knight bounty patrols against nearby `OutlawBand`s
/// and causal outlaw breakoffs from starving, homeless, desperate, and cruel commoners.
fn step_season_bounty_patrols_and_causal_bandits(world: &mut SimWorld) {
    // 1. Physical Watchman / Knight Bounty Patrols (`FieldMissionKind::CampMarch`)
    let camp_start = world.first_active_camp.min(world.camps.len());
    let active_outlaws: Vec<(crate::id::CampId, (u16, u16), u16)> = world.camps[camp_start..]
        .iter()
        .filter(|c| c.active && c.kind == crate::types::CampKind::OutlawBand)
        .map(|c| {
            let lm = crate::topology::landmass_at(world, c.tile.0, c.tile.1);
            (c.id, c.tile, lm)
        })
        .collect();

    let mut patrols_sent = 0usize;
    for &(cid, ctile, clm) in &active_outlaws {
        if patrols_sent >= 3 {
            break;
        }
        // Skip if a patrol is already marching on this camp
        let already_hunted = world.people[world.first_alive_person.min(world.people.len())..]
            .iter()
            .any(|p| {
                p.alive
                    && matches!(
                        &p.activity,
                        ActivityMode::InFieldMission { mission }
                            if mission.kind == FieldMissionKind::CampMarch(cid)
                                && !world.camps[cid.index()].members.contains(&p.id)
                                && world.camps[cid.index()].leader_id != p.id
                    )
            });
        if already_hunted {
            continue;
        }
        let nearest_town = world
            .towns
            .iter()
            .filter(|t| {
                t.alive
                    && t.under_siege.is_none()
                    && t.residents.len() >= 10
                    && (clm == 0 || t.landmass_id == clm)
                    && chebyshev_dist(t.center, ctile) <= 24
            })
            .min_by_key(|t| chebyshev_dist(t.center, ctile))
            .map(|t| t.id);
        let Some(tid) = nearest_town else {
            continue;
        };
        let hunter = world.town(tid).and_then(|t| {
            t.residents.iter().copied().find(|&pid| {
                world.inhabited_person != Some(pid)
                    && world.person(pid).is_some_and(|p| {
                        p.alive
                            && p.age >= 16
                            && !p.occupation_locked
                            && p.health >= 70
                            && matches!(p.activity, ActivityMode::InTown { .. })
                            && (p.is_knight
                                || matches!(
                                    p.role,
                                    SocialRole::Commoner {
                                        work: crate::types::CommonerWork::Watchman
                                    }
                                ))
                    })
            })
        });
        if let Some(hid) = hunter {
            if start_field_mission(world, hid, FieldMissionKind::CampMarch(cid), tid, ctile, None) {
                patrols_sent += 1;
            }
        }
    }

    // 2. Causal Bandits: starving, homeless, desperate, and cruel commoners break off into OutlawBands!
    let mut active_outlaw_count = active_outlaws.len();
    let town_ids: Vec<TownId> = world
        .towns
        .iter()
        .filter(|t| t.alive && t.residents.len() >= 8)
        .map(|t| t.id)
        .collect();

    for tid in town_ids {
        let Some((center, lm, total_food, residents)) = world.town(tid).map(|t| {
            let food = t.granary_food
                + t.stockpiles[GoodKind::Grain as usize]
                + t.stockpiles[GoodKind::Bread as usize]
                + t.stockpiles[GoodKind::Fish as usize];
            (t.center, t.landmass_id, food, t.residents.clone())
        }) else {
            continue;
        };

        let desperate: Vec<PersonId> = residents
            .into_iter()
            .filter(|&pid| {
                world.inhabited_person != Some(pid)
                    && world.person(pid).is_some_and(|p| {
                        p.alive
                            && p.age >= 16
                            && !p.occupation_locked
                            && matches!(p.activity, ActivityMode::InTown { .. })
                            && matches!(p.role, SocialRole::Commoner { .. })
                            && (p.hunger < 30 || total_food == 0)
                            && p.home_property.is_none()
                            && p.wealth < 4
                            && (p.mind.compassionate_vs_cruel <= -20
                                || p.traits.contains(&crate::types::Trait::Cruel))
                    })
            })
            .take(3)
            .collect();

        if desperate.is_empty() {
            continue;
        }

        // First try joining an existing nearby OutlawBand on the same landmass
        let nearby_camp = world.camps[camp_start..]
            .iter()
            .position(|c| {
                c.active
                    && c.kind == crate::types::CampKind::OutlawBand
                    && c.members.len() < 8
                    && chebyshev_dist(c.tile, center) <= 28
                    && (lm == 0 || crate::topology::landmass_at(world, c.tile.0, c.tile.1) == lm)
            })
            .map(|off| camp_start + off);

        if let Some(ci) = nearby_camp {
            let pid = desperate[0];
            if !world.rng.chance_pct(35) {
                continue;
            }
            let cid = world.camps[ci].id;
            let ctile = world.camps[ci].tile;
            if let Some(tw) = world.town_mut(tid) {
                tw.residents.retain(|&id| id != pid);
            }
            crate::politics::strip_outlaw_properties(world, pid);
            if !world.camps[ci].members.contains(&pid) {
                world.camps[ci].members.push(pid);
            }
            if let Some(p) = world.person_mut(pid) {
                p.role = SocialRole::Outcast {
                    kind: OutcastKind::Outlaw,
                };
                p.workplace = None;
                p.tile = ctile;
                p.prev_tile = ctile;
                p.walk_target = None;
                p.walk_path.clear();
                p.activity = ActivityMode::InFieldMission {
                    mission: FieldMission {
                        kind: FieldMissionKind::CampMarch(cid),
                        origin_town: tid,
                        target_tile: ctile,
                        rations_days: 14,
                        camped_tonight: false,
                        sponsor_id: None,
                        returning_home: false,
                        path: Vec::new(),
                        discovered_towns: Vec::new(),
                        pending_proposal: None,
                        target_realm: None,
                    },
                };
            }
            register_field_traveler(world, pid);
        } else if desperate.len() >= 2 && active_outlaw_count < 6 && world.rng.chance_pct(30) {
            // Break off together (`>= 2` members strictly preserving `one_member_camps == 0`)!
            let camp_tile = find_outside_town_walkable_tile(world, tid, 5);
            let cid = crate::id::CampId(world.camps.len() as u32);
            let leader = desperate[0];
            let members = desperate.clone();
            let lname = world.full_name(leader);
            let tname = world
                .town(tid)
                .map(|t| t.name.clone())
                .unwrap_or_else(|| "the frontier".to_string());
            world.camps.push(crate::types::LandlessCamp {
                id: cid,
                name: format!("{}'s Outlaws", lname),
                kind: crate::types::CampKind::OutlawBand,
                leader_id: leader,
                members: members.clone(),
                tile: camp_tile,
                target_tile: camp_tile,
                treasury: 0,
                rations_days: 14,
                hired_by: None,
                unpaid_seasons: 0,
                active_contract: None,
                active: true,
            });
            active_outlaw_count += 1;
            for &pid in &members {
                if let Some(tw) = world.town_mut(tid) {
                    tw.residents.retain(|&id| id != pid);
                }
                crate::politics::strip_outlaw_properties(world, pid);
                if let Some(p) = world.person_mut(pid) {
                    p.role = SocialRole::Outcast {
                        kind: OutcastKind::Outlaw,
                    };
                    p.workplace = None;
                    p.tile = camp_tile;
                    p.prev_tile = camp_tile;
                    p.walk_target = None;
                    p.walk_path.clear();
                    p.activity = ActivityMode::InFieldMission {
                        mission: FieldMission {
                            kind: FieldMissionKind::CampMarch(cid),
                            origin_town: tid,
                            target_tile: camp_tile,
                            rations_days: 14,
                            camped_tonight: false,
                            sponsor_id: None,
                            returning_home: false,
                            path: Vec::new(),
                            discovered_towns: Vec::new(),
                            pending_proposal: None,
                            target_realm: None,
                        },
                    };
                }
                register_field_traveler(world, pid);
            }
            crate::chronicle::log_chronicle(
                world,
                ChronicleCategory::Politics,
                false,
                format!("Desperate outlaws broke away from {} under {}", tname, lname),
                "Starving, homeless, and ruthless commoners fled into the wilds to form an outlaw band.".to_string(),
                Some(tid),
                Some(camp_tile),
                members,
                None,
            );
        }
    }
}
