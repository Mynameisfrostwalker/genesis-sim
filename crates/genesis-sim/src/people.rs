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
#[inline(always)]
pub fn is_walkable_villager_tile(world: &SimWorld, x: u16, y: u16) -> bool {
    if x >= world.width || y >= world.height {
        return false;
    }
    let tile = &world.tiles[(y as usize) * (world.width as usize) + (x as usize)];
    if matches!(
        tile.wall,
        WallKind::TimberPalisade
            | WallKind::StoneWall
            | WallKind::TimberTower
            | WallKind::Watchtower
    ) {
        return false;
    }
    if matches!(
        tile.bridge,
        crate::types::BridgeMaterial::Timber | crate::types::BridgeMaterial::StoneArch
    ) {
        return true;
    }
    tile.terrain.is_walkable_land()
}

#[inline(always)]
fn is_walkable_tile_slice(
    tiles: &[crate::types::Tile],
    width: u16,
    height: u16,
    x: u16,
    y: u16,
) -> bool {
    if x >= width || y >= height {
        return false;
    }
    let tile = &tiles[(y as usize) * (width as usize) + (x as usize)];
    if matches!(
        tile.wall,
        WallKind::TimberPalisade
            | WallKind::StoneWall
            | WallKind::TimberTower
            | WallKind::Watchtower
    ) {
        return false;
    }
    if matches!(
        tile.bridge,
        crate::types::BridgeMaterial::Timber | crate::types::BridgeMaterial::StoneArch
    ) {
        return true;
    }
    tile.terrain.is_walkable_land()
}

fn nearest_dry_villager_tile_slice(
    tiles: &[crate::types::Tile],
    width: u16,
    height: u16,
    pos: (u16, u16),
    town_center: (u16, u16),
) -> (u16, u16) {
    if is_walkable_tile_slice(tiles, width, height, pos.0, pos.1) {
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
                if nx >= 0 && ny >= 0 && (nx as u16) < width && (ny as u16) < height {
                    let cand = (nx as u16, ny as u16);
                    if is_walkable_tile_slice(tiles, width, height, cand.0, cand.1) {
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
    if is_walkable_tile_slice(tiles, width, height, town_center.0, town_center.1) {
        town_center
    } else {
        pos
    }
}

#[inline]
fn pick_walkable_ring_tile_slice(
    tiles: &[crate::types::Tile],
    width: u16,
    height: u16,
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
        if nx >= 0 && ny >= 0 && (nx as u16) < width && (ny as u16) < height {
            let ux = nx as u16;
            let uy = ny as u16;
            if is_walkable_tile_slice(tiles, width, height, ux, uy) {
                return Some((ux, uy));
            }
        }
    }
    None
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
        #[allow(clippy::needless_range_loop)]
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
                        "Searching old ruins, because lost heirlooms lie buried there".to_string()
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
                    crate::types::FieldMissionKind::EconomicMigrant => {
                        format!("Migrating from {} in search of better wages and hearth", town_name)
                    }
                    crate::types::FieldMissionKind::RefugeeExodus => {
                        format!("Fleeing terminal famine from {} with kin", town_name)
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
                TownTask::Studying => {
                    if let Some(tw) = town {
                        let study_tech = tw.active_research_focus.or_else(|| {
                            crate::types::TechId::ALL
                                .iter()
                                .copied()
                                .find(|tech| !tw.known_techs.contains(tech) && tech.era() <= tw.era)
                        });
                        if let Some(tech) = study_tech {
                            let prog = tw.tech_progress.get(&tech).copied().unwrap_or(0);
                            let pct = ((prog as u32 * 100) / tech.cost().max(1) as u32).min(99);
                            format!("Studying {} ({}%) in {}", tech.label(), pct, town_name)
                        } else {
                            format!("Studying chronicles in {}", town_name)
                        }
                    } else {
                        "Studying old scrolls and ledgers".to_string()
                    }
                }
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
                            BuildingKind::Library => {
                                if let Some(tw) = town {
                                    let study_tech = tw.active_research_focus.or_else(|| {
                                        crate::types::TechId::ALL.iter().copied().find(|tech| {
                                            !tw.known_techs.contains(tech) && tech.era() <= tw.era
                                        })
                                    });
                                    if let Some(tech) = study_tech {
                                        let prog = tw.tech_progress.get(&tech).copied().unwrap_or(0);
                                        let pct = ((prog as u32 * 100) / tech.cost().max(1) as u32).min(99);
                                        format!("Researching {} ({}%) in the Library", tech.label(), pct)
                                    } else {
                                        "Copying chronicles in the library".to_string()
                                    }
                                } else {
                                    "Copying chronicles in the library".to_string()
                                }
                            }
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
    let has_roaming_nomads = world
        .wanderer_bands
        .iter()
        .any(|b| b.is_nomadic && b.founded_town.is_none());

    for idx in 0..people_len {
        let (alive, pid, age, role, carrying, cur_tile, home_town, activity_task, is_field) = {
            let p = &world.people[idx];
            let task_opt = match p.activity {
                ActivityMode::InTown { task } => Some(task),
                _ => None,
            };
            let is_roaming_band_member = has_roaming_nomads
                && world
                    .wanderer_bands
                    .iter()
                    .any(|b| b.is_nomadic && b.founded_town.is_none() && b.members.contains(&p.id));
            let in_field = is_roaming_band_member
                || matches!(
                    p.activity,
                    ActivityMode::InFieldMission { .. }
                        | ActivityMode::InArmy { .. }
                        | ActivityMode::WildernessExile { .. }
                );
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
            let step_max = 2.4 * dt;
            if dist > 16.0 || dist <= step_max {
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

        // Smoothly steer toward authoritative tile if > 2.5 tiles away (avoids freezing until 8-tile teleport!)
        let dx_auth = (cur_tile.0 as f32 + 0.5 + world.people[idx].vis.lane_ox) - world.people[idx].vis.x;
        let dy_auth = (cur_tile.1 as f32 + 0.5 + world.people[idx].vis.lane_oy) - world.people[idx].vis.y;
        let auth_d2 = dx_auth * dx_auth + dy_auth * dy_auth;
        if auth_d2 > 144.0 {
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
        } else if auth_d2 > 6.25 {
            let dist = auth_d2.sqrt();
            let step = (1.8 * dt).min(dist);
            world.people[idx].vis.x += (dx_auth / dist) * step;
            world.people[idx].vis.y += (dy_auth / dist) * step;
            world.people[idx].vis.facing_left = dx_auth < -0.02;
            world.people[idx].vis.bob_phase += dt * 6.5;
            world.people[idx].vis.waypoints.clear();
            world.people[idx].vis.pause_secs = 0.0;
            world.people[idx].vis.last_auth_tile = cur_tile;
            continue;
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
        let road_mult = match world.tile(vis_tile.0, vis_tile.1).road {
            crate::types::RoadTier::PavedHighway => 1.35,
            crate::types::RoadTier::Cobble => 1.20,
            crate::types::RoadTier::Dirt => 1.08,
            crate::types::RoadTier::None => 1.0,
        };
        let step_dist = base_speed * road_mult * dt;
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
                    let near_other = world.town(home_town).is_some_and(|t| {
                        t.residents.iter().any(|&other_pid| {
                            other_pid != pid
                                && world.person(other_pid).is_some_and(|op| {
                                    op.alive
                                        && op.tile.0.abs_diff(gx) <= 2
                                        && op.tile.1.abs_diff(gy) <= 2
                                })
                        })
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
        if world.wanderer_bands[bi].founded_town.is_some()
            || world.wanderer_bands[bi].is_nomadic
        {
            continue;
        }
        // Prune any deceased members before marching or founding (zero ghost towns!)
        let living_members: Vec<PersonId> = world.wanderer_bands[bi]
            .members
            .iter()
            .copied()
            .filter(|&pid| world.person(pid).is_some_and(|p| p.alive))
            .collect();
        world.wanderer_bands[bi].members = living_members;
        if world.wanderer_bands[bi].members.is_empty() {
            continue;
        }
        if !world.wanderer_bands[bi]
            .members
            .contains(&world.wanderer_bands[bi].leader)
        {
            world.wanderer_bands[bi].leader = world.wanderer_bands[bi].members[0];
        }

        let (cur, target, leader, members) = {
            let b = &world.wanderer_bands[bi];
            (b.tile, b.target_site, b.leader, b.members.clone())
        };

        if cur != target {
            // Follow exact A* land route (2 tiles/day) so bands never ping-pong against rivers or ridges!
            let next = if let Some(route) = crate::topology::find_land_route(world, cur, target) {
                route
                    .get(2)
                    .or_else(|| route.get(1))
                    .copied()
                    .unwrap_or(target)
            } else {
                // Unreachable target across water/cliff: settle cleanly right here
                world.wanderer_bands[bi].target_site = cur;
                cur
            };
            world.wanderer_bands[bi].tile = next;
            let w_max = world.width as i32 - 1;
            let h_max = world.height as i32 - 1;
            for (mi, &pid) in members.iter().enumerate() {
                let (ox, oy) = if mi == 0 { (0, 0) } else { ring_offset(mi) };
                let px = (next.0 as i32 + ox.clamp(-2, 2)).clamp(0, w_max) as u16;
                let py = (next.1 as i32 + oy.clamp(-2, 2)).clamp(0, h_max) as u16;
                let dest = if is_walkable_villager_tile(world, px, py) {
                    (px, py)
                } else {
                    next
                };
                if let Some(p) = world.person_mut(pid) {
                    if p.alive {
                        p.prev_tile = p.tile;
                        p.tile = dest;
                        p.walk_target = None;
                        p.walk_path.clear();
                        p.activity = ActivityMode::InTown {
                            task: if mi == 0 {
                                TownTask::Exploring
                            } else if mi % 3 == 1 {
                                TownTask::ChoppingWood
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
            TerrainKind::Jungle => Some("the emerald jungle"),
            TerrainKind::Savanna => Some("the sunlit savanna"),
            TerrainKind::Taiga => Some("the northern taiga"),
            TerrainKind::SnowPeak => Some("the snow-crowned peaks"),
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
    let mut living_towns: Vec<(TownId, u16, u16)> = Vec::with_capacity(world.towns.len());
    for t in &world.towns {
        if t.alive {
            living_towns.push((t.id, t.center.0, t.center.1));
        }
    }
    if living_towns.is_empty() {
        return;
    }
    // If all living towns are > 18 tiles apart and the field cache is synced today,
    // InTown residents cannot reach a foreign town's 4-tile radius (and already have home_town recorded),
    // so only active field travelers, soldiers, and wanderers need checking!
    let mut wide_spaced = true;
    'spacing: for i in 0..living_towns.len() {
        let (_, ax, ay) = living_towns[i];
        for &(_, bx, by) in &living_towns[(i + 1)..] {
            if ax.abs_diff(bx) <= 18 && ay.abs_diff(by) <= 18 {
                wide_spaced = false;
                break 'spacing;
            }
        }
    }

    let cache_fresh = world.field_cache_synced_day == Some(world.clock.total_days);
    if wide_spaced && world.clock.total_days > 1 && cache_fresh {
        let mark_person = |people: &mut [crate::types::Person], idx: usize| {
            if let Some(p) = people.get_mut(idx) {
                if !p.alive {
                    return;
                }
                let (px, py) = p.tile;
                for &(tid, tx, ty) in &living_towns {
                    if px.abs_diff(tx) <= 4
                        && py.abs_diff(ty) <= 4
                        && !p.visited_towns.contains(&tid)
                    {
                        p.visited_towns.insert(tid);
                    }
                }
            }
        };
        let people = &mut world.people;
        for &idx in &world.field_traveler_cache {
            mark_person(people, idx);
        }
        let army_start = world.first_active_army.min(world.armies.len());
        for a in &world.armies[army_start..] {
            if a.active {
                for &pid in &a.soldiers {
                    mark_person(people, pid.index());
                }
            }
        }
        for b in &world.wanderer_bands {
            if b.founded_town.is_none() {
                for &pid in &b.members {
                    mark_person(people, pid.index());
                }
            }
        }
        return;
    }

    let start = world.first_alive_person.min(world.people.len());
    let mut rebuilt_field_cache = Vec::new();
    for (offset, p) in world.people[start..].iter_mut().enumerate() {
        if !p.alive {
            continue;
        }
        if p.exiled_from.is_some()
            || matches!(
                p.activity,
                ActivityMode::InFieldMission { .. } | ActivityMode::WildernessExile { .. }
            )
        {
            rebuilt_field_cache.push(start + offset);
        }
        let (px, py) = p.tile;
        for &(tid, tx, ty) in &living_towns {
            if px.abs_diff(tx) <= 4 && py.abs_diff(ty) <= 4 && !p.visited_towns.contains(&tid) {
                p.visited_towns.insert(tid);
            }
        }
    }
    world.field_traveler_cache = rebuilt_field_cache;
    world.field_cache_synced_day = Some(world.clock.total_days);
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
struct VillagerScratch {
    active_scaffolds: Vec<((u16, u16), bool)>,
    to_banish: Vec<PersonId>,
    discovery_hits: Vec<(PersonId, (u16, u16))>,
}

thread_local! {
    static VILLAGER_SCRATCH: std::cell::RefCell<VillagerScratch> = const {
        std::cell::RefCell::new(VillagerScratch {
            active_scaffolds: Vec::new(),
            to_banish: Vec::new(),
            discovery_hits: Vec::new(),
        })
    };
}

pub fn step_phase_villagers(world: &mut SimWorld) {
    let phase = world.clock.phase;
    let season = world.clock.season;
    let year = world.clock.year;
    let total_days = world.clock.total_days;
    let total_phases = world.clock.total_phases;
    let day_in_season = world.clock.day_in_season;
    let width = world.width;
    let height = world.height;
    let town_count = world.towns.len();
    let do_discovery = phase == DayPhase::Day && year <= 25 && world.discovered_terrains.len() < 8;
    let need_work = matches!(phase, DayPhase::Dawn | DayPhase::Day);

    if world.town_anchors_cache.len() < town_count {
        world
            .town_anchors_cache
            .resize_with(town_count, crate::world::TownAnchorsCache::default);
    }

    VILLAGER_SCRATCH.with(|cell| {
        let mut sc = cell.borrow_mut();
        let VillagerScratch {
            active_scaffolds,
            to_banish,
            discovery_hits,
        } = &mut *sc;

        for t_idx in 0..town_count {
            if !world.towns[t_idx].alive {
                continue;
            }
            let town_id = world.towns[t_idx].id;
            let center = world.towns[t_idx].center;
            let under_siege = world.towns[t_idx].under_siege.is_some();
            let town_has_food = {
                let tw = &world.towns[t_idx];
                tw.granary_food
                    + tw.stockpiles[crate::types::GoodKind::Grain as usize]
                    + tw.stockpiles[crate::types::GoodKind::Bread as usize]
                    + tw.stockpiles[crate::types::GoodKind::Fish as usize]
                    > 0
            };
            let wall_tier = world.towns[t_idx].wall_tier;
            let b_len = world.towns[t_idx].buildings.len();
            let b_rev = world.towns[t_idx].buildings_rev;
            let res_len = world.towns[t_idx].residents.len();
            if res_len == 0 {
                continue;
            }
            let is_early_camp =
                world.towns[t_idx].stage == SettlementStage::Camp && b_len <= 3;

            // Refresh per-town building & terrain-probe cache ONLY when buildings, walls, center, or year change!
            let cache_stale = {
                let c = &world.town_anchors_cache[t_idx];
                c.synced_year != year
                    || c.buildings_len != b_len
                    || c.buildings_rev != b_rev
                    || c.center != center
                    || c.wall_tier != wall_tier
            };
            if cache_stale {
                let c = &mut world.town_anchors_cache[t_idx];
                c.synced_year = year;
                c.buildings_len = b_len;
                c.buildings_rev = b_rev;
                c.center = center;
                c.wall_tier = wall_tier;
                c.center_walkable =
                    is_walkable_tile_slice(&world.tiles, width, height, center.0, center.1);
                c.town_hall_b = None;
                c.temple_b = None;
                c.tavern_b = None;
                c.well_b = None;
                c.granary_b = None;
                c.market_b = None;
                c.library_b = None;
                c.guardhouse_b = None;
                c.dock_b = None;
                c.graveyard_b = None;
                c.dwellings.clear();
                c.farms.clear();
                c.workshops.clear();
                for &bid in &world.towns[t_idx].buildings {
                    if let Some(b) = world.buildings.get(bid.index()) {
                        match b.kind {
                            BuildingKind::TownHall => c.town_hall_b = Some((bid, b.tile)),
                            BuildingKind::Temple => c.temple_b = Some((bid, b.tile)),
                            BuildingKind::Tavern => c.tavern_b = Some((bid, b.tile)),
                            BuildingKind::Well => c.well_b = Some((bid, b.tile)),
                            BuildingKind::Granary => c.granary_b = Some((bid, b.tile)),
                            BuildingKind::Market => c.market_b = Some((bid, b.tile)),
                            BuildingKind::Library => c.library_b = Some((bid, b.tile)),
                            BuildingKind::Guardhouse => c.guardhouse_b = Some((bid, b.tile)),
                            BuildingKind::Dock => c.dock_b = Some((bid, b.tile)),
                            BuildingKind::Graveyard => c.graveyard_b = Some((bid, b.tile)),
                            BuildingKind::Dwelling => c.dwellings.push((bid, b.tile)),
                            BuildingKind::FarmPlot | BuildingKind::Pasture => {
                                c.farms.push((bid, b.tile))
                            }
                            BuildingKind::Smithy
                            | BuildingKind::Weaver
                            | BuildingKind::Kiln
                            | BuildingKind::Windmill
                            | BuildingKind::Apothecary => c.workshops.push((bid, b.tile)),
                            _ => {}
                        }
                    }
                }
                c.forest_len = 0;
                c.ore_len = 0;
                c.fish_len = 0;
                const PROBES: [(i32, i32); 16] = [
                    (3, 0), (-3, 0), (0, 3), (0, -3),
                    (5, 0), (-5, 0), (0, 5), (0, -5),
                    (4, 4), (-4, 4), (4, -4), (-4, -4),
                    (7, 2), (-7, -2), (2, 7), (-2, -7),
                ];
                for (dx, dy) in PROBES {
                    let nx = center.0 as i32 + dx;
                    let ny = center.1 as i32 + dy;
                    if nx >= 0 && ny >= 0 && (nx as u16) < width && (ny as u16) < height {
                        let ux = nx as u16;
                        let uy = ny as u16;
                        if !is_walkable_tile_slice(&world.tiles, width, height, ux, uy) {
                            continue;
                        }
                        let t = world.tiles[(uy as usize) * (width as usize) + (ux as usize)].terrain;
                        if matches!(
                            t,
                            TerrainKind::Forest | TerrainKind::DenseDeepwoods | TerrainKind::Taiga
                        ) {
                            c.forest_edges[c.forest_len] = (ux, uy);
                            c.forest_len += 1;
                        } else if matches!(t, TerrainKind::Hills | TerrainKind::MountainPass) {
                            c.ore_edges[c.ore_len] = (ux, uy);
                            c.ore_len += 1;
                        } else if matches!(t, TerrainKind::BeachSand) {
                            c.fish_edges[c.fish_len] = (ux, uy);
                            c.fish_len += 1;
                        }
                    }
                }
            }

            // O(active in town): iterate ONLY this town's active scaffolds!
            active_scaffolds.clear();
            if !under_siege
                && phase != DayPhase::Night
                && !world.towns[t_idx].scaffolds.is_empty()
            {
                for &sid in &world.towns[t_idx].scaffolds {
                    if let Some(s) = world.scaffolds.get(sid.index()) {
                        if s.progress < 100 {
                            active_scaffolds.push((s.tile, s.stone_needed > s.stone_delivered));
                        }
                    }
                }
            }

            to_banish.clear();
            discovery_hits.clear();

            // Disjoint field borrows: ZERO double lookups in world.people and ZERO heap allocs!
            let residents = &world.towns[t_idx].residents;
            let town_buildings = &world.towns[t_idx].buildings;
            let people = &mut world.people;
            let tiles = &world.tiles;
            let road_wear = &mut world.road_wear;
            let buildings = &world.buildings;
            let properties = &world.properties;
            let rng = &mut world.rng;
            let cache = &world.town_anchors_cache[t_idx];
            let graveyard_b = cache.graveyard_b;

            let town_hall_b = cache.town_hall_b;
            let temple_b = cache.temple_b;
            let tavern_b = cache.tavern_b;
            let well_b = cache.well_b;
            let granary_b = cache.granary_b;
            let market_b = cache.market_b;
            let library_b = cache.library_b;
            let guardhouse_b = cache.guardhouse_b;
            let dock_b = cache.dock_b;
            let dwellings = &cache.dwellings;
            let farms = &cache.farms;
            let workshops = &cache.workshops;
            let forest_edges = &cache.forest_edges;
            let forest_len = cache.forest_len;
            let ore_edges = &cache.ore_edges;
            let ore_len = cache.ore_len;
            let fish_edges = &cache.fish_edges;
            let fish_len = cache.fish_len;
            let center_walkable = cache.center_walkable;

            // Ensure towns with pop >= 12 or a Guardhouse maintain 1..=3 active Watchmen!
            if phase == DayPhase::Day
                && day_in_season == 1
                && (res_len >= 12 || guardhouse_b.is_some())
            {
                let target_watch = if guardhouse_b.is_some() || res_len >= 32 { 3 } else { 1 };
                let mut cur_watch = 0usize;
                for &pid in residents {
                    if people.get(pid.index()).is_some_and(|p| {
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
                    for &pid in residents {
                        if need_w == 0 {
                            break;
                        }
                        if let Some(p) = people.get_mut(pid.index()) {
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

            let rw_len = road_wear.len();
            let w_usize = width as usize;

            for &pid in residents {
                let Some(p) = people.get_mut(pid.index()) else {
                    continue;
                };
                if !p.alive || !matches!(p.activity, ActivityMode::InTown { .. }) {
                    continue;
                }
                let role = p.role;
                if p.exiled_from == Some(town_id)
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

                let daily_order = p.daily_order;
                let occ_locked = p.occupation_locked;
                let energy = p.energy;
                let hunger = p.hunger;
                let thirst = p.thirst;
                let company = p.company;
                let home_prop = p.home_property;
                let raw_tile = p.tile;

                let cur_tile = if is_walkable_tile_slice(tiles, width, height, raw_tile.0, raw_tile.1)
                {
                    raw_tile
                } else {
                    nearest_dry_villager_tile_slice(tiles, width, height, raw_tile, center)
                };

                let resolve_home_tile = || -> (u16, u16) {
                    home_prop
                        .and_then(|pr_id| properties.get(pr_id.index()))
                        .and_then(|pr| buildings.get(pr.building_id.index()))
                        .map(|b| b.tile)
                        .or_else(|| {
                            if dwellings.is_empty() {
                                let (ox, oy) = ring_offset(pid.0 as usize);
                                let sx = (center.0 as i32 + ox)
                                    .clamp(0, width as i32 - 1)
                                    as u16;
                                let sy = (center.1 as i32 + oy)
                                    .clamp(0, height as i32 - 1)
                                    as u16;
                                if is_walkable_tile_slice(tiles, width, height, sx, sy) {
                                    Some((sx, sy))
                                } else {
                                    pick_walkable_ring_tile_slice(
                                        tiles,
                                        width,
                                        height,
                                        center,
                                        2,
                                        pid.0 as usize,
                                    )
                                }
                            } else {
                                Some(dwellings[(pid.0 as usize) % dwellings.len()].1)
                            }
                        })
                        .unwrap_or(center)
                };

                let resolve_social_tile = || -> (u16, u16) {
                    match (pid.0 % 3, tavern_b, well_b) {
                        (0, Some((_, t)), _) => t,
                        (1, _, Some((_, w))) => w,
                        (_, Some((_, t)), None) => t,
                        _ => {
                            let (ox, oy) = ring_offset(pid.0 as usize + 4);
                            let sx = (center.0 as i32 + ox).clamp(0, width as i32 - 1) as u16;
                            let sy = (center.1 as i32 + oy).clamp(0, height as i32 - 1) as u16;
                            if is_walkable_tile_slice(tiles, width, height, sx, sy) {
                                (sx, sy)
                            } else {
                                center
                            }
                        }
                    }
                };

                let (farm_b, smithy_b, workplace_destroyed) = if need_work {
                    // Check exact `Person.workplace` binding first (fixes flat `workshops` modulo bug!)
                    let mut wp_broken = false;
                    let mut bound_wp = p.workplace.and_then(|bid| {
                        let b = buildings.get(bid.index())?;
                        if b.town_id == town_id && b.condition > 0 {
                            Some((b.id, b.tile, b.kind))
                        } else {
                            wp_broken = true;
                            None
                        }
                    });
                    if wp_broken {
                        p.workplace = None;
                        p.stress = p.stress.saturating_add(4).min(100);
                    }
                    // Auto-bind to an exact matching building kind in this town if unbound
                    if bound_wp.is_none() && !wp_broken {
                        let want_kind = |k: BuildingKind| -> bool {
                            match role {
                                SocialRole::Ruler { .. } => k == BuildingKind::TownHall,
                                SocialRole::Clergy { .. } => k == BuildingKind::Temple,
                                SocialRole::ImpoverishedGentry { .. } => {
                                    matches!(k, BuildingKind::Guardhouse | BuildingKind::TownHall)
                                }
                                SocialRole::Burgher { craft, .. } => match craft {
                                    CraftKind::Blacksmith => k == BuildingKind::Smithy,
                                    CraftKind::Miller => k == BuildingKind::Windmill,
                                    CraftKind::Weaver => k == BuildingKind::Weaver,
                                    CraftKind::PotterKiln => k == BuildingKind::Kiln,
                                    CraftKind::Tavernkeep => k == BuildingKind::Tavern,
                                    CraftKind::Merchant => {
                                        matches!(k, BuildingKind::Market | BuildingKind::Dock)
                                    }
                                    CraftKind::Scholar => k == BuildingKind::Library,
                                    CraftKind::Apothecary => k == BuildingKind::Apothecary,
                                    CraftKind::Shipwright => k == BuildingKind::Dock,
                                    CraftKind::MasonBuilder => {
                                        matches!(k, BuildingKind::Kiln | BuildingKind::TownHall)
                                    }
                                },
                                SocialRole::Commoner { work } => match work {
                                    CommonerWork::FreeholderFarmer | CommonerWork::TenantFarmer => {
                                        matches!(k, BuildingKind::FarmPlot | BuildingKind::Pasture)
                                    }
                                    CommonerWork::Shepherd => {
                                        matches!(k, BuildingKind::Pasture | BuildingKind::FarmPlot)
                                    }
                                    CommonerWork::Fisher | CommonerWork::Sailor => {
                                        k == BuildingKind::Dock
                                    }
                                    CommonerWork::Watchman => k == BuildingKind::Guardhouse,
                                    _ => false,
                                },
                                _ => false,
                            }
                        };
                        let owned_match = p.owned_properties.iter().find_map(|&prid| {
                            let pr = properties.get(prid.index())?;
                            let b = buildings.get(pr.building_id.index())?;
                            if b.town_id == town_id && b.condition > 0 && want_kind(b.kind) {
                                Some((b.id, b.tile, b.kind))
                            } else {
                                None
                            }
                        });
                        let town_match = owned_match.or_else(|| {
                            let mut matches_found = 0usize;
                            let mut chosen = None;
                            for &bid in town_buildings {
                                if let Some(b) = buildings.get(bid.index()) {
                                    if b.condition > 0 && want_kind(b.kind) {
                                        if matches_found == 0
                                            || (pid.0 as usize).is_multiple_of(matches_found + 1)
                                        {
                                            chosen = Some((b.id, b.tile, b.kind));
                                        }
                                        matches_found += 1;
                                    }
                                }
                            }
                            chosen
                        });
                        if let Some((bid, tile, k)) = town_match {
                            p.workplace = Some(bid);
                            bound_wp = Some((bid, tile, k));
                        }
                    }
                    let fb = bound_wp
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
                    let sb = bound_wp
                        .and_then(|(bid, tile, k)| {
                            if !matches!(
                                k,
                                BuildingKind::FarmPlot
                                    | BuildingKind::Pasture
                                    | BuildingKind::Dwelling
                            ) {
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
                    (fb, sb, wp_broken)
                } else {
                    (None, None, false)
                };

                let day_salt = total_days as usize + pid.0 as usize;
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
                            let patrol_tile = pick_walkable_ring_tile_slice(
                                tiles, width, height, center, 4, day_salt,
                            )
                            .unwrap_or_else(&resolve_home_tile);
                            (TownTask::Patrolling, patrol_tile)
                        } else {
                            if matches!(
                                role,
                                SocialRole::Ruler { .. } | SocialRole::LandedNoble { .. }
                            ) {
                                carry = CarryKind::Torch;
                            }
                            (TownTask::Sleeping, resolve_home_tile())
                        }
                    }
                    DayPhase::Dawn => {
                        if occ_locked {
                            match daily_order {
                                DailyOrder::RestRecover => {
                                    (TownTask::Sleeping, resolve_home_tile())
                                }
                                DailyOrder::TendHearth => (TownTask::Idle, resolve_home_tile()),
                                DailyOrder::SocializeTavern => {
                                    (TownTask::Socializing, resolve_social_tile())
                                }
                                DailyOrder::MarketTrade => {
                                    carry = CarryKind::Scroll;
                                    (
                                        TownTask::Trading,
                                        market_b
                                            .or(dock_b)
                                            .map(|x| x.1)
                                            .unwrap_or_else(&resolve_social_tile),
                                    )
                                }
                                DailyOrder::TrainCraft => (
                                    TownTask::TrainingAtArms,
                                    guardhouse_b
                                        .or(smithy_b)
                                        .or(town_hall_b)
                                        .map(|x| x.1)
                                        .unwrap_or(center),
                                ),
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
                        } else {
                            match role {
                                SocialRole::Ruler { .. } => {
                                    if day_salt.is_multiple_of(2) {
                                        (
                                            TownTask::Governing,
                                            town_hall_b.map(|x| x.1).unwrap_or(center),
                                        )
                                    } else {
                                        (
                                            TownTask::Inspecting,
                                            market_b
                                                .or(town_hall_b)
                                                .map(|x| x.1)
                                                .unwrap_or(center),
                                        )
                                    }
                                }
                                SocialRole::LandedNoble { .. } => {
                                    if let Some((bid, bt)) = farm_b.or(town_hall_b) {
                                        (TownTask::InspectingEstate(bid), bt)
                                    } else {
                                        (
                                            TownTask::TrainingAtArms,
                                            guardhouse_b
                                                .or(town_hall_b)
                                                .map(|x| x.1)
                                                .unwrap_or(center),
                                        )
                                    }
                                }
                                SocialRole::Clergy { .. } => {
                                    carry = CarryKind::Scroll;
                                    (
                                        TownTask::Preaching,
                                        temple_b
                                            .or(library_b)
                                            .map(|x| x.1)
                                            .unwrap_or(center),
                                    )
                                }
                                SocialRole::Child => (
                                    TownTask::Playing,
                                    pick_walkable_ring_tile_slice(
                                        tiles,
                                        width,
                                        height,
                                        center,
                                        2 + (day_salt % 4) as i32,
                                        day_salt,
                                    )
                                    .unwrap_or_else(&resolve_home_tile),
                                ),
                                SocialRole::Burgher { craft, .. } => {
                                    if !under_siege
                                        && !active_scaffolds.is_empty()
                                        && craft == CraftKind::MasonBuilder
                                    {
                                        let (sc_tile, needs_stone) = active_scaffolds
                                            [(pid.0 as usize) % active_scaffolds.len()];
                                        carry = if needs_stone {
                                            CarryKind::Stone
                                        } else {
                                            CarryKind::Timber
                                        };
                                        (TownTask::Hauling, sc_tile)
                                    } else {
                                        pick_role_work_task(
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
                                        )
                                    }
                                }
                                SocialRole::Commoner { work } => {
                                    if !under_siege
                                        && !active_scaffolds.is_empty()
                                        && pid.0 % 3 == 0
                                    {
                                        let (sc_tile, needs_stone) = active_scaffolds
                                            [(pid.0 as usize) % active_scaffolds.len()];
                                        carry = if needs_stone {
                                            CarryKind::Stone
                                        } else {
                                            CarryKind::Timber
                                        };
                                        (TownTask::Hauling, sc_tile)
                                    } else if work == CommonerWork::Woodcutter && forest_len > 0 {
                                        carry = CarryKind::Timber;
                                        (
                                            TownTask::ChoppingWood,
                                            forest_edges[day_salt % forest_len],
                                        )
                                    } else if work == CommonerWork::Watchman {
                                        (
                                            TownTask::Patrolling,
                                            guardhouse_b.map(|x| x.1).unwrap_or(center),
                                        )
                                    } else if let Some((fbid, ft)) = farm_b {
                                        (
                                            TownTask::Working(fbid),
                                            if under_siege { center } else { ft },
                                        )
                                    } else if let Some((_, wt)) = well_b {
                                        (
                                            TownTask::Foraging,
                                            pick_walkable_ring_tile_slice(
                                                tiles,
                                                width,
                                                height,
                                                center,
                                                3 + (day_salt % 4) as i32,
                                                day_salt,
                                            )
                                            .unwrap_or(wt),
                                        )
                                    } else {
                                        (
                                            TownTask::Foraging,
                                            pick_walkable_ring_tile_slice(
                                                tiles,
                                                width,
                                                height,
                                                center,
                                                3 + (day_salt % 5) as i32,
                                                day_salt,
                                            )
                                            .unwrap_or_else(&resolve_home_tile),
                                        )
                                    }
                                }
                                SocialRole::ImpoverishedGentry { .. }
                                | SocialRole::Outcast { .. } => {
                                    (TownTask::Socializing, resolve_social_tile())
                                }
                            }
                        }
                    }
                    DayPhase::Day => {
                        if occ_locked {
                            match daily_order {
                                DailyOrder::RestRecover => {
                                    (TownTask::Sleeping, resolve_home_tile())
                                }
                                DailyOrder::TrainCraft => (
                                    TownTask::TrainingAtArms,
                                    guardhouse_b
                                        .or(town_hall_b)
                                        .map(|x| x.1)
                                        .unwrap_or(center),
                                ),
                                DailyOrder::MarketTrade => {
                                    carry = CarryKind::Scroll;
                                    if let Some((_, tile)) = market_b.or(dock_b) {
                                        (TownTask::Trading, tile)
                                    } else {
                                        (TownTask::Trading, resolve_social_tile())
                                    }
                                }
                                DailyOrder::SocializeTavern => {
                                    (TownTask::Socializing, resolve_social_tile())
                                }
                                DailyOrder::TendHearth => (TownTask::Idle, resolve_home_tile()),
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
                                if day_salt.is_multiple_of(3) {
                                    (TownTask::Studying, lib_t)
                                } else {
                                    (
                                        TownTask::Playing,
                                        pick_walkable_ring_tile_slice(
                                            tiles,
                                            width,
                                            height,
                                            center,
                                            2 + (day_salt % 5) as i32,
                                            day_salt,
                                        )
                                        .unwrap_or_else(&resolve_home_tile),
                                    )
                                }
                            } else {
                                (
                                    TownTask::Playing,
                                    pick_walkable_ring_tile_slice(
                                        tiles,
                                        width,
                                        height,
                                        center,
                                        2 + (day_salt % 5) as i32,
                                        day_salt,
                                    )
                                    .unwrap_or_else(&resolve_home_tile),
                                )
                            }
                        } else if is_early_camp
                            && !under_siege
                            && !role.is_exempt_from_menial_labor()
                        {
                            let rad = 4 + (day_salt % 8) as i32;
                            let target = pick_walkable_ring_tile_slice(
                                tiles, width, height, center, rad, day_salt,
                            )
                            .unwrap_or_else(&resolve_home_tile);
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
                                    let (sc_tile, needs_stone) = active_scaffolds
                                        [(pid.0 as usize) % active_scaffolds.len()];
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
                                SocialRole::Commoner {
                                    work: CommonerWork::Woodcutter,
                                } if !under_siege => {
                                    dt = if forest_len > 0 {
                                        forest_edges[day_salt % forest_len]
                                    } else {
                                        pick_walkable_ring_tile_slice(
                                            tiles,
                                            width,
                                            height,
                                            center,
                                            5 + (day_salt % 9) as i32,
                                            day_salt,
                                        )
                                        .unwrap_or(dt)
                                    };
                                    carry = CarryKind::Timber;
                                    tsk = TownTask::ChoppingWood;
                                }
                                SocialRole::Commoner {
                                    work: CommonerWork::Miner,
                                } if !under_siege => {
                                    dt = if ore_len > 0 {
                                        ore_edges[day_salt % ore_len]
                                    } else {
                                        pick_walkable_ring_tile_slice(
                                            tiles,
                                            width,
                                            height,
                                            center,
                                            5 + (day_salt % 5) as i32,
                                            day_salt,
                                        )
                                        .unwrap_or(dt)
                                    };
                                    carry = CarryKind::Stone;
                                    tsk = TownTask::Hauling;
                                }
                                SocialRole::Commoner {
                                    work: CommonerWork::Fisher | CommonerWork::Sailor,
                                } if !under_siege => {
                                    if let Some((_, d_t)) = dock_b {
                                        dt = d_t;
                                    } else if fish_len > 0 {
                                        dt = fish_edges[day_salt % fish_len];
                                    }
                                    tsk = TownTask::Fishing;
                                }
                                SocialRole::Commoner {
                                    work: CommonerWork::Watchman,
                                } => {
                                    dt = if !under_siege {
                                        pick_walkable_ring_tile_slice(
                                            tiles,
                                            width,
                                            height,
                                            center,
                                            4 + (day_salt % 3) as i32,
                                            day_salt,
                                        )
                                        .unwrap_or(dt)
                                    } else {
                                        guardhouse_b.map(|x| x.1).unwrap_or(center)
                                    };
                                    tsk = TownTask::Patrolling;
                                }
                                SocialRole::Commoner {
                                    work:
                                        CommonerWork::FreeholderFarmer | CommonerWork::TenantFarmer,
                                } => {
                                    if matches!(season, Season::Summer | Season::Autumn) {
                                        carry = CarryKind::Grain;
                                    }
                                }
                                SocialRole::Burgher {
                                    craft: CraftKind::Merchant,
                                    ..
                                } => {
                                    carry = CarryKind::Scroll;
                                    tsk = TownTask::Trading;
                                }
                                SocialRole::Burgher {
                                    craft: CraftKind::Scholar,
                                    ..
                                }
                                | SocialRole::Clergy { .. } => {
                                    carry = CarryKind::Scroll;
                                }
                                SocialRole::Ruler { .. } | SocialRole::LandedNoble { .. }
                                    if !under_siege && day_salt.is_multiple_of(2) => {
                                        if let Some((_, ft)) = farm_b.or(town_hall_b) {
                                            dt = ft;
                                            tsk = TownTask::Inspecting;
                                        } else {
                                            dt = pick_walkable_ring_tile_slice(
                                                tiles, width, height, center, 5, day_salt,
                                            )
                                            .unwrap_or(dt);
                                            tsk = TownTask::Exploring;
                                        }
                                    }
                                _ => {}
                            }
                            (tsk, dt)
                        }
                    }
                    DayPhase::Dusk => {
                        if matches!(
                            role,
                            SocialRole::Ruler { .. } | SocialRole::LandedNoble { .. }
                        ) {
                            carry = CarryKind::Torch;
                            (
                                TownTask::Feasting,
                                town_hall_b
                                    .map(|x| x.1)
                                    .unwrap_or_else(&resolve_home_tile),
                            )
                        } else if matches!(role, SocialRole::Clergy { .. }) {
                            carry = CarryKind::Scroll;
                            (
                                TownTask::Studying,
                                temple_b
                                    .or(library_b)
                                    .map(|x| x.1)
                                    .unwrap_or_else(&resolve_home_tile),
                            )
                        } else if matches!(role, SocialRole::Child) {
                            (
                                TownTask::Playing,
                                pick_walkable_ring_tile_slice(
                                    tiles, width, height, center, 2, day_salt,
                                )
                                .unwrap_or_else(&resolve_home_tile),
                            )
                        } else {
                            (TownTask::Socializing, resolve_social_tile())
                        }
                    }
                };

                // Living 4-Phase Integer Utility AI + Visible Interruption Rules!
                // Evaluates local affordances (Work, Eat/Buy Food, Rest, Tavern/Socialize,
                // Temple/Pray, Graveyard/Mourn, Train/Study, Market/Browse) weighted by MindAxes,
                // traits, life stage, and decaying memory modifiers — while strictly respecting
                // `occ_locked` DailyOrder and siege/famine/grief/destroyed-workplace interruptions.
                let is_grieving = p
                    .cooldowns
                    .get("mod_grieving")
                    .is_some_and(|&exp| exp > total_days);
                let is_elder = p.age >= 53;
                let is_young_adult = (16..=28).contains(&p.age);
                let mind = p.mind;
                let health = p.health;
                let stress = p.stress;
                let wealth = p.wealth;

                let (new_task, mut dest_tile) = if occ_locked {
                    (new_task, dest_tile)
                } else if workplace_destroyed && need_work {
                    // Interruption 1: Destroyed workplace -> visibly react (haul at scaffold or forage/idle)
                    if !under_siege && !active_scaffolds.is_empty() {
                        let (sc_tile, needs_stone) =
                            active_scaffolds[(pid.0 as usize) % active_scaffolds.len()];
                        carry = if needs_stone {
                            CarryKind::Stone
                        } else {
                            CarryKind::Timber
                        };
                        (TownTask::Hauling, sc_tile)
                    } else {
                        (TownTask::Idle, center)
                    }
                } else if under_siege {
                    // Interruption 2: Siege horn -> Watchmen/Knights/Nobles defend; civilians shelter inside perimeter
                    if matches!(
                        role,
                        SocialRole::Commoner {
                            work: CommonerWork::Watchman
                        } | SocialRole::ImpoverishedGentry { .. }
                    ) || p.is_knight
                    {
                        carry = CarryKind::Torch;
                        (
                            TownTask::Patrolling,
                            guardhouse_b.map(|x| x.1).unwrap_or(center),
                        )
                    } else if phase == DayPhase::Night {
                        (TownTask::Sleeping, resolve_home_tile())
                    } else {
                        (new_task, dest_tile)
                    }
                } else if !town_has_food && hunger < 65 && phase != DayPhase::Night {
                    // Interruption 3: Dry granary -> hungry villagers break routine to forage or gather at granary
                    if !role.is_exempt_from_menial_labor() {
                        (
                            TownTask::Foraging,
                            pick_walkable_ring_tile_slice(
                                tiles,
                                width,
                                height,
                                center,
                                4 + (day_salt % 4) as i32,
                                day_salt,
                            )
                            .unwrap_or(center),
                        )
                    } else {
                        (
                            TownTask::Inspecting,
                            granary_b.or(town_hall_b).map(|x| x.1).unwrap_or(center),
                        )
                    }
                } else if is_grieving && matches!(phase, DayPhase::Dawn | DayPhase::Dusk) {
                    // Interruption 4: Spouse/kin death -> mourn at Graveyard (or Temple/Home)
                    let mourn_tile = graveyard_b
                        .or(temple_b)
                        .map(|x| x.1)
                        .unwrap_or_else(&resolve_home_tile);
                    (TownTask::Idle, mourn_tile)
                } else {
                    // Integer Utility AI scoring across 8 local affordances
                    let mut best_score: i32 = match phase {
                        DayPhase::Dawn | DayPhase::Day => {
                            68 + (mind.ambitious_vs_content as i32) / 5
                                - if is_elder { 14 } else { 0 }
                        }
                        DayPhase::Dusk => 22,
                        DayPhase::Night => {
                            if matches!(
                                role,
                                SocialRole::Commoner {
                                    work: CommonerWork::Watchman
                                }
                            ) {
                                90
                            } else {
                                10
                            }
                        }
                    };
                    let mut chosen = (new_task, dest_tile);

                    // 1. Eat / Drink / Buy Food
                    if thirst < 52 || hunger < 52 {
                        let food_score =
                            (100 - hunger.min(thirst) as i32) * 2 + if phase == DayPhase::Night { -35 } else { 15 };
                        if food_score > best_score {
                            best_score = food_score;
                            chosen = if role.is_exempt_from_menial_labor() {
                                (
                                    TownTask::Feasting,
                                    town_hall_b
                                        .or(tavern_b)
                                        .map(|x| x.1)
                                        .unwrap_or_else(&resolve_home_tile),
                                )
                            } else if thirst < hunger {
                                (TownTask::Idle, well_b.map(|x| x.1).unwrap_or(center))
                            } else if let Some((_, gt)) = granary_b.or(market_b).or(tavern_b) {
                                (TownTask::Trading, gt)
                            } else {
                                (TownTask::Foraging, center)
                            };
                        }
                    }

                    // 2. Rest at Home (healthy villagers ALWAYS wake up at Dawn/Day!)
                    let rest_score = match phase {
                        DayPhase::Night => 95,
                        DayPhase::Dusk => {
                            if energy < 25 || health < 35 {
                                80
                            } else if is_elder {
                                42
                            } else {
                                10
                            }
                        }
                        DayPhase::Dawn | DayPhase::Day => {
                            if energy < 20 || health < 30 {
                                82
                            } else {
                                0
                            }
                        }
                    };
                    if rest_score > best_score
                        && !(phase == DayPhase::Night
                            && matches!(
                                role,
                                SocialRole::Commoner {
                                    work: CommonerWork::Watchman
                                }
                            ))
                    {
                        best_score = rest_score;
                        chosen = (TownTask::Sleeping, resolve_home_tile());
                    }

                    // 3. Tavern / Socialize
                    if phase != DayPhase::Night {
                        let soc_score = if phase == DayPhase::Dusk { 54 } else { 18 }
                            + ((60 - company as i32).max(0))
                            + (mind.gregarious_vs_shy as i32) / 3
                            + (stress as i32) / 4;
                        if soc_score > best_score {
                            best_score = soc_score;
                            chosen = (
                                TownTask::Socializing,
                                tavern_b
                                    .or(well_b)
                                    .map(|x| x.1)
                                    .unwrap_or_else(&resolve_social_tile),
                            );
                        }
                    }

                    // 4. Temple / Pray
                    if let Some((_, t_tile)) = temple_b {
                        if phase != DayPhase::Night {
                            let pray_score = if matches!(phase, DayPhase::Dawn | DayPhase::Dusk) {
                                30
                            } else {
                                12
                            } + (mind.zealous_vs_cynical as i32) / 2
                                + (stress as i32) / 3
                                + if is_elder { 16 } else { 0 }
                                + if is_grieving { 28 } else { 0 };
                            if pray_score > best_score {
                                best_score = pray_score;
                                chosen = (TownTask::Preaching, t_tile);
                            }
                        }
                    }

                    // 5. Graveyard / Mourn
                    if let Some((_, g_tile)) = graveyard_b {
                        if is_grieving && phase != DayPhase::Night {
                            let mourn_score = 78 + (stress as i32) / 4;
                            if mourn_score > best_score {
                                best_score = mourn_score;
                                chosen = (TownTask::Idle, g_tile);
                            }
                        }
                    }

                    // 6. Train / Study (young adults, knights, gentry, scholars)
                    if phase != DayPhase::Night {
                        let train_score = if matches!(
                            role,
                            SocialRole::ImpoverishedGentry { .. }
                        ) || p.is_knight
                        {
                            64 + (mind.brave_vs_cautious as i32) / 3
                        } else if is_young_adult {
                            36 + (mind.ambitious_vs_content as i32) / 3
                        } else {
                            14
                        };
                        if train_score > best_score {
                            if let Some((_, gh)) = guardhouse_b {
                                if p.skills.combat >= p.skills.scholarship || p.is_knight {
                                    best_score = train_score;
                                    chosen = (TownTask::TrainingAtArms, gh);
                                }
                            }
                            if let Some((_, lib)) = library_b {
                                if p.skills.scholarship > p.skills.combat && train_score > best_score
                                {
                                    best_score = train_score;
                                    chosen = (TownTask::Studying, lib);
                                }
                            }
                        }
                    }

                    // 7. Market / Browse
                    if let Some((_, m_tile)) = market_b.or(dock_b) {
                        if matches!(phase, DayPhase::Dawn | DayPhase::Dusk) && wealth >= 20 {
                            let browse_score =
                                38 - (mind.generous_vs_greedy as i32) / 3 + (wealth.min(80) as i32) / 4;
                            if browse_score > best_score {
                                chosen = (TownTask::Trading, m_tile);
                            }
                        }
                    }

                    chosen
                };

                if under_siege
                    && (dest_tile.0.abs_diff(center.0) > 3 || dest_tile.1.abs_diff(center.1) > 3)
                {
                    dest_tile = center;
                }
                let safe_tile = if dest_tile == cur_tile
                    || is_walkable_tile_slice(tiles, width, height, dest_tile.0, dest_tile.1)
                {
                    dest_tile
                } else if center_walkable {
                    center
                } else {
                    cur_tile
                };

                let new_tile = if cur_tile == safe_tile {
                    safe_tile
                } else {
                    let mut pos = cur_tile;
                    let step_budget = if phase == DayPhase::Day { 3 } else { 2 };
                    for _ in 0..step_budget {
                        if pos == safe_tile {
                            break;
                        }
                        let dx = (safe_tile.0 as i32 - pos.0 as i32).signum();
                        let dy = (safe_tile.1 as i32 - pos.1 as i32).signum();
                        let cand_x = ((pos.0 as i32 + dx) as u16, pos.1);
                        let cand_y = (pos.0, (pos.1 as i32 + dy) as u16);
                        if dx != 0
                            && is_walkable_tile_slice(tiles, width, height, cand_x.0, cand_x.1)
                        {
                            pos = cand_x;
                        } else if dy != 0
                            && is_walkable_tile_slice(tiles, width, height, cand_y.0, cand_y.1)
                        {
                            pos = cand_y;
                        } else {
                            break;
                        }
                    }
                    pos
                };

                let train_bonus = occ_locked && daily_order == DailyOrder::TrainCraft;
                let skill_tick = phase == DayPhase::Day
                    && rng.chance_bp(if train_bonus { 1800 } else { 140 });

                if new_tile != cur_tile && (total_phases as usize + pid.0 as usize).is_multiple_of(3) {
                    let tidx = (new_tile.1 as usize) * w_usize + (new_tile.0 as usize);
                    if tidx < rw_len && road_wear[tidx] < 200 {
                        let is_farm = tiles[tidx]
                            .building
                            .and_then(|bid| buildings.get(bid.index()))
                            .is_some_and(|b| {
                                matches!(b.kind, BuildingKind::FarmPlot | BuildingKind::Pasture)
                            });
                        if !is_farm {
                            road_wear[tidx] = road_wear[tidx].saturating_add(1);
                        }
                    }
                }

                let far_from_home = cur_tile.0.abs_diff(center.0).max(cur_tile.1.abs_diff(center.1)) > 14;
                let final_task = if far_from_home {
                    TownTask::Idle
                } else {
                    new_task
                };
                p.prev_tile = cur_tile;
                p.activity = ActivityMode::InTown { task: final_task };
                p.tile = new_tile;
                p.walk_target = if new_tile == safe_tile {
                    None
                } else {
                    Some(safe_tile)
                };
                if !p.walk_path.is_empty() {
                    p.walk_path.clear();
                }
                p.carrying = carry;
                match phase {
                    DayPhase::Night => {
                        if final_task == TownTask::Patrolling {
                            p.energy = energy.saturating_sub(6).max(20);
                        } else {
                            p.energy = energy.saturating_add(34).min(100);
                        }
                        p.hunger = if town_has_food {
                            hunger.saturating_sub(4).max(20.min(hunger))
                        } else {
                            hunger.saturating_sub(4)
                        };
                        p.thirst = thirst.saturating_sub(4).max(20.min(thirst));
                        p.company = company.saturating_sub(2).max(25);
                    }
                    DayPhase::Dawn => {
                        p.energy = if final_task == TownTask::Sleeping {
                            energy.saturating_add(24).min(100)
                        } else {
                            energy.saturating_sub(6).max(20)
                        };
                        p.company = company.saturating_sub(4).max(25);
                        if !under_siege {
                            if town_has_food {
                                p.hunger = hunger.saturating_add(4).min(100);
                            } else {
                                p.hunger = hunger.saturating_sub(2);
                            }
                            p.thirst = thirst.saturating_add(5).min(100);
                        }
                    }
                    DayPhase::Day => {
                        p.energy = if final_task == TownTask::Sleeping {
                            energy.saturating_add(24).min(100)
                        } else {
                            energy.saturating_sub(12).max(20)
                        };
                        p.company = company.saturating_sub(6).max(25);
                        if !under_siege {
                            if town_has_food {
                                p.hunger = hunger.saturating_add(6).min(100);
                            } else {
                                p.hunger = hunger.saturating_sub(2);
                            }
                            p.thirst = thirst.saturating_add(6).min(100);
                        }
                    }
                    DayPhase::Dusk => {
                        p.energy = if final_task == TownTask::Sleeping {
                            energy.saturating_add(20).min(100)
                        } else {
                            energy.saturating_sub(4).max(25)
                        };
                        p.company = if final_task == TownTask::Socializing {
                            company.saturating_add(14).min(100)
                        } else {
                            company.saturating_add(6).min(100)
                        };
                        if !under_siege {
                            if town_has_food {
                                p.hunger = hunger.saturating_add(4).min(100);
                            } else {
                                p.hunger = hunger.saturating_sub(2);
                            }
                            p.thirst = thirst.saturating_add(4).min(100);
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
                                p.skills.scholarship =
                                    p.skills.scholarship.saturating_add(1).min(100);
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
                                p.skills.exploration =
                                    p.skills.exploration.saturating_add(1).min(100);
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
                    if train_bonus {
                        if let Some(ref lp) = p.life_path {
                            match lp.kind {
                                crate::types::LifePathKind::CraftAndMerchant => {
                                    p.skills.crafting =
                                        p.skills.crafting.saturating_add(2).min(100);
                                    p.skills.trading = p.skills.trading.saturating_add(2).min(100);
                                }
                                crate::types::LifePathKind::SwordAndAdventurer => {
                                    p.skills.combat = p.skills.combat.saturating_add(2).min(100);
                                    p.skills.leadership =
                                        p.skills.leadership.saturating_add(1).min(100);
                                }
                                crate::types::LifePathKind::Shadow => {
                                    p.skills.intrigue =
                                        p.skills.intrigue.saturating_add(2).min(100);
                                }
                                crate::types::LifePathKind::Faith => {
                                    p.skills.scholarship =
                                        p.skills.scholarship.saturating_add(2).min(100);
                                }
                            }
                        } else {
                            p.skills.crafting = p.skills.crafting.saturating_add(1).min(100);
                            p.skills.combat = p.skills.combat.saturating_add(1).min(100);
                        }
                    }
                }

                if do_discovery {
                    discovery_hits.push((pid, new_tile));
                }
            }

            #[allow(clippy::needless_range_loop)]
            for i in 0..discovery_hits.len() {
                let (d_pid, d_tile) = discovery_hits[i];
                record_terrain_discovery(world, d_pid, d_tile);
            }
            #[allow(clippy::needless_range_loop)]
            for i in 0..to_banish.len() {
                let b_pid = to_banish[i];
                crate::travel::banish_person(world, b_pid, town_id);
            }

            // Amortized Co-located Dusk Socializing & Situated Gossip (`t_idx % 8 == total_days % 8`)
            if phase == DayPhase::Dusk && (t_idx % 8) == ((total_days as usize) % 8) {
                step_dusk_socializing_and_gossip(world, town_id);
            }
        }
    });
}

/// Amortized Dusk co-located socializing & situated gossip (`town_idx % 8` bucket):
/// - Compatible coworkers/neighbors -> `Friend` / `BestFriend` / `Lover` + hearth warmth
/// - Rivals / cruel temperaments -> insults, tavern brawls, `Rival` grudges & `"mod_bitter"`
/// - Situated gossip spreads real known secrets (`world.secrets`) between co-located friends!
fn step_dusk_socializing_and_gossip(world: &mut SimWorld, town_id: TownId) {
    let Some(residents) = world.town(town_id).map(|t| t.residents.clone()) else {
        return;
    };
    let total_days = world.clock.total_days;
    let year = world.clock.year;
    let mut social_adults: Vec<(PersonId, (u16, u16), Option<crate::id::BuildingId>)> = Vec::new();
    for &pid in &residents {
        if let Some(p) = world.person(pid) {
            if p.alive
                && p.age >= 16
                && matches!(
                    p.activity,
                    ActivityMode::InTown {
                        task: TownTask::Socializing
                            | TownTask::Feasting
                            | TownTask::Trading
                            | TownTask::Idle
                    }
                )
            {
                social_adults.push((pid, p.tile, p.workplace));
            }
        }
    }
    if social_adults.len() < 2 {
        return;
    }

    let mut pairs_done = 0usize;
    let len = social_adults.len();
    let start = ((total_days as usize) + town_id.0 as usize) % len;
    for offset in 0..len {
        if pairs_done >= 5 {
            break;
        }
        let (a, a_tile, a_wp) = social_adults[(start + offset) % len];
        // Find a co-located partner (within 2 tiles or same workplace)
        let partner = social_adults.iter().find_map(|&(b, b_tile, b_wp)| {
            if b == a {
                return None;
            }
            let near = a_tile.0.abs_diff(b_tile.0) <= 2 && a_tile.1.abs_diff(b_tile.1) <= 2;
            let coworkers = a_wp.is_some() && a_wp == b_wp;
            if near || coworkers {
                Some(b)
            } else {
                None
            }
        });
        let Some(b) = partner else {
            continue;
        };
        pairs_done += 1;

        let op = compute_opinion_breakdown(world, a, b).total;
        let (
            a_mind,
            b_mind,
            a_gender,
            b_gender,
            a_age,
            b_age,
            a_spouse,
            b_spouse,
            existing_rel,
            same_family,
        ) = {
            let pa = &world.people[a.index()];
            let pb = &world.people[b.index()];
            let kin = (pa.father.is_some() && pa.father == pb.father)
                || (pa.mother.is_some() && pa.mother == pb.mother)
                || pa.father == Some(b)
                || pa.mother == Some(b)
                || pb.father == Some(a)
                || pb.mother == Some(a);
            (
                pa.mind,
                pb.mind,
                pa.gender,
                pb.gender,
                pa.age,
                pb.age,
                pa.spouse,
                pb.spouse,
                pa.relations.get(&b).copied(),
                kin,
            )
        };
        let axis_compat = (100 - (a_mind.compassionate_vs_cruel as i32 - b_mind.compassionate_vs_cruel as i32).abs())
            + (100 - (a_mind.honest_vs_deceitful as i32 - b_mind.honest_vs_deceitful as i32).abs())
            + (a_mind.gregarious_vs_shy as i32 + b_mind.gregarious_vs_shy as i32) / 2;

        if op >= 15 || axis_compat >= 165 {
            // Warm socializing -> build Friend / BestFriend / Lover
            if let Some(pa) = world.person_mut(a) {
                pa.company = pa.company.saturating_add(12).min(100);
                pa.stress = pa.stress.saturating_sub(4);
            }
            if let Some(pb) = world.person_mut(b) {
                pb.company = pb.company.saturating_add(12).min(100);
                pb.stress = pb.stress.saturating_sub(4);
            }
            if !same_family
                && a_spouse.is_none()
                && b_spouse.is_none()
                && a_gender != b_gender
                && a_age.abs_diff(b_age) <= 12
                && op >= 28
                && world.rng.chance_pct(22)
            {
                set_relationship(world, a, b, RelationshipKind::Lover);
            } else if existing_rel == Some(RelationshipKind::Friend) && op >= 40 && world.rng.chance_pct(18) {
                set_relationship(world, a, b, RelationshipKind::BestFriend);
            } else if existing_rel.is_none() && world.rng.chance_pct(35) {
                set_relationship(world, a, b, RelationshipKind::Friend);
            }
            // Situated Gossip: whisper a real known secret from A to friend/coworker B!
            if world.rng.chance_pct(25) {
                let shared_secret_idx = world.secrets.iter().position(|s| {
                    !s.exposed
                        && s.owner_id != a
                        && s.owner_id != b
                        && s.known_by.contains(&a)
                        && !s.known_by.contains(&b)
                });
                if let Some(si) = shared_secret_idx {
                    world.secrets[si].known_by.insert(b);
                }
            }
        } else if op <= -22
            || matches!(existing_rel, Some(RelationshipKind::Rival | RelationshipKind::Nemesis))
            || (a_mind.compassionate_vs_cruel <= -35 && world.rng.chance_pct(20))
        {
            // Insults, tavern brawl, grudge & decaying Bitter modifier
            add_opinion_modifier(world, a, b, "Tavern Grudge".to_string(), -12, Some(4));
            add_opinion_modifier(world, b, a, "Tavern Grudge".to_string(), -12, Some(4));
            if existing_rel.is_none() && world.rng.chance_pct(40) {
                set_relationship(world, a, b, RelationshipKind::Rival);
            }
            let bitter_exp = total_days.saturating_add(365 * 4);
            if let Some(pa) = world.person_mut(a) {
                pa.stress = pa.stress.saturating_add(6).min(100);
                pa.health = pa.health.saturating_sub(3).max(20);
                pa.cooldowns.insert("mod_bitter".to_string(), bitter_exp);
            }
            if let Some(pb) = world.person_mut(b) {
                pb.stress = pb.stress.saturating_add(6).min(100);
                pb.health = pb.health.saturating_sub(3).max(20);
                pb.cooldowns.insert("mod_bitter".to_string(), bitter_exp);
            }
        }
    }

    // Bottom-up unrest & revolt leaders + readable `town.last_unrest_breakdown`!
    let _ = year;
    let (unrest, food_price_bp, crowding_bp, war_scar, plague_sev, homeless_cnt) = world
        .town(town_id)
        .map(|t| {
            let hl = t
                .residents
                .iter()
                .filter(|&&rid| {
                    world
                        .person(rid)
                        .is_some_and(|p| p.alive && p.age >= 16 && p.home_property.is_none())
                })
                .count();
            (
                t.unrest,
                t.food_price_bp,
                t.crowding_bp,
                t.war_scar_seasons,
                t.plague_severity,
                hl,
            )
        })
        .unwrap_or((0, 100, 0, 0, 0, 0));

    let mut reasons: Vec<String> = Vec::new();
    if food_price_bp >= 200 {
        reasons.push(format!(
            "High bread prices ({}.{}x normal)",
            food_price_bp / 100,
            (food_price_bp % 100) / 10
        ));
    }
    if homeless_cnt >= 3 {
        reasons.push(format!("{} unsheltered adults lacking cottages", homeless_cnt));
    }
    if crowding_bp >= 10_000 {
        reasons.push("Overcrowded hearths & strained granaries".to_string());
    }
    if war_scar > 0 {
        reasons.push("War scars & military exhaustion".to_string());
    }
    if plague_sev > 0 {
        reasons.push("Plague dread & grief in the wards".to_string());
    }

    if unrest >= 55 || food_price_bp >= 240 {
        if let Some((agitator, _, _)) = social_adults.iter().copied().find(|&(pid, _, _)| {
            world.person(pid).is_some_and(|p| {
                p.alive
                    && !p.occupation_locked
                    && matches!(p.role, SocialRole::Commoner { .. })
                    && (p.mind.ambitious_vs_content >= 20
                        || p.cooldowns.contains_key("mod_bitter")
                        || p.stress >= 55)
            })
        }) {
            let ag_name = world.full_name(agitator);
            reasons.push(format!("{} agitating discontent in the square", ag_name));
            if let Some(tw) = world.town_mut(town_id) {
                tw.unrest = tw.unrest.saturating_add(2).min(100);
            }
            crate::arcs::arc_action_nudge(
                world,
                agitator,
                crate::types::StoryArcKind::PeasantTribune,
                12,
            );
        }
    }
    if !reasons.is_empty() || unrest >= 25 {
        if let Some(tw) = world.town_mut(town_id) {
            tw.last_unrest_breakdown = reasons;
        }
    }

    // Everyday citizen memories: attending seasonal festivals or witnessing town unrest/revolt
    let (town_name, festival_name, rebel_org) = world
        .town(town_id)
        .map(|t| {
            (
                t.name.clone(),
                t.active_festival
                    .as_ref()
                    .filter(|f| f.ends_total_day >= total_days)
                    .map(|f| f.name.clone()),
                t.rebel_organization,
            )
        })
        .unwrap_or_default();
    if let Some(fname) = festival_name {
        for &(pid, _, _) in social_adults.iter().take(6) {
            push_unique_memory(
                world,
                pid,
                format!("festival_{}_{}", town_id.0, year),
                format!("Joined the {} in {}.", fname, town_name),
                None,
                None,
            );
        }
    }
    if unrest >= 65 || rebel_org >= 50 {
        for &(pid, _, _) in social_adults.iter().take(4) {
            push_unique_memory(
                world,
                pid,
                format!("revolt_unrest_{}_{}", town_id.0, year),
                format!("Witnessed unrest and defiance in the square of {}.", town_name),
                None,
                None,
            );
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
        SocialRole::ImpoverishedGentry { .. } => {
            if let Some((bid, tile)) = town_hall {
                (TownTask::InspectingEstate(bid), tile)
            } else {
                (TownTask::TrainingAtArms, center)
            }
        }
        SocialRole::Outcast { .. } => (TownTask::Socializing, center),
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
            let syncretic = world.faith(fa).is_some_and(|f| f.syncretic_with.contains(&fb))
                || world.faith(fb).is_some_and(|f| f.syncretic_with.contains(&fa));
            let tolerant = world.faith(fa).is_some_and(|f| {
                f.doctrines
                    .contains(&crate::types::Doctrine::TolerantSyncretism)
            });
            if syncretic {
                modifiers.push(OpinionModifier {
                    label: "Syncretic Concord".to_string(),
                    value: 4,
                    expires_year: None,
                });
            } else if !tolerant {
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
    // Never allow a town or realm to imprison its own faith's Head of Faith!
    let town_faith = world.town(captor_town).and_then(|t| t.faith_id);
    let ruler_faith = world
        .title(captor_realm)
        .and_then(|t| t.holder)
        .and_then(|h| world.person(h))
        .and_then(|p| p.faith_id);
    let is_own_hof = world.faiths.iter().any(|f| {
        f.head_of_faith == Some(victim)
            && (town_faith == Some(f.id) || ruler_faith == Some(f.id))
    });
    if is_own_hof {
        return Err("Cannot imprison the Head of Faith of your own faith.".to_string());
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
    // Physically relocate diplomatic hostages into the captor realm's capital/town so `hostage_outside_captor_realm == 0`!
    if let Some(captor_realm) = hostage_of {
        let captor_town = world
            .title(captor_realm)
            .and_then(|t| t.capital_town)
            .filter(|&tid| world.town(tid).is_some_and(|tw| tw.alive))
            .or_else(|| {
                world
                    .person(guardian)
                    .map(|g| g.home_town)
                    .filter(|&tid| world.town(tid).is_some_and(|tw| tw.alive))
            });
        if let Some(dest_town) = captor_town {
            relocate_person_to_town(world, child, dest_town);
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

/// Physically moves a living person from their current `home_town` into `dest_town`,
/// updating `town.residents`, `home_town`, `tile`, and clearing stale walk/housing links.
pub fn relocate_person_to_town(world: &mut SimWorld, person_id: PersonId, dest_town: TownId) {
    let Some((alive, old_town)) = world.person(person_id).map(|p| (p.alive, p.home_town)) else {
        return;
    };
    if !alive {
        return;
    }
    let Some(dest_center) = world.town(dest_town).filter(|t| t.alive).map(|t| t.center) else {
        return;
    };
    if old_town != dest_town {
        if let Some(ot) = world.town_mut(old_town) {
            ot.residents.retain(|&id| id != person_id);
        }
        for prop in &mut world.properties {
            prop.tenants.retain(|&id| id != person_id);
            prop.apprentices.retain(|&id| id != person_id);
        }
    }
    if let Some(dt) = world.town_mut(dest_town) {
        if !dt.residents.contains(&person_id) {
            dt.residents.push(person_id);
        }
    }
    if let Some(p) = world.person_mut(person_id) {
        p.home_town = dest_town;
        p.tile = dest_center;
        p.prev_tile = dest_center;
        p.walk_path.clear();
        p.walk_target = None;
        if old_town != dest_town {
            p.home_property = None;
            p.workplace = None;
        }
        p.visited_towns.insert(dest_town);
        p.activity = ActivityMode::InTown {
            task: TownTask::Idle,
        };
    }
}

/// Releases a diplomatic hostage and physically returns them to their home family/house town.
pub fn release_diplomatic_hostage(world: &mut SimWorld, child_id: PersonId) {
    let Some((alive, cur_town, guardian_opt, father, mother, house_id)) = world
        .person(child_id)
        .map(|p| {
            (
                p.alive,
                p.home_town,
                p.guardian,
                p.father,
                p.mother,
                p.house_id,
            )
        })
    else {
        return;
    };
    if let Some(g) = guardian_opt {
        if let Some(gp) = world.person_mut(g) {
            gp.wards.retain(|&w| w != child_id);
        }
    }
    if let Some(cp) = world.person_mut(child_id) {
        cp.guardian = None;
        cp.is_diplomatic_hostage_of = None;
    }
    if !alive {
        return;
    }
    let return_town = father
        .and_then(|f| world.person(f))
        .filter(|p| p.alive && world.town(p.home_town).is_some_and(|t| t.alive))
        .map(|p| p.home_town)
        .or_else(|| {
            mother
                .and_then(|m| world.person(m))
                .filter(|p| p.alive && world.town(p.home_town).is_some_and(|t| t.alive))
                .map(|p| p.home_town)
        })
        .or_else(|| {
            world
                .people
                .iter()
                .find(|p| {
                    p.alive
                        && p.id != child_id
                        && p.house_id == house_id
                        && p.is_diplomatic_hostage_of.is_none()
                        && world.town(p.home_town).is_some_and(|t| t.alive)
                })
                .map(|p| p.home_town)
        });
    if let Some(dest) = return_town {
        if dest != cur_town {
            relocate_person_to_town(world, child_id, dest);
        }
    }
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

/// Normalizes memory text to lowercase alphanumeric words for robust cross-bank deduplication.
fn normalize_memory_text(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_ascii_alphanumeric() || c.is_ascii_whitespace())
        .map(|c| c.to_ascii_lowercase())
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// Checks if two normalized memory strings describe the same event (exact match or strong substring overlap).
fn memories_overlap(a: &str, b: &str) -> bool {
    if a.is_empty() || b.is_empty() {
        return false;
    }
    a == b || (a.len() >= 14 && b.contains(a)) || (b.len() >= 14 && a.contains(b))
}

/// Records a deduplicated everyday or notable memory on `person_id`:
/// - Guarantees the exact same event (same `key` OR same `year` + overlapping normalized text)
///   is NEVER duplicated across `p.memories`, `bank.core`, `bank.personal`, or `bank.world`!
/// - Optionally promotes high-significance events into `NotableMemoryBank` via `narrative_db::push_notable_memory`.
pub fn push_unique_memory(
    world: &mut SimWorld,
    person_id: PersonId,
    key: String,
    text: String,
    other_person: Option<PersonId>,
    notable: Option<(crate::types::MemoryGroup, u8, &str, bool)>,
) {
    let year = world.clock.year;
    let season = world.clock.season;
    let norm = normalize_memory_text(&text);

    let Some(p) = world.person_mut(person_id) else {
        return;
    };

    // Check existing log + notable bank for duplicates in the same year
    let dup_in_log = p.memories.iter().any(|m| {
        m.key == key || (m.year == year && memories_overlap(&normalize_memory_text(&m.text), &norm))
    });
    let dup_in_bank = p.memory_bank.as_ref().is_some_and(|bank| {
        bank.core
            .as_ref()
            .is_some_and(|c| c.year == year && memories_overlap(&normalize_memory_text(&c.text), &norm))
            || bank
                .personal
                .iter()
                .chain(bank.world.iter())
                .any(|m| m.year == year && memories_overlap(&normalize_memory_text(&m.text), &norm))
    });

    if let Some((group, weight, tag, promote_core)) = notable {
        let bank = p.memory_bank.get_or_insert_with(Default::default);
        if promote_core && bank.core.is_none() && !dup_in_bank {
            bank.core = Some(crate::types::CoreMemory {
                year,
                tag: tag.to_string(),
                text,
                origin_chronicle_id: None,
            });
            return;
        }
        if !dup_in_bank {
            crate::narrative_db::push_notable_memory(
                bank,
                crate::types::TimedMemory {
                    year,
                    group,
                    weight,
                    tag: tag.to_string(),
                    text,
                },
            );
            return;
        }
    }

    if !dup_in_log && !dup_in_bank {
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

/// Appends a memory only if `person_id` does not already hold a memory with the same dedup `key`
/// or overlapping normalized text in the same year.
pub fn add_memory_dedup(
    world: &mut SimWorld,
    person_id: PersonId,
    key: String,
    text: String,
    other_person: Option<PersonId>,
) {
    push_unique_memory(world, person_id, key, text, other_person, None);
}

// ============================================================================
// Atomic Death Cleanup, Epitaphs, Succession & Handoff
// ============================================================================

/// Generates a rich multi-sentence historical Biography & Epitaph via `chronicle::generate_epitaph` (`E-11`).
pub fn generate_epitaph(world: &SimWorld, person_id: PersonId, cause: DeathCause) -> String {
    crate::chronicle::generate_epitaph(world, person_id, cause)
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
    // Increment `world.total_deaths` EXACTLY ONCE when `alive` transitions `true -> false`!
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
    world.total_deaths = world.total_deaths.saturating_add(1);
    crate::arcs::reconcile_on_death_or_ruin(world);

    // 2. Remove from ALL towns' resident lists AND all roaming WandererBands (zero orphaned_wanderer_or_refugee!)
    for town in &mut world.towns {
        town.residents.retain(|&id| id != person_id);
    }
    for band in &mut world.wanderer_bands {
        if band.founded_town.is_none() {
            band.members.retain(|&id| id != person_id);
            if band.leader == person_id {
                if let Some(&new_leader) = band.members.first() {
                    band.leader = new_leader;
                }
            }
        }
    }
    world
        .wanderer_bands
        .retain(|b| b.founded_town.is_some() || !b.members.is_empty());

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
    // Apprentice Craft Lineage Inheritance (`E-3`): if a Burgher master dies without a living adult child,
    // their senior workshop apprentice inherits the workshop and rises to Master rank!
    let deceased_craft = match snapshot.role {
        SocialRole::Burgher { craft, .. } => Some(craft),
        _ => None,
    };
    let has_adult_child = snapshot
        .children
        .iter()
        .any(|&c| c != person_id && world.person(c).is_some_and(|cp| cp.alive && cp.age >= 16));
    let mut apprentice_successions: Vec<(crate::id::PropertyId, TownId, BuildingKind, PersonId)> =
        Vec::new();
    if deceased_craft.is_some() && !has_adult_child {
        for prop in &world.properties {
            if prop.owner_id == Some(person_id)
                && matches!(
                    prop.kind,
                    BuildingKind::Smithy
                        | BuildingKind::Weaver
                        | BuildingKind::Windmill
                        | BuildingKind::Kiln
                        | BuildingKind::Tavern
                        | BuildingKind::Market
                        | BuildingKind::Apothecary
                )
            {
                if let Some(&app_id) = prop.apprentices.iter().find(|&&aid| {
                    aid != person_id
                        && world.person(aid).is_some_and(|ap| {
                            ap.alive && ap.age >= 16 && !ap.role.is_exempt_from_menial_labor()
                        })
                }) {
                    apprentice_successions.push((prop.id, prop.town_id, prop.kind, app_id));
                }
            }
        }
    }

    let property_heir = personal_heir.filter(|&hid| {
        world.person(hid).is_some_and(|hp| {
            hp.alive
                && !matches!(hp.role, SocialRole::Outcast { .. })
                && !matches!(hp.activity, ActivityMode::WildernessExile { .. })
                && hp.exiled_from.is_none()
        })
    });
    let mut inherited_props = Vec::new();
    for prop in &mut world.properties {
        prop.tenants.retain(|&id| id != person_id);
        prop.apprentices.retain(|&id| id != person_id);
        if prop.owner_id == Some(person_id) {
            if let Some(&(_, _, _, app_id)) = apprentice_successions
                .iter()
                .find(|&&(prid, _, _, _)| prid == prop.id)
            {
                prop.owner_id = Some(app_id);
                prop.apprentices.retain(|&id| id != app_id);
            } else {
                prop.owner_id = property_heir;
                if property_heir.is_some() {
                    inherited_props.push(prop.id);
                }
            }
        }
    }
    if let Some(heir_id) = property_heir {
        if let Some(hp) = world.person_mut(heir_id) {
            for pr_id in inherited_props {
                if !hp.owned_properties.contains(&pr_id) {
                    hp.owned_properties.push(pr_id);
                }
            }
        }
    }
    if let Some(craft) = deceased_craft {
        for (pr_id, ptown, bkind, app_id) in apprentice_successions {
            // Pay a small conserved guild charter fee (up to 10g) to the local guild or town treasury
            let fee_paid = world
                .person_mut(app_id)
                .map(|ap| {
                    let fee = 10u32.min(ap.wealth / 3);
                    ap.wealth -= fee;
                    if !ap.owned_properties.contains(&pr_id) {
                        ap.owned_properties.push(pr_id);
                    }
                    if !ap.occupation_locked {
                        ap.role = SocialRole::Burgher {
                            craft,
                            rank: BurgherRank::Master,
                        };
                    }
                    ap.prestige += 25;
                    fee
                })
                .unwrap_or(0);
            if fee_paid > 0 {
                if let Some(g) = world.guilds.iter_mut().find(|g| g.chapters.contains(&ptown)) {
                    g.treasury = g.treasury.saturating_add(fee_paid);
                    g.members.insert(app_id);
                } else if let Some(tw) = world.town_mut(ptown) {
                    tw.treasury = tw.treasury.saturating_add(fee_paid);
                }
            }
            add_memory_dedup(
                world,
                app_id,
                format!("inherited_workshop_{}", pr_id.0),
                format!("Inherited {}'s {} workshop as Master.", deceased_name, bkind.label().to_lowercase()),
                Some(person_id),
            );
            let aname = world.full_name(app_id);
            let tname = world.town(ptown).map(|t| t.name.clone()).unwrap_or_default();
            let tile = world.town(ptown).map(|t| t.center);
            crate::chronicle::log_chronicle(
                world,
                ChronicleCategory::Economy,
                false,
                format!("Apprentice {} inherited {}'s {} in {}", aname, deceased_name, bkind.label(), tname),
                "Craft lineage continued as the senior apprentice rose to Master.".to_string(),
                Some(ptown),
                tile,
                vec![app_id, person_id],
                None,
            );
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
    let grieve_spouse_until = world.clock.total_days.saturating_add(365 * 3);
    let grieve_kin_until = world.clock.total_days.saturating_add(365 * 2);
    if let Some(sp) = snapshot.spouse {
        if let Some(spp) = world.person_mut(sp) {
            if spp.spouse == Some(person_id) {
                spp.spouse = None;
            }
            spp.cooldowns
                .insert("mod_grieving".to_string(), grieve_spouse_until);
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
        let was_hostage = world
            .person(w)
            .is_some_and(|wp| wp.guardian == Some(person_id) && wp.is_diplomatic_hostage_of.is_some());
        if was_hostage {
            release_diplomatic_hostage(world, w);
        } else if let Some(wp) = world.person_mut(w) {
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
    let army_start = world.first_active_army.min(world.armies.len());
    for army in &mut world.armies[army_start..] {
        if !army.active {
            continue;
        }
        army.soldiers.retain(|&id| id != person_id);
        if army.commander == Some(person_id) {
            army.commander = army.soldiers.first().copied();
        }
    }
    let ship_start = world.first_active_ship.min(world.ships.len());
    for ship in &mut world.ships[ship_start..] {
        if !ship.active {
            continue;
        }
        if ship.captain_id == Some(person_id) {
            ship.captain_id = None;
        }
        if !ship.carrying_settlers.is_empty() {
            ship.carrying_settlers.retain(|&id| id != person_id);
        }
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
    let camp_start = world.first_active_camp.min(world.camps.len());
    let mut lost_camp_gold = 0u64;
    for camp in &mut world.camps[camp_start..] {
        if !camp.active {
            continue;
        }
        camp.members.retain(|&id| id != person_id);
        if camp.members.is_empty() {
            camp.active = false;
            camp.hired_by = None;
            camp.active_contract = None;
            lost_camp_gold = lost_camp_gold.saturating_add(std::mem::take(&mut camp.treasury) as u64);
        } else if camp.leader_id == person_id {
            camp.leader_id = camp.members[0];
        }
    }
    if lost_camp_gold > 0 {
        world.economy_ledger.total_destroyed_gold = world
            .economy_ledger
            .total_destroyed_gold
            .saturating_add(lost_camp_gold);
    }
    let fac_start = world.first_active_faction.min(world.factions.len());
    for faction in &mut world.factions[fac_start..] {
        if !faction.active {
            continue;
        }
        if faction.claimant_id == Some(person_id) {
            faction.active = false;
        }
        if faction.leader_id == person_id {
            faction.active = false; // Re-evaluated or disbanded cleanly
        }
    }
    let scheme_start = world.first_active_scheme.min(world.schemes.len());
    for scheme in &mut world.schemes[scheme_start..] {
        if !scheme.active {
            continue;
        }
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
                .filter(|p| {
                    p.alive
                        && p.age >= 18
                        && p.faith_id == Some(fid)
                        && p.id != person_id
                        && !matches!(p.activity, ActivityMode::Imprisoned { .. })
                })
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

    // 7. Deduplicated grief memories on children & parents + decaying Grieving modifier
    for &c in &snapshot.children {
        if let Some(cp) = world.person_mut(c) {
            if cp.alive {
                cp.cooldowns
                    .insert("mod_grieving".to_string(), grieve_kin_until);
                add_memory_dedup(
                    world,
                    c,
                    format!("mourned_parent_{}", person_id.0),
                    format!("Mourned my parent {} who {}.", deceased_name, cause.label()),
                    Some(person_id),
                );
            }
        }
    }
    for par in [snapshot.father, snapshot.mother].into_iter().flatten() {
        if let Some(pp) = world.person_mut(par) {
            if pp.alive {
                pp.cooldowns
                    .insert("mod_grieving".to_string(), grieve_kin_until);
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
    let p_start = world.first_alive_person.min(world.people.len());
    world
        .people[p_start..]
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
    let start_idx = world.first_alive_person.min(people_len);

    // Pre-index sitting rulers once per year (O(titles), not O(people * titles)!)
    let sitting_rulers: BTreeSet<PersonId> = world
        .titles
        .iter()
        .filter(|t| t.dissolved_year.is_none())
        .filter_map(|t| t.holder)
        .collect();

    for idx in start_idx..people_len {
        let (
            alive,
            age,
            role,
            guardian,
            father,
            house_id,
            home_town,
            faith_id,
            skills,
            wealth,
            prestige,
            occ_locked,
            imprisoned,
            _has_owned_props,
            has_confidant,
            has_artifacts,
            stress_cur,
        ) = {
            let p = &mut world.people[idx];
            if !p.alive {
                continue;
            }
            // 1. Prune expired opinion modifiers in-place (zero clone!)
            if !p.opinion_modifiers.is_empty() {
                for mods in p.opinion_modifiers.values_mut() {
                    mods.retain(|m| m.expires_year.is_none_or(|exp| exp > year));
                }
                p.opinion_modifiers.retain(|_, v| !v.is_empty());
            }
            (
                p.alive,
                p.age,
                p.role,
                p.guardian,
                p.father,
                p.house_id,
                p.home_town,
                p.faith_id,
                p.skills,
                p.wealth,
                p.prestige,
                p.occupation_locked,
                matches!(p.activity, ActivityMode::Imprisoned { .. }),
                !p.owned_properties.is_empty(),
                p.coping_traits.contains(&CopingTrait::Confidant),
                !p.artifacts.is_empty(),
                p.stress,
            )
        };
        if !alive {
            continue;
        }
        let pid = PersonId(idx as u32);
        let _ = father;

        // Note: Age-16 coming-of-age is handled exclusively by the unified slot-based
        // labor board in `demography::transition_youth_to_adult` (zero duplicate block!).

        // 2. Ward / Apprentice / Diplomatic Hostage mentoring (`age 8..=15`)
        if (8..=15).contains(&age) {
            if let Some(gid) = guardian {
                if let Some((g_alive, g_mind, g_skills, g_culture, g_faith, g_children)) =
                    world.person(gid).map(|gp| {
                        (
                            gp.alive,
                            gp.mind,
                            gp.skills,
                            gp.culture_id,
                            gp.faith_id,
                            gp.children.clone(),
                        )
                    })
                {
                    if g_alive {
                        let is_hostage = world
                            .person(pid)
                            .is_some_and(|p| p.is_diplomatic_hostage_of.is_some());
                        let assimilate = age >= 12 && world.rng.chance_pct(if is_hostage { 38 } else { 28 });
                        let convert = age >= 12
                            && g_faith.is_some()
                            && g_faith != faith_id
                            && (g_mind.zealous_vs_cynical > 15 || world.rng.chance_pct(22));
                        if let Some(cp) = world.person_mut(pid) {
                            cp.mind.brave_vs_cautious =
                                nudge_axis(cp.mind.brave_vs_cautious, g_mind.brave_vs_cautious);
                            cp.mind.compassionate_vs_cruel = nudge_axis(
                                cp.mind.compassionate_vs_cruel,
                                g_mind.compassionate_vs_cruel,
                            );
                            cp.mind.zealous_vs_cynical =
                                nudge_axis(cp.mind.zealous_vs_cynical, g_mind.zealous_vs_cynical);
                            cp.mind.just_vs_arbitrary =
                                nudge_axis(cp.mind.just_vs_arbitrary, g_mind.just_vs_arbitrary);
                            cp.mind.ambitious_vs_content = nudge_axis(
                                cp.mind.ambitious_vs_content,
                                g_mind.ambitious_vs_content,
                            );
                            cp.traits = derive_traits_from_mind(&cp.mind);
                            if g_skills.combat >= 40 {
                                cp.skills.combat = cp.skills.combat.saturating_add(4).min(80);
                            }
                            if g_skills.diplomacy >= 40 {
                                cp.skills.diplomacy = cp.skills.diplomacy.saturating_add(4).min(80);
                            }
                            if g_skills.leadership >= 40 {
                                cp.skills.leadership =
                                    cp.skills.leadership.saturating_add(4).min(80);
                            }
                            if g_skills.intrigue >= 40 {
                                cp.skills.intrigue = cp.skills.intrigue.saturating_add(4).min(80);
                            }
                            if g_skills.scholarship >= 40 {
                                cp.skills.scholarship =
                                    cp.skills.scholarship.saturating_add(4).min(80);
                            }
                            if g_skills.crafting >= 40 {
                                cp.skills.crafting = cp.skills.crafting.saturating_add(3).min(80);
                            }
                            if g_skills.trading >= 40 {
                                cp.skills.trading = cp.skills.trading.saturating_add(3).min(80);
                            }
                            if g_skills.farming >= 40 {
                                cp.skills.farming = cp.skills.farming.saturating_add(3).min(80);
                            }
                            if assimilate {
                                cp.culture_id = g_culture;
                            }
                            if convert {
                                cp.faith_id = g_faith;
                            }
                        }
                        // Hostage court bonds: build friendship with guardian's peer-age children
                        if is_hostage {
                            if let Some(&peer) = g_children.iter().find(|&&cid| {
                                cid != pid
                                    && world.person(cid).is_some_and(|c| c.alive && c.age.abs_diff(age) <= 5)
                            }) {
                                if world.rng.chance_pct(30) {
                                    set_relationship(world, pid, peer, RelationshipKind::Friend);
                                }
                            }
                        }
                    }
                }
            } else if matches!(role, SocialRole::Child) && world.rng.chance_pct(20) {
                let potential = world.town(home_town).and_then(|tw| {
                    tw.residents.iter().copied().find(|&rid| {
                        rid != pid
                            && world.person(rid).is_some_and(|rp| {
                                rp.alive
                                    && rp.age >= 22
                                    && rp.wards.len() < 2
                                    && !matches!(rp.activity, ActivityMode::Imprisoned { .. })
                                    && (rp.house_id == house_id
                                        || rp.age >= 53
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
        if has_confidant {
            stress_delta -= 4;
        }
        if has_artifacts {
            for &aid in &world.people[idx].artifacts {
                if let Some(art) = world.artifacts.get(aid.index()) {
                    match art.kind {
                        ArtifactKind::BladeOfMurmurs => stress_delta += 4,
                        ArtifactKind::CrownOfTheSunlessKing => stress_delta += 5,
                        ArtifactKind::TomeOfUnmaking => stress_delta += 6,
                        _ => {}
                    }
                }
            }
        }
        if sitting_rulers.contains(&pid) {
            if let Some(site_id) = world.town(home_town).and_then(|tw| tw.mythic_site) {
                if let Some(site) = world.mythic_sites.get(site_id.index()) {
                    if site.kind == SiteKind::SunlessBarrow {
                        stress_delta += 3;
                    } else if site.kind == SiteKind::MirrorLake {
                        stress_delta += 2;
                    }
                }
            }
        }
        if stress_delta != 0 && (stress_cur > 0 || stress_delta > 0) {
            add_stress(world, pid, stress_delta, "the weight of office and artifacts");
        }

        // 4a. AI Mental Breaks (`stress >= 90`) + bounded NotableMemoryBank record
        if world.inhabited_person != Some(pid)
            && world.person(pid).is_some_and(|p| p.alive && p.stress >= 90)
        {
            let year_now = world.clock.year;
            let total_days_now = world.clock.total_days;
            if let Some(p) = world.person_mut(pid) {
                p.stress = p.stress.saturating_sub(32);
                if p.coping_traits.len() < 2 {
                    let next_cope = if !p.coping_traits.contains(&CopingTrait::Reclusive) {
                        CopingTrait::Reclusive
                    } else if !p.coping_traits.contains(&CopingTrait::Drunkard) {
                        CopingTrait::Drunkard
                    } else {
                        CopingTrait::Flagellant
                    };
                    p.coping_traits.push(next_cope);
                }
                p.cooldowns
                    .insert("mod_bitter".to_string(), total_days_now.saturating_add(365 * 3));
                let bank = p.memory_bank.get_or_insert_with(Default::default);
                crate::narrative_db::push_notable_memory(
                    bank,
                    crate::types::TimedMemory {
                        year: year_now,
                        group: crate::types::MemoryGroup::Personal,
                        weight: 8,
                        tag: "mental_break".to_string(),
                        text: "Suffered a severe mental break under crushing stress.".to_string(),
                    },
                );
            }
        }

        // 4b. Resident Scholars physically advance their home town's active tech research!
        if !imprisoned
            && matches!(
                role,
                SocialRole::Burgher {
                    craft: CraftKind::Scholar,
                    ..
                }
            )
        {
            let has_lib = world.town(home_town).is_some_and(|t| {
                t.alive
                    && t.under_siege.is_none()
                    && t.buildings.iter().any(|bid| {
                        world
                            .buildings
                            .get(bid.index())
                            .is_some_and(|b| b.kind == BuildingKind::Library)
                    })
            });
            let gain: u16 = if has_lib { 55 } else { 25 };
            if let Some(tw) = world.town_mut(home_town) {
                if tw.alive && tw.under_siege.is_none() {
                    let target = tw.active_research_focus.or_else(|| {
                        crate::types::TechId::ALL
                            .iter()
                            .copied()
                            .find(|tech| !tw.known_techs.contains(tech) && tech.era() <= tw.era)
                    });
                    if let Some(tech) = target {
                        let entry = tw.tech_progress.entry(tech).or_insert(0);
                        *entry = (*entry).saturating_add(gain).min(tech.cost());
                    }
                }
            }
        }

        // 5. Rags-to-Nobility Social Mobility Ladder (skip if player occupation_locked)
        if !occ_locked && age >= 18 && !imprisoned {
            step_social_mobility_ladder(world, pid, role, skills, wealth, prestige, home_town);
        }

        // 5b. Elder Transition (age 53+): step down from heavy physical labor into lighter craft/farming/mentoring
        if !occ_locked
            && age >= 53
            && !imprisoned
            && matches!(
                role,
                SocialRole::Commoner {
                    work: CommonerWork::Miner | CommonerWork::Woodcutter | CommonerWork::Watchman
                }
            )
        {
            let lighter_role = if skills.scholarship >= 38 {
                SocialRole::Burgher {
                    craft: CraftKind::Scholar,
                    rank: BurgherRank::Journeyman,
                }
            } else {
                SocialRole::Commoner {
                    work: CommonerWork::FreeholderFarmer,
                }
            };
            let wp = crate::demography::find_workplace_for_role(
                world,
                home_town,
                lighter_role,
                Some(pid),
            );
            if let Some(p) = world.person_mut(pid) {
                p.role = lighter_role;
                p.workplace = wp;
            }
        }

        // 5c. Decaying Memory Modifiers (`mod_grieving`, `mod_war_hardened`, `mod_grateful`, `mod_bitter`)
        //     + Everyday survival & coronation memories for ordinary citizens!
        let total_days = world.clock.total_days;
        let town_mem_info = world.town(home_town).map(|t| {
            (
                t.name.clone(),
                t.under_siege.is_some() || t.war_scar_seasons > 0,
                t.consecutive_starve_seasons >= 1 || t.food_price_bp >= 240,
                t.plague_severity > 0 || t.plague_id.is_some(),
            )
        });
        let survived_war = town_mem_info.as_ref().is_some_and(|x| x.1);
        if let Some(p) = world.person_mut(pid) {
            p.cooldowns.retain(|k, &mut exp| {
                !k.starts_with("mod_") || exp > total_days
            });
            if age >= 16 && survived_war && !p.cooldowns.contains_key("mod_war_hardened") {
                p.cooldowns
                    .insert("mod_war_hardened".to_string(), total_days.saturating_add(365 * 5));
                p.skills.combat = p.skills.combat.saturating_add(2).min(100);
            }
        }
        if age >= 16 && !imprisoned {
            if let Some((tname, had_siege, had_famine, had_plague)) = town_mem_info {
                if had_siege {
                    push_unique_memory(
                        world,
                        pid,
                        format!("survived_siege_{}_{}", home_town.0, year),
                        format!("Endured the siege and war scars of {}.", tname),
                        None,
                        None,
                    );
                }
                if had_famine {
                    push_unique_memory(
                        world,
                        pid,
                        format!("survived_famine_{}_{}", home_town.0, year),
                        format!("Survived the great hunger of Year {} in {}.", year, tname),
                        None,
                        None,
                    );
                }
                if had_plague {
                    push_unique_memory(
                        world,
                        pid,
                        format!("survived_plague_{}_{}", home_town.0, year),
                        format!("Outlived the pestilence that struck {}.", tname),
                        None,
                        None,
                    );
                }
                if year > 1 && idx.is_multiple_of(3) {
                    let new_ruler = world.titles.iter().find_map(|ti| {
                        if ti.dissolved_year.is_none()
                            && ti.capital_town == Some(home_town)
                            && ti.tenure_years_under_liege == 0
                            && matches!(
                                ti.tier,
                                crate::types::TitleTier::Duchy
                                    | crate::types::TitleTier::Kingdom
                                    | crate::types::TitleTier::Empire
                            )
                        {
                            ti.holder.filter(|&h| h != pid)
                        } else {
                            None
                        }
                    });
                    if let Some(rid) = new_ruler {
                        let rname = world.full_name(rid);
                        push_unique_memory(
                            world,
                            pid,
                            format!("coronation_{}_{}", rid.0, year),
                            format!("Witnessed the coronation of {} in {}.", rname, tname),
                            Some(rid),
                            None,
                        );
                    }
                }
            }
        }

        // 5d. Active Personal Ambitions (assign, progress, complete)
        if age >= 16 && !imprisoned {
            step_person_ambition(world, pid, home_town);
        }
    }

    // 6. House Legacies (renown accrual + unlockable house-wide perks) & Cadet Branches (>18 living across >=2 towns)
    step_year_houses_legacies_and_cadets(world, year);

    // 7. Prune expired House Memories
    for h in &mut world.houses {
        h.house_memories.retain(|m| m.expires_year > year);
    }
}

/// Assigns, tracks, and completes organic personal ambitions for living adults.
fn step_person_ambition(world: &mut SimWorld, pid: PersonId, home_town: TownId) {
    let Some((ambition_opt, role, wealth, home_prop, mind, skills, is_knight, has_vengeance)) =
        world.person(pid).map(|p| {
            let veng = p.relations.iter().any(|(&other, &rk)| {
                matches!(rk, RelationshipKind::SwornVengeance | RelationshipKind::Nemesis)
                    && world.person(other).is_some_and(|op| op.alive)
            });
            (
                p.ambition.clone(),
                p.role,
                p.wealth,
                p.home_property,
                p.mind,
                p.skills,
                p.is_knight,
                veng,
            )
        })
    else {
        return;
    };

    let current = match ambition_opt {
        Some(a) => a,
        None => {
            let chosen = if has_vengeance {
                "Avenge Kin"
            } else if home_prop.is_none()
                && matches!(role, SocialRole::Commoner { .. } | SocialRole::Burgher { .. })
            {
                "Buy Own Cottage"
            } else if matches!(
                role,
                SocialRole::Burgher {
                    rank: BurgherRank::Apprentice | BurgherRank::Journeyman,
                    ..
                }
            ) {
                "Become Guild Master"
            } else if (matches!(role, SocialRole::ImpoverishedGentry { .. })
                || matches!(
                    role,
                    SocialRole::Commoner {
                        work: CommonerWork::Watchman
                    }
                ))
                && !is_knight
                && (skills.combat >= 28 || mind.brave_vs_cautious >= 15)
            {
                "Earn Knighthood"
            } else if mind.zealous_vs_cynical >= 25 {
                "Pilgrimage"
            } else if mind.ambitious_vs_content >= 10 || mind.generous_vs_greedy <= -15 {
                "Save 100g"
            } else {
                return;
            };
            if let Some(p) = world.person_mut(pid) {
                p.ambition = Some(chosen.to_string());
                p.ambition_progress = 10;
            }
            return;
        }
    };

    let (new_prog, completed) = match current.as_str() {
        "Buy Own Cottage" => {
            if home_prop.is_some() {
                (100, true)
            } else if wealth >= 35 {
                // Claim an available dwelling in home_town if one exists!
                let vacant_dwelling = world
                    .properties
                    .iter()
                    .find(|pr| {
                        pr.town_id == home_town
                            && pr.kind == BuildingKind::Dwelling
                            && pr.owner_id.is_none()
                    })
                    .map(|pr| pr.id);
                if let Some(pr_id) = vacant_dwelling {
                    let paid = crate::economy::transfer_person_town_gold(world, pid, home_town, 25, true);
                    if paid >= 20 {
                        if let Some(pr) = world.properties.get_mut(pr_id.index()) {
                            pr.owner_id = Some(pid);
                        }
                        if let Some(p) = world.person_mut(pid) {
                            p.home_property = Some(pr_id);
                            if !p.owned_properties.contains(&pr_id) {
                                p.owned_properties.push(pr_id);
                            }
                        }
                        (100, true)
                    } else {
                        (((wealth * 100) / 35).min(95) as u8, false)
                    }
                } else {
                    (90, false)
                }
            } else {
                (((wealth * 100) / 35).min(95) as u8, false)
            }
        }
        "Become Guild Master" => match role {
            SocialRole::Burgher {
                rank: BurgherRank::Master | BurgherRank::Guildmaster | BurgherRank::Patrician,
                ..
            } => (100, true),
            SocialRole::Burgher { .. } => {
                let best_sk = skills.crafting.max(skills.trading).max(skills.scholarship);
                (((best_sk as u16 * 100) / 62).min(95) as u8, false)
            }
            _ => (0, true), // Role changed; clear stale ambition
        },
        "Avenge Kin" => {
            if !has_vengeance {
                (100, true)
            } else {
                (45, false)
            }
        }
        "Save 100g" => {
            if wealth >= 100 {
                (100, true)
            } else {
                (wealth.min(99) as u8, false)
            }
        }
        "Earn Knighthood" => {
            if is_knight || skills.combat >= 60 {
                if let Some(p) = world.person_mut(pid) {
                    p.is_knight = true;
                }
                (100, true)
            } else {
                (((skills.combat as u16 * 100) / 60).min(95) as u8, false)
            }
        }
        "Pilgrimage" => {
            let cur_prog = world.person(pid).map(|p| p.ambition_progress).unwrap_or(0);
            let visited_holy = world
                .person(pid)
                .is_some_and(|p| p.visited_towns.len() >= 2);
            if visited_holy || cur_prog >= 85 {
                (100, true)
            } else {
                (cur_prog.saturating_add(20).min(95), false)
            }
        }
        _ => (100, true),
    };

    if completed {
        let total_days = world.clock.total_days;
        let year_now = world.clock.year;
        let tname = world
            .town(home_town)
            .map(|t| t.name.clone())
            .unwrap_or_else(|| "town".to_string());
        if let Some(p) = world.person_mut(pid) {
            p.ambition = None;
            p.ambition_progress = 0;
            if new_prog >= 100 {
                p.prestige += 18;
                p.stress = p.stress.saturating_sub(18);
                p.cooldowns.insert(
                    "mod_grateful".to_string(),
                    total_days.saturating_add(365 * 3),
                );
            }
        }
        if new_prog >= 100 {
            let mem_text = if current == "Buy Own Cottage" {
                format!("Purchased my first cottage in {}.", tname)
            } else {
                format!("Fulfilled life ambition: {}.", current)
            };
            push_unique_memory(
                world,
                pid,
                format!("ambition_done_{}_{}", current, year_now),
                mem_text,
                None,
                Some((crate::types::MemoryGroup::Personal, 7, "ambition_fulfilled", true)),
            );
        }
    } else if let Some(p) = world.person_mut(pid) {
        p.ambition_progress = new_prog;
    }
}

/// Annual House Legacy renown accrual, house-wide legacy perk unlocks, and Cadet Branch formation
/// when a House exceeds 18 living members across multiple towns.
fn step_year_houses_legacies_and_cadets(world: &mut SimWorld, year: u32) {
    let house_count = world.houses.len();
    let mut members_by_house: BTreeMap<crate::id::HouseId, Vec<PersonId>> = BTreeMap::new();
    let start_idx = world.first_alive_person.min(world.people.len());
    for p in &world.people[start_idx..] {
        if p.alive {
            members_by_house.entry(p.house_id).or_default().push(p.id);
        }
    }

    let mut cadet_spawns: Vec<(crate::id::HouseId, PersonId, TownId)> = Vec::new();

    for hi in 0..house_count {
        let hid = world.houses[hi].id;
        let Some(members) = members_by_house.get(&hid) else {
            continue;
        };
        if members.is_empty() {
            continue;
        }
        let mut coin_gain = 0u32;
        let mut iron_gain = 0u32;
        let mut whisper_gain = 0u32;
        let mut lore_gain = 0u32;
        let mut towns_present: BTreeSet<TownId> = BTreeSet::new();

        for &pid in members {
            if let Some(p) = world.person(pid) {
                towns_present.insert(p.home_town);
                if p.wealth >= 80 || matches!(p.role, SocialRole::Burgher { craft: CraftKind::Merchant, .. }) {
                    coin_gain += 3;
                }
                if p.is_knight || p.skills.combat >= 50 {
                    iron_gain += 3;
                }
                if p.skills.intrigue >= 45 {
                    whisper_gain += 3;
                }
                if p.skills.scholarship >= 45
                    || matches!(
                        p.role,
                        SocialRole::Clergy { .. }
                            | SocialRole::Burgher {
                                craft: CraftKind::Scholar,
                                ..
                            }
                    )
                {
                    lore_gain += 3;
                }
            }
        }

        let h = &mut world.houses[hi];
        for (track, gain) in [
            (crate::types::DynasticLegacyTrack::HouseOfCoin, coin_gain),
            (crate::types::DynasticLegacyTrack::BloodOfIron, iron_gain),
            (crate::types::DynasticLegacyTrack::WhisperingHouse, whisper_gain),
            (crate::types::DynasticLegacyTrack::KeepersOfLore, lore_gain),
        ] {
            if gain > 0 {
                let e = h.legacy_renown.entry(track).or_insert(0);
                *e = (*e).saturating_add(gain.min(18));
                if *e >= 100 && !h.unlocked_legacies.contains(&track) {
                    h.unlocked_legacies.insert(track);
                    h.prestige += 25;
                }
            }
        }

        // Apply subtle house-wide legacy perks to adult members
        let unlocked = h.unlocked_legacies.clone();
        if !unlocked.is_empty() && year.is_multiple_of(2) {
            for &pid in members {
                if let Some(p) = world.person_mut(pid) {
                    if p.age >= 16 {
                        if unlocked.contains(&crate::types::DynasticLegacyTrack::HouseOfCoin) {
                            p.skills.trading = p.skills.trading.saturating_add(1).min(100);
                        }
                        if unlocked.contains(&crate::types::DynasticLegacyTrack::BloodOfIron) {
                            p.skills.combat = p.skills.combat.saturating_add(1).min(100);
                        }
                        if unlocked.contains(&crate::types::DynasticLegacyTrack::WhisperingHouse) {
                            p.skills.intrigue = p.skills.intrigue.saturating_add(1).min(100);
                        }
                        if unlocked.contains(&crate::types::DynasticLegacyTrack::KeepersOfLore) {
                            p.skills.scholarship = p.skills.scholarship.saturating_add(1).min(100);
                        }
                    }
                }
            }
        }

        // Cadet Branch formation: > 18 living members across >= 2 towns!
        if members.len() > 18 && towns_present.len() >= 2 {
            let head_id = world.houses[hi].head_id;
            let head_town = head_id.and_then(|hd| world.person(hd).map(|p| p.home_town));
            if let Some(&founder) = members.iter().find(|&&pid| {
                Some(pid) != head_id
                    && world.person(pid).is_some_and(|p| {
                        p.age >= 24
                            && (p.spouse.is_some() || !p.children.is_empty())
                            && Some(p.home_town) != head_town
                    })
            }) {
                let ftown = world.person(founder).map(|p| p.home_town).unwrap_or(TownId(0));
                cadet_spawns.push((hid, founder, ftown));
            }
        }
    }

    for (parent_hid, founder_id, ftown) in cadet_spawns {
        let new_hid = crate::id::HouseId(world.houses.len() as u32);
        let parent_name = world
            .houses
            .get(parent_hid.index())
            .map(|h| h.name.clone())
            .unwrap_or_else(|| "Vane".to_string());
        let town_prefix = world
            .town(ftown)
            .map(|t| t.name.chars().take(4).collect::<String>())
            .unwrap_or_else(|| "Cadet".to_string());
        let cadet_name = format!("{}-{}", parent_name, town_prefix);
        let parent_bloodline = world.houses.get(parent_hid.index()).and_then(|h| h.bloodline);
        let parent_color = world
            .houses
            .get(parent_hid.index())
            .map(|h| (h.color_idx + 5) % 24)
            .unwrap_or(3);
        world.houses.push(House {
            id: new_hid,
            name: cadet_name.clone(),
            color_idx: parent_color,
            founder_id,
            head_id: Some(founder_id),
            parent_house: Some(parent_hid),
            founded_year: year,
            prestige: 15,
            bloodline: parent_bloodline,
            legacy_renown: BTreeMap::new(),
            unlocked_legacies: BTreeSet::new(),
            house_memories: Vec::new(),
            blood_feuds: BTreeSet::new(),
        });
        let (spouse_opt, kids) = world
            .person(founder_id)
            .map(|p| (p.spouse, p.children.clone()))
            .unwrap_or((None, Vec::new()));
        let mut to_move = vec![founder_id];
        if let Some(sp) = spouse_opt {
            if world.person(sp).is_some_and(|p| p.alive && p.house_id == parent_hid) {
                to_move.push(sp);
            }
        }
        for c in kids {
            if world.person(c).is_some_and(|p| p.alive && p.house_id == parent_hid) {
                to_move.push(c);
            }
        }
        for pid in to_move {
            if let Some(p) = world.person_mut(pid) {
                p.house_id = new_hid;
                if let SocialRole::LandedNoble { house } = &mut p.role {
                    *house = new_hid;
                } else if let SocialRole::ImpoverishedGentry { house } = &mut p.role {
                    *house = new_hid;
                }
            }
        }
        let fname = world.full_name(founder_id);
        let ftile = world.town(ftown).map(|t| t.center);
        crate::chronicle::log_chronicle(
            world,
            ChronicleCategory::Dynasty,
            false,
            format!("{} founded Cadet Branch House {}", fname, cadet_name),
            format!(
                "With House {} flourishing across multiple towns, a cadet branch took root.",
                parent_name
            ),
            Some(ftown),
            ftile,
            vec![founder_id],
            None,
        );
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
    role: SocialRole,
    skills: crate::types::Skills,
    wealth: u32,
    prestige: i32,
    home_town: TownId,
) {
    match role {
        SocialRole::Commoner { .. } => {
            // Preserve a real working base (>= 45% of living adults) so cities always have farmers & laborers
            let (adults, commoners) = world
                .town(home_town)
                .map(|t| {
                    let mut a = 0usize;
                    let mut c = 0usize;
                    for &rid in &t.residents {
                        if let Some(rp) = world.person(rid) {
                            if rp.alive && rp.age >= 16 {
                                a += 1;
                                if matches!(rp.role, SocialRole::Commoner { .. }) {
                                    c += 1;
                                }
                            }
                        }
                    }
                    (a, c)
                })
                .unwrap_or((0, 0));
            let has_lib = world.town(home_town).is_some_and(|t| {
                t.buildings.iter().any(|bid| {
                    world
                        .buildings
                        .get(bid.index())
                        .is_some_and(|b| b.kind == BuildingKind::Library)
                })
            });
            let workforce_ok = adults < 8 || commoners * 100 >= adults * 48;
            if workforce_ok
                && (skills.crafting >= 48
                    || skills.trading >= 48
                    || (has_lib && skills.scholarship >= 44))
                && wealth >= 45
            {
                let craft = if has_lib && skills.scholarship >= skills.trading && skills.scholarship >= skills.crafting {
                    CraftKind::Scholar
                } else if skills.trading >= skills.crafting {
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
            BurgherRank::Apprentice
                if skills.crafting >= 35 || skills.trading >= 35 || skills.scholarship >= 35 =>
            {
                if let Some(p) = world.person_mut(pid) {
                    p.role = SocialRole::Burgher {
                        craft,
                        rank: BurgherRank::Journeyman,
                    };
                }
                let name = world.full_name(pid);
                let tname = world
                    .town(home_town)
                    .map(|t| t.name.clone())
                    .unwrap_or_default();
                let tile = world.town(home_town).map(|t| t.center);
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
                    Some(home_town),
                    tile,
                    vec![pid],
                    None,
                );
            }
            BurgherRank::Journeyman
                if (skills.crafting >= 62 || skills.trading >= 62 || skills.scholarship >= 62)
                    && wealth >= 85 =>
            {
                if let Some(p) = world.person_mut(pid) {
                    p.role = SocialRole::Burgher {
                        craft,
                        rank: BurgherRank::Master,
                    };
                    p.prestige += 30;
                }
                let tname = world
                    .town(home_town)
                    .map(|t| t.name.clone())
                    .unwrap_or_else(|| "town".to_string());
                push_unique_memory(
                    world,
                    pid,
                    format!("master_craft_{}_{}", craft.label(), world.clock.year),
                    format!("Earned Master rank as a {} in {}.", craft.label().to_lowercase(), tname),
                    None,
                    Some((crate::types::MemoryGroup::Personal, 6, "guild_master", false)),
                );
            }
            BurgherRank::Master | BurgherRank::Guildmaster if wealth >= 220 && prestige >= 55 => {
                let free_prop = world
                    .properties
                    .iter()
                    .find(|pr| pr.town_id == home_town && pr.owner_id.is_none())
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
                    let tname = world
                        .town(home_town)
                        .map(|t| t.name.clone())
                        .unwrap_or_else(|| "town".to_string());
                    push_unique_memory(
                        world,
                        pid,
                        format!("acquired_workshop_{}_{}", pr_id.0, world.clock.year),
                        format!("Acquired my own holding in {}.", tname),
                        None,
                        None,
                    );
                }
            }
            BurgherRank::Patrician if wealth >= 650 && prestige >= 200 => {
                // Strict medieval aristocracy cap: nobles <= 10% of living town pop (min 2) + 200g royal patent fee
                let (pop, nobles) = world
                    .town(home_town)
                    .map(|t| {
                        let mut p_cnt = 0usize;
                        let mut n_cnt = 0usize;
                        for &rid in &t.residents {
                            if let Some(rp) = world.person(rid) {
                                if rp.alive {
                                    p_cnt += 1;
                                    if matches!(
                                        rp.role,
                                        SocialRole::LandedNoble { .. } | SocialRole::Ruler { .. }
                                    ) {
                                        n_cnt += 1;
                                    }
                                }
                            }
                        }
                        (p_cnt, n_cnt)
                    })
                    .unwrap_or((0, 99));
                let noble_cap = (pop / 10).max(2);
                if nobles < noble_cap {
                    let paid = crate::economy::transfer_person_town_gold(world, pid, home_town, 200, true);
                    if paid >= 150 {
                        ennoble_commoner_founder(world, pid, home_town);
                    }
                }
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
    } else {
        if let Some(p) = world.person_mut(person_id) {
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
                    discovered_towns: Vec::new(),
        pending_proposal: None,
        target_realm: None,
                },
            };
        }
        crate::travel::register_field_traveler(world, person_id);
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
                discovered_towns: Vec::new(),
        pending_proposal: None,
        target_realm: None,
            },
        };
    }
    crate::travel::register_field_traveler(world, agent);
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
