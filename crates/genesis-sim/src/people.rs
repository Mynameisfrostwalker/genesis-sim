//! Villager Life enactment, mutually exclusive `SocialRole`/`ActivityMode` transitions,
//! atomic `on_person_died` cleanup, 16-Axis Mind, Stress & Mental Breaks, Wards/Hostages,
//! Transparent Opinion Breakdown, House-Level Memory & Blood Feuds, and Social Mobility.
//! Owned in Wave 2B by `sim-politics`.

use crate::id::{HouseId, PersonId, TitleId, TownId};
use crate::rng::SimRng;
use crate::types::{
    ActivityMode, ArtifactKind, BuildingKind, BurgherRank, CarryKind, ChronicleCategory,
    CommonerWork, CopingTrait, CraftKind, DailyOrder, DayPhase, DeathCause, HeirCandidate, House,
    HouseMemory, Memory, MindAxes, OpinionBreakdown, OpinionModifier, RelationshipKind, Season,
    SettlementStage, SiteKind, SocialRole, SpecialRight, SuccessionHandoff, TerrainKind, TownTask,
    Trait, VisualScene, VisualSceneKind, WallKind,
};
use crate::world::SimWorld;
use std::collections::{BTreeMap, BTreeSet, VecDeque};

// ============================================================================
// Core State Helpers
// ============================================================================

#[inline]
pub fn is_imprisoned(world: &SimWorld, person_id: PersonId) -> bool {
    world
        .person(person_id)
        .is_some_and(|p| matches!(p.activity, ActivityMode::Imprisoned { .. }))
}

/// Returns `true` if `town_id` is a fragile young settlement (`< 30` living pop OR `< 6`
/// married couples). Murder plots, executions, and lethal duels are disabled/softened in
/// fragile towns so Year-1 hamlets survive and grow!
pub fn is_town_fragile(world: &SimWorld, town_id: TownId) -> bool {
    let Some(tw) = world.town(town_id) else {
        return true;
    };
    let mut living = 0usize;
    let mut married_people = 0usize;
    for &pid in &tw.residents {
        if let Some(p) = world.person(pid) {
            if p.alive {
                living += 1;
                if p.spouse.is_some() {
                    married_people += 1;
                }
            }
        }
    }
    living < 30 || (married_people / 2) < 6
}

/// Checks whether a foot villager may legally step onto `(x, y)`:
/// strictly passable on foot (never open water/mountain; `TerrainKind::River` ONLY walkable if bridged!),
/// AND never standing on a solid `TimberPalisade`/`StoneWall`/`TimberTower`/`Watchtower`
/// (routing through `Gatehouse` / `TimberGate` tiles instead!).
#[inline]
pub fn is_walkable_villager_tile(world: &SimWorld, x: u16, y: u16) -> bool {
    if !crate::topology::is_passable_on_foot(world, x, y) {
        return false;
    }
    let tile = world.tile(x, y);
    if tile.terrain == TerrainKind::River
        && tile.road == crate::types::RoadTier::None
        && !matches!(
            tile.bridge,
            crate::types::BridgeMaterial::Timber | crate::types::BridgeMaterial::StoneArch
        )
    {
        return false;
    }
    !matches!(
        tile.wall,
        WallKind::TimberPalisade | WallKind::StoneWall | WallKind::TimberTower | WallKind::Watchtower
    )
}

/// Finds the nearest dry walkable villager tile toward `town_center` if a villager is stranded on
/// an unbridged river or newly built wall tile.
fn nearest_dry_villager_tile(world: &SimWorld, pos: (u16, u16), town_center: (u16, u16)) -> (u16, u16) {
    if is_walkable_villager_tile(world, pos.0, pos.1) {
        return pos;
    }
    for r in 1i32..=4 {
        let mut best: Option<(u32, (u16, u16))> = None;
        for dy in -r..=r {
            for dx in -r..=r {
                if dx.abs() != r && dy.abs() != r {
                    continue;
                }
                let nx = pos.0 as i32 + dx;
                let ny = pos.1 as i32 + dy;
                if world.in_bounds(nx, ny) {
                    let cand = (nx as u16, ny as u16);
                    if is_walkable_villager_tile(world, cand.0, cand.1) {
                        let d2 = (cand.0.abs_diff(town_center.0) as u32).pow(2)
                            + (cand.1.abs_diff(town_center.1) as u32).pow(2);
                        if best.is_none_or(|(bd, _)| d2 < bd) {
                            best = Some((d2, cand));
                        }
                    }
                }
            }
        }
        if let Some((_, c)) = best {
            return c;
        }
    }
    if is_walkable_villager_tile(world, town_center.0, town_center.1) {
        town_center
    } else {
        pos
    }
}

/// Deterministic lightweight integer hash for visual-only movement/wildlife steering
/// (NEVER reads or mutates `world.rng`, preserving bit-exact `1x` vs `100x` determinism).
#[inline]
pub fn vis_hash_u32(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7FEB_352D);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846C_A68B);
    x ^= x >> 16;
    x
}

#[inline]
fn vis_rand_01(seed: u32) -> f32 {
    ((vis_hash_u32(seed) & 0x00FF_FFFF) as f32) / (0x0100_0000 as f32)
}

/// Checks whether a straight line in continuous tile space stays strictly on walkable land tiles
/// (prevents string-pulling from cutting through water, mountains, or solid walls).
fn has_walkable_los(world: &SimWorld, a: (u16, u16), b: (u16, u16)) -> bool {
    let dx = b.0 as f32 - a.0 as f32;
    let dy = b.1 as f32 - a.1 as f32;
    let dist = (dx * dx + dy * dy).sqrt();
    let steps = (dist * 2.5).ceil().max(1.0) as i32;
    for i in 1..steps {
        let t = i as f32 / steps as f32;
        let sx = (a.0 as f32 + 0.5 + dx * t).floor() as i32;
        let sy = (a.1 as f32 + 0.5 + dy * t).floor() as i32;
        if !world.in_bounds(sx, sy) || !is_walkable_villager_tile(world, sx as u16, sy as u16) {
            return false;
        }
    }
    true
}

/// Bounded deterministic 8-neighbor diagonal BFS pathfinder with corner-cutting protection
/// and line-of-sight string-pulling so villagers walk naturally in diagonals/curves rather than
/// robotic orthogonal L-shapes. Never touches `SimRng`.
pub fn compute_local_walk_path(
    world: &SimWorld,
    start: (u16, u16),
    goal: (u16, u16),
    max_radius: u16,
) -> Vec<(u16, u16)> {
    if start == goal || !is_walkable_villager_tile(world, goal.0, goal.1) {
        return Vec::new();
    }
    if start.0.abs_diff(goal.0) + start.1.abs_diff(goal.1) > max_radius {
        return Vec::new();
    }
    // Fast direct diagonal line-of-sight shortcut for open clearings & meadows!
    if start.0.abs_diff(goal.0).max(start.1.abs_diff(goal.1)) <= 10 && has_walkable_los(world, start, goal) {
        return vec![goal];
    }
    let mut queue = VecDeque::new();
    let mut came_from: BTreeMap<(u16, u16), (u16, u16)> = BTreeMap::new();
    let mut visited: BTreeSet<(u16, u16)> = BTreeSet::new();
    queue.push_back(start);
    visited.insert(start);

    let mut found = false;
    let mut expanded = 0usize;
    const DIRS: [(i32, i32); 8] = [
        (1, 0), (-1, 0), (0, 1), (0, -1),
        (1, 1), (-1, 1), (-1, -1), (1, -1),
    ];
    while let Some(cur) = queue.pop_front() {
        if cur == goal {
            found = true;
            break;
        }
        expanded += 1;
        if expanded > 280 {
            break;
        }
        for (dx, dy) in DIRS {
            let nx = cur.0 as i32 + dx;
            let ny = cur.1 as i32 + dy;
            if !world.in_bounds(nx, ny) {
                continue;
            }
            let nt = (nx as u16, ny as u16);
            if nt.0.abs_diff(start.0) + nt.1.abs_diff(start.1) > max_radius {
                continue;
            }
            if visited.contains(&nt) || !is_walkable_villager_tile(world, nt.0, nt.1) {
                continue;
            }
            // Prevent diagonal corner-cutting through solid wall corners or rivers!
            if dx != 0 && dy != 0 {
                let ax = (cur.0 as i32 + dx) as u16;
                let ay = cur.1;
                let bx = cur.0;
                let by = (cur.1 as i32 + dy) as u16;
                if !is_walkable_villager_tile(world, ax, ay)
                    || !is_walkable_villager_tile(world, bx, by)
                {
                    continue;
                }
            }
            visited.insert(nt);
            came_from.insert(nt, cur);
            queue.push_back(nt);
        }
    }

    if !found {
        return Vec::new();
    }
    let mut raw = Vec::new();
    let mut cur = goal;
    while cur != start {
        raw.push(cur);
        match came_from.get(&cur) {
            Some(&prev) => cur = prev,
            None => break,
        }
    }
    raw.reverse();
    if raw.len() <= 2 {
        return raw;
    }
    // String-pulling pass: collapse intermediate jagged steps when straight LoS is clear.
    let mut smoothed = Vec::with_capacity(raw.len());
    let mut anchor = start;
    let mut i = 0usize;
    while i < raw.len() {
        let mut furthest = i;
        let max_look = (i + 6).min(raw.len());
        for j in (i + 1)..max_look {
            if has_walkable_los(world, anchor, raw[j]) {
                furthest = j;
            }
        }
        smoothed.push(raw[furthest]);
        anchor = raw[furthest];
        i = furthest + 1;
    }
    smoothed
}

/// Computes a rich, causal Unity-Spark-style live action description for hover tooltips
/// and the Character Sheet subtitle (e.g., `"Fetching timber for the hut, 8 households have no roof"`).
pub fn describe_villager_live_action(world: &SimWorld, pid: PersonId) -> String {
    let Some(p) = world.person(pid) else {
        return String::new();
    };
    let town = world.town(p.home_town);
    let town_name = town.map(|t| t.name.as_str()).unwrap_or("their home");
    let phase = world.clock.phase;

    if p.vis.chat_timer > 0.0 {
        return format!("Chatting with a neighbour in {}, sharing local news", town_name);
    }

    match &p.activity {
        ActivityMode::Dead { .. } => "Departed from this world".to_string(),
        ActivityMode::WildernessExile { banished_from, .. } => {
            let bn = world
                .town(*banished_from)
                .map(|t| t.name.as_str())
                .unwrap_or("their home");
            format!("Foraging in exile, banished from {}", bn)
        }
        ActivityMode::Imprisoned { .. } => "Held under lock and key".to_string(),
        ActivityMode::AtSea { .. } => "Sailing across open waters".to_string(),
        ActivityMode::InArmy { .. } => "Marching under the realm banner".to_string(),
        ActivityMode::InFieldMission { mission } => {
            if mission.camped_tonight {
                "Resting by a field campfire, because night fell on the road".to_string()
            } else if mission.returning_home {
                format!("Returning home to {}, because their errand is done", town_name)
            } else {
                match mission.kind {
                    crate::types::FieldMissionKind::LandExplore => {
                        format!("Exploring unknown country, because {} seeks new lands", town_name)
                    }
                    crate::types::FieldMissionKind::SeaExplore => {
                        format!("Charting distant waters, because {} seeks new shores", town_name)
                    }
                    crate::types::FieldMissionKind::SettlerExpedition => {
                        format!("Marching with settlers from {}, because pioneers seek a new home", town_name)
                    }
                    crate::types::FieldMissionKind::TradeCaravan => {
                        format!("Leading a trade caravan from {}, because distant markets pay well", town_name)
                    }
                    crate::types::FieldMissionKind::DiplomaticEnvoy => {
                        format!("Carrying an envoy's seal from {}, because realms must parley", town_name)
                    }
                    crate::types::FieldMissionKind::MythicDelve(_) => {
                        format!("Delving into a mythic site, because ancient power beckons from {}", town_name)
                    }
                    crate::types::FieldMissionKind::RuinDelve(_) => {
                        format!("Searching old ruins, because lost heirlooms lie buried there")
                    }
                    crate::types::FieldMissionKind::Pilgrimage(_) => {
                        "Walking a holy pilgrimage, because faith calls them onward".to_string()
                    }
                    crate::types::FieldMissionKind::Tournament(_) => {
                        "Riding to a grand tournament, because glory awaits the bold".to_string()
                    }
                    crate::types::FieldMissionKind::RefugeeFlight(_) => {
                        format!("Fleeing upheaval from {}, because danger drove them out", town_name)
                    }
                    crate::types::FieldMissionKind::ExileRefuge(_) => {
                        format!("Seeking refuge abroad, because they were banished from {}", town_name)
                    }
                    crate::types::FieldMissionKind::CampMarch(_) => {
                        "Marching with a roving band, because the road is their home".to_string()
                    }
                }
            }
        }
        ActivityMode::InTown { task } => {
            let active_sc = world
                .scaffolds
                .iter()
                .find(|s| s.town_id == p.home_town && s.progress < 100 && !s.is_wall);
            let homeless = town
                .map(|t| {
                    let living = t.residents.iter().filter(|&&id| world.person(id).is_some_and(|rp| rp.alive)).count();
                    let homes = t.buildings.iter().filter(|&&bid| {
                        world.buildings.get(bid.index()).is_some_and(|b| b.kind == BuildingKind::Dwelling && b.abandoned_years == 0)
                    }).count();
                    (living / 3).saturating_sub(homes)
                })
                .unwrap_or(0);

            match task {
                TownTask::Sleeping => {
                    if phase == DayPhase::Night {
                        if homeless > 0 {
                            "Sleeping by the campfire, because night has fallen".to_string()
                        } else {
                            "Sleeping soundly indoors, because night has fallen".to_string()
                        }
                    } else {
                        "Resting to recover strength".to_string()
                    }
                }
                TownTask::Playing => {
                    if p.vis.pause_secs > 0.0 {
                        "Playing tag in the meadow with friends".to_string()
                    } else {
                        "Roaming the outskirts to play and explore".to_string()
                    }
                }
                TownTask::ChoppingWood => {
                    if let Some(sc) = active_sc {
                        format!(
                            "Chopping wood for the {}, {} needs timber",
                            sc.kind.label().to_lowercase(),
                            town_name
                        )
                    } else if homeless > 0 {
                        format!(
                            "Chopping wood, {} {} no roof yet",
                            homeless,
                            if homeless == 1 { "household has" } else { "households have" }
                        )
                    } else {
                        format!("Chopping wood, {} needs timber for new builds", town_name)
                    }
                }
                TownTask::Foraging => {
                    if town.is_some_and(|t| t.granary_food < 30) {
                        format!("Foraging berries & roots, {}'s larder runs thin", town_name)
                    } else {
                        "Foraging herbs and berries along the woodline".to_string()
                    }
                }
                TownTask::Fishing => "Casting nets along the shore".to_string(),
                TownTask::Hauling => {
                    if let Some(sc) = active_sc {
                        let mat = match p.carrying {
                            CarryKind::Stone => "stone",
                            CarryKind::Grain => "grain",
                            _ => "timber",
                        };
                        if homeless > 0 {
                            format!(
                                "Fetching {} for the {}, {} {} no roof",
                                mat,
                                sc.kind.label().to_lowercase(),
                                homeless,
                                if homeless == 1 { "household has" } else { "households have" }
                            )
                        } else {
                            format!(
                                "Hauling {} to the {} scaffold ({}%)",
                                mat,
                                sc.kind.label().to_lowercase(),
                                sc.progress
                            )
                        }
                    } else {
                        format!("Hauling supplies across {}", town_name)
                    }
                }
                TownTask::InspectingEstate(bid) => {
                    let b_lbl = world
                        .buildings
                        .get(bid.index())
                        .map(|b| b.kind.label().to_lowercase())
                        .unwrap_or_else(|| "holding".to_string());
                    format!(
                        "Inspecting their {} (on the way), because a landlord sees to what they own",
                        b_lbl
                    )
                }
                TownTask::Inspecting => {
                    "Inspecting local works, because a landlord sees to what they own".to_string()
                }
                TownTask::Exploring => "Scouting the surrounding wilderness for clearings & water".to_string(),
                TownTask::Patrolling => "Patrolling the town perimeter to keep watch".to_string(),
                TownTask::Trading => "Bartering goods in the market square".to_string(),
                TownTask::Governing => format!("Governing {}, tending to realm affairs", town_name),
                TownTask::TrainingAtArms => "Training at arms near the watchtower".to_string(),
                TownTask::Studying => "Studying old scrolls and ledgers".to_string(),
                TownTask::Feasting => "Feasting beside the great hall hearth".to_string(),
                TownTask::Preaching => "Preaching to the gathered townsfolk".to_string(),
                TownTask::Socializing => format!("Socializing with neighbours in {}", town_name),
                TownTask::Working(bid) => {
                    if let Some(b) = world.buildings.get(bid.index()) {
                        match b.kind {
                            BuildingKind::FarmPlot => {
                                if town.is_some_and(|t| t.granary_food < 40) {
                                    format!("Tending the wheat fields, {} needs harvest stores", town_name)
                                } else {
                                    "Tending the outer wheat fields".to_string()
                                }
                            }
                            BuildingKind::Pasture => "Tending the flocks in the pasture".to_string(),
                            BuildingKind::Smithy => "Forging tools and arms at the smithy".to_string(),
                            BuildingKind::Weaver => "Spinning wool and cloth at the loom".to_string(),
                            BuildingKind::Windmill => "Grinding grain at the mill".to_string(),
                            BuildingKind::Kiln => "Firing clay pots and bricks at the kiln".to_string(),
                            BuildingKind::Library => "Copying chronicles in the library".to_string(),
                            BuildingKind::Apothecary => "Brewing remedies at the apothecary".to_string(),
                            BuildingKind::Guardhouse => "Standing watch over the gatehouse".to_string(),
                            BuildingKind::Market => "Weighing coin and goods at the market".to_string(),
                            BuildingKind::Tavern => "Tending the hearth at the tavern".to_string(),
                            BuildingKind::Dock => "Mending nets and crates on the pier".to_string(),
                            BuildingKind::Temple => "Tending candles at the temple".to_string(),
                            _ => format!("Working at the {} in {}", b.kind.label().to_lowercase(), town_name),
                        }
                    } else if let Some(sc) = active_sc {
                        format!(
                            "Raising the {} ({}%), because families need shelter",
                            sc.kind.label().to_lowercase(),
                            sc.progress
                        )
                    } else {
                        task.describe().to_string()
                    }
                }
                TownTask::Idle => {
                    if phase == DayPhase::Dusk || phase == DayPhase::Night {
                        "Warming by the campfire, because evening has fallen".to_string()
                    } else {
                        task.describe().to_string()
                    }
                }
            }
        }
    }
}

/// Smooth 60-FPS continuous floating-point villager steering at `1x–5x`.
/// Speed is naturally paced (~0.95 tiles/sec at `1x`, varied by age & load), with diagonal
/// curved waypoints, lane offsets, 1.8–4.5s work/forage pauses, neighbor chats, and dusk
/// campfire gathering. Strictly enforces `is_walkable_villager_tile` and NEVER touches `SimRng`.
pub fn step_visual_kinematics(world: &mut SimWorld, dt_secs: f32, speed_mult: f32) {
    let people_len = world.people.len();
    let phase = world.clock.phase;
    let salt = (world.clock.total_phases as u32).wrapping_add(world.clock.total_days.wrapping_mul(17));
    let dt = (dt_secs * speed_mult.clamp(0.5, 4.0)).clamp(0.0, 0.25);

    // Pre-collect nearby town centers & campfire positions for O(1) dusk gathering
    let town_centers: Vec<(u16, u16)> = world.towns.iter().map(|t| t.center).collect();
    let town_under_siege: Vec<bool> = world.towns.iter().map(|t| t.under_siege.is_some()).collect();

    for idx in 0..people_len {
        let (alive, pid, age, role, carrying, cur_tile, home_town, activity_task, is_field) = {
            let p = &world.people[idx];
            let task_opt = match p.activity {
                ActivityMode::InTown { task } => Some(task),
                _ => None,
            };
            let in_field = matches!(p.activity, ActivityMode::InFieldMission { .. });
            (
                p.alive,
                p.id,
                p.age,
                p.role,
                p.carrying,
                p.tile,
                p.home_town,
                task_opt,
                in_field,
            )
        };
        if !alive || (activity_task.is_none() && !is_field) {
            continue;
        }

        // Initialize visual position & deterministic lane offset (`±0.22` tile) once
        if !world.people[idx].vis.initialized {
            let h1 = vis_rand_01(pid.0.wrapping_mul(2654435761) ^ 0xA1B2);
            let h2 = vis_rand_01(pid.0.wrapping_mul(1597334677) ^ 0xC3D4);
            let ox = (h1 - 0.5) * 0.44;
            let oy = (h2 - 0.5) * 0.44;
            world.people[idx].vis.lane_ox = ox;
            world.people[idx].vis.lane_oy = oy;
            world.people[idx].vis.x = cur_tile.0 as f32 + 0.5 + ox;
            world.people[idx].vis.y = cur_tile.1 as f32 + 0.5 + oy;
            world.people[idx].vis.initialized = true;
            world.people[idx].vis.pause_secs = h1 * 1.4;
            world.people[idx].vis.last_auth_tile = cur_tile;
        }

        // Smoothly steer InFieldMission travelers directly toward authoritative tile (NO freeze/teleport!)
        if is_field {
            let ox = world.people[idx].vis.lane_ox;
            let oy = world.people[idx].vis.lane_oy;
            let goal_x = cur_tile.0 as f32 + 0.5 + ox;
            let goal_y = cur_tile.1 as f32 + 0.5 + oy;
            let dx = goal_x - world.people[idx].vis.x;
            let dy = goal_y - world.people[idx].vis.y;
            let dist = (dx * dx + dy * dy).sqrt();
            let step_max = 2.8 * speed_mult.clamp(0.25, 6.0) * dt;
            if dist > 10.0 || dist <= step_max {
                world.people[idx].vis.x = goal_x;
                world.people[idx].vis.y = goal_y;
            } else if dist > 0.001 {
                world.people[idx].vis.x += (dx / dist) * step_max;
                world.people[idx].vis.y += (dy / dist) * step_max;
                world.people[idx].vis.facing_left = dx < -0.02;
                world.people[idx].vis.bob_phase += dt * 7.5;
            }
            world.people[idx].vis.last_auth_tile = cur_tile;
            world.people[idx].vis.waypoints.clear();
            world.people[idx].vis.pause_secs = 0.0;
            continue;
        }

        // Snap cleanly if authoritatively moved > 8 tiles away (e.g., emigration / load)
        let dx_auth = (cur_tile.0 as f32 + 0.5) - world.people[idx].vis.x;
        let dy_auth = (cur_tile.1 as f32 + 0.5) - world.people[idx].vis.y;
        if dx_auth * dx_auth + dy_auth * dy_auth > 64.0 {
            let ox = world.people[idx].vis.lane_ox;
            let oy = world.people[idx].vis.lane_oy;
            let safe = nearest_dry_villager_tile(
                world,
                cur_tile,
                town_centers.get(home_town.index()).copied().unwrap_or(cur_tile),
            );
            world.people[idx].vis.x = safe.0 as f32 + 0.5 + ox;
            world.people[idx].vis.y = safe.1 as f32 + 0.5 + oy;
            world.people[idx].vis.waypoints.clear();
            world.people[idx].vis.vis_goal = None;
            world.people[idx].vis.last_auth_tile = safe;
        } else if cur_tile != world.people[idx].vis.last_auth_tile {
            // Re-anchor visual goal when the authoritative sim step moves the person
            world.people[idx].vis.last_auth_tile = cur_tile;
        }

        if world.people[idx].vis.chat_timer > 0.0 {
            world.people[idx].vis.chat_timer = (world.people[idx].vis.chat_timer - dt).max(0.0);
        }
        if world.people[idx].vis.pause_secs > 0.0 {
            world.people[idx].vis.pause_secs = (world.people[idx].vis.pause_secs - dt).max(0.0);
            if matches!(
                activity_task,
                Some(TownTask::ChoppingWood | TownTask::Hauling | TownTask::Foraging | TownTask::Working(_))
            ) {
                world.people[idx].vis.bob_phase += dt * 4.2;
            }
            continue;
        }

        let town_center = town_centers.get(home_town.index()).copied().unwrap_or(cur_tile);
        let under_siege = town_under_siege.get(home_town.index()).copied().unwrap_or(false);
        let vis_tile = (
            world.people[idx].vis.x.floor().clamp(0.0, (world.width - 1) as f32) as u16,
            world.people[idx].vis.y.floor().clamp(0.0, (world.height - 1) as f32) as u16,
        );

        // If no smooth waypoints left, pick an organic next waypoint (STRICTLY in `vis.vis_goal`!)
        if world.people[idx].vis.waypoints.is_empty() {
            let mut next_tile: Option<(u16, u16)> = world.people[idx]
                .walk_target
                .filter(|&g| g != vis_tile && is_walkable_villager_tile(world, g.0, g.1));

            if next_tile.is_none() && !under_siege {
                if let Some(task) = activity_task {
                    if phase == DayPhase::Night || phase == DayPhase::Dusk && (pid.0 % 3 == 0) {
                        // Gather in a loose cozy ring around the town hearth/campfire at night!
                        let angle = vis_rand_01(pid.0.wrapping_mul(7919) ^ salt) * std::f32::consts::TAU;
                        let rad = 1.2 + vis_rand_01(pid.0.wrapping_mul(4217)) * 1.4;
                        let gx = (town_center.0 as f32 + angle.cos() * rad).round().clamp(0.0, (world.width - 1) as f32) as u16;
                        let gy = (town_center.1 as f32 + angle.sin() * rad).round().clamp(0.0, (world.height - 1) as f32) as u16;
                        if is_walkable_villager_tile(world, gx, gy) && (gx, gy) != vis_tile {
                            next_tile = Some((gx, gy));
                        }
                    } else {
                        next_tile = next_subtick_errand_tile(
                            world,
                            pid,
                            role,
                            task,
                            vis_tile,
                            town_center,
                            salt.wrapping_add(pid.0.wrapping_mul(13)) as usize,
                        );
                    }
                }
            }

            if let Some(goal) = next_tile {
                let path = compute_local_walk_path(world, vis_tile, goal, 24);
                let ox = world.people[idx].vis.lane_ox;
                let oy = world.people[idx].vis.lane_oy;
                if !path.is_empty() {
                    world.people[idx].vis.waypoints = path
                        .into_iter()
                        .map(|(px, py)| (px as f32 + 0.5 + ox, py as f32 + 0.5 + oy))
                        .collect();
                    world.people[idx].vis.vis_goal = Some(goal);
                } else {
                    world.people[idx].vis.pause_secs =
                        1.5 + vis_rand_01(pid.0.wrapping_mul(313) ^ salt) * 2.0;
                }
            } else {
                world.people[idx].vis.pause_secs =
                    2.0 + vis_rand_01(pid.0.wrapping_mul(997) ^ salt) * 2.5;
            }
            continue;
        }

        // Compute natural varied human speed (tiles/sec at 1x)
        let base_speed = if matches!(activity_task, Some(TownTask::Playing)) || age < 16 {
            1.28 // Children dart & play
        } else if carrying != CarryKind::None || matches!(activity_task, Some(TownTask::Hauling)) {
            0.70 // Heavy timber/stone/grain haulers walk steadily
        } else if age >= 60 {
            0.66 // Elders stroll calmly
        } else if is_field {
            1.15 // Scouts & field travelers stride briskly
        } else {
            0.94 // Natural adult walking pace (NOT 3.4 tiles/sec robots!)
        };
        let step_dist = base_speed * dt;
        let (tx_f, ty_f) = world.people[idx].vis.waypoints[0];
        let cur_x = world.people[idx].vis.x;
        let cur_y = world.people[idx].vis.y;
        let vx = tx_f - cur_x;
        let vy = ty_f - cur_y;
        let dist = (vx * vx + vy * vy).sqrt();

        if dist <= step_dist.max(0.05) {
            let gx = tx_f.floor().clamp(0.0, (world.width - 1) as f32) as u16;
            let gy = ty_f.floor().clamp(0.0, (world.height - 1) as f32) as u16;
            let siege_ok = !under_siege
                || (gx.abs_diff(town_center.0) <= 4 && gy.abs_diff(town_center.1) <= 4);
            if is_walkable_villager_tile(world, gx, gy) && siege_ok {
                world.people[idx].vis.x = tx_f;
                world.people[idx].vis.y = ty_f;
            }
            world.people[idx].vis.waypoints.remove(0);
            if world.people[idx].vis.waypoints.is_empty() {
                world.people[idx].vis.vis_goal = None;
                let p_hash = vis_rand_01(pid.0.wrapping_mul(1999) ^ salt ^ (gx as u32 * 31 + gy as u32));
                world.people[idx].vis.pause_secs = if phase == DayPhase::Night {
                    3.2 + p_hash * 3.0
                } else {
                    1.6 + p_hash * 2.8
                };
                if phase != DayPhase::Night && p_hash > 0.72 {
                    let near_other = world.people.iter().enumerate().any(|(oi, op)| {
                        oi != idx
                            && op.alive
                            && op.home_town == home_town
                            && (op.tile.0.abs_diff(gx) <= 2 && op.tile.1.abs_diff(gy) <= 2)
                    });
                    if near_other {
                        world.people[idx].vis.chat_timer = 2.4;
                    }
                }
            }
        } else {
            let nx = cur_x + (vx / dist) * step_dist;
            let ny = cur_y + (vy / dist) * step_dist;
            let ntx = nx.floor().clamp(0.0, (world.width - 1) as f32) as u16;
            let nty = ny.floor().clamp(0.0, (world.height - 1) as f32) as u16;
            let siege_ok = !under_siege
                || (ntx.abs_diff(town_center.0) <= 4 && nty.abs_diff(town_center.1) <= 4);
            if is_walkable_villager_tile(world, ntx, nty) && siege_ok {
                world.people[idx].vis.x = nx;
                world.people[idx].vis.y = ny;
                world.people[idx].vis.facing_left = vx < -0.02;
                world.people[idx].vis.bob_phase += dt * base_speed * 6.5;
            } else {
                // Hard barrier safety: never step on water or walls!
                world.people[idx].vis.waypoints.clear();
                world.people[idx].vis.vis_goal = None;
                world.people[idx].vis.pause_secs = 0.8;
            }
        }
    }
}

/// Daily nomadic Year-1 `WandererBand` progression:
/// bands trek smoothly across untouched land to their chosen clearing, kindle a glowing
/// Campfire (`campfire_lit = true`), camp 2 days exploring/foraging, and formally found
/// their first hamlet with initial `Dwelling` scaffolds queued!
pub fn step_day_wanderer_bands(world: &mut SimWorld) {
    let band_count = world.wanderer_bands.len();
    let mut ready_to_found: Vec<usize> = Vec::new();

    for bi in 0..band_count {
        if world.wanderer_bands[bi].founded_town.is_some() {
            continue;
        }
        let (cur, target, leader, members) = {
            let b = &world.wanderer_bands[bi];
            (b.tile, b.target_site, b.leader, b.members.clone())
        };

        if cur != target {
            // Move 1-2 walkable steps closer to chosen clearing site
            let step_dx = (target.0 as i32 - cur.0 as i32).signum();
            let step_dy = (target.1 as i32 - cur.1 as i32).signum();
            let mut next = cur;
            let candidates = [
                (cur.0 as i32 + step_dx, cur.1 as i32 + step_dy),
                (cur.0 as i32 + step_dx, cur.1 as i32),
                (cur.0 as i32, cur.1 as i32 + step_dy),
            ];
            for (nx, ny) in candidates {
                if world.in_bounds(nx, ny) && is_walkable_villager_tile(world, nx as u16, ny as u16) {
                    next = (nx as u16, ny as u16);
                    break;
                }
            }
            if next == cur {
                // Force arrival if blocked by tricky coastline
                next = target;
            }
            world.wanderer_bands[bi].tile = next;
            let w_max = world.width as i32 - 1;
            let h_max = world.height as i32 - 1;
            for (mi, &pid) in members.iter().enumerate() {
                let (ox, oy) = ring_offset(mi);
                let px = (next.0 as i32 + (ox / 2)).clamp(0, w_max) as u16;
                let py = (next.1 as i32 + (oy / 2)).clamp(0, h_max) as u16;
                let dest = if is_walkable_villager_tile(world, px, py) {
                    (px, py)
                } else {
                    next
                };
                if let Some(p) = world.person_mut(pid) {
                    if p.alive {
                        p.prev_tile = p.tile;
                        p.tile = dest;
                        p.walk_target = Some(target);
                        p.activity = ActivityMode::InTown {
                            task: if mi == 0 {
                                TownTask::Exploring
                            } else {
                                TownTask::Foraging
                            },
                        };
                    }
                }
            }
            record_terrain_discovery(world, leader, next);
        } else {
            if !world.wanderer_bands[bi].campfire_lit {
                world.wanderer_bands[bi].campfire_lit = true;
                let leader_name = world.full_name(leader);
                let tname = world.wanderer_bands[bi].town_name.clone();
                crate::chronicle::log_chronicle(
                    world,
                    ChronicleCategory::Founding,
                    false,
                    format!("{} kindled the first campfire near {}", leader_name, tname),
                    "The wanderers chose a sheltered clearing with fresh timber and soil.".to_string(),
                    None,
                    Some(target),
                    vec![leader],
                    None,
                );
            }
            world.wanderer_bands[bi].camp_days = world.wanderer_bands[bi].camp_days.saturating_add(1);
            if world.wanderer_bands[bi].camp_days >= 2 {
                ready_to_found.push(bi);
            }
        }
    }

    for bi in ready_to_found {
        let tid = crate::worldgen::found_town_from_band(world, bi);
        world.wanderer_bands[bi].founded_town = Some(tid);
    }
}

/// Records authentic Year-1+ first-ever terrain discoveries into `world.discovered_terrains`
/// and logs evocative personal discovery Chronicles.
pub fn record_terrain_discovery(world: &mut SimWorld, person_id: PersonId, center: (u16, u16)) {
    if world.clock.year > 40 && world.discovered_terrains.len() >= 8 {
        return;
    }
    let dirs: [(i32, i32); 5] = [(0, 0), (1, 0), (-1, 0), (0, 1), (0, -1)];
    for (dx, dy) in dirs {
        let nx = center.0 as i32 + dx;
        let ny = center.1 as i32 + dy;
        if !world.in_bounds(nx, ny) {
            continue;
        }
        let terrain = world.tile(nx as u16, ny as u16).terrain;
        let phrase = match terrain {
            TerrainKind::BeachSand => Some("the shore"),
            TerrainKind::ShallowWater => Some("the shallow sea"),
            TerrainKind::Desert => Some("the desert"),
            TerrainKind::Mountain => Some("the mountains"),
            TerrainKind::DenseDeepwoods => Some("the ancient deepwoods"),
            TerrainKind::Marsh => Some("the marshlands"),
            TerrainKind::Steppe => Some("the open steppe"),
            TerrainKind::River => Some("the great river"),
            _ => None,
        };
        let Some(label) = phrase else {
            continue;
        };
        if world.discovered_terrains.insert(terrain) {
            let name = world.full_name(person_id);
            let town_id = world.person(person_id).map(|p| p.home_town);
            crate::chronicle::log_chronicle(
                world,
                ChronicleCategory::Founding,
                false,
                format!("{} became the first to set eyes on {}", name, label),
                "Early frontier scouts charted the surrounding wilderness.".to_string(),
                town_id,
                Some((nx as u16, ny as u16)),
                vec![person_id],
                None,
            );
        }
    }
}

/// Deterministic, RNG-free ring offset for spreading sleepers, kids, watchmen, and scouts.
#[inline]
fn ring_offset(slot: usize) -> (i32, i32) {
    const RING: [(i32, i32); 16] = [
        (2, 0), (0, 2), (-2, 0), (0, -2),
        (2, 1), (-1, 2), (-2, -1), (1, -2),
        (1, 1), (-1, 1), (-1, -1), (1, -1),
        (3, 0), (0, 3), (-3, 0), (0, -3),
    ];
    RING[slot % RING.len()]
}

/// Deterministic, RNG-free walkable probe around `origin` starting at `seed_slot`.
fn pick_walkable_ring_tile(
    world: &SimWorld,
    origin: (u16, u16),
    radius: i32,
    seed_slot: usize,
) -> Option<(u16, u16)> {
    const DIRS: [(i32, i32); 12] = [
        (1, 0), (-1, 0), (0, 1), (0, -1),
        (1, 1), (-1, 1), (1, -1), (-1, -1),
        (2, 1), (-2, -1), (1, -2), (-1, 2),
    ];
    let r = radius.max(1);
    for i in 0..DIRS.len() {
        let (dx, dy) = DIRS[(seed_slot + i) % DIRS.len()];
        let nx = origin.0 as i32 + (dx * r) / if dx.abs() == 2 || dy.abs() == 2 { 2 } else { 1 };
        let ny = origin.1 as i32 + (dy * r) / if dx.abs() == 2 || dy.abs() == 2 { 2 } else { 1 };
        if world.in_bounds(nx, ny) {
            let ux = nx as u16;
            let uy = ny as u16;
            if is_walkable_villager_tile(world, ux, uy) {
                return Some((ux, uy));
            }
        }
    }
    None
}

/// Deterministic RNG-free next errand tile when a villager arrives at `walk_target` during
/// `Dawn`/`Day`/`Dusk` so towns visibly bustle continuously at `1x–5x`.
fn next_subtick_errand_tile(
    world: &SimWorld,
    pid: PersonId,
    role: SocialRole,
    task: TownTask,
    cur_tile: (u16, u16),
    town_center: (u16, u16),
    salt: usize,
) -> Option<(u16, u16)> {
    match task {
        TownTask::Playing => {
            let radius = 2 + ((salt + pid.0 as usize) % 5) as i32; // r=2..6 meadow roaming
            pick_walkable_ring_tile(world, town_center, radius, salt + pid.0 as usize * 3)
        }
        TownTask::Exploring | TownTask::Foraging | TownTask::ChoppingWood => {
            let radius = 4 + ((salt + pid.0 as usize) % 6) as i32; // r=4..9 wilderness
            pick_walkable_ring_tile(world, town_center, radius, salt + pid.0 as usize * 5)
        }
        TownTask::Patrolling => {
            // Pace around town perimeter / wall corners
            let slot = (salt + pid.0 as usize) % 4;
            let corners: [(i32, i32); 4] = [(4, 4), (-4, 4), (-4, -4), (4, -4)];
            let (ox, oy) = corners[slot];
            let nx = (town_center.0 as i32 + ox).clamp(0, world.width as i32 - 1) as u16;
            let ny = (town_center.1 as i32 + oy).clamp(0, world.height as i32 - 1) as u16;
            if is_walkable_villager_tile(world, nx, ny) {
                Some((nx, ny))
            } else {
                pick_walkable_ring_tile(world, town_center, 4, slot * 3)
            }
        }
        TownTask::Hauling => {
            // Shuttle between town center / forest and an active scaffold
            if cur_tile.0.abs_diff(town_center.0) + cur_tile.1.abs_diff(town_center.1) <= 2 {
                world.scaffolds.iter().find(|s| {
                    s.town_id == world.person(pid).map(|p| p.home_town).unwrap_or(s.town_id)
                        && is_walkable_villager_tile(world, s.tile.0, s.tile.1)
                }).map(|s| s.tile)
            } else {
                pick_walkable_ring_tile(world, town_center, 2, salt + pid.0 as usize)
            }
        }
        TownTask::Inspecting | TownTask::InspectingEstate(_) | TownTask::Trading => {
            let radius = 2 + ((salt + pid.0 as usize) % 4) as i32;
            pick_walkable_ring_tile(world, town_center, radius, salt + pid.0 as usize * 7)
        }
        TownTask::Working(_) => {
            // Step across adjacent plot tile so farmers/crafters visibly work
            if matches!(role, SocialRole::Commoner { .. }) {
                pick_walkable_ring_tile(world, cur_tile, 1, salt + pid.0 as usize)
            } else {
                None
            }
        }
        _ => None,
    }
}

/// Visual-only subtick bookkeeping invoked from `SimWorld::step_subtick_visual()` at `1x–5x`.
/// Strictly visual-only: NEVER mutates `world.rng`, `world.road_wear`, or any hashed/saved
/// simulation state, guaranteeing bit-exact `1x` vs `100x` determinism!
pub fn step_subtick_walking(_world: &mut SimWorld) {
    // Authoritative road wear is recorded inside `step_phase_villagers()` so 1x and 100x
    // execute the exact same state transitions.
}

/// Authoritative daily `visited_towns` update: whenever any living person (villager, scout,
/// diplomat, settler, merchant, soldier, or wanderer) is within 4 tiles of a living town,
/// record that town in `p.visited_towns`. Deterministic & RNG-free.
pub fn record_nearby_visited_towns(world: &mut SimWorld) {
    let living_towns: Vec<(TownId, u16, u16)> = world
        .towns
        .iter()
        .filter(|t| t.alive)
        .map(|t| (t.id, t.center.0, t.center.1))
        .collect();
    if living_towns.is_empty() {
        return;
    }
    for p in &mut world.people {
        if !p.alive {
            continue;
        }
        let (px, py) = p.tile;
        for &(tid, tx, ty) in &living_towns {
            if px.abs_diff(tx) <= 4 && py.abs_diff(ty) <= 4 {
                p.visited_towns.insert(tid);
            }
        }
    }
}

/// High-level strategic & social decision categories evaluated by `personality_decision_score`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DecisionKind {
    War,
    Alliance,
    Plot,
    Heresy,
    Mercy,
    Betrayal,
    RegimeReform,
    Revolt,
}

/// Deterministic 16-Axis Personality Decision Engine combining all 8 `MindAxes`, `Trait`s,
/// current `stress`, and `HouseMemory` / `blood_feuds` into a signed score (`-100..=100`).
pub fn personality_decision_score(
    world: &SimWorld,
    actor: PersonId,
    target: Option<PersonId>,
    kind: DecisionKind,
) -> i16 {
    let Some(p) = world.person(actor) else {
        return 0;
    };
    let m = &p.mind;
    let mut score: i16 = match kind {
        DecisionKind::War => {
            (m.brave_vs_cautious as i16) / 2
                + (m.ambitious_vs_content as i16) / 2
                - (m.compassionate_vs_cruel as i16) / 3
                + (m.zealous_vs_cynical as i16) / 4
                - (m.generous_vs_greedy as i16) / 5
        }
        DecisionKind::Alliance => {
            (m.gregarious_vs_shy as i16) / 2
                + (m.honest_vs_deceitful as i16) / 3
                + (m.compassionate_vs_cruel as i16) / 3
                + (m.generous_vs_greedy as i16) / 4
                + (m.just_vs_arbitrary as i16) / 4
        }
        DecisionKind::Plot => {
            -(m.honest_vs_deceitful as i16) / 2
                + (m.ambitious_vs_content as i16) / 2
                - (m.compassionate_vs_cruel as i16) / 3
                - (m.just_vs_arbitrary as i16) / 4
        }
        DecisionKind::Heresy => {
            (m.zealous_vs_cynical as i16) / 2
                + (m.brave_vs_cautious as i16) / 3
                + (m.just_vs_arbitrary as i16) / 3
                + (m.ambitious_vs_content as i16) / 4
        }
        DecisionKind::Mercy => {
            (m.compassionate_vs_cruel as i16) / 2
                + (m.just_vs_arbitrary as i16) / 3
                + (m.generous_vs_greedy as i16) / 3
                - (m.brave_vs_cautious as i16) / 5
        }
        DecisionKind::Betrayal => {
            -(m.honest_vs_deceitful as i16) / 2
                + (m.ambitious_vs_content as i16) / 2
                - (m.generous_vs_greedy as i16) / 3
                - (m.just_vs_arbitrary as i16) / 3
        }
        DecisionKind::RegimeReform => {
            (m.ambitious_vs_content as i16) / 3
                + (m.just_vs_arbitrary as i16) / 3
                + (m.gregarious_vs_shy as i16) / 4
                - (m.zealous_vs_cynical as i16) / 5
        }
        DecisionKind::Revolt => {
            (m.brave_vs_cautious as i16) / 2
                + (m.ambitious_vs_content as i16) / 2
                - (m.just_vs_arbitrary as i16) / 4
                - (m.honest_vs_deceitful as i16) / 5
        }
    };

    // Trait modifiers
    for tr in &p.traits {
        score += match (kind, tr) {
            (DecisionKind::War, Trait::Brave | Trait::Wrathful) => 16,
            (DecisionKind::War, Trait::Zealous | Trait::Ambitious) => 10,
            (DecisionKind::War, Trait::Cautious | Trait::Compassionate | Trait::Content) => -14,
            (DecisionKind::Alliance, Trait::Gregarious | Trait::Honest | Trait::Generous) => 14,
            (DecisionKind::Alliance, Trait::Deceitful | Trait::Cautious | Trait::Shy) => -14,
            (DecisionKind::Plot, Trait::Deceitful | Trait::Ambitious | Trait::Cruel) => 16,
            (DecisionKind::Plot, Trait::Honest | Trait::Just | Trait::Compassionate) => -16,
            (DecisionKind::Heresy, Trait::Zealous | Trait::Just) => 14,
            (DecisionKind::Heresy, Trait::Cynical | Trait::Content) => -10,
            (DecisionKind::Mercy, Trait::Compassionate | Trait::Generous | Trait::Just) => 16,
            (DecisionKind::Mercy, Trait::Cruel | Trait::Wrathful | Trait::Arbitrary) => -16,
            (DecisionKind::Betrayal, Trait::Deceitful | Trait::Greedy | Trait::Ambitious) => 16,
            (DecisionKind::Betrayal, Trait::Honest | Trait::Just | Trait::Content) => -18,
            (DecisionKind::RegimeReform, Trait::Ambitious | Trait::Just | Trait::Gregarious) => 12,
            (DecisionKind::Revolt, Trait::Brave | Trait::Ambitious | Trait::Wrathful) => 15,
            (DecisionKind::Revolt, Trait::Content | Trait::Cautious) => -15,
            _ => 0,
        };
    }

    // Stress volatility: high stress pushes erratic war/plot/betrayal/revolt and erodes mercy
    if p.stress >= 60 {
        let s_pen = ((p.stress - 50) / 3) as i16;
        match kind {
            DecisionKind::War | DecisionKind::Plot | DecisionKind::Betrayal | DecisionKind::Revolt => {
                score += s_pen;
            }
            DecisionKind::Mercy | DecisionKind::Alliance => {
                score -= s_pen;
            }
            _ => {}
        }
    }

    // Target-specific opinion, House Memory & Blood Feuds
    if let Some(tid) = target {
        let op = compute_opinion_breakdown(world, actor, tid).total;
        match kind {
            DecisionKind::War | DecisionKind::Plot | DecisionKind::Betrayal | DecisionKind::Revolt => {
                score -= op / 3;
            }
            DecisionKind::Alliance | DecisionKind::Mercy => {
                score += op / 3;
            }
            _ => {}
        }
        if let Some(tp) = world.person(tid) {
            if let Some(h) = world.houses.get(p.house_id.index()) {
                if h.blood_feuds.contains(&tp.house_id) {
                    match kind {
                        DecisionKind::War
                        | DecisionKind::Plot
                        | DecisionKind::Betrayal
                        | DecisionKind::Revolt => score += 28,
                        DecisionKind::Alliance | DecisionKind::Mercy => score -= 32,
                        _ => {}
                    }
                }
                let mem_sum: i16 = h
                    .house_memories
                    .iter()
                    .filter(|hm| hm.target_house == tp.house_id)
                    .map(|hm| hm.magnitude)
                    .sum();
                if mem_sum != 0 {
                    match kind {
                        DecisionKind::War | DecisionKind::Plot | DecisionKind::Betrayal => {
                            score -= (mem_sum / 3).clamp(-20, 20);
                        }
                        DecisionKind::Alliance | DecisionKind::Mercy => {
                            score += (mem_sum / 3).clamp(-20, 20);
                        }
                        _ => {}
                    }
                }
            }
        }
    }

    score.clamp(-100, 100)
}

/// Generates deterministic 16-axis `MindAxes` and 3 coherent personality `Trait` pills.
pub fn generate_mind_and_traits(rng: &mut SimRng) -> (MindAxes, Vec<Trait>) {
    let axis = |r: &mut SimRng| -> i8 { r.gen_inclusive_i32(-85, 85) as i8 };
    let mind = MindAxes {
        brave_vs_cautious: axis(rng),
        compassionate_vs_cruel: axis(rng),
        zealous_vs_cynical: axis(rng),
        generous_vs_greedy: axis(rng),
        just_vs_arbitrary: axis(rng),
        ambitious_vs_content: axis(rng),
        honest_vs_deceitful: axis(rng),
        gregarious_vs_shy: axis(rng),
    };
    let traits = derive_traits_from_mind(&mind);
    (mind, traits)
}

/// Derives the top 3 strongest traits directly from a character's 8 bipolar `MindAxes`.
pub fn derive_traits_from_mind(mind: &MindAxes) -> Vec<Trait> {
    let mut ranked: [(i16, Trait); 8] = [
        (
            (mind.brave_vs_cautious as i16).abs(),
            if mind.brave_vs_cautious >= 0 {
                Trait::Brave
            } else {
                Trait::Cautious
            },
        ),
        (
            (mind.compassionate_vs_cruel as i16).abs(),
            if mind.compassionate_vs_cruel >= 0 {
                Trait::Compassionate
            } else {
                Trait::Cruel
            },
        ),
        (
            (mind.zealous_vs_cynical as i16).abs(),
            if mind.zealous_vs_cynical >= 0 {
                Trait::Zealous
            } else {
                Trait::Cynical
            },
        ),
        (
            (mind.generous_vs_greedy as i16).abs(),
            if mind.generous_vs_greedy >= 0 {
                Trait::Generous
            } else {
                Trait::Greedy
            },
        ),
        (
            (mind.just_vs_arbitrary as i16).abs(),
            if mind.just_vs_arbitrary >= 0 {
                Trait::Just
            } else {
                Trait::Arbitrary
            },
        ),
        (
            (mind.ambitious_vs_content as i16).abs(),
            if mind.ambitious_vs_content >= 0 {
                Trait::Ambitious
            } else {
                Trait::Content
            },
        ),
        (
            (mind.honest_vs_deceitful as i16).abs(),
            if mind.honest_vs_deceitful >= 0 {
                Trait::Honest
            } else {
                Trait::Deceitful
            },
        ),
        (
            (mind.gregarious_vs_shy as i16).abs(),
            if mind.gregarious_vs_shy >= 0 {
                Trait::Gregarious
            } else {
                Trait::Shy
            },
        ),
    ];
    ranked.sort_by_key(|&(mag, tr)| (std::cmp::Reverse(mag), tr));
    ranked.iter().take(3).map(|&(_, tr)| tr).collect()
}

// ============================================================================
// Per-Phase Villager Enactment (Respects ActivityMode, Sieges & Role Rules!)
// ============================================================================

/// Per-phase local town villager enactment (sleeping, crafting, governing, tavern, foraging).
/// Strictly ignores `InFieldMission`, `InArmy`, `AtSea`, `WildernessExile`, `Imprisoned`, and `Dead`
/// people so zero walk-home aborts, exile leaks, or civilian siege breaches ever occur.
pub fn step_phase_villagers(world: &mut SimWorld) {
    let phase = world.clock.phase;
    let season = world.clock.season;
    let town_count = world.towns.len();
    let do_discovery = phase == DayPhase::Day
        && world.clock.year <= 25
        && world.discovered_terrains.len() < 8;
    let has_any_scaffolds = !world.scaffolds.is_empty();

    for t_idx in 0..town_count {
        if !world.towns[t_idx].alive {
            continue;
        }
        let town_id = world.towns[t_idx].id;
        let center = world.towns[t_idx].center;
        let under_siege = world.towns[t_idx].under_siege.is_some();
        let res_len = world.towns[t_idx].residents.len();
        if res_len == 0 {
            continue;
        }
        let is_early_camp = world.towns[t_idx].stage == SettlementStage::Camp
            && world.towns[t_idx].buildings.len() <= 3;

        // Genuine 4-phase Daily Schedule (`Dawn -> Day -> Dusk -> Night`) across ALL towns!
        // Pre-index distinct town building anchors without cloning `town.buildings`.
        let mut town_hall_b = None;
        let mut temple_b = None;
        let mut tavern_b = None;
        let mut well_b = None;
        let mut granary_b = None;
        let mut market_b = None;
        let mut library_b = None;
        let mut guardhouse_b = None;
        let mut dock_b = None;
        let mut dwellings: Vec<(crate::id::BuildingId, (u16, u16))> = Vec::new();
        let mut farms: Vec<(crate::id::BuildingId, (u16, u16))> = Vec::new();
        let mut workshops: Vec<(crate::id::BuildingId, (u16, u16))> = Vec::new();
        for &bid in &world.towns[t_idx].buildings {
            if let Some(b) = world.buildings.get(bid.index()) {
                match b.kind {
                    BuildingKind::TownHall => town_hall_b = Some((bid, b.tile)),
                    BuildingKind::Temple => temple_b = Some((bid, b.tile)),
                    BuildingKind::Tavern => tavern_b = Some((bid, b.tile)),
                    BuildingKind::Well => well_b = Some((bid, b.tile)),
                    BuildingKind::Granary => granary_b = Some((bid, b.tile)),
                    BuildingKind::Market => market_b = Some((bid, b.tile)),
                    BuildingKind::Library => library_b = Some((bid, b.tile)),
                    BuildingKind::Guardhouse => guardhouse_b = Some((bid, b.tile)),
                    BuildingKind::Dock => dock_b = Some((bid, b.tile)),
                    BuildingKind::Dwelling => dwellings.push((bid, b.tile)),
                    BuildingKind::FarmPlot | BuildingKind::Pasture => farms.push((bid, b.tile)),
                    BuildingKind::Smithy
                    | BuildingKind::Weaver
                    | BuildingKind::Kiln
                    | BuildingKind::Windmill
                    | BuildingKind::Apothecary => workshops.push((bid, b.tile)),
                    _ => {}
                }
            }
        }
        let active_scaffolds: Vec<((u16, u16), bool)> = if has_any_scaffolds && !under_siege && phase != DayPhase::Night {
            world
                .scaffolds
                .iter()
                .filter(|s| s.town_id == town_id)
                .map(|s| (s.tile, s.stone_needed > s.stone_delivered))
                .collect()
        } else {
            Vec::new()
        };

        // Fast probes for nearby walkable forest, ore/hill, and fishing riverbank/coast tiles (O(1))
        let mut forest_edges: Vec<(u16, u16)> = Vec::new();
        let mut ore_edges: Vec<(u16, u16)> = Vec::new();
        let mut fish_edges: Vec<(u16, u16)> = Vec::new();
        if !under_siege && matches!(phase, DayPhase::Dawn | DayPhase::Day) {
            const PROBES: [(i32, i32); 16] = [
                (3, 0), (-3, 0), (0, 3), (0, -3),
                (5, 0), (-5, 0), (0, 5), (0, -5),
                (4, 4), (-4, 4), (4, -4), (-4, -4),
                (7, 2), (-7, -2), (2, 7), (-2, -7),
            ];
            for (dx, dy) in PROBES {
                let nx = center.0 as i32 + dx;
                let ny = center.1 as i32 + dy;
                if world.in_bounds(nx, ny) {
                    let ux = nx as u16;
                    let uy = ny as u16;
                    if !is_walkable_villager_tile(world, ux, uy) {
                        continue;
                    }
                    let t = world.tile(ux, uy).terrain;
                    if matches!(t, TerrainKind::Forest | TerrainKind::DenseDeepwoods) {
                        forest_edges.push((ux, uy));
                    } else if matches!(t, TerrainKind::Hills | TerrainKind::MountainPass) {
                        ore_edges.push((ux, uy));
                    } else if matches!(t, TerrainKind::BeachSand) {
                        fish_edges.push((ux, uy));
                    }
                }
            }
        }

        let mut to_banish: Vec<PersonId> = Vec::new();
        // Ensure towns with pop >= 12 or a Guardhouse maintain 1..=3 active Watchmen patrolling gates & walls!
        if phase == DayPhase::Dawn && world.clock.day_in_season == 1 && (res_len >= 12 || guardhouse_b.is_some()) {
            let target_watch = if guardhouse_b.is_some() || res_len >= 32 { 3 } else { 1 };
            let mut cur_watch = 0usize;
            for r_i in 0..res_len {
                let pid = world.towns[t_idx].residents[r_i];
                if world.people.get(pid.index()).is_some_and(|p| {
                    p.alive
                        && matches!(
                            p.role,
                            SocialRole::Commoner {
                                work: CommonerWork::Watchman
                            }
                        )
                }) {
                    cur_watch += 1;
                }
            }
            if cur_watch < target_watch {
                let mut need_w = target_watch - cur_watch;
                for r_i in 0..res_len {
                    if need_w == 0 {
                        break;
                    }
                    let pid = world.towns[t_idx].residents[r_i];
                    if let Some(p) = world.people.get_mut(pid.index()) {
                        if p.alive
                            && p.age >= 16
                            && !p.occupation_locked
                            && matches!(p.activity, ActivityMode::InTown { .. })
                            && matches!(p.role, SocialRole::Commoner { work } if work != CommonerWork::Watchman)
                            && (p.skills.combat >= 22 || p.mind.brave_vs_cautious >= 0)
                        {
                            p.role = SocialRole::Commoner {
                                work: CommonerWork::Watchman,
                            };
                            need_w -= 1;
                        }
                    }
                }
            }
        }
        for r_i in 0..res_len {
            let pid = world.towns[t_idx].residents[r_i];
            let Some((
                alive,
                role,
                in_town,
                daily_order,
                occ_locked,
                exiled_from,
                energy,
                hunger,
                thirst,
                company,
                home_prop,
                cur_tile,
                owned_work_b,
            )) = world.people.get(pid.index()).map(|p| {
                let work_b = p.owned_properties.iter().find_map(|&prid| {
                    world.properties.get(prid.index()).and_then(|pr| {
                        if pr.kind != BuildingKind::Dwelling {
                            world.buildings.get(pr.building_id.index()).map(|b| (b.id, b.tile, b.kind))
                        } else {
                            None
                        }
                    })
                });
                (
                    p.alive,
                    p.role,
                    matches!(p.activity, ActivityMode::InTown { .. }),
                    p.daily_order,
                    p.occupation_locked,
                    p.exiled_from,
                    p.energy,
                    p.hunger,
                    p.thirst,
                    p.company,
                    p.home_property,
                    p.tile,
                    work_b,
                )
            }) else {
                continue;
            };

            if !alive || !in_town {
                continue;
            }
            // Guard: an exiled person OR OutcastKind::Outlaw must NEVER operate inside a town (`outlaw_inside_town == 0`)!
            if exiled_from == Some(town_id)
                || matches!(
                    role,
                    SocialRole::Outcast {
                        kind: crate::types::OutcastKind::Outlaw
                    }
                )
            {
                to_banish.push(pid);
                continue;
            }
            // Immediately recover any villager stranded on an unbridged river or newly built solid wall!
            let cur_tile = nearest_dry_villager_tile(world, cur_tile, center);

            // Individual home tile (`home_property`, distinct dwelling, OR distinct ring tile r=1..2 around campfire!)
            let home_tile = home_prop
                .and_then(|pr_id| world.properties.get(pr_id.index()))
                .and_then(|pr| world.buildings.get(pr.building_id.index()))
                .map(|b| b.tile)
                .or_else(|| {
                    if dwellings.is_empty() {
                        let (ox, oy) = ring_offset(pid.0 as usize);
                        let sx = (center.0 as i32 + ox).clamp(0, world.width as i32 - 1) as u16;
                        let sy = (center.1 as i32 + oy).clamp(0, world.height as i32 - 1) as u16;
                        if is_walkable_villager_tile(world, sx, sy) {
                            Some((sx, sy))
                        } else {
                            pick_walkable_ring_tile(world, center, 2, pid.0 as usize)
                        }
                    } else {
                        Some(dwellings[(pid.0 as usize) % dwellings.len()].1)
                    }
                })
                .unwrap_or(center);

            // Real property-bound work anchor (owned FarmPlot/Workshop first, fallback to town pool!)
            let farm_b = owned_work_b
                .and_then(|(bid, tile, k)| {
                    if matches!(k, BuildingKind::FarmPlot | BuildingKind::Pasture) {
                        Some((bid, tile))
                    } else {
                        None
                    }
                })
                .or_else(|| {
                    if farms.is_empty() {
                        None
                    } else {
                        Some(farms[(pid.0 as usize) % farms.len()])
                    }
                });
            let smithy_b = owned_work_b
                .and_then(|(bid, tile, k)| {
                    if !matches!(k, BuildingKind::FarmPlot | BuildingKind::Pasture | BuildingKind::Dwelling) {
                        Some((bid, tile))
                    } else {
                        None
                    }
                })
                .or_else(|| {
                    if workshops.is_empty() {
                        None
                    } else {
                        Some(workshops[(pid.0 as usize) % workshops.len()])
                    }
                });
            let social_tile = match (pid.0 % 3, tavern_b, well_b) {
                (0, Some((_, t)), _) => t,
                (1, _, Some((_, w))) => w,
                (_, Some((_, t)), None) => t,
                _ => {
                    let (ox, oy) = ring_offset(pid.0 as usize + 4);
                    let sx = (center.0 as i32 + ox).clamp(0, world.width as i32 - 1) as u16;
                    let sy = (center.1 as i32 + oy).clamp(0, world.height as i32 - 1) as u16;
                    if is_walkable_villager_tile(world, sx, sy) {
                        (sx, sy)
                    } else {
                        center
                    }
                }
            };
            let day_salt = world.clock.total_days as usize + pid.0 as usize;

            let mut carry = CarryKind::None;
            let (new_task, dest_tile) = match phase {
                DayPhase::Night => {
                    if matches!(
                        role,
                        SocialRole::Commoner {
                            work: CommonerWork::Watchman
                        }
                    ) {
                        carry = CarryKind::Torch;
                        let patrol_tile = pick_walkable_ring_tile(world, center, 4, day_salt)
                            .unwrap_or(home_tile);
                        (TownTask::Patrolling, patrol_tile)
                    } else {
                        if matches!(role, SocialRole::Ruler { .. } | SocialRole::LandedNoble { .. }) {
                            carry = CarryKind::Torch;
                        }
                        (TownTask::Sleeping, home_tile)
                    }
                }
                DayPhase::Dawn => {
                    if occ_locked {
                        match daily_order {
                            DailyOrder::RestRecover => (TownTask::Sleeping, home_tile),
                            DailyOrder::TendHearth => (TownTask::Idle, home_tile),
                            DailyOrder::SocializeTavern => (TownTask::Socializing, social_tile),
                            DailyOrder::MarketTrade => {
                                carry = CarryKind::Scroll;
                                (TownTask::Trading, market_b.or(dock_b).map(|x| x.1).unwrap_or(social_tile))
                            }
                            DailyOrder::TrainCraft => {
                                (TownTask::TrainingAtArms, guardhouse_b.or(town_hall_b).map(|x| x.1).unwrap_or(center))
                            }
                            DailyOrder::WorkFocus => pick_role_work_task(
                                role,
                                under_siege,
                                center,
                                town_hall_b,
                                temple_b,
                                market_b,
                                library_b,
                                farm_b,
                                smithy_b,
                                dock_b,
                            ),
                        }
                    } else if !under_siege && !active_scaffolds.is_empty() && (matches!(role, SocialRole::Burgher { craft: CraftKind::MasonBuilder, .. }) || (matches!(role, SocialRole::Commoner { .. }) && pid.0 % 3 == 0)) {
                        let (sc_tile, needs_stone) =
                            active_scaffolds[(pid.0 as usize) % active_scaffolds.len()];
                        carry = if needs_stone {
                            CarryKind::Stone
                        } else {
                            CarryKind::Timber
                        };
                        (TownTask::Hauling, sc_tile)
                    } else if matches!(role, SocialRole::Commoner { work: CommonerWork::Woodcutter }) && !forest_edges.is_empty() {
                        carry = CarryKind::Timber;
                        (TownTask::ChoppingWood, forest_edges[day_salt % forest_edges.len()])
                    } else if let Some((_, wt)) = well_b {
                        if pid.0 % 2 == 0 {
                            (TownTask::Foraging, wt)
                        } else {
                            (
                                TownTask::Foraging,
                                pick_walkable_ring_tile(world, center, 4 + (day_salt % 4) as i32, day_salt)
                                    .unwrap_or(wt),
                            )
                        }
                    } else {
                        (
                            TownTask::Foraging,
                            pick_walkable_ring_tile(world, center, 3 + (day_salt % 5) as i32, day_salt)
                                .unwrap_or(home_tile),
                        )
                    }
                }
                DayPhase::Day => {
                    if occ_locked {
                        match daily_order {
                            DailyOrder::RestRecover => (TownTask::Sleeping, home_tile),
                            DailyOrder::TrainCraft => {
                                (TownTask::TrainingAtArms, guardhouse_b.or(town_hall_b).map(|x| x.1).unwrap_or(center))
                            }
                            DailyOrder::MarketTrade => {
                                carry = CarryKind::Scroll;
                                if let Some((_, tile)) = market_b.or(dock_b) {
                                    (TownTask::Trading, tile)
                                } else {
                                    (TownTask::Trading, social_tile)
                                }
                            }
                            DailyOrder::SocializeTavern => (TownTask::Socializing, social_tile),
                            DailyOrder::TendHearth => (TownTask::Idle, home_tile),
                            DailyOrder::WorkFocus => pick_role_work_task(
                                role,
                                under_siege,
                                center,
                                town_hall_b,
                                temple_b,
                                market_b,
                                library_b,
                                farm_b,
                                smithy_b,
                                dock_b,
                            ),
                        }
                    } else if matches!(role, SocialRole::Child) {
                        if let Some((_, lib_t)) = library_b {
                            if day_salt % 3 == 0 {
                                (TownTask::Studying, lib_t)
                            } else {
                                (
                                    TownTask::Playing,
                                    pick_walkable_ring_tile(world, center, 2 + (day_salt % 5) as i32, day_salt)
                                        .unwrap_or(home_tile),
                                )
                            }
                        } else {
                            (
                                TownTask::Playing,
                                pick_walkable_ring_tile(world, center, 2 + (day_salt % 5) as i32, day_salt)
                                    .unwrap_or(home_tile),
                            )
                        }
                    } else if is_early_camp && !under_siege {
                        // Early Camp adults fan out r=4..11 exploring/foraging/chopping
                        let rad = 4 + (day_salt % 8) as i32;
                        let target = pick_walkable_ring_tile(world, center, rad, day_salt)
                            .unwrap_or(home_tile);
                        if pid.0 % 3 == 0 {
                            carry = CarryKind::Timber;
                            (TownTask::ChoppingWood, target)
                        } else if pid.0 % 3 == 1 {
                            (TownTask::Exploring, target)
                        } else {
                            (TownTask::Foraging, target)
                        }
                    } else {
                        let (mut tsk, mut dt) = pick_role_work_task(
                            role,
                            under_siege,
                            center,
                            town_hall_b,
                            temple_b,
                            market_b,
                            library_b,
                            farm_b,
                            smithy_b,
                            dock_b,
                        );
                        if !under_siege && !active_scaffolds.is_empty() {
                            let is_builder = matches!(
                                role,
                                SocialRole::Burgher {
                                    craft: CraftKind::MasonBuilder,
                                    ..
                                }
                            ) || (matches!(role, SocialRole::Commoner { .. })
                                && (pid.0 % 3 == 0));
                            if is_builder {
                                let (sc_tile, needs_stone) =
                                    active_scaffolds[(pid.0 as usize) % active_scaffolds.len()];
                                dt = sc_tile;
                                tsk = TownTask::Hauling;
                                carry = if needs_stone {
                                    CarryKind::Stone
                                } else {
                                    CarryKind::Timber
                                };
                            }
                        }
                        match role {
                            SocialRole::Commoner { work: CommonerWork::Woodcutter } if !under_siege => {
                                dt = if !forest_edges.is_empty() {
                                    forest_edges[day_salt % forest_edges.len()]
                                } else {
                                    pick_walkable_ring_tile(world, center, 5 + (day_salt % 9) as i32, day_salt)
                                        .unwrap_or(dt)
                                };
                                carry = CarryKind::Timber;
                                tsk = TownTask::ChoppingWood;
                            }
                            SocialRole::Commoner { work: CommonerWork::Miner } if !under_siege => {
                                dt = if !ore_edges.is_empty() {
                                    ore_edges[day_salt % ore_edges.len()]
                                } else {
                                    pick_walkable_ring_tile(world, center, 5 + (day_salt % 5) as i32, day_salt)
                                        .unwrap_or(dt)
                                };
                                carry = CarryKind::Stone;
                                tsk = TownTask::Hauling;
                            }
                            SocialRole::Commoner { work: CommonerWork::Fisher | CommonerWork::Sailor } if !under_siege => {
                                if let Some((_, d_t)) = dock_b {
                                    dt = d_t;
                                } else if !fish_edges.is_empty() {
                                    dt = fish_edges[day_salt % fish_edges.len()];
                                }
                                tsk = TownTask::Fishing;
                            }
                            SocialRole::Commoner { work: CommonerWork::Watchman } => {
                                dt = if !under_siege {
                                    pick_walkable_ring_tile(world, center, 4 + (day_salt % 3) as i32, day_salt)
                                        .unwrap_or(dt)
                                } else {
                                    guardhouse_b.map(|x| x.1).unwrap_or(center)
                                };
                                tsk = TownTask::Patrolling;
                            }
                            SocialRole::Commoner { work: CommonerWork::FreeholderFarmer | CommonerWork::TenantFarmer } => {
                                if matches!(season, Season::Summer | Season::Autumn) {
                                    carry = CarryKind::Grain;
                                }
                            }
                            SocialRole::Burgher { craft: CraftKind::Merchant, .. } => {
                                carry = CarryKind::Scroll;
                                tsk = TownTask::Trading;
                            }
                            SocialRole::Burgher { craft: CraftKind::Scholar, .. } | SocialRole::Clergy { .. } => {
                                carry = CarryKind::Scroll;
                            }
                            SocialRole::Ruler { .. } | SocialRole::LandedNoble { .. } => {
                                if !under_siege && day_salt % 2 == 0 {
                                    if let Some((_, ft)) = farm_b.or(town_hall_b) {
                                        dt = ft;
                                        tsk = TownTask::Inspecting;
                                    } else {
                                        dt = pick_walkable_ring_tile(world, center, 5, day_salt).unwrap_or(dt);
                                        tsk = TownTask::Exploring;
                                    }
                                }
                            }
                            _ => {}
                        }
                        (tsk, dt)
                    }
                }
                DayPhase::Dusk => {
                    if matches!(role, SocialRole::Ruler { .. } | SocialRole::LandedNoble { .. }) {
                        carry = CarryKind::Torch;
                        (TownTask::Feasting, town_hall_b.map(|x| x.1).unwrap_or(home_tile))
                    } else if matches!(role, SocialRole::Clergy { .. }) {
                        carry = CarryKind::Scroll;
                        (TownTask::Studying, temple_b.or(library_b).map(|x| x.1).unwrap_or(home_tile))
                    } else if matches!(role, SocialRole::Child) {
                        (
                            TownTask::Playing,
                            pick_walkable_ring_tile(world, center, 2, day_salt).unwrap_or(home_tile),
                        )
                    } else {
                        (TownTask::Socializing, social_tile)
                    }
                }
            };

            // Real Needs overrides (thirst < 45 -> Well; hunger < 45 -> Granary/Market/Campfire;
            // energy < 35 -> Home Dwelling; company < 45 -> Tavern/Hall/Social!)
            let (new_task, mut dest_tile) = if !under_siege && phase != DayPhase::Night {
                if thirst < 45 {
                    (TownTask::Foraging, well_b.map(|x| x.1).unwrap_or(center))
                } else if hunger < 45 {
                    (
                        TownTask::Foraging,
                        granary_b.or(market_b).map(|x| x.1).unwrap_or(center),
                    )
                } else if energy < 35 {
                    (TownTask::Sleeping, home_tile)
                } else if company < 45 {
                    (TownTask::Socializing, tavern_b.or(town_hall_b).map(|x| x.1).unwrap_or(social_tile))
                } else {
                    (new_task, dest_tile)
                }
            } else {
                (new_task, dest_tile)
            };

            if under_siege
                && (dest_tile.0.abs_diff(center.0) > 3 || dest_tile.1.abs_diff(center.1) > 3)
            {
                dest_tile = center;
            }
            // Keep villager strictly on walkable land (zero water/wall standing!)
            let safe_tile = if is_walkable_villager_tile(world, dest_tile.0, dest_tile.1) {
                dest_tile
            } else if is_walkable_villager_tile(world, center.0, center.1) {
                center
            } else {
                cur_tile
            };

            // Zero-allocation O(1) greedy step per phase: NEVER teleport over a wall/obstacle!
            // If blocked, stay at last walkable tile and set `walk_target = Some(safe_tile)` so
            // `step_subtick_walking`'s BFS routes cleanly through Gatehouses.
            let new_tile = if cur_tile == safe_tile {
                safe_tile
            } else {
                let mut pos = cur_tile;
                for _ in 0..2 {
                    if pos == safe_tile {
                        break;
                    }
                    let dx = (safe_tile.0 as i32 - pos.0 as i32).signum();
                    let dy = (safe_tile.1 as i32 - pos.1 as i32).signum();
                    let cand_x = ((pos.0 as i32 + dx) as u16, pos.1);
                    let cand_y = (pos.0, (pos.1 as i32 + dy) as u16);
                    if dx != 0 && is_walkable_villager_tile(world, cand_x.0, cand_x.1) {
                        pos = cand_x;
                    } else if dy != 0 && is_walkable_villager_tile(world, cand_y.0, cand_y.1) {
                        pos = cand_y;
                    } else {
                        break;
                    }
                }
                pos
            };

            let mut skill_tick = false;
            if phase == DayPhase::Day && world.rng.chance_bp(140) {
                skill_tick = true;
            }

            // Deterministic road wear recorded strictly inside authoritative `step_phase_villagers`
            // (identical at 1x and 100x, never mutating hashed state inside visual subticks!).
            if new_tile != cur_tile {
                let tidx = world.tile_idx(new_tile.0, new_tile.1);
                if tidx < world.road_wear.len() && world.road_wear[tidx] < 200 {
                    let is_farm = world.tiles[tidx]
                        .building
                        .and_then(|bid| world.buildings.get(bid.index()))
                        .is_some_and(|b| {
                            matches!(b.kind, BuildingKind::FarmPlot | BuildingKind::Pasture)
                        });
                    if !is_farm && (world.clock.total_phases as usize + pid.0 as usize) % 3 == 0 {
                        world.road_wear[tidx] = world.road_wear[tidx].saturating_add(1);
                    }
                }
            }

            if let Some(p) = world.person_mut(pid) {
                p.prev_tile = cur_tile;
                p.activity = ActivityMode::InTown { task: new_task };
                p.tile = new_tile;
                p.walk_target = if new_tile == safe_tile {
                    None
                } else {
                    Some(safe_tile)
                };
                p.walk_path.clear();
                p.carrying = carry;
                match phase {
                    DayPhase::Night => {
                        p.energy = energy.saturating_add(24).min(100);
                        p.hunger = hunger.saturating_sub(2).max(20);
                        p.thirst = thirst.saturating_sub(2).max(20);
                        p.company = company.saturating_add(6).min(100);
                    }
                    DayPhase::Dawn | DayPhase::Day => {
                        p.energy = energy.saturating_sub(8).max(20);
                        p.company = company.saturating_sub(4).max(25);
                        if !under_siege {
                            p.hunger = hunger.saturating_add(4).min(100);
                            p.thirst = thirst.saturating_add(5).min(100);
                        }
                    }
                    DayPhase::Dusk => {
                        p.energy = energy.saturating_sub(4).max(25);
                        p.company = company.saturating_add(14).min(100);
                        if !under_siege {
                            p.hunger = hunger.saturating_add(6).min(100);
                            p.thirst = thirst.saturating_add(6).min(100);
                        }
                    }
                }
                if skill_tick {
                    match role {
                        SocialRole::Ruler { .. } => {
                            p.skills.leadership = p.skills.leadership.saturating_add(1).min(100);
                            p.skills.diplomacy = p.skills.diplomacy.saturating_add(1).min(100);
                        }
                        SocialRole::Clergy { .. } => {
                            p.skills.scholarship = p.skills.scholarship.saturating_add(1).min(100);
                        }
                        SocialRole::LandedNoble { .. } => {
                            p.skills.combat = p.skills.combat.saturating_add(1).min(100);
                            p.skills.leadership = p.skills.leadership.saturating_add(1).min(100);
                        }
                        SocialRole::Burgher { craft, .. } => match craft {
                            CraftKind::Merchant => {
                                p.skills.trading = p.skills.trading.saturating_add(1).min(100);
                            }
                            CraftKind::Scholar | CraftKind::Apothecary => {
                                p.skills.scholarship = p.skills.scholarship.saturating_add(1).min(100);
                            }
                            _ => {
                                p.skills.crafting = p.skills.crafting.saturating_add(1).min(100);
                            }
                        },
                        SocialRole::Commoner { work } => match work {
                            CommonerWork::Watchman => {
                                p.skills.combat = p.skills.combat.saturating_add(1).min(100);
                            }
                            CommonerWork::Sailor | CommonerWork::Fisher => {
                                p.skills.exploration = p.skills.exploration.saturating_add(1).min(100);
                            }
                            _ => {
                                p.skills.farming = p.skills.farming.saturating_add(1).min(100);
                            }
                        },
                        SocialRole::Child => {
                            p.skills.scholarship = p.skills.scholarship.saturating_add(1).min(60);
                        }
                        _ => {}
                    }
                }
            }

            // Year-1 frontier terrain discovery Chronicles (short-circuits once all 8 discovered)
            if do_discovery {
                record_terrain_discovery(world, pid, new_tile);
            }
        }
        for b_pid in to_banish {
            crate::travel::banish_person(world, b_pid, town_id);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn pick_role_work_task(
    role: SocialRole,
    under_siege: bool,
    center: (u16, u16),
    town_hall: Option<(crate::id::BuildingId, (u16, u16))>,
    temple: Option<(crate::id::BuildingId, (u16, u16))>,
    market: Option<(crate::id::BuildingId, (u16, u16))>,
    library: Option<(crate::id::BuildingId, (u16, u16))>,
    farm: Option<(crate::id::BuildingId, (u16, u16))>,
    smithy: Option<(crate::id::BuildingId, (u16, u16))>,
    dock: Option<(crate::id::BuildingId, (u16, u16))>,
) -> (TownTask, (u16, u16)) {
    match role {
        SocialRole::Child => (TownTask::Studying, library.map(|x| x.1).unwrap_or(center)),
        SocialRole::Ruler { .. } => (TownTask::Governing, town_hall.map(|x| x.1).unwrap_or(center)),
        SocialRole::Clergy { .. } => (TownTask::Preaching, temple.map(|x| x.1).unwrap_or(center)),
        SocialRole::LandedNoble { .. } => {
            if let Some((bid, tile)) = town_hall {
                (TownTask::InspectingEstate(bid), tile)
            } else {
                (TownTask::TrainingAtArms, center)
            }
        }
        SocialRole::Burgher { craft, .. } => match craft {
            CraftKind::Merchant => market
                .or(dock)
                .map(|(b, t)| (TownTask::Working(b), t))
                .unwrap_or((TownTask::Socializing, center)),
            CraftKind::Scholar => library
                .map(|(_, t)| (TownTask::Studying, t))
                .unwrap_or((TownTask::Studying, center)),
            CraftKind::Shipwright => dock
                .map(|(b, t)| (TownTask::Working(b), t))
                .unwrap_or((TownTask::Idle, center)),
            _ => smithy
                .or(market)
                .map(|(b, t)| (TownTask::Working(b), t))
                .unwrap_or((TownTask::Idle, center)),
        },
        SocialRole::Commoner { work } => match work {
            CommonerWork::Watchman => (TownTask::TrainingAtArms, center),
            CommonerWork::Fisher | CommonerWork::Sailor => {
                if !under_siege {
                    if let Some((b, t)) = dock {
                        return (TownTask::Working(b), t);
                    }
                }
                (TownTask::Idle, center)
            }
            _ => {
                if let Some((b, t)) = farm {
                    (TownTask::Working(b), if under_siege { center } else { t })
                } else if under_siege {
                    (TownTask::Idle, center)
                } else {
                    (TownTask::Foraging, center)
                }
            }
        },
        SocialRole::ImpoverishedGentry { .. } | SocialRole::Outcast { .. } => {
            (TownTask::Socializing, center)
        }
    }
}

// ============================================================================
// Transparent Opinion Breakdown, Relations, Stress & Coping Traits
// ============================================================================

/// Computes an itemized, human-readable opinion breakdown from `from` toward `to` (`-100..=100`).
pub fn compute_opinion_breakdown(
    world: &SimWorld,
    from: PersonId,
    to: PersonId,
) -> OpinionBreakdown {
    if from == to {
        return OpinionBreakdown {
            total: 100,
            relation: None,
            modifiers: Vec::new(),
        };
    }
    let (Some(fp), Some(tp)) = (world.person(from), world.person(to)) else {
        return OpinionBreakdown {
            total: 0,
            relation: None,
            modifiers: Vec::new(),
        };
    };

    let mut modifiers = Vec::new();
    let relation = fp.relations.get(&to).copied();

    // 1. Typed Relationship
    if let Some(rel) = relation {
        let (lbl, val) = match rel {
            RelationshipKind::BestFriend => ("Best Friend", 40),
            RelationshipKind::Friend => ("Friend", 25),
            RelationshipKind::Lover => ("Lover", 30),
            RelationshipKind::Mentor => ("Mentor", 18),
            RelationshipKind::Apprentice => ("Apprentice", 15),
            RelationshipKind::Ward => ("Ward / Guardian", 18),
            RelationshipKind::Hostage => ("Diplomatic Hostage", -10),
            RelationshipKind::Rival => ("Rival", -35),
            RelationshipKind::Nemesis => ("Nemesis", -60),
            RelationshipKind::SwornVengeance => ("Sworn Vengeance", -75),
        };
        modifiers.push(OpinionModifier {
            label: lbl.to_string(),
            value: val,
            expires_year: None,
        });
    }

    // 2. Family & House ties
    if fp.spouse == Some(to) {
        modifiers.push(OpinionModifier {
            label: "Spouse".to_string(),
            value: 25,
            expires_year: None,
        });
    } else if fp.father == Some(to) || fp.mother == Some(to) || fp.children.contains(&to) {
        modifiers.push(OpinionModifier {
            label: "Close Family".to_string(),
            value: 22,
            expires_year: None,
        });
    } else if (fp.father.is_some() && fp.father == tp.father)
        || (fp.mother.is_some() && fp.mother == tp.mother)
    {
        modifiers.push(OpinionModifier {
            label: "Sibling".to_string(),
            value: 14,
            expires_year: None,
        });
    } else if fp.house_id == tp.house_id {
        modifiers.push(OpinionModifier {
            label: "Same House".to_string(),
            value: 10,
            expires_year: None,
        });
    }

    // 3. 16-Axis Personality compatibility
    let compat_raw: i32 = ((fp.mind.brave_vs_cautious as i32) * (tp.mind.brave_vs_cautious as i32)
        + (fp.mind.compassionate_vs_cruel as i32) * (tp.mind.compassionate_vs_cruel as i32)
        + (fp.mind.zealous_vs_cynical as i32) * (tp.mind.zealous_vs_cynical as i32)
        + (fp.mind.generous_vs_greedy as i32) * (tp.mind.generous_vs_greedy as i32)
        + (fp.mind.just_vs_arbitrary as i32) * (tp.mind.just_vs_arbitrary as i32)
        + (fp.mind.honest_vs_deceitful as i32) * (tp.mind.honest_vs_deceitful as i32))
        / 2200;
    let compat = compat_raw.clamp(-18, 18) as i16;
    if compat >= 5 {
        modifiers.push(OpinionModifier {
            label: "Kindred Personality".to_string(),
            value: compat,
            expires_year: None,
        });
    } else if compat <= -5 {
        modifiers.push(OpinionModifier {
            label: "Clashing Personality".to_string(),
            value: compat,
            expires_year: None,
        });
    }

    // 4. Culture & Faith affinity
    if fp.culture_id == tp.culture_id {
        modifiers.push(OpinionModifier {
            label: "Same Culture".to_string(),
            value: 5,
            expires_year: None,
        });
    } else {
        let acc = world
            .culture(fp.culture_id)
            .and_then(|c| c.acceptance.get(&tp.culture_id).copied())
            .unwrap_or(25);
        if acc < 40 {
            modifiers.push(OpinionModifier {
                label: "Foreign Culture".to_string(),
                value: -((40 - acc as i16) / 3).max(4),
                expires_year: None,
            });
        }
    }
    match (fp.faith_id, tp.faith_id) {
        (Some(fa), Some(fb)) if fa == fb => {
            modifiers.push(OpinionModifier {
                label: "Shared Faith".to_string(),
                value: 8,
                expires_year: None,
            });
        }
        (Some(fa), Some(fb)) if fa != fb => {
            let tolerant = world.faith(fa).is_some_and(|f| {
                f.doctrines
                    .contains(&crate::types::Doctrine::TolerantSyncretism)
            });
            if !tolerant {
                let zealous_pen = if fp.traits.contains(&Trait::Zealous) || fp.mind.zealous_vs_cynical > 35 {
                    -22
                } else {
                    -10
                };
                modifiers.push(OpinionModifier {
                    label: "Hostile Faith".to_string(),
                    value: zealous_pen,
                    expires_year: None,
                });
            }
        }
        _ => {}
    }

    // 5. Feudal Liege/Vassal, Powerful Vassal Council Snub (-30), and Laws
    if let (Some(v_title), Some(l_title)) = (
        crate::titles::primary_title(world, from),
        crate::titles::primary_title(world, to),
    ) {
        let l_top = crate::titles::top_liege(world, l_title);
        if v_title != l_top && crate::titles::top_liege(world, v_title) == l_top {
            if let Some(lt) = world.title(l_top) {
                if lt.council.contains(from) {
                    modifiers.push(OpinionModifier {
                        label: "On Council".to_string(),
                        value: 15,
                        expires_year: None,
                    });
                } else if crate::politics::is_powerful_vassal(world, l_top, from) {
                    modifiers.push(OpinionModifier {
                        label: "Wants seat on council".to_string(),
                        value: -25,
                        expires_year: None,
                    });
                }
                if let Some(vt) = world.title(v_title) {
                    if let Some(ref c) = vt.vassal_contract {
                        if c.rights.contains(&SpecialRight::GuaranteedCouncilSeat)
                            && !lt.council.contains(from)
                        {
                            modifiers.push(OpinionModifier {
                                label: "Breached Council Right".to_string(),
                                value: -25,
                                expires_year: None,
                            });
                        }
                        if c.tax == crate::types::ObligationLevel::High {
                            modifiers.push(OpinionModifier {
                                label: "Harsh Vassal Taxes".to_string(),
                                value: -12,
                                expires_year: None,
                            });
                        } else if c.tax == crate::types::ObligationLevel::Low {
                            modifiers.push(OpinionModifier {
                                label: "Light Vassal Taxes".to_string(),
                                value: 8,
                                expires_year: None,
                            });
                        }
                    }
                }
            }
        }
    }

    // 6. House-Level Memory & Blood Feuds
    if fp.house_id != tp.house_id {
        if let Some(h) = world.house(fp.house_id) {
            if h.blood_feuds.contains(&tp.house_id) {
                modifiers.push(OpinionModifier {
                    label: "House Blood Feud".to_string(),
                    value: -45,
                    expires_year: None,
                });
            }
            for hm in &h.house_memories {
                if hm.target_house == tp.house_id && hm.expires_year > world.clock.year {
                    modifiers.push(OpinionModifier {
                        label: hm.reason.clone(),
                        value: hm.magnitude.clamp(-30, 30),
                        expires_year: Some(hm.expires_year),
                    });
                }
            }
        }
    }

    // 7. Mythic Artifact & Site Opinion Modifiers
    for &aid in &tp.artifacts {
        if let Some(art) = world.artifacts.get(aid.index()) {
            match art.kind {
                ArtifactKind::DiademOfConcord => modifiers.push(OpinionModifier {
                    label: "Diadem of Concord".to_string(),
                    value: 15,
                    expires_year: None,
                }),
                ArtifactKind::VeilOfTheMirror => modifiers.push(OpinionModifier {
                    label: "Veil of the Mirror".to_string(),
                    value: -10,
                    expires_year: None,
                }),
                ArtifactKind::CrownOfTheSunlessKing
                    if matches!(fp.role, SocialRole::Clergy { .. }) =>
                {
                    modifiers.push(OpinionModifier {
                        label: "Crown of the Sunless King".to_string(),
                        value: -20,
                        expires_year: None,
                    });
                }
                ArtifactKind::LanternOfTheDawn
                    if fp.faith_id.is_some() && fp.faith_id != tp.faith_id =>
                {
                    modifiers.push(OpinionModifier {
                        label: "Lantern of the Dawn".to_string(),
                        value: -20,
                        expires_year: None,
                    });
                }
                ArtifactKind::HornOfTheOldKings
                    if crate::titles::is_sitting_ruler(world, from)
                        && fp.house_id != tp.house_id =>
                {
                    modifiers.push(OpinionModifier {
                        label: "Horn of the Old Kings".to_string(),
                        value: -10,
                        expires_year: None,
                    });
                }
                _ => {}
            }
        }
    }
    if matches!(fp.role, SocialRole::Clergy { .. }) {
        if let Some(site_id) = world.town(tp.home_town).and_then(|tw| tw.mythic_site) {
            if world
                .mythic_sites
                .get(site_id.index())
                .is_some_and(|s| s.kind == SiteKind::SunlessBarrow)
            {
                modifiers.push(OpinionModifier {
                    label: "Controls The Sunless Barrow".to_string(),
                    value: -15,
                    expires_year: None,
                });
            }
        }
    }

    // 8. Stored dynamic opinion modifiers (excluding expired)
    if let Some(stored) = fp.opinion_modifiers.get(&to) {
        for m in stored {
            if m.expires_year.is_none_or(|exp| exp > world.clock.year) {
                modifiers.push(m.clone());
            }
        }
    }

    let total: i16 = modifiers
        .iter()
        .map(|m| m.value)
        .sum::<i16>()
        .clamp(-100, 100);
    OpinionBreakdown {
        total,
        relation,
        modifiers,
    }
}

/// Adds or refreshes a named opinion modifier on `from` toward `to`.
pub fn add_opinion_modifier(
    world: &mut SimWorld,
    from: PersonId,
    to: PersonId,
    label: String,
    value: i16,
    duration_years: Option<u32>,
) {
    if from == to {
        return;
    }
    let expires_year = duration_years.map(|d| world.clock.year.saturating_add(d));
    if let Some(p) = world.person_mut(from) {
        let list = p.opinion_modifiers.entry(to).or_default();
        if let Some(existing) = list.iter_mut().find(|m| m.label == label) {
            existing.value = value;
            existing.expires_year = expires_year;
        } else {
            list.push(OpinionModifier {
                label,
                value,
                expires_year,
            });
        }
    }
}

/// Sets a typed relationship between `a` and `b` (symmetric for Friend/BestFriend/Rival/Nemesis/Lover).
pub fn set_relationship(world: &mut SimWorld, a: PersonId, b: PersonId, kind: RelationshipKind) {
    if a == b {
        return;
    }
    if let Some(pa) = world.person_mut(a) {
        pa.relations.insert(b, kind);
    }
    let mirror = match kind {
        RelationshipKind::Friend
        | RelationshipKind::BestFriend
        | RelationshipKind::Rival
        | RelationshipKind::Nemesis
        | RelationshipKind::Lover => Some(kind),
        RelationshipKind::Mentor => Some(RelationshipKind::Apprentice),
        RelationshipKind::Apprentice => Some(RelationshipKind::Mentor),
        RelationshipKind::Ward => Some(RelationshipKind::Mentor),
        RelationshipKind::Hostage | RelationshipKind::SwornVengeance => None,
    };
    if let Some(mk) = mirror {
        if let Some(pb) = world.person_mut(b) {
            pb.relations.insert(a, mk);
        }
    }
}

/// Computes trait-matched Stress impact for an action (`"execute"`, `"murder"`, `"gift"`,
/// `"blackmail"`, `"feast"`, `"war"`, `"pardon"`).
pub fn stress_for_action(person: &crate::types::Person, action: &str) -> (i16, Option<&'static str>) {
    match action {
        "execute" | "murder" | "torture" => {
            if person.traits.contains(&Trait::Compassionate) || person.mind.compassionate_vs_cruel > 35 {
                (28, Some("Compassionate"))
            } else if person.traits.contains(&Trait::Just) && action == "murder" {
                (22, Some("Just"))
            } else if person.traits.contains(&Trait::Cruel) || person.mind.compassionate_vs_cruel < -35 {
                (-15, Some("Cruel"))
            } else {
                (0, None)
            }
        }
        "blackmail" | "scheme" | "bribe" => {
            if person.traits.contains(&Trait::Honest) || person.mind.honest_vs_deceitful > 35 {
                (22, Some("Honest"))
            } else if person.traits.contains(&Trait::Deceitful) || person.mind.honest_vs_deceitful < -35 {
                (-10, Some("Deceitful"))
            } else {
                (0, None)
            }
        }
        "gift" | "charity" => {
            if person.traits.contains(&Trait::Greedy) || person.mind.generous_vs_greedy < -35 {
                (20, Some("Greedy"))
            } else if person.traits.contains(&Trait::Generous) || person.mind.generous_vs_greedy > 35 {
                (-15, Some("Generous"))
            } else {
                (0, None)
            }
        }
        "feast" | "sway" => {
            if person.traits.contains(&Trait::Shy) || person.mind.gregarious_vs_shy < -35 {
                (18, Some("Shy"))
            } else if person.traits.contains(&Trait::Gregarious) || person.mind.gregarious_vs_shy > 35 {
                (-15, Some("Gregarious"))
            } else {
                (0, None)
            }
        }
        "war" => {
            if person.traits.contains(&Trait::Content) || person.traits.contains(&Trait::Cautious) {
                (18, Some("Cautious"))
            } else if person.traits.contains(&Trait::Brave) || person.traits.contains(&Trait::Ambitious) {
                (-12, Some("Brave"))
            } else {
                (0, None)
            }
        }
        "pardon" => {
            if person.traits.contains(&Trait::Wrathful) || person.traits.contains(&Trait::Cruel) {
                (18, Some("Cruel"))
            } else if person.traits.contains(&Trait::Compassionate) {
                (-15, Some("Compassionate"))
            } else {
                (0, None)
            }
        }
        _ => (0, None),
    }
}

/// Applies Stress delta and triggers a Mental Break (granting a Coping Trait) if stress hits 100.
pub fn add_stress(world: &mut SimWorld, person_id: PersonId, delta: i16, reason: &str) {
    let Some((alive, new_stress, mind, coping_len)) = world.person(person_id).map(|p| {
        let s = (p.stress as i16 + delta).clamp(0, 100) as u8;
        (p.alive, s, p.mind, p.coping_traits.len())
    }) else {
        return;
    };
    if !alive {
        return;
    }
    if let Some(p) = world.person_mut(person_id) {
        p.stress = new_stress;
    }
    if new_stress >= 100 {
        let coping = if mind.gregarious_vs_shy < -20 {
            CopingTrait::Reclusive
        } else if mind.zealous_vs_cynical > 25 {
            CopingTrait::Flagellant
        } else if mind.gregarious_vs_shy > 25 {
            CopingTrait::Confidant
        } else {
            CopingTrait::Drunkard
        };
        if let Some(p) = world.person_mut(person_id) {
            p.stress = 42;
            if coping_len < 2 && !p.coping_traits.contains(&coping) {
                p.coping_traits.push(coping);
            }
            if coping == CopingTrait::Flagellant || coping == CopingTrait::Drunkard {
                p.health = p.health.saturating_sub(8).max(15);
            }
        }
        add_memory_dedup(
            world,
            person_id,
            format!("mental_break_{}_{}", world.clock.year, coping.label()),
            format!("Suffered a mental break ({}) and became {}.", reason, coping.label()),
            None,
        );
        if crate::titles::is_sitting_ruler(world, person_id)
            || world.inhabited_person == Some(person_id)
        {
            let name = world.full_name(person_id);
            let town_id = world.person(person_id).map(|p| p.home_town);
            let tile = town_id.and_then(|tid| world.town(tid).map(|t| t.center));
            crate::chronicle::log_chronicle(
                world,
                ChronicleCategory::Dynasty,
                false,
                format!("{} suffered a mental break and became {}", name, coping.label()),
                format!("Overwhelming stress from {}.", reason),
                town_id,
                tile,
                vec![person_id],
                None,
            );
        }
    }
}

// ============================================================================
// Imprisonment, Wards/Hostages, House Memory & Role Promotion
// ============================================================================

/// Safely imprisons a living person (strictly forbids imprisoning dead people -> `slain_and_captured == 0`!).
pub fn imprison_person(
    world: &mut SimWorld,
    victim: PersonId,
    captor_town: TownId,
    captor_realm: TitleId,
    ransom_gold: u32,
) -> Result<(), String> {
    if !world.person(victim).is_some_and(|p| p.alive) {
        return Err("Cannot imprison a deceased person.".to_string());
    }
    let tile = world.town(captor_town).map(|t| t.center).unwrap_or((1, 1));

    // Remove prisoner from armies, factions, and active schemes
    for army in &mut world.armies {
        army.soldiers.retain(|&id| id != victim);
        if army.commander == Some(victim) {
            army.commander = None;
        }
    }
    for faction in &mut world.factions {
        if faction.leader_id == victim {
            faction.active = false;
        }
        let held: Vec<TitleId> = world
            .titles
            .iter()
            .filter(|t| t.holder == Some(victim))
            .map(|t| t.id)
            .collect();
        for tid in held {
            faction.member_titles.remove(&tid);
        }
    }
    for scheme in &mut world.schemes {
        scheme.agents.remove(&victim);
        if scheme.owner_id == victim {
            scheme.active = false;
        }
    }

    let since_day = world.clock.total_days;
    if let Some(p) = world.person_mut(victim) {
        p.tile = tile;
        p.activity = ActivityMode::Imprisoned {
            captor_town,
            captor_realm,
            since_day,
            ransom_gold: ransom_gold.max(25),
        };
    }
    Ok(())
}

/// Releases a living prisoner back to their home town (or exile if banished).
pub fn release_prisoner(world: &mut SimWorld, person_id: PersonId) {
    let Some((alive, home_town, exiled_from)) = world
        .person(person_id)
        .map(|p| (p.alive, p.home_town, p.exiled_from))
    else {
        return;
    };
    if !alive {
        return;
    }
    if exiled_from == Some(home_town) {
        crate::travel::banish_person(world, person_id, home_town);
        return;
    }
    let center = world.town(home_town).map(|t| t.center).unwrap_or((1, 1));
    if let Some(p) = world.person_mut(person_id) {
        p.tile = center;
        p.activity = ActivityMode::InTown {
            task: TownTask::Idle,
        };
    }
}

/// Assigns a child (`age 8..=15`) as a Ward, Apprentice, or Diplomatic Hostage to an adult `guardian`.
pub fn assign_ward(
    world: &mut SimWorld,
    child: PersonId,
    guardian: PersonId,
    hostage_of: Option<TitleId>,
) -> Result<(), String> {
    if child == guardian {
        return Err("A child cannot be their own guardian.".to_string());
    }
    let Some((c_alive, c_age, old_g)) = world
        .person(child)
        .map(|p| (p.alive, p.age, p.guardian))
    else {
        return Err("Unknown child.".to_string());
    };
    if !c_alive || !(6..=15).contains(&c_age) {
        return Err("Wards and diplomatic hostages must be living children aged 6-15.".to_string());
    }
    if !world
        .person(guardian)
        .is_some_and(|p| p.alive && p.age >= 16 && !is_imprisoned(world, guardian))
    {
        return Err("Guardian must be a free living adult.".to_string());
    }

    if let Some(og) = old_g {
        if let Some(ogp) = world.person_mut(og) {
            ogp.wards.retain(|&w| w != child);
        }
    }
    if let Some(cp) = world.person_mut(child) {
        cp.guardian = Some(guardian);
        cp.is_diplomatic_hostage_of = hostage_of;
    }
    if let Some(gp) = world.person_mut(guardian) {
        if !gp.wards.contains(&child) {
            gp.wards.push(child);
        }
    }
    set_relationship(
        world,
        child,
        guardian,
        if hostage_of.is_some() {
            RelationshipKind::Hostage
        } else {
            RelationshipKind::Ward
        },
    );
    Ok(())
}

/// Records a deduplicated multi-generation `HouseMemory` and ignites a `blood_feuds` entry on severe grievances.
pub fn record_house_memory(
    world: &mut SimWorld,
    house_id: HouseId,
    target_house: HouseId,
    is_grievance: bool,
    magnitude: i16,
    reason: String,
    duration_years: u32,
) {
    if house_id == target_house {
        return;
    }
    let year = world.clock.year;
    let expires = year.saturating_add(duration_years.max(30));
    let mut ignited_feud = false;
    if let Some(h) = world.houses.get_mut(house_id.index()) {
        if !h.house_memories.iter().any(|m| {
            m.target_house == target_house && m.is_grievance == is_grievance && m.reason == reason
        }) {
            h.house_memories.push(HouseMemory {
                year,
                target_house,
                is_grievance,
                magnitude,
                reason: reason.clone(),
                expires_year: expires,
            });
        }
        if is_grievance {
            let total_grudge: i16 = h
                .house_memories
                .iter()
                .filter(|m| m.target_house == target_house && m.is_grievance && m.expires_year > year)
                .map(|m| m.magnitude)
                .sum();
            if total_grudge <= -35 && h.blood_feuds.insert(target_house) {
                ignited_feud = true;
            }
        }
    }
    if ignited_feud {
        if let Some(th) = world.houses.get_mut(target_house.index()) {
            th.blood_feuds.insert(house_id);
        }
        let h_a = world
            .house(house_id)
            .map(|h| h.name.clone())
            .unwrap_or_else(|| "House".to_string());
        let h_b = world
            .house(target_house)
            .map(|h| h.name.clone())
            .unwrap_or_else(|| "House".to_string());
        crate::chronicle::log_chronicle(
            world,
            ChronicleCategory::Dynasty,
            true,
            format!("Blood Feud ignited between House {} and House {}", h_a, h_b),
            reason,
            None,
            None,
            Vec::new(),
            None,
        );
    }
}

/// Promotes `person_id` to `new_role` and atomically strips them from all tenant/menial rosters
/// whenever `new_role.is_exempt_from_menial_labor()` is true (`ruler_or_priest_doing_tenant_labor == 0`).
pub fn promote_to_ruler_or_noble(world: &mut SimWorld, person_id: PersonId, new_role: SocialRole) {
    if let Some(p) = world.person_mut(person_id) {
        p.role = new_role;
        if new_role.is_exempt_from_menial_labor() {
            if let ActivityMode::InTown { task } = p.activity {
                if matches!(task, TownTask::Working(_) | TownTask::Foraging) {
                    p.activity = ActivityMode::InTown {
                        task: match new_role {
                            SocialRole::Ruler { .. } => TownTask::Governing,
                            SocialRole::Clergy { .. } => TownTask::Preaching,
                            _ => TownTask::TrainingAtArms,
                        },
                    };
                }
            }
        }
    }
    if new_role.is_exempt_from_menial_labor() {
        for prop in &mut world.properties {
            prop.tenants.retain(|&id| id != person_id);
            prop.apprentices.retain(|&id| id != person_id);
        }
    }
}

/// Appends a memory only if `person_id` does not already hold a memory with the same dedup `key`.
pub fn add_memory_dedup(
    world: &mut SimWorld,
    person_id: PersonId,
    key: String,
    text: String,
    other_person: Option<PersonId>,
) {
    let year = world.clock.year;
    let season = world.clock.season;
    if let Some(p) = world.person_mut(person_id) {
        if !p.memories.iter().any(|m| m.key == key) {
            p.memories.push(Memory {
                year,
                season,
                key,
                text,
                other_person,
            });
            if p.memories.len() > 48 {
                p.memories.remove(0);
            }
        }
    }
}

// ============================================================================
// Atomic Death Cleanup, Epitaphs, Succession & Handoff
// ============================================================================

/// Generates a 2-line historical Epitaph for `person_id`.
pub fn generate_epitaph(world: &SimWorld, person_id: PersonId, cause: DeathCause) -> String {
    let name = world.full_name(person_id);
    let Some(p) = world.person(person_id) else {
        return format!("{} {}.", name, cause.label());
    };
    let role_line = if let Some(pt) = crate::titles::primary_title(world, person_id) {
        let title_str = crate::titles::displayed_ruler_title(world, pt);
        let realm_name = world
            .title(pt)
            .map(|t| t.name.clone())
            .unwrap_or_default();
        format!("{} {} of {}, lived {} years", title_str, name, realm_name, p.age)
    } else {
        match p.role {
            SocialRole::Clergy { is_head: true, .. } => {
                format!("Head of Faith {}, shepherd of souls for {} years", name, p.age)
            }
            SocialRole::Clergy { .. } => {
                format!("Devoted cleric {}, remembered after {} years", name, p.age)
            }
            SocialRole::LandedNoble { .. } => {
                format!("Noble {}, bearer of house honour for {} years", name, p.age)
            }
            SocialRole::Burgher { craft, .. } => {
                format!("Master {} {}, pillar of craft for {} years", craft.label(), name, p.age)
            }
            _ => format!("{}, soul of the realm for {} years", name, p.age),
        }
    };
    let trait_desc = p
        .traits
        .first()
        .map(|t| t.label().to_lowercase())
        .unwrap_or_else(|| "steadfast".to_string());
    format!(
        "{}.\nKnown as {} in life, and {} in Year {}.",
        role_line,
        trait_desc,
        cause.label(),
        world.clock.year
    )
}

/// Atomic death cleanup: marks `person_id` dead, strips them from ALL armies, prisons, factions,
/// schemes, council seats, guilds, orders, camps, ships, caravans, and tenant rosters so zero
/// slain+captured or dangling IDs occur; executes property/artifact/house/faith/title succession;
/// records deduplicated grief memories + Epitaph; and opens Succession Handoff if inhabited!
pub fn on_person_died(world: &mut SimWorld, person_id: PersonId, cause: DeathCause) {
    let year = world.clock.year;
    let season = world.clock.season;

    let Some(snapshot) = world.person(person_id).cloned() else {
        return;
    };
    if !snapshot.alive {
        return;
    }

    let epitaph = generate_epitaph(world, person_id, cause);
    let was_ruler = crate::titles::is_sitting_ruler(world, person_id);
    let deceased_name = world.full_name(person_id);

    // 1. Mark dead & clear ActivityMode atomically (impossible to remain Imprisoned or InArmy!)
    if let Some(p) = world.person_mut(person_id) {
        p.alive = false;
        p.health = 0;
        p.activity = ActivityMode::Dead {
            year,
            season,
            cause,
        };
        p.epitaph = Some(epitaph.clone());
        p.occupation_locked = false;
        p.guardian = None;
        p.is_diplomatic_hostage_of = None;
    }

    // 2. Remove from ALL towns' resident lists (never leave dangling dead residents!)
    for town in &mut world.towns {
        town.residents.retain(|&id| id != person_id);
    }

    // 3. Pick personal/family heir for properties, wealth, and artifacts
    let personal_heir = pick_personal_heir(world, person_id, &snapshot);

    // Transfer personal wealth & properties
    if let Some(heir_id) = personal_heir {
        if snapshot.wealth > 0 {
            if let Some(hp) = world.person_mut(heir_id) {
                hp.wealth = hp.wealth.saturating_add(snapshot.wealth);
            }
            if let Some(dp) = world.person_mut(person_id) {
                dp.wealth = 0;
            }
        }
    }
    let mut inherited_props = Vec::new();
    for prop in &mut world.properties {
        prop.tenants.retain(|&id| id != person_id);
        prop.apprentices.retain(|&id| id != person_id);
        if prop.owner_id == Some(person_id) {
            prop.owner_id = personal_heir;
            if personal_heir.is_some() {
                inherited_props.push(prop.id);
            }
        }
    }
    if let Some(heir_id) = personal_heir {
        if let Some(hp) = world.person_mut(heir_id) {
            for pr_id in inherited_props {
                if !hp.owned_properties.contains(&pr_id) {
                    hp.owned_properties.push(pr_id);
                }
            }
        }
    }

    // Inherit Artifacts cleanly
    if !snapshot.artifacts.is_empty() {
        for &aid in &snapshot.artifacts {
            if let Some(art) = world.artifacts.get_mut(aid.index()) {
                art.owner_id = personal_heir;
                if personal_heir.is_some() {
                    art.times_changed_hands = art.times_changed_hands.saturating_add(1);
                }
            }
            if let Some(heir_id) = personal_heir {
                if let Some(hp) = world.person_mut(heir_id) {
                    if !hp.artifacts.contains(&aid) {
                        hp.artifacts.push(aid);
                    }
                }
            }
        }
        if let Some(dp) = world.person_mut(person_id) {
            dp.artifacts.clear();
        }
    }

    // 4. Clear spouse, betrothals, guardian, and ward references
    if let Some(sp) = snapshot.spouse {
        if let Some(spp) = world.person_mut(sp) {
            if spp.spouse == Some(person_id) {
                spp.spouse = None;
            }
        }
        add_memory_dedup(
            world,
            sp,
            format!("mourned_spouse_{}", person_id.0),
            format!("Mourned my spouse {} who {}.", deceased_name, cause.label()),
            Some(person_id),
        );
    }
    if let Some(g) = snapshot.guardian {
        if let Some(gp) = world.person_mut(g) {
            gp.wards.retain(|&w| w != person_id);
        }
    }
    for &w in &snapshot.wards {
        if let Some(wp) = world.person_mut(w) {
            if wp.guardian == Some(person_id) {
                wp.guardian = None;
                wp.is_diplomatic_hostage_of = None;
            }
        }
    }
    let mut cleared_betrothals = Vec::new();
    world.betrothals.retain(|b| {
        if b.person_a == person_id || b.person_b == person_id {
            let other = if b.person_a == person_id {
                b.person_b
            } else {
                b.person_a
            };
            cleared_betrothals.push((other, b.id));
            false
        } else {
            true
        }
    });
    for (other, bid) in cleared_betrothals {
        if let Some(op) = world.person_mut(other) {
            if op.betrothal == Some(bid) {
                op.betrothal = None;
            }
        }
    }

    // 5. Strip from councils, regencies, armies, ships, caravans, guilds, orders, camps, factions, schemes, hooks
    for title in &mut world.titles {
        title.council.remove_person(person_id);
        if title
            .regent
            .as_ref()
            .is_some_and(|r| r.regent_id == person_id)
        {
            title.regent = None;
        }
    }
    for army in &mut world.armies {
        army.soldiers.retain(|&id| id != person_id);
        if army.commander == Some(person_id) {
            army.commander = army.soldiers.first().copied();
        }
    }
    for ship in &mut world.ships {
        if ship.captain_id == Some(person_id) {
            ship.captain_id = None;
        }
        ship.carrying_settlers.retain(|&id| id != person_id);
    }
    for caravan in &mut world.caravans {
        if caravan.merchant_id == Some(person_id) {
            caravan.merchant_id = None;
        }
    }
    for guild in &mut world.guilds {
        guild.members.remove(&person_id);
        if guild.guildmaster == Some(person_id) {
            guild.guildmaster = guild.members.iter().next().copied();
        }
    }
    for order in &mut world.orders {
        order.members.remove(&person_id);
        if order.grandmaster == Some(person_id) {
            order.grandmaster = order.members.iter().next().copied();
        }
    }
    for camp in &mut world.camps {
        camp.members.retain(|&id| id != person_id);
        if camp.leader_id == person_id {
            if let Some(&next_l) = camp.members.first() {
                camp.leader_id = next_l;
            } else {
                camp.active = false;
            }
        }
    }
    for faction in &mut world.factions {
        if faction.claimant_id == Some(person_id) {
            faction.active = false;
        }
        if faction.leader_id == person_id {
            faction.active = false; // Re-evaluated or disbanded cleanly
        }
    }
    for scheme in &mut world.schemes {
        scheme.agents.remove(&person_id);
        if scheme.owner_id == person_id || scheme.target_id == person_id {
            scheme.active = false;
        }
    }
    for hook in &mut world.hooks {
        if hook.holder_id == person_id || hook.target_id == person_id {
            hook.spent = true;
        }
    }

    // 6. House Head & Head of Faith succession
    let house_id = snapshot.house_id;
    if world
        .house(house_id)
        .is_some_and(|h| h.head_id == Some(person_id))
    {
        let next_head = world
            .people
            .iter()
            .filter(|p| p.alive && p.house_id == house_id && p.id != person_id)
            .max_by_key(|p| (p.age >= 16, p.prestige, p.age, std::cmp::Reverse(p.id.0)))
            .map(|p| p.id);
        if let Some(h) = world.houses.get_mut(house_id.index()) {
            h.head_id = next_head;
        }
    }
    for f_idx in 0..world.faiths.len() {
        if world.faiths[f_idx].head_of_faith == Some(person_id) {
            let fid = world.faiths[f_idx].id;
            let next_hof = world
                .people
                .iter()
                .filter(|p| p.alive && p.age >= 18 && p.faith_id == Some(fid) && p.id != person_id)
                .max_by_key(|p| {
                    (
                        matches!(p.role, SocialRole::Clergy { .. }),
                        p.skills.scholarship,
                        p.mind.zealous_vs_cynical,
                        std::cmp::Reverse(p.id.0),
                    )
                })
                .map(|p| p.id);
            world.faiths[f_idx].head_of_faith = next_hof;
            if let Some(nh) = next_hof {
                if crate::titles::primary_title(world, nh).is_none() {
                    promote_to_ruler_or_noble(
                        world,
                        nh,
                        SocialRole::Clergy {
                            faith: fid,
                            is_head: true,
                        },
                    );
                }
            }
        }
    }

    // 7. Deduplicated grief memories on children & parents
    for &c in &snapshot.children {
        if world.person(c).is_some_and(|p| p.alive) {
            add_memory_dedup(
                world,
                c,
                format!("mourned_parent_{}", person_id.0),
                format!("Mourned my parent {} who {}.", deceased_name, cause.label()),
                Some(person_id),
            );
        }
    }
    for parent_opt in [snapshot.father, snapshot.mother] {
        if let Some(par) = parent_opt {
            if world.person(par).is_some_and(|p| p.alive) {
                add_memory_dedup(
                    world,
                    par,
                    format!("mourned_child_{}", person_id.0),
                    format!("Mourned my child {} who {}.", deceased_name, cause.label()),
                    Some(person_id),
                );
            }
        }
    }

    // 8. Title Succession (resets Tenure Loyalty, merges Personal Unions, guarantees headless_realms == 0)
    if was_ruler {
        let color_idx = crate::titles::primary_title(world, person_id)
            .and_then(|pt| world.title(pt))
            .map(|t| t.color_idx)
            .unwrap_or(1);
        let funeral_tile = world
            .town(snapshot.home_town)
            .map(|t| t.center)
            .unwrap_or(snapshot.tile);
        world.push_visual_scene(VisualScene {
            kind: VisualSceneKind::StateFuneral,
            tile: funeral_tile,
            secondary_tile: None,
            realm_color: color_idx,
            participants: vec![person_id],
            ttl_subticks: 18,
            label: format!("State Funeral of {}", deceased_name),
        });
        crate::titles::handle_title_succession(world, person_id);
    }

    // 9. Succession Handoff Modal if this was the Inhabited character!
    if world.inhabited_person == Some(person_id) {
        let mut candidates = Vec::new();
        if let Some(ph) = personal_heir {
            if let Some(p) = world.person(ph) {
                if p.alive {
                    candidates.push(HeirCandidate {
                        person_id: ph,
                        name: world.full_name(ph),
                        relation: if snapshot.children.contains(&ph) {
                            "Primary Heir (Child)".to_string()
                        } else {
                            "Primary Heir".to_string()
                        },
                        age: p.age,
                    });
                }
            }
        }
        for p in &world.people {
            if candidates.len() >= 5 {
                break;
            }
            if p.alive
                && p.id != person_id
                && p.house_id == house_id
                && !candidates.iter().any(|c| c.person_id == p.id)
            {
                candidates.push(HeirCandidate {
                    person_id: p.id,
                    name: world.full_name(p.id),
                    relation: if snapshot.children.contains(&p.id) {
                        "Child".to_string()
                    } else if snapshot.spouse == Some(p.id) {
                        "Spouse".to_string()
                    } else {
                        "Dynasty Member".to_string()
                    },
                    age: p.age,
                });
            }
        }
        world.pending_handoff = Some(SuccessionHandoff {
            deceased_id: person_id,
            deceased_name,
            epitaph,
            years_lived: snapshot.age,
            cause,
            primary_heir: personal_heir,
            candidates,
        });
        world.inhabited_person = None;
    }
}

fn pick_personal_heir(
    world: &SimWorld,
    deceased_id: PersonId,
    snap: &crate::types::Person,
) -> Option<PersonId> {
    let mut living_children: Vec<PersonId> = snap
        .children
        .iter()
        .copied()
        .filter(|&c| c != deceased_id && world.person(c).is_some_and(|p| p.alive))
        .collect();
    living_children.sort_by_key(|&c| {
        let p = world.person(c).unwrap();
        (p.is_bastard, std::cmp::Reverse(p.age), c.0)
    });
    if let Some(&c) = living_children.first() {
        return Some(c);
    }
    if let Some(sp) = snap.spouse {
        if sp != deceased_id && world.person(sp).is_some_and(|p| p.alive) {
            return Some(sp);
        }
    }
    world
        .people
        .iter()
        .filter(|p| p.alive && p.house_id == snap.house_id && p.id != deceased_id)
        .max_by_key(|p| (p.age >= 16, p.prestige, p.age, std::cmp::Reverse(p.id.0)))
        .map(|p| p.id)
}

// ============================================================================
// Annual People Lifecycle: Coming of Age, Wards/Hostages, Stress & Mobility
// ============================================================================

/// Annual people maintenance invoked from `titles::step_year_titles`:
/// 1. Coming-of-age (`age >= 16`) transitions & ward/hostage graduation,
/// 2. Guardian mentoring for Wards/Apprentices/Diplomatic Hostages (`age 8..=15`),
/// 3. Passive Stress recovery & Coping Trait / Artifact / Site stress effects,
/// 4. Rags-to-Nobility Social Mobility Ladder (Commoner -> Burgher -> Estate -> Ennobled House),
/// 5. Pruning expired opinion modifiers and house memories.
pub fn step_year_people(world: &mut SimWorld) {
    let year = world.clock.year;
    let people_len = world.people.len();

    for idx in 0..people_len {
        if !world.people[idx].alive {
            continue;
        }
        let pid = PersonId(idx as u32);
        let p_snap = world.people[idx].clone();

        // 1. Prune expired opinion modifiers
        if let Some(p) = world.person_mut(pid) {
            for mods in p.opinion_modifiers.values_mut() {
                mods.retain(|m| m.expires_year.is_none_or(|exp| exp > year));
            }
            p.opinion_modifiers.retain(|_, v| !v.is_empty());
        }

        // 2. Coming of age at 16: graduate from Child & release Hostage/Ward bond
        if p_snap.age >= 16 && matches!(p_snap.role, SocialRole::Child) {
            if let Some(g) = p_snap.guardian {
                if let Some(gp) = world.person_mut(g) {
                    gp.wards.retain(|&w| w != pid);
                }
            }
            if let Some(p) = world.person_mut(pid) {
                p.guardian = None;
                p.is_diplomatic_hostage_of = None;
            }
            let new_role = if let Some(pt) = crate::titles::primary_title(world, pid) {
                SocialRole::Ruler { primary_title: pt }
            } else if p_snap.father.is_some_and(|f| {
                world.person(f).is_some_and(|fp| {
                    matches!(fp.role, SocialRole::Ruler { .. } | SocialRole::LandedNoble { .. })
                })
            }) || !p_snap.owned_properties.is_empty()
            {
                SocialRole::LandedNoble {
                    house: p_snap.house_id,
                }
            } else if p_snap.skills.crafting >= 30 || p_snap.skills.trading >= 30 {
                let craft = match world.rng.gen_range_usize(4) {
                    0 => CraftKind::Blacksmith,
                    1 => CraftKind::Merchant,
                    2 => CraftKind::MasonBuilder,
                    _ => CraftKind::Weaver,
                };
                SocialRole::Burgher {
                    craft,
                    rank: BurgherRank::Apprentice,
                }
            } else {
                let work = if world
                    .town(p_snap.home_town)
                    .is_some_and(|t| t.has_fishing_water)
                    && world.rng.chance_pct(25)
                {
                    CommonerWork::Fisher
                } else {
                    CommonerWork::FreeholderFarmer
                };
                SocialRole::Commoner { work }
            };
            promote_to_ruler_or_noble(world, pid, new_role);
        }

        // 3. Ward / Apprentice / Diplomatic Hostage mentoring (`age 8..=15`)
        if (8..=15).contains(&p_snap.age) {
            if let Some(gid) = p_snap.guardian {
                if let Some(gp) = world.person(gid).cloned() {
                    if gp.alive {
                        let assimilate = p_snap.age >= 12 && world.rng.chance_pct(28);
                        let convert = p_snap.age >= 12
                            && gp.faith_id.is_some()
                            && gp.faith_id != p_snap.faith_id
                            && (gp.mind.zealous_vs_cynical > 15 || world.rng.chance_pct(22));
                        if let Some(cp) = world.person_mut(pid) {
                            cp.mind.brave_vs_cautious = nudge_axis(cp.mind.brave_vs_cautious, gp.mind.brave_vs_cautious);
                            cp.mind.compassionate_vs_cruel = nudge_axis(cp.mind.compassionate_vs_cruel, gp.mind.compassionate_vs_cruel);
                            cp.mind.zealous_vs_cynical = nudge_axis(cp.mind.zealous_vs_cynical, gp.mind.zealous_vs_cynical);
                            cp.mind.just_vs_arbitrary = nudge_axis(cp.mind.just_vs_arbitrary, gp.mind.just_vs_arbitrary);
                            cp.mind.ambitious_vs_content = nudge_axis(cp.mind.ambitious_vs_content, gp.mind.ambitious_vs_content);
                            cp.traits = derive_traits_from_mind(&cp.mind);
                            // Transfer guardian's top strengths
                            if gp.skills.combat >= 40 {
                                cp.skills.combat = cp.skills.combat.saturating_add(4).min(80);
                            }
                            if gp.skills.diplomacy >= 40 {
                                cp.skills.diplomacy = cp.skills.diplomacy.saturating_add(4).min(80);
                            }
                            if gp.skills.leadership >= 40 {
                                cp.skills.leadership = cp.skills.leadership.saturating_add(4).min(80);
                            }
                            if gp.skills.intrigue >= 40 {
                                cp.skills.intrigue = cp.skills.intrigue.saturating_add(4).min(80);
                            }
                            if gp.skills.scholarship >= 40 {
                                cp.skills.scholarship = cp.skills.scholarship.saturating_add(4).min(80);
                            }
                            if assimilate {
                                cp.culture_id = gp.culture_id;
                            }
                            if convert {
                                cp.faith_id = gp.faith_id;
                            }
                        }
                    }
                }
            } else if matches!(p_snap.role, SocialRole::Child) && world.rng.chance_pct(20) {
                // Organically assign an available adult guardian/master in the same town
                let town_id = p_snap.home_town;
                let potential = world.town(town_id).and_then(|tw| {
                    tw.residents
                        .iter()
                        .copied()
                        .find(|&rid| {
                            rid != pid
                                && world.person(rid).is_some_and(|rp| {
                                    rp.alive
                                        && rp.age >= 22
                                        && rp.wards.len() < 2
                                        && !is_imprisoned(world, rid)
                                        && (rp.house_id == p_snap.house_id
                                            || matches!(
                                                rp.role,
                                                SocialRole::Burgher { .. }
                                                    | SocialRole::Clergy { .. }
                                                    | SocialRole::LandedNoble { .. }
                                            ))
                                })
                        })
                });
                if let Some(g) = potential {
                    let _ = assign_ward(world, pid, g, None);
                }
            }
        }

        // 4. Annual Stress drift from artifacts, Mythic Sites, and natural calm recovery
        let mut stress_delta: i16 = -5;
        if p_snap.coping_traits.contains(&CopingTrait::Confidant) {
            stress_delta -= 4;
        }
        for &aid in &p_snap.artifacts {
            if let Some(art) = world.artifacts.get(aid.index()) {
                match art.kind {
                    ArtifactKind::BladeOfMurmurs => stress_delta += 4,
                    ArtifactKind::CrownOfTheSunlessKing => stress_delta += 5,
                    ArtifactKind::TomeOfUnmaking => stress_delta += 6,
                    _ => {}
                }
            }
        }
        if crate::titles::is_sitting_ruler(world, pid) {
            if let Some(site_id) = world.town(p_snap.home_town).and_then(|tw| tw.mythic_site) {
                if let Some(site) = world.mythic_sites.get(site_id.index()) {
                    if site.kind == SiteKind::SunlessBarrow {
                        stress_delta += 3;
                    } else if site.kind == SiteKind::MirrorLake {
                        stress_delta += 2;
                    }
                }
            }
        }
        if stress_delta != 0 {
            add_stress(world, pid, stress_delta, "the weight of office and artifacts");
        }

        // 5. Rags-to-Nobility Social Mobility Ladder (skip if player occupation_locked)
        if !p_snap.occupation_locked && p_snap.age >= 18 && !is_imprisoned(world, pid) {
            step_social_mobility_ladder(world, pid, &p_snap);
        }
    }

    // 6. Prune expired House Memories
    for h in &mut world.houses {
        h.house_memories.retain(|m| m.expires_year > year);
    }
}

fn nudge_axis(cur: i8, target: i8) -> i8 {
    let diff = (target as i16) - (cur as i16);
    let step = (diff / 6).clamp(-6, 6);
    (cur as i16 + step).clamp(-100, 100) as i8
}

/// Commoner -> Burgher Journeyman -> Burgher Master -> Estate Owner -> Ennobled House Founder.
fn step_social_mobility_ladder(
    world: &mut SimWorld,
    pid: PersonId,
    snap: &crate::types::Person,
) {
    match snap.role {
        SocialRole::Commoner { .. } => {
            if (snap.skills.crafting >= 45 || snap.skills.trading >= 45) && snap.wealth >= 35 {
                let craft = if snap.skills.trading >= snap.skills.crafting {
                    CraftKind::Merchant
                } else {
                    CraftKind::Blacksmith
                };
                if let Some(p) = world.person_mut(pid) {
                    p.role = SocialRole::Burgher {
                        craft,
                        rank: BurgherRank::Journeyman,
                    };
                    p.prestige += 15;
                }
            }
        }
        SocialRole::Burgher { craft, rank } => match rank {
            BurgherRank::Apprentice if snap.skills.crafting >= 35 || snap.skills.trading >= 35 => {
                if let Some(p) = world.person_mut(pid) {
                    p.role = SocialRole::Burgher {
                        craft,
                        rank: BurgherRank::Journeyman,
                    };
                }
                let name = world.full_name(pid);
                let tname = world
                    .town(snap.home_town)
                    .map(|t| t.name.clone())
                    .unwrap_or_default();
                let tile = world.town(snap.home_town).map(|t| t.center);
                crate::chronicle::log_chronicle(
                    world,
                    ChronicleCategory::Economy,
                    false,
                    format!(
                        "{} finished an apprenticeship and became a {} in {}",
                        name,
                        craft.label().to_lowercase(),
                        tname
                    ),
                    "Completed guild training and entered full journeyman trade.".to_string(),
                    Some(snap.home_town),
                    tile,
                    vec![pid],
                    None,
                );
            }
            BurgherRank::Journeyman
                if (snap.skills.crafting >= 62 || snap.skills.trading >= 62) && snap.wealth >= 85 =>
            {
                if let Some(p) = world.person_mut(pid) {
                    p.role = SocialRole::Burgher {
                        craft,
                        rank: BurgherRank::Master,
                    };
                    p.prestige += 30;
                }
            }
            BurgherRank::Master | BurgherRank::Guildmaster
                if snap.wealth >= 220 && snap.prestige >= 55 =>
            {
                // Acquire an unowned property/estate in town if available
                let free_prop = world
                    .properties
                    .iter()
                    .find(|pr| pr.town_id == snap.home_town && pr.owner_id.is_none())
                    .map(|pr| pr.id);
                if let Some(pr_id) = free_prop {
                    if let Some(pr) = world.properties.get_mut(pr_id.index()) {
                        pr.owner_id = Some(pid);
                        pr.is_noble_estate = true;
                        pr.tenants.retain(|&id| id != pid);
                    }
                    if let Some(p) = world.person_mut(pid) {
                        if !p.owned_properties.contains(&pr_id) {
                            p.owned_properties.push(pr_id);
                        }
                        p.role = SocialRole::Burgher {
                            craft,
                            rank: BurgherRank::Patrician,
                        };
                        p.prestige += 40;
                    }
                }
            }
            BurgherRank::Patrician if snap.wealth >= 340 && snap.prestige >= 110 => {
                ennoble_commoner_founder(world, pid, snap.home_town);
            }
            _ => {}
        },
        _ => {}
    }
}

/// Elevates a wealthy Patrician or heroic figure into a new Noble House (`LandedNoble`).
pub fn ennoble_commoner_founder(world: &mut SimWorld, pid: PersonId, town_id: TownId) {
    let house_prefixes = [
        "Alder", "Bram", "Corv", "Dorn", "Elden", "Falk", "Garr", "Hald", "Iron", "Kest",
        "Lorn", "Marrow", "North", "Oakh", "Red", "Silver", "Thorn", "Valen", "West", "Wyrm",
    ];
    let house_suffixes = [
        "ford", "mont", "crest", "wick", "hall", "vale", "stead", "wood", "keep", "bridge",
        "hearth", "stone", "ward", "mere", "brook", "shield",
    ];
    let pre = house_prefixes[world.rng.gen_range_usize(house_prefixes.len())];
    let suf = house_suffixes[world.rng.gen_range_usize(house_suffixes.len())];
    let new_house_name = format!("{}{}", pre, suf);
    let new_house_id = HouseId(world.houses.len() as u32);
    let color_idx = ((world.houses.len() * 5 + 3) % 24) as u8;
    let old_house = world.person(pid).map(|p| p.house_id);

    world.houses.push(House {
        id: new_house_id,
        name: new_house_name.clone(),
        color_idx,
        founder_id: pid,
        head_id: Some(pid),
        parent_house: old_house,
        founded_year: world.clock.year,
        prestige: 120,
        bloodline: None,
        legacy_renown: BTreeMap::new(),
        unlocked_legacies: Default::default(),
        house_memories: Vec::new(),
        blood_feuds: Default::default(),
    });

    if let Some(p) = world.person_mut(pid) {
        p.house_id = new_house_id;
        p.prestige += 80;
    }
    promote_to_ruler_or_noble(world, pid, SocialRole::LandedNoble { house: new_house_id });

    let name = world.full_name(pid);
    let tile = world.town(town_id).map(|t| t.center);
    add_memory_dedup(
        world,
        pid,
        format!("founded_noble_house_{}", new_house_id.0),
        format!("Rose from humble origins to found Noble House {}.", new_house_name),
        None,
    );
    crate::chronicle::log_chronicle(
        world,
        ChronicleCategory::Dynasty,
        false,
        format!("{} was ennobled, founding House {}", name, new_house_name),
        "Earned patrician fortune and civic prestige through the social mobility ladder.".to_string(),
        Some(town_id),
        tile,
        vec![pid],
        None,
    );
}

/// Safely walks an inhabited or free person to a target walkable tile (`PlayerCommand::WalkToTile`),
/// strictly preventing water-walking, siege gate breaches, or entering a banishing town.
pub fn walk_person_to_tile(
    world: &mut SimWorld,
    person_id: PersonId,
    target_x: u16,
    target_y: u16,
) -> Result<(), String> {
    if !world.in_bounds(target_x as i32, target_y as i32) {
        return Err("Target tile is out of bounds.".to_string());
    }
    if !crate::topology::is_passable_on_foot(world, target_x, target_y) {
        return Err("Cannot walk onto impassable water or mountain terrain.".to_string());
    }
    let Some((alive, home_town, cur_tile, activity, exiled_from)) = world.person(person_id).map(|p| {
        (p.alive, p.home_town, p.tile, p.activity.clone(), p.exiled_from)
    }) else {
        return Err("Unknown character.".to_string());
    };
    if !alive {
        return Err("Deceased characters cannot walk.".to_string());
    }
    if matches!(activity, ActivityMode::Imprisoned { .. } | ActivityMode::Dead { .. }) {
        return Err("Cannot walk while imprisoned.".to_string());
    }
    if let Some(banished) = exiled_from {
        if let Some(bt) = world.town(banished) {
            if bt.center.0.abs_diff(target_x) <= 4 && bt.center.1.abs_diff(target_y) <= 4 {
                return Err("Cannot re-enter a town from which you were banished.".to_string());
            }
        }
    }
    if let Some(ht) = world.town(home_town) {
        if ht.under_siege.is_some()
            && (ht.center.0.abs_diff(target_x) > 3 || ht.center.1.abs_diff(target_y) > 3)
        {
            return Err("Town gates are locked during an active siege.".to_string());
        }
    }

    // Short local step sets smooth tile-by-tile walk path; longer journeys dispatch FieldMission
    let dist = cur_tile.0.abs_diff(target_x) + cur_tile.1.abs_diff(target_y);
    if dist <= 12 {
        let path = compute_local_walk_path(world, cur_tile, (target_x, target_y), 16);
        let target_walkable = is_walkable_villager_tile(world, target_x, target_y);
        if let Some(p) = world.person_mut(person_id) {
            p.prev_tile = cur_tile;
            if let Some(&first) = path.first() {
                p.tile = first;
                p.walk_path = path[1..].to_vec();
                p.walk_target = if p.walk_path.is_empty() {
                    None
                } else {
                    Some((target_x, target_y))
                };
            } else if target_walkable {
                p.tile = (target_x, target_y);
                p.walk_path.clear();
                p.walk_target = None;
            }
        }
    } else if let Some(p) = world.person_mut(person_id) {
        p.activity = ActivityMode::InFieldMission {
            mission: crate::types::FieldMission {
                kind: crate::types::FieldMissionKind::LandExplore,
                origin_town: home_town,
                target_tile: (target_x, target_y),
                rations_days: 18,
                camped_tonight: false,
                sponsor_id: None,
                returning_home: false,
                path: Vec::new(),
            },
        };
    }
    Ok(())
}

/// Resolves an Honor Duel between two adults, pushing a `VisualSceneKind::HonorDuel`.
/// Respects Fragile Early-Town Protection (`is_town_fragile`): scars/wounds instead of killing!
pub fn resolve_honor_duel(world: &mut SimWorld, a: PersonId, b: PersonId) {
    let (Some(pa), Some(pb)) = (world.person(a).cloned(), world.person(b).cloned()) else {
        return;
    };
    if !pa.alive || !pb.alive || pa.age < 16 || pb.age < 16 {
        return;
    }
    let fragile = is_town_fragile(world, pa.home_town) || is_town_fragile(world, pb.home_town);
    let score_a = pa.skills.combat as i32 + world.rng.gen_inclusive_i32(-15, 15);
    let score_b = pb.skills.combat as i32 + world.rng.gen_inclusive_i32(-15, 15);
    let (winner, loser) = if score_a >= score_b { (a, b) } else { (b, a) };

    let town_id = pa.home_town;
    let tile = world.town(town_id).map(|t| t.center).unwrap_or(pa.tile);
    let color = crate::titles::town_top_realm(world, town_id)
        .and_then(|r| world.title(r))
        .map(|t| t.color_idx)
        .unwrap_or(2);
    world.push_visual_scene(VisualScene {
        kind: VisualSceneKind::HonorDuel,
        tile,
        secondary_tile: None,
        realm_color: color,
        participants: vec![a, b],
        ttl_subticks: 16,
        label: format!("Honor Duel: {} vs {}", world.full_name(a), world.full_name(b)),
    });

    if let Some(wp) = world.person_mut(winner) {
        wp.prestige += 25;
    }
    let lethal = !fragile && world.rng.chance_pct(22);
    if lethal {
        on_person_died(world, loser, DeathCause::Duel);
    } else if let Some(lp) = world.person_mut(loser) {
        lp.health = lp.health.saturating_sub(20).max(25);
        lp.prestige -= 15;
    }
}

/// Executes a prisoner — or softens execution into public banishment (`VisualSceneKind::PublicExile`)
/// whenever the town is fragile (`< 30` pop or `< 6` married couples).
pub fn execute_or_exile_prisoner(
    world: &mut SimWorld,
    executor: PersonId,
    victim: PersonId,
) -> Result<(), String> {
    let Some(vp) = world.person(victim).cloned() else {
        return Err("Unknown prisoner.".to_string());
    };
    if !vp.alive {
        return Err("Prisoner is already dead.".to_string());
    }
    if is_town_fragile(world, vp.home_town) {
        let from_town = vp.home_town;
        let tile = world.town(from_town).map(|t| t.center).unwrap_or(vp.tile);
        crate::travel::banish_person(world, victim, from_town);
        world.push_visual_scene(VisualScene {
            kind: VisualSceneKind::PublicExile,
            tile,
            secondary_tile: None,
            realm_color: 4,
            participants: vec![executor, victim],
            ttl_subticks: 16,
            label: format!("Public Exile of {}", world.full_name(victim)),
        });
        return Ok(());
    }
    on_person_died(world, victim, DeathCause::Execution);
    Ok(())
}

/// Allows a sitting Ruler, LandedNoble, or Clergy patron to sponsor a younger Knight, Scholar,
/// or Adventurer on a physical `MythicDelve` expedition (respecting `MysticismMode`).
pub fn sponsor_delve(
    world: &mut SimWorld,
    patron: PersonId,
    agent: PersonId,
    site_id: crate::id::SiteId,
) -> Result<(), String> {
    if !world.rules.mysticism.allows_mythic() {
        return Err("Mythic delves are disabled in Historical mode.".to_string());
    }
    if patron == agent {
        return Err("Choose a younger Knight, Scholar, or Adventurer to sponsor.".to_string());
    }
    let Some(site) = world.mythic_sites.get(site_id.index()).cloned() else {
        return Err("Unknown Mythic Site.".to_string());
    };
    let Some(pp) = world.person(patron) else {
        return Err("Unknown patron.".to_string());
    };
    if !pp.alive || pp.age < 16 || pp.wealth < 30 {
        return Err("Patron must be a living adult with at least 30g to sponsor an expedition.".to_string());
    }
    let Some(ap) = world.person(agent) else {
        return Err("Unknown expedition agent.".to_string());
    };
    if !ap.alive
        || ap.age < 16
        || crate::titles::is_sitting_ruler(world, agent)
        || is_imprisoned(world, agent)
    {
        return Err("Sponsored delver must be a free, non-ruling living adult.".to_string());
    }

    let origin_town = ap.home_town;
    if let Some(mp) = world.person_mut(patron) {
        mp.wealth -= 30;
    }
    if let Some(ma) = world.person_mut(agent) {
        ma.wealth = ma.wealth.saturating_add(30);
        ma.activity = ActivityMode::InFieldMission {
            mission: crate::types::FieldMission {
                kind: crate::types::FieldMissionKind::MythicDelve(site_id),
                origin_town,
                target_tile: site.tile,
                rations_days: 22,
                camped_tonight: false,
                sponsor_id: Some(patron),
                returning_home: false,
                path: Vec::new(),
            },
        };
    }
    add_opinion_modifier(
        world,
        agent,
        patron,
        "Sponsored my delve expedition".to_string(),
        20,
        Some(15),
    );
    Ok(())
}
