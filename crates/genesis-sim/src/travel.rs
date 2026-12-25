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

/// Returns a guaranteed foot-passable land tile (`topology::is_passable_on_foot == true`),
/// scanning outward from `preferred`, then falling back to any living town center, then any
/// walkable land tile on the map. NEVER returns an ocean/water tile!
pub fn find_nearest_walkable_land(world: &SimWorld, preferred: (u16, u16)) -> (u16, u16) {
    if world.in_bounds(preferred.0 as i32, preferred.1 as i32)
        && crate::topology::is_passable_on_foot(world, preferred.0, preferred.1)
    {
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
                if world.in_bounds(nx, ny)
                    && crate::topology::is_passable_on_foot(world, nx as u16, ny as u16)
                {
                    return (nx as u16, ny as u16);
                }
            }
        }
    }
    if let Some(t) = world.towns.iter().find(|t| {
        t.alive && crate::topology::is_passable_on_foot(world, t.center.0, t.center.1)
    }) {
        return t.center;
    }
    for y in 0..world.height {
        for x in 0..world.width {
            if crate::topology::is_passable_on_foot(world, x, y) {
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
        .map(|t| {
            if t.wall_tiles.is_empty() {
                4u16
            } else {
                t.wall_tiles
                    .iter()
                    .map(|&wt| chebyshev_dist(t.center, wt))
                    .max()
                    .unwrap_or(5)
                    .clamp(4, 10)
            }
        })
        .unwrap_or(4);

    let start_r = base_r.saturating_add(min_extra_dist.max(2));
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

    // Fallback: full-ring scan outward for any walkable land tile outside perimeter.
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
                    if crate::topology::is_passable_on_foot(world, ux, uy)
                        && !is_inside_town_perimeter(world, town_id, (ux, uy))
                    {
                        return (ux, uy);
                    }
                }
            }
        }
    }
    // Fallback 2: on tiny archipelago islands where no dry tile exists within r<=40 outside perimeter,
    // relocate to another living town's outskirts or any dry walkable tile >= 5 tiles from `center`!
    for other in &world.towns {
        if other.alive && other.id != town_id {
            let oc = find_nearest_walkable_land(world, other.center);
            if chebyshev_dist(oc, center) >= 5 && !is_inside_town_perimeter(world, town_id, oc) {
                return oc;
            }
        }
    }
    for y in 0..world.height {
        for x in 0..world.width {
            if chebyshev_dist((x, y), center) >= 5
                && crate::topology::is_passable_on_foot(world, x, y)
                && !is_inside_town_perimeter(world, town_id, (x, y))
            {
                return (x, y);
            }
        }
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
            if !crate::topology::is_passable_on_foot(world, ux, uy) {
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
            candidates.push(((ux, uy), dist_sq + road_bonus));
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
    let path = crate::topology::find_land_route(world, start_tile, target_tile).unwrap_or_default();

    if let Some(pm) = world.person_mut(person_id) {
        pm.tile = start_tile;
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
            },
        };
        true
    } else {
        false
    }
}

/// Per-phase movement and self-sufficiency tick for all `ActivityMode::InFieldMission`,
/// `ActivityMode::WildernessExile`, and moving `LandlessCamp` groups.
pub fn step_phase_travelers(world: &mut SimWorld) {
    let phase = world.clock.phase;
    let is_winter = world.clock.season == Season::Winter;
    let is_blizzard = world.climate.global_weather == WeatherKind::Blizzard;

    // On Day 2 of each season (starting Year 1 Summer / Year 2 Spring), dispatch visible land explorers.
    if phase == DayPhase::Dawn && world.clock.day_in_season == 2 {
        step_season_land_explorers(world);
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
        if !crate::topology::is_passable_on_foot(world, camp_tile.0, camp_tile.1) {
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
                world.camps[ci].tile = next;
                for pid in std::iter::once(leader_id).chain(members.into_iter()) {
                    if let Some(p) = world.person_mut(pid) {
                        if p.alive {
                            p.tile = next;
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
                let raid_target = world
                    .caravans
                    .iter()
                    .filter(|cv| chebyshev_dist(cv.tile, c_tile) <= 18)
                    .min_by_key(|cv| chebyshev_dist(cv.tile, c_tile))
                    .map(|cv| cv.tile)
                    .or_else(|| {
                        world
                            .towns
                            .iter()
                            .filter(|t| t.alive && chebyshev_dist(t.center, c_tile) <= 18)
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
            // If outlaws approach within 4 tiles of a defended town, town watch intercepts with FieldClash!
            if let Some(tid) = world.towns.iter().find_map(|t| {
                if t.alive && t.garrison_strength >= 3 && chebyshev_dist(t.center, c_tile) <= 4 {
                    Some(t.id)
                } else {
                    None
                }
            }) {
                let retreat = find_outside_town_walkable_tile(world, tid, 6);
                world.camps[ci].target_tile = retreat;
                world.push_visual_scene(crate::types::VisualScene {
                    kind: crate::types::VisualSceneKind::FieldClash,
                    tile: c_tile,
                    secondary_tile: world.town(tid).map(|t| t.center),
                    realm_color: 1,
                    participants: vec![c_leader],
                    ttl_subticks: 10,
                    label: "Town watch drove off raiders".to_string(),
                });
            }
        }
    }
    }

    // 2. Advance every individual `InFieldMission` and `WildernessExile` traveler.
    let person_count = world.people.len();
    for idx in 0..person_count {
        let pid = PersonId(idx as u32);
        let (alive, tile, exiled_from, exploration, foraging, activity) = {
            let p = &world.people[idx];
            if !p.alive {
                continue;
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
                // Caravan traders are driven and settled by `trade.rs` — never override or teleport them here.
                if mission.kind == FieldMissionKind::TradeCaravan {
                    continue;
                }

                // Guarantee traveler stands on passable land (zero water walking!).
                let mut cur_tile = tile;
                if !crate::topology::is_passable_on_foot(world, cur_tile.0, cur_tile.1) {
                    cur_tile = find_outside_town_walkable_tile(world, mission.origin_town, 1);
                    if let Some(p) = world.person_mut(pid) {
                        p.tile = cur_tile;
                    }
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
                    if let Some(p) = world.person_mut(pid) {
                        p.energy = p.energy.saturating_add(38).min(100);
                        if mission.rations_days > 0 {
                            p.hunger = p.hunger.max(85);
                            p.thirst = p.thirst.max(85);
                        } else {
                            p.hunger = p.hunger.saturating_sub(12);
                            p.thirst = p.thirst.saturating_sub(12);
                            if is_winter && is_blizzard {
                                p.health = p.health.saturating_sub(5);
                            }
                        }
                        p.activity = ActivityMode::InFieldMission { mission };
                    }
                    if world.person(pid).is_some_and(|p| p.health == 0) {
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
                        // Wild Foraging scaled by Foraging skill & local terrain!
                        let t_kind = world.tile(cur_tile.0, cur_tile.1).terrain;
                        let terrain_bonus: u16 = match t_kind {
                            crate::types::TerrainKind::FertileFloodplain
                            | crate::types::TerrainKind::Forest
                            | crate::types::TerrainKind::DenseDeepwoods
                            | crate::types::TerrainKind::Oasis => 4,
                            crate::types::TerrainKind::Plains
                            | crate::types::TerrainKind::Steppe
                            | crate::types::TerrainKind::Hills => 3,
                            _ => 2,
                        };
                        let winter_penalty = if is_winter { 1 } else { 0 };
                        let deer_bonus = if world
                            .deer_herds
                            .iter()
                            .any(|d| chebyshev_dist(d.tile, cur_tile) <= 4)
                        {
                            3
                        } else {
                            0
                        };
                        let yield_days = (terrain_bonus + (foraging as u16 / 20) + deer_bonus)
                            .saturating_sub(winter_penalty)
                            .max(2);
                        mission.rations_days = mission.rations_days.saturating_add(yield_days).min(20);
                        let gain_foraging = world.rng.chance_pct(15);
                        if let Some(p) = world.person_mut(pid) {
                            p.hunger = p.hunger.max(80);
                            p.thirst = p.thirst.max(80);
                            if gain_foraging {
                                p.skills.foraging = p.skills.foraging.saturating_add(1).min(100);
                            }
                        }
                    }
                }

                // Smooth per-phase daytime stepping: 1 tile per daytime phase (Dawn, Day, Dusk)
                // along `mission.path` (fallback `step_one_land_tile`) instead of multi-tile bursts!
                let prev_dist = chebyshev_dist(cur_tile, mission.target_tile);
                let mut stepped = false;
                if chebyshev_dist(cur_tile, mission.target_tile) > 1 {
                    while let Some(&next_wp) = mission.path.first() {
                        if next_wp == cur_tile {
                            mission.path.remove(0);
                            continue;
                        }
                        if chebyshev_dist(cur_tile, next_wp) <= 1
                            && crate::topology::is_passable_on_foot(world, next_wp.0, next_wp.1)
                            && exiled_from.is_none_or(|bf| !is_inside_town_perimeter(world, bf, next_wp))
                        {
                            cur_tile = mission.path.remove(0);
                            stepped = true;
                        } else {
                            mission.path.clear();
                        }
                        break;
                    }
                    if !stepped {
                        if let Some(next) =
                            step_one_land_tile(world, cur_tile, mission.target_tile, false, exiled_from)
                        {
                            cur_tile = next;
                            stepped = true;
                        }
                    }
                }
                let new_dist = chebyshev_dist(cur_tile, mission.target_tile);

                // En-route discoveries on Dawn or whenever a LandExplore scout steps onto a new tile!
                let mut discovered_first_contact = false;
                if phase == DayPhase::Dawn || (stepped && mission.kind == FieldMissionKind::LandExplore) {
                    discovered_first_contact =
                        record_en_route_discoveries(world, pid, mission.origin_town, cur_tile);
                }

                // If an outbound LandExplore scout made first contact, flip them to walk home with word!
                if discovered_first_contact
                    && mission.kind == FieldMissionKind::LandExplore
                    && !mission.returning_home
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
                        let safe = safe_town_tile(world, mission.origin_town);
                        if let Some(p) = world.person_mut(pid) {
                            p.prev_tile = p.tile;
                            p.tile = if new_dist <= 2 { cur_tile } else { safe };
                            p.carrying = CarryKind::None;
                            p.activity = ActivityMode::InTown {
                                task: TownTask::Idle,
                            };
                        }
                    }
                } else if new_dist <= 2
                    || timed_out_delve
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
                let too_close = world
                    .town(banished_from)
                    .is_some_and(|t| t.alive && chebyshev_dist(camp_tile, t.center) <= 3);
                if too_close
                    || is_inside_town_perimeter(world, banished_from, camp_tile)
                    || !crate::topology::is_passable_on_foot(world, camp_tile.0, camp_tile.1)
                {
                    camp_tile = find_outside_town_walkable_tile(world, banished_from, 3);
                }

                // Self-sufficient wilderness foraging.
                if let Some(p) = world.person_mut(pid) {
                    p.tile = camp_tile;
                    p.hunger = p.hunger.max(70);
                    p.thirst = p.thirst.max(70);
                    p.energy = p.energy.max(70);
                    p.activity = ActivityMode::WildernessExile {
                        banished_from,
                        camp_tile,
                    };
                }

                // Periodically check if another reachable known town exists on the same landmass to seek refuge.
                if phase == DayPhase::Dawn && world.rng.chance_pct(10) {
                    let my_lm = world
                        .topology
                        .landmass_id
                        .get(world.tile_idx(camp_tile.0, camp_tile.1))
                        .copied()
                        .unwrap_or(0);
                    let refuge = world.towns.iter().find(|t| {
                        t.alive
                            && t.id != banished_from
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

    // 3. Authoritative Exile Integrity Guard (runs identically on 1x & 100x at Dawn & Night):
    // Guarantee no living exiled person is ever in `banished_from.residents`, `InTown` at `banished_from`,
    // or standing within <= 4 tiles of `banished_from.center` (`exiled_inside_banishing_town == 0`).
    if matches!(phase, DayPhase::Dawn | DayPhase::Night) {
        let exiled_ids: Vec<(PersonId, TownId)> = world
            .people
            .iter()
            .filter_map(|p| {
                if p.alive {
                    p.exiled_from.map(|bt| (p.id, bt))
                } else {
                    None
                }
            })
            .collect();
        for (pid, bt) in exiled_ids {
            if let Some(t) = world.town_mut(bt) {
                t.residents.retain(|&id| id != pid);
            }
            let needs_relocate = world.person(pid).is_some_and(|p| {
                let in_banished_town =
                    matches!(p.activity, ActivityMode::InTown { .. }) && p.home_town == bt;
                let too_close = world
                    .town(bt)
                    .is_some_and(|t| t.alive && chebyshev_dist(p.tile, t.center) <= 4);
                in_banished_town || too_close
            });
            if needs_relocate {
                let camp = find_outside_town_walkable_tile(world, bt, 4);
                if let Some(p) = world.person_mut(pid) {
                    p.prev_tile = camp;
                    p.tile = camp;
                    if matches!(p.activity, ActivityMode::InTown { .. }) && p.home_town == bt {
                        p.activity = ActivityMode::WildernessExile {
                            banished_from: bt,
                            camp_tile: camp,
                        };
                    }
                }
            }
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
        if !already_known {
            crate::diplomacy::handle_first_contact(world, origin_town, other, Some(person_id));
            world.counters.physical_first_contacts =
                world.counters.physical_first_contacts.saturating_add(1);
            made_first_contact = true;
        }
        exchange_carrier_intel(world, origin_town, other);
    }

    // Chart promising inland colony/outpost sites (>= 5 tiles from ocean, >= MIN_TOWN_SPACING from all towns)!
    if world.in_bounds(tile.0 as i32, tile.1 as i32) && world.tile(tile.0, tile.1).terrain.is_habitable() {
        let can_chart_more = world
            .town(origin_town)
            .is_some_and(|t| t.charted_inland_sites.len() < 6);
        let far_from_towns = can_chart_more
            && world.towns.iter().all(|t| {
                !t.alive || chebyshev_dist(t.center, tile) >= crate::types::MIN_TOWN_SPACING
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
            if !near_ocean {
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
                    let origin_dist = world
                        .town(origin_town)
                        .map(|t| chebyshev_dist(t.center, tile))
                        .unwrap_or(0);
                    let site_origin = if near_pass || origin_dist >= 18 {
                        FoundingOrigin::RoyalBorderFortress
                    } else if near_river || tinfo.road != crate::types::RoadTier::None {
                        FoundingOrigin::TradeOutpost
                    } else if tinfo.ore_richness >= 30
                        || matches!(
                            tinfo.terrain,
                            TerrainKind::Hills | TerrainKind::DenseDeepwoods | TerrainKind::Forest
                        )
                    {
                        FoundingOrigin::ResourceOutpost
                    } else if near_mythic {
                        FoundingOrigin::MonasticShrine
                    } else {
                        FoundingOrigin::OvercrowdedColony
                    };
                    if let Some(ot) = world.town_mut(origin_town) {
                        ot.charted_inland_sites.push((tile.0, tile.1, site_origin));
                    }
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
            if let Some(p) = world.person_mut(pid) {
                p.stress = p.stress.saturating_sub(20);
                p.prestige += 8;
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
            return_traveler_home(world, pid, mission.origin_town);
        }
        FieldMissionKind::DiplomaticEnvoy => {
            let target_town = world
                .towns
                .iter()
                .filter(|t| t.alive && chebyshev_dist(t.center, mission.target_tile) <= 5)
                .map(|t| t.id)
                .next();
            if let Some(dt) = target_town {
                exchange_carrier_intel(world, mission.origin_town, dt);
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
            } else {
                return_traveler_home(world, pid, mission.origin_town);
            }
        }
        FieldMissionKind::SettlerExpedition => {
            // Attempt to found an inland colony/outpost (honoring charted FoundingOrigin) if spacing & habitability allow!
            let tile = mission.target_tile;
            let spacing_ok = world.towns.iter().all(|t| {
                !t.alive || chebyshev_dist(t.center, tile) >= crate::types::MIN_TOWN_SPACING
            });
            let habitable = world.in_bounds(tile.0 as i32, tile.1 as i32)
                && world.tile(tile.0, tile.1).terrain.is_habitable();
            if spacing_ok && habitable && world.living_town_count() < 28 {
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
                if crate::maritime::found_settlement_from_expedition(
                    world,
                    mission.origin_town,
                    tile,
                    settlers,
                    chosen_origin,
                    false,
                )
                .is_some()
                {
                    world.counters.inland_colonies_founded =
                        world.counters.inland_colonies_founded.saturating_add(1);
                }
            } else {
                return_traveler_home(world, pid, mission.origin_town);
            }
        }
        FieldMissionKind::CampMarch(camp_id) => {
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
        FieldMissionKind::LandExplore => {
            record_en_route_discoveries(world, pid, mission.origin_town, mission.target_tile);
            if let Some(p) = world.person_mut(pid) {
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

    for tid in town_ids {
        // Skip if this town already has an active LandExplore scout out in the field.
        let has_active_scout = world.people.iter().any(|p| {
            p.alive
                && matches!(
                    &p.activity,
                    ActivityMode::InFieldMission { mission }
                        if mission.origin_town == tid && mission.kind == FieldMissionKind::LandExplore
                )
        });
        if has_active_scout {
            continue;
        }

        let Some((origin_center, origin_lm, known)) = world
            .town(tid)
            .map(|t| (t.center, t.landmass_id, t.known_towns.clone()))
        else {
            continue;
        };

        // Target nearest unknown living town on the same landmass (or nearest undiscovered region!).
        let target_tile = world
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

    let (cur_tile, cur_kind, cur_sponsor) = match world.person(pid) {
        Some(p) => match &p.activity {
            ActivityMode::InFieldMission { mission } => (p.tile, mission.kind, mission.sponsor_id),
            _ => (p.tile, FieldMissionKind::LandExplore, None),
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
                },
            };
        }
        return;
    }

    if let Some(p) = world.person_mut(pid) {
        p.prev_tile = p.tile;
        p.tile = safe_tile;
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
    if let Some(t) = world.town_mut(from_town) {
        t.residents.retain(|&id| id != person_id);
    }
    for prop in &mut world.properties {
        prop.tenants.retain(|&id| id != person_id);
        prop.apprentices.retain(|&id| id != person_id);
    }
    for title in &mut world.titles {
        title.council.remove_person(person_id);
        if title.regent.as_ref().is_some_and(|r| r.regent_id == person_id) {
            title.regent = None;
        }
    }

    let camp_tile = find_outside_town_walkable_tile(world, from_town, 4);
    let from_lm = world.town(from_town).map(|t| t.landmass_id).unwrap_or(0);

    // Check for another known reachable town on the same landmass to walk to for refuge.
    let refuge_target = world
        .town(from_town)
        .and_then(|bt| {
            bt.known_towns
                .iter()
                .copied()
                .find(|&other| {
                    other != from_town
                        && world.town(other).is_some_and(|ot| {
                            ot.alive
                                && ot.under_siege.is_none()
                                && (from_lm == 0 || ot.landmass_id == from_lm)
                        })
                })
        });

    if let Some(p) = world.person_mut(person_id) {
        p.exiled_from = Some(from_town);
        p.role = SocialRole::Outcast {
            kind: OutcastKind::Exile,
        };
        p.prev_tile = camp_tile;
        p.tile = camp_tile;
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

    let name = world.full_name(person_id);
    let tname = world
        .town(from_town)
        .map(|t| t.name.clone())
        .unwrap_or_else(|| "the town".to_string());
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
