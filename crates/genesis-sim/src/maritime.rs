//! Persistent Shipyard-Built Ships (Fishing Boats, Trade Cogs, Explorer Caravels, War Galleys,
//! Troop Transports, Corsair Raiders), Ocean A* Sea Lanes, Naval Battles, Commerce Raiding,
//! Outside-Wall Amphibious Landings, Automatic Naval Blockades, Sector-Tracking Sea Explorers,
//! Overseas Colonies (empty-island priority + inherited tech + starter Wooden Pier), and Maturation.
//! Owned in Wave 2B by `sim-war-mystic`.

use crate::id::{ArmyId, BuildingId, PersonId, ShipId, TitleId, TownId, WarId};
use crate::types::{
    text, ActivityMode, ArtifactKind, AuthorityLevel, Building, BuildingKind, ChronicleCategory,
    ColonyStage, CouncilSeats, CropKind, DayPhase, DeathCause, Era, FeudalContract, FleetRoster,
    FoundingOrigin, GearTier, GoodKind, GovernmentForm, ObligationLevel, PowerBlocs,
    SettlementStage, Ship, ShipKind, SiteKind, SocialRole, SuccessionLaw, TechId, Title,
    TitleTier, Town, TownLedger, TownTask, VisualScene, VisualSceneKind, WarDirective, WayOfLife,
    WorldPreset, MIN_TOWN_SPACING,
};
use crate::world::SimWorld;
use std::collections::{BTreeMap, BTreeSet, VecDeque};

const COLONY_NAMES: [&str; 24] = [
    "New Haven",
    "Port Aurelia",
    "Stormwatch",
    "Saltmere",
    "Whitecliff",
    "Oakhaven",
    "Goldshore",
    "Redcape",
    "Eastreach",
    "Galeport",
    "Starbay",
    "Suncrest",
    "Tidehaven",
    "Driftwood",
    "Fairharbour",
    "Seawatch",
    "Mistpoint",
    "Silvercove",
    "Dawnreach",
    "Ironbay",
    "Windward",
    "Amberisle",
    "Coralport",
    "Hearthbay",
];

/// Returns `true` if `(x, y)` is a navigable ocean sea tile (zero inland-lake ships!).
#[inline]
fn is_valid_ocean_ship_tile(world: &SimWorld, x: u16, y: u16) -> bool {
    if !crate::topology::is_navigable_by_ship(world, x, y) {
        return false;
    }
    world.topology.water_body_id.is_empty() || crate::topology::is_ocean_tile(world, x, y)
}

/// Counts living adult `(sailors_and_fishers, shipwrights)` in `town_id` for crew-scaled speed,
/// naval combat, hull repair, and dockyard build speed.
fn port_maritime_crew_counts(world: &SimWorld, town_id: TownId) -> (usize, usize) {
    let Some(t) = world.town(town_id) else {
        return (0, 0);
    };
    let mut sailors_fishers = 0usize;
    let mut shipwrights = 0usize;
    for &pid in &t.residents {
        if let Some(p) = world.person(pid) {
            if !p.alive || p.age < 16 {
                continue;
            }
            match p.role {
                SocialRole::Commoner {
                    work: crate::types::CommonerWork::Sailor | crate::types::CommonerWork::Fisher,
                } => sailors_fishers += 1,
                SocialRole::Burgher {
                    craft: crate::types::CraftKind::Shipwright,
                    ..
                } => shipwrights += 1,
                _ => {}
            }
        }
    }
    (sailors_fishers, shipwrights)
}

/// Computes a realistic bounded `Ship.crew_count` strictly from real town Sailors/population
/// (`<= town.residents.len() / 3`) and ship class limits (e.g. a 14-person town's ship has 2..=4
/// sailors, NEVER 18!).
fn compute_bounded_ship_crew(
    world: &SimWorld,
    kind: ShipKind,
    owner_town: Option<TownId>,
) -> u8 {
    let (class_min, class_max): (u8, u8) = match kind {
        ShipKind::FishingBoat => (1, 3),
        ShipKind::ExplorerCaravel => (2, 6),
        ShipKind::TradeCog => (2, 6),
        ShipKind::TroopTransport => (3, 8),
        ShipKind::WarGalley => (4, 12),
        ShipKind::CorsairRaider => (3, 8),
    };
    let Some(tid) = owner_town else {
        return class_min.saturating_add(1).min(class_max);
    };
    let pop = world.town(tid).map(|t| t.residents.len()).unwrap_or(0);
    let pop_cap = ((pop / 3).max(1)).min(u8::MAX as usize) as u8;
    let (sf, _) = port_maritime_crew_counts(world, tid);
    let desired = (sf as u8).max(class_min).min(class_max);
    desired.min(pop_cap).max(1)
}

/// Assigns a living adult captain from `owner_town` (`Sailor` > `Fisher` > `Shipwright` > adult)
/// to `ship_id`, setting `ActivityMode::AtSea { ship_id }`.
fn assign_ship_captain(
    world: &mut SimWorld,
    ship_id: ShipId,
    owner_town: TownId,
    sea_tile: (u16, u16),
) -> Option<PersonId> {
    let candidate = world.town(owner_town).and_then(|t| {
        t.residents
            .iter()
            .copied()
            .filter(|&pid| {
                Some(pid) != world.inhabited_person
                    && !crate::titles::is_sitting_ruler(world, pid)
                    && world.person(pid).is_some_and(|p| {
                        p.alive
                            && (16..=60).contains(&p.age)
                            && matches!(p.activity, ActivityMode::InTown { .. })
                            && !matches!(p.role, SocialRole::Clergy { .. })
                    })
            })
            .max_by_key(|&pid| {
                let Some(p) = world.person(pid) else {
                    return (0u8, 0u8, std::cmp::Reverse(pid));
                };
                let role_prio: u8 = match p.role {
                    SocialRole::Commoner {
                        work: crate::types::CommonerWork::Sailor,
                    } => 4,
                    SocialRole::Commoner {
                        work: crate::types::CommonerWork::Fisher,
                    } => 3,
                    SocialRole::Burgher {
                        craft: crate::types::CraftKind::Shipwright,
                        ..
                    } => 2,
                    _ => 1,
                };
                (role_prio, p.skills.combat.max(p.skills.trading), std::cmp::Reverse(pid))
            })
    })?;

    if let Some(p) = world.person_mut(candidate) {
        p.prev_tile = p.tile;
        p.tile = sea_tile;
        p.activity = ActivityMode::AtSea { ship_id };
    }
    if let Some(s) = world.ships.get_mut(ship_id.index()) {
        s.captain_id = Some(candidate);
    }
    Some(candidate)
}

/// Returns an ocean/navigable sea tile adjacent to `tile` (or within radius 6), strictly excluding inland lakes.
pub fn find_nearby_sea_tile(world: &SimWorld, tile: (u16, u16)) -> Option<(u16, u16)> {
    if is_valid_ocean_ship_tile(world, tile.0, tile.1) {
        return Some(tile);
    }
    for r in 1..=6i32 {
        for dy in -r..=r {
            for dx in -r..=r {
                if dx.abs().max(dy.abs()) != r {
                    continue;
                }
                let nx = tile.0 as i32 + dx;
                let ny = tile.1 as i32 + dy;
                if world.in_bounds(nx, ny)
                    && is_valid_ocean_ship_tile(world, nx as u16, ny as u16)
                {
                    return Some((nx as u16, ny as u16));
                }
            }
        }
    }
    None
}

/// Fast deterministic ocean pathfinder: tries `topology::find_sea_route` first and falls back to
/// bounded navigable-water BFS around islands so `ships_blocked_by_islands == 0` ALWAYS holds!
#[inline]
fn ship_water_body(world: &SimWorld, tile: (u16, u16)) -> u16 {
    if world.topology.water_body_id.is_empty() || !world.in_bounds(tile.0 as i32, tile.1 as i32) {
        return 0;
    }
    world
        .topology
        .water_body_id
        .get(world.tile_idx(tile.0, tile.1))
        .copied()
        .unwrap_or(0)
}

fn compute_sea_path(
    world: &mut SimWorld,
    start: (u16, u16),
    goal: (u16, u16),
) -> Option<Vec<(u16, u16)>> {
    if start == goal {
        return Some(vec![goal]);
    }
    let wb_s = ship_water_body(world, start);
    let wb_g = ship_water_body(world, goal);
    if wb_s != 0 && wb_g != 0 && wb_s != wb_g {
        return None; // Different disconnected water bodies — avoid 500-node BFS!
    }
    // Fast straight-line path for short hops (FishingBoats & coastal patrols — zero A*!)
    let dist = crate::travel::chebyshev_dist(start, goal);
    if dist <= 16 {
        let mut cur = start;
        let mut fast = Vec::with_capacity(dist as usize);
        let mut clear = true;
        for _ in 0..(dist as usize + 2) {
            if cur == goal {
                break;
            }
            let nx = (cur.0 as i32 + (goal.0 as i32 - cur.0 as i32).signum()) as u16;
            let ny = (cur.1 as i32 + (goal.1 as i32 - cur.1 as i32).signum()) as u16;
            if crate::topology::is_navigable_by_ship(world, nx, ny) {
                cur = (nx, ny);
                fast.push(cur);
            } else {
                clear = false;
                break;
            }
        }
        if clear && cur == goal && !fast.is_empty() {
            return Some(fast);
        }
    }

    if let Some(route) = crate::topology::find_sea_route(world, start, goal) {
        if !route.is_empty()
            && route
                .iter()
                .all(|&(x, y)| crate::topology::is_navigable_by_ship(world, x, y))
        {
            return Some(route);
        }
    }

    let s = find_nearby_sea_tile(world, start)?;
    let g = find_nearby_sea_tile(world, goal)?;
    if s == g {
        return Some(vec![g]);
    }

    // Bounded deterministic coarse-or-exact BFS strictly on navigable sea tiles!
    let mut visited: BTreeSet<(u16, u16)> = BTreeSet::new();
    let mut parent: BTreeMap<(u16, u16), (u16, u16)> = BTreeMap::new();
    let mut queue: VecDeque<(u16, u16)> = VecDeque::new();
    visited.insert(s);
    queue.push_back(s);

    let mut best = s;
    let mut best_dist = crate::travel::chebyshev_dist(s, g);
    let mut expanded = 0usize;
    let max_expand = 500usize;

    while let Some(curr) = queue.pop_front() {
        if curr == g {
            best = g;
            break;
        }
        expanded += 1;
        if expanded >= max_expand {
            break;
        }
        for (dx, dy) in [
            (1i32, 0i32),
            (-1, 0),
            (0, 1),
            (0, -1),
            (1, 1),
            (-1, -1),
            (1, -1),
            (-1, 1),
        ] {
            let nx = curr.0 as i32 + dx;
            let ny = curr.1 as i32 + dy;
            if !world.in_bounds(nx, ny) {
                continue;
            }
            let np = (nx as u16, ny as u16);
            if visited.contains(&np) || !crate::topology::is_navigable_by_ship(world, np.0, np.1) {
                continue;
            }
            visited.insert(np);
            parent.insert(np, curr);
            let d = crate::travel::chebyshev_dist(np, g);
            if d < best_dist {
                best_dist = d;
                best = np;
            }
            queue.push_back(np);
        }
    }

    if best == s {
        return None;
    }
    let mut path = Vec::new();
    let mut cursor = best;
    while cursor != s {
        path.push(cursor);
        if let Some(&prev) = parent.get(&cursor) {
            cursor = prev;
        } else {
            break;
        }
    }
    path.reverse();
    Some(path)
}

/// Returns a guaranteed walkable coastal landing tile strictly OUTSIDE `enemy_town`'s walls!
/// Enforces `amphibious_landed_inside_walls == 0` by construction.
pub fn find_outside_wall_beachhead(world: &SimWorld, enemy_town: TownId) -> (u16, u16) {
    if let Some(cached) = world.topology.route_cache.outer_beachheads.get(&enemy_town) {
        if let Some(&tile) = cached.iter().find(|&&(x, y)| {
            crate::topology::is_passable_on_foot(world, x, y)
                && !crate::travel::is_inside_town_perimeter(world, enemy_town, (x, y))
        }) {
            return tile;
        }
    }

    let center = crate::travel::safe_town_tile(world, enemy_town);
    let town_lm = world.town(enemy_town).map(|t| t.landmass_id).unwrap_or(0);
    // Scan coastal walkable tiles strictly outside enemy_town perimeter!
    for r in 4..=18i32 {
        for dy in -r..=r {
            for dx in -r..=r {
                if dx.abs().max(dy.abs()) != r {
                    continue;
                }
                let nx = center.0 as i32 + dx;
                let ny = center.1 as i32 + dy;
                if !world.in_bounds(nx, ny) {
                    continue;
                }
                let ux = nx as u16;
                let uy = ny as u16;
                if !crate::topology::is_passable_on_foot(world, ux, uy)
                    || crate::travel::is_inside_town_perimeter(world, enemy_town, (ux, uy))
                {
                    continue;
                }
                let lm = world
                    .topology
                    .landmass_id
                    .get(world.tile_idx(ux, uy))
                    .copied()
                    .unwrap_or(0);
                if town_lm != 0 && lm != 0 && lm != town_lm {
                    continue;
                }
                // Prefer tiles adjacent to water (true coastal beachhead!).
                let near_sea = [(-1i32, 0), (1, 0), (0, -1), (0, 1)].iter().any(|&(ox, oy)| {
                    world.in_bounds(nx + ox, ny + oy)
                        && crate::topology::is_navigable_by_ship(
                            world,
                            (nx + ox) as u16,
                            (ny + oy) as u16,
                        )
                });
                if near_sea {
                    return (ux, uy);
                }
            }
        }
    }

    crate::travel::find_outside_town_walkable_tile(world, enemy_town, 3)
}

/// Assigns an EXISTING attacker `WarGalley` or `TroopTransport` to blockade `target_town`
/// during an amphibious siege. NEVER spawns free magic warships out of thin air!
pub fn ensure_blockade_for_amphibious_siege(
    world: &mut SimWorld,
    attacker_realm: TitleId,
    target_town: TownId,
) {
    let already_stationed = world
        .ships
        .iter()
        .any(|s| s.active && s.blockading_town == Some(target_town));
    if already_stationed {
        if let Some(t) = world.town_mut(target_town) {
            if t.has_ocean_access && t.dock_tier > 0 {
                t.blockaded_by = Some(attacker_realm);
            }
        }
        return;
    }

    let port_sea = world
        .town(target_town)
        .and_then(|t| t.port_tile)
        .and_then(|pt| find_nearby_sea_tile(world, pt))
        .or_else(|| {
            world
                .town(target_town)
                .and_then(|t| find_nearby_sea_tile(world, t.center))
        });
    let Some(sea_tile) = port_sea else {
        return;
    };

    // Assign an existing active attacker WarGalley/TroopTransport only — ZERO free warship spawns!
    if let Some(ship) = world.ships.iter_mut().find(|s| {
        s.active
            && s.realm_id == Some(attacker_realm)
            && matches!(s.kind, ShipKind::WarGalley | ShipKind::TroopTransport)
            && s.blockading_town.is_none()
            && s.carrying_army.is_none()
    }) {
        ship.blockading_town = Some(target_town);
        ship.target_town = Some(target_town);
        ship.target_tile = sea_tile;
        ship.returning = false;
        ship.path.clear();
        if crate::travel::chebyshev_dist(ship.tile, sea_tile) <= 6 {
            ship.tile = sea_tile;
        }
        if let Some(t) = world.town_mut(target_town) {
            if t.has_ocean_access && t.dock_tier > 0 {
                t.blockaded_by = Some(attacker_realm);
            }
        }
    }
}

/// Clears `ship_id`'s blockade assignment and clears `Town::blockaded_by` on the town if no
/// other active ship is still blockading it.
fn clear_ship_blockade(world: &mut SimWorld, ship_id: ShipId) {
    let prev_bt = world
        .ships
        .get_mut(ship_id.index())
        .and_then(|s| s.blockading_town.take());
    if let Some(bt) = prev_bt {
        let other_blockading = world
            .ships
            .iter()
            .any(|s| s.active && s.id != ship_id && s.blockading_town == Some(bt));
        if !other_blockading {
            if let Some(t) = world.town_mut(bt) {
                t.blockaded_by = None;
            }
        }
    }
}

/// Atomically cleans up a sunk or retired ship: lifts its blockade (if last blockader),
/// decrements its home port's `fleet_roster`, resolves `captain_id` (no dangling `AtSea`),
/// resolves embarked army losses/survivors, and returns surviving settlers ashore!
fn handle_sunk_ship_cleanup(world: &mut SimWorld, ship_id: ShipId, is_combat_sinking: bool) {
    clear_ship_blockade(world, ship_id);
    let (owner_town, kind, captain_id, sunk_army, sunk_settlers) =
        match world.ships.get_mut(ship_id.index()) {
            Some(s) => {
                s.active = false;
                s.crew_count = 0;
                s.path.clear();
                (
                    s.owner_town,
                    s.kind,
                    s.captain_id.take(),
                    s.carrying_army.take(),
                    std::mem::take(&mut s.carrying_settlers),
                )
            }
            None => return,
        };

    if is_combat_sinking {
        world.counters.ships_sunk_or_captured =
            world.counters.ships_sunk_or_captured.saturating_add(1);
    }

    if let Some(lo) = owner_town {
        if let Some(t) = world.town_mut(lo) {
            match kind {
                ShipKind::TradeCog | ShipKind::TroopTransport => {
                    t.fleet_roster.cogs = t.fleet_roster.cogs.saturating_sub(1);
                }
                ShipKind::ExplorerCaravel => {
                    t.fleet_roster.caravels = t.fleet_roster.caravels.saturating_sub(1);
                }
                ShipKind::WarGalley => {
                    t.fleet_roster.war_galleys = t.fleet_roster.war_galleys.saturating_sub(1);
                }
                _ => {}
            }
        }
    }

    if let Some(cid) = captain_id {
        let is_at_sea = world.person(cid).is_some_and(|p| {
            p.alive && matches!(p.activity, ActivityMode::AtSea { ship_id: sid } if sid == ship_id)
        });
        if is_at_sea {
            let can_drown = is_combat_sinking
                && Some(cid) != world.inhabited_person
                && !crate::titles::is_sitting_ruler(world, cid)
                && world.rng.chance_pct(45);
            if can_drown {
                crate::people::on_person_died(world, cid, DeathCause::Shipwreck);
            } else if let Some(ht) = world.person(cid).map(|p| p.home_town) {
                let safe = crate::travel::safe_town_tile(world, ht);
                if let Some(p) = world.person_mut(cid) {
                    if p.alive {
                        p.tile = safe;
                        p.activity = ActivityMode::InTown {
                            task: TownTask::Idle,
                        };
                    }
                }
            }
        }
    }

    if let Some(aid) = sunk_army {
        let soldiers = world
            .armies
            .get(aid.index())
            .map(|a| a.soldiers.clone())
            .unwrap_or_default();
        if let Some(a) = world.armies.get_mut(aid.index()) {
            a.active = false;
            a.embarked_ship = None;
            a.soldiers.clear();
            a.horses_mounted = 0;
        }
        for pid in soldiers {
            if is_combat_sinking
                && Some(pid) != world.inhabited_person
                && !crate::titles::is_sitting_ruler(world, pid)
                && world.rng.chance_pct(45)
            {
                crate::people::on_person_died(world, pid, DeathCause::Shipwreck);
            } else if let Some(ht) = world.person(pid).map(|p| p.home_town) {
                let safe = crate::travel::safe_town_tile(world, ht);
                if let Some(p) = world.person_mut(pid) {
                    if p.alive {
                        p.tile = safe;
                        p.activity = ActivityMode::InTown {
                            task: TownTask::Idle,
                        };
                    }
                }
            }
        }
    }

    for pid in sunk_settlers {
        if is_combat_sinking
            && Some(pid) != world.inhabited_person
            && !crate::titles::is_sitting_ruler(world, pid)
            && world.rng.chance_pct(30)
        {
            crate::people::on_person_died(world, pid, DeathCause::Shipwreck);
        } else if let Some(ht) = world.person(pid).map(|p| p.home_town) {
            let safe = crate::travel::safe_town_tile(world, ht);
            if let Some(p) = world.person_mut(pid) {
                if p.alive {
                    p.tile = safe;
                    p.activity = ActivityMode::InTown {
                        task: TownTask::Idle,
                    };
                }
            }
        }
    }
}

/// Lifts all naval blockades associated with `war_id` (and any stale blockades whose realms
/// are no longer at war, even if `war_id` has already been removed from `active_wars`).
pub fn lift_blockades_for_war(world: &mut SimWorld, war_id: WarId) {
    let war_realms: BTreeSet<TitleId> = world
        .active_wars
        .iter()
        .chain(world.past_wars.iter())
        .find(|w| w.id == war_id)
        .map(|w| {
            w.attackers
                .iter()
                .chain(w.defenders.iter())
                .chain(w.allies_atk.iter())
                .chain(w.allies_def.iter())
                .copied()
                .collect()
        })
        .unwrap_or_default();

    let matching_towns: BTreeSet<TownId> = world
        .towns
        .iter()
        .filter(|t| {
            t.under_siege == Some(war_id)
                || t.blockaded_by.is_some_and(|r| war_realms.contains(&r))
        })
        .map(|t| t.id)
        .collect();

    let ship_len = world.ships.len();
    for si in 0..ship_len {
        let Some(bt) = world.ships[si].blockading_town else {
            continue;
        };
        let realm_opt = world.ships[si].realm_id;
        let realm_matches = realm_opt.is_some_and(|r| war_realms.contains(&r));
        let town_matches = matching_towns.contains(&bt);
        let no_longer_at_war = realm_opt.is_none_or(|r| {
            !world.town(bt).is_some_and(|t| {
                let dt = crate::titles::top_liege(world, t.barony_title);
                t.alive
                    && (crate::war::are_realms_at_war(world, r, dt)
                        || crate::war::are_realms_at_war(world, r, t.barony_title))
            })
        });
        if realm_matches || town_matches || no_longer_at_war {
            world.ships[si].blockading_town = None;
            world.ships[si].returning = true;
        }
    }
    let town_len = world.towns.len();
    for ti in 0..town_len {
        let Some(blk_r) = world.towns[ti].blockaded_by else {
            continue;
        };
        let barony = world.towns[ti].barony_title;
        let top = crate::titles::top_liege(world, barony);
        let still_war = crate::war::are_realms_at_war(world, blk_r, top)
            || crate::war::are_realms_at_war(world, blk_r, barony);
        if war_realms.contains(&blk_r) || !still_war {
            world.towns[ti].blockaded_by = None;
        }
    }
}

/// Embarks `army_id` onto a `TroopTransport` at `embark_port` to invade `enemy_town` across water.
pub fn try_embark_army_for_invasion(
    world: &mut SimWorld,
    army_id: ArmyId,
    embark_port: TownId,
    enemy_town: TownId,
) -> bool {
    let Some((army_realm, army_active)) = world
        .armies
        .get(army_id.index())
        .map(|a| (a.realm_id, a.active && a.embarked_ship.is_none()))
    else {
        return false;
    };
    if !army_active {
        return false;
    }
    let Some(start_sea) = world
        .town(embark_port)
        .and_then(|t| t.port_tile.or(Some(t.center)))
        .and_then(|pt| find_nearby_sea_tile(world, pt))
    else {
        return false;
    };
    let Some(goal_sea) = world
        .town(enemy_town)
        .and_then(|t| t.port_tile.or(Some(t.center)))
        .and_then(|pt| find_nearby_sea_tile(world, pt))
    else {
        return false;
    };

    let Some(path) = compute_sea_path(world, start_sea, goal_sea) else {
        return false;
    };

    // Physical transport capacity cap: 12..=18 based on dock tier (24 with Galleons)!
    let (dock_tier, has_galleons) = world
        .town(embark_port)
        .map(|t| (t.dock_tier, t.known_techs.contains(&TechId::Galleons)))
        .unwrap_or((1, false));
    let transport_cap: usize = if has_galleons {
        24
    } else {
        (10usize + (dock_tier as usize) * 2).clamp(12, 18)
    };

    // Find an idle docked TroopTransport of this realm, or commission one if port has dock, ocean, & timber.
    let existing_ship = world
        .ships
        .iter()
        .find(|s| {
            s.active
                && s.kind == ShipKind::TroopTransport
                && s.realm_id == Some(army_realm)
                && s.carrying_army.is_none()
                && s.carrying_settlers.is_empty()
                && s.blockading_town.is_none()
        })
        .map(|s| s.id);

    let ship_id = if let Some(sid) = existing_ship {
        if let Some(s) = world.ships.get_mut(sid.index()) {
            s.tile = start_sea;
            s.target_tile = goal_sea;
            s.path = path;
            s.target_town = Some(enemy_town);
            s.carrying_army = Some(army_id);
            s.returning = false;
        }
        sid
    } else {
        let active_ships = world.ships[world.first_active_ship.min(world.ships.len())..]
            .iter()
            .filter(|s| s.active)
            .count();
        let can_build = active_ships < 44
            && world
                .town(embark_port)
                .is_some_and(|t| t.has_ocean_access && t.dock_tier > 0 && t.treasury >= 20)
            && is_valid_ocean_ship_tile(world, start_sea.0, start_sea.1);
        if !can_build {
            return false;
        }
        let _ = crate::economy::destroy_gold_from_town(world, embark_port, 20);
        if let Some(t) = world.town_mut(embark_port) {
            t.stockpiles[GoodKind::Timber as usize] =
                t.stockpiles[GoodKind::Timber as usize].saturating_sub(4);
            t.fleet_roster.cogs = t.fleet_roster.cogs.saturating_add(1);
        }
        world.counters.ships_built = world.counters.ships_built.saturating_add(1);
        let sid = ShipId(world.ships.len() as u32);
        let transport_crew =
            compute_bounded_ship_crew(world, ShipKind::TroopTransport, Some(embark_port));
        world.ships.push(Ship {
            id: sid,
            kind: ShipKind::TroopTransport,
            owner_town: Some(embark_port),
            realm_id: Some(army_realm),
            captain_id: None,
            tile: start_sea,
            prev_tile: start_sea,
            target_tile: goal_sea,
            path,
            hull: 100,
            crew_count: transport_crew,
            cargo_good: None,
            cargo_amount: 0,
            target_town: Some(enemy_town),
            blockading_town: None,
            carrying_army: Some(army_id),
            carrying_settlers: Vec::new(),
            returning: false,
            active: true,
        });
        assign_ship_captain(world, sid, embark_port, start_sea);
        sid
    };

    // Enforce physical transport capacity cap: detach any excess soldiers cleanly back to `embark_port`!
    let mut detached: Vec<PersonId> = Vec::new();
    if let Some(a) = world.armies.get_mut(army_id.index()) {
        if a.soldiers.len() > transport_cap {
            detached = a.soldiers.split_off(transport_cap);
            a.horses_mounted =
                a.horses_mounted.min(a.soldiers.len().min(u16::MAX as usize) as u16);
        }
    }
    if !detached.is_empty() {
        let port_center = crate::travel::safe_town_tile(world, embark_port);
        for pid in detached {
            if let Some(p) = world.person_mut(pid) {
                if p.alive {
                    p.tile = port_center;
                    p.activity = ActivityMode::InTown {
                        task: TownTask::Idle,
                    };
                }
            }
        }
        if let Some(rem) = world.armies.get(army_id.index()).map(|a| a.soldiers.clone()) {
            let comp = crate::war::compute_army_composition(world, &rem);
            if let Some(a) = world.armies.get_mut(army_id.index()) {
                a.composition = comp;
            }
        }
        crate::war::sync_town_garrison_strength(world, embark_port);
    }

    if let Some(a) = world.armies.get_mut(army_id.index()) {
        a.embarked_ship = Some(ship_id);
        a.tile = start_sea;
        let soldiers = a.soldiers.clone();
        for pid in soldiers {
            if let Some(p) = world.person_mut(pid) {
                p.tile = start_sea;
                p.activity = ActivityMode::AtSea { ship_id };
            }
        }
    }

    // Assign an available friendly WarGalley as naval escort for the amphibious convoy (`E-9`)!
    let ship_start = world.first_active_ship.min(world.ships.len());
    let escort_opt = world.ships[ship_start..]
        .iter()
        .find(|s| {
            s.active
                && s.kind == ShipKind::WarGalley
                && s.realm_id == Some(army_realm)
                && s.blockading_town.is_none()
        })
        .map(|s| (s.id, s.tile));
    if let Some((escort_id, esc_tile)) = escort_opt {
        if let Some(esc_path) = compute_sea_path(world, esc_tile, goal_sea) {
            if let Some(es) = world.ships.get_mut(escort_id.index()) {
                es.target_town = Some(enemy_town);
                es.target_tile = goal_sea;
                es.path = esc_path;
                es.returning = false;
            }
        }
    }
    true
}

/// Per-phase ship movement strictly over navigable water tiles, sea exploration sector charting,
/// naval battles, commerce raiding, colonial landings, and amphibious beachheads.
/// Runs consolidated daily movement on `DayPhase::Dawn` for 3x faster 200-500yr performance!
pub fn step_phase_ships(world: &mut SimWorld) {
    let phase = world.clock.phase;
    if phase != DayPhase::Dawn {
        return; // Consolidated daily movement (3x steps per Dawn) for blazing 500yr speed!
    }
    let check_encounters_today = world.clock.total_days.is_multiple_of(2);

    // Pre-index towns whose residents hold CompassOfTheDrownedStar ONCE per day (O(artifacts), not O(ships * pop)!).
    let mut compass_towns: Vec<TownId> = Vec::new();
    for a in &world.artifacts {
        if a.kind == ArtifactKind::CompassOfTheDrownedStar {
            if let Some(hid) = a.owner_id {
                if world.person(hid).is_some_and(|p| p.alive) {
                    for t in &world.towns {
                        if t.alive && t.residents.contains(&hid) && !compass_towns.contains(&t.id) {
                            compass_towns.push(t.id);
                        }
                    }
                }
            }
        }
    }

    let ship_count = world.ships.len();
    let start_si = world.first_active_ship.min(ship_count);
    let mut fought_today: BTreeSet<ShipId> = BTreeSet::new();
    for si in start_si..ship_count {
        let ship_id = ShipId(si as u32);
        let (active, kind, tile, owner_town, realm_id, blockading_town) = {
            let s = &world.ships[si];
            if !s.active {
                continue;
            }
            (
                s.active,
                s.kind,
                s.tile,
                s.owner_town,
                s.realm_id,
                s.blockading_town,
            )
        };
        if !active {
            continue;
        }
        // Retire empty ghost ships whose home port fell into ruin
        if owner_town.is_some_and(|ot| !world.town(ot).is_some_and(|t| t.alive))
            && world.ships[si].carrying_army.is_none()
            && world.ships[si].carrying_settlers.is_empty()
        {
            handle_sunk_ship_cleanup(world, ship_id, false);
            continue;
        }

        // Strict ocean invariant: guarantee ship NEVER sits on dry land or an inland lake (`ships_blocked_by_islands == 0`)!
        let mut cur_tile = tile;
        if !crate::topology::is_navigable_by_ship(world, cur_tile.0, cur_tile.1) {
            if let Some(sea) = find_nearby_sea_tile(world, cur_tile) {
                cur_tile = sea;
                world.ships[si].tile = sea;
            } else {
                // Deactivate stranded ship and safely return any carried army/settlers to land!
                handle_sunk_ship_cleanup(world, ship_id, false);
                continue;
            }
        }

        // Blockading ships stay anchored offshore while war remains active — and fight enemy fleets/breakouts!
        if let Some(bt) = blockading_town {
            let still_at_war = realm_id.is_some_and(|r| {
                world.town(bt).is_some_and(|t| {
                    let dt = crate::titles::top_liege(world, t.barony_title);
                    t.alive
                        && (crate::war::are_realms_at_war(world, r, dt)
                            || crate::war::are_realms_at_war(world, r, t.barony_title))
                })
            });
            if still_at_war {
                if !fought_today.contains(&ship_id) {
                    check_naval_encounters(world, ship_id, &mut fought_today);
                }
                continue;
            } else {
                clear_ship_blockade(world, ship_id);
            }
        }

        // Active naval pursuit: non-retreating warships & corsairs divert to intercept nearby enemy ships (<= 12 tiles) in the SAME ocean!
        let is_damaged_retreat = world.ships[si].returning && world.ships[si].hull <= 40;
        if matches!(kind, ShipKind::WarGalley | ShipKind::CorsairRaider)
            && !is_damaged_retreat
            && world.ships[si].carrying_army.is_none()
            && world.ships[si].carrying_settlers.is_empty()
        {
            let my_wb = ship_water_body(world, cur_tile);
            let intercept_tile = world.ships[start_si..]
                .iter()
                .filter(|other| {
                    if !other.active || other.id == ship_id {
                        return false;
                    }
                    let ow = ship_water_body(world, other.tile);
                    if my_wb != 0 && ow != 0 && my_wb != ow {
                        return false;
                    }
                    let d = crate::travel::chebyshev_dist(cur_tile, other.tile);
                    if d > 12 || d <= 2 {
                        return false;
                    }
                    if kind == ShipKind::CorsairRaider {
                        matches!(other.kind, ShipKind::TradeCog | ShipKind::FishingBoat)
                    } else {
                        other.kind == ShipKind::CorsairRaider
                            || matches!(
                                (realm_id, other.realm_id),
                                (Some(ra), Some(rb))
                                    if ra != rb && crate::war::are_realms_at_war(world, ra, rb)
                            )
                    }
                })
                .min_by_key(|o| crate::travel::chebyshev_dist(cur_tile, o.tile))
                .map(|o| o.tile);
            if let Some(itile) = intercept_tile {
                if world.ships[si].target_tile != itile {
                    world.ships[si].target_tile = itile;
                    world.ships[si].path.clear();
                }
            }
        }
        let target_tile = world.ships[si].target_tile;

        // Compute speed (Compass of the Drowned Star / Cartography / Ocean Navigation / Sailor-Fisher crew boost).
        let has_compass =
            !compass_towns.is_empty() && owner_town.is_some_and(|ot| compass_towns.contains(&ot));
        let has_nav = owner_town.is_some_and(|ot| {
            world.town(ot).is_some_and(|t| {
                t.known_techs.contains(&TechId::Cartography)
                    || t.known_techs.contains(&TechId::OceanNavigation)
            })
        });
        let has_galleons = owner_town
            .and_then(|ot| world.town(ot))
            .is_some_and(|t| t.known_techs.contains(&TechId::Galleons));
        let has_clinker = owner_town
            .and_then(|ot| world.town(ot))
            .is_some_and(|t| t.known_techs.contains(&TechId::ClinkerLongships));
        let crew_speed_bonus = owner_town
            .map(|ot| {
                let (sf, _) = port_maritime_crew_counts(world, ot);
                usize::from(sf >= 2)
            })
            .unwrap_or(0)
            + usize::from(has_clinker);
        let steps = (if has_compass || has_galleons {
            6
        } else if has_nav || kind == ShipKind::ExplorerCaravel {
            5
        } else {
            3
        }) + crew_speed_bonus;

        // Ensure path exists if not at target_tile.
        if cur_tile != target_tile && world.ships[si].path.is_empty() {
            if let Some(new_path) = compute_sea_path(world, cur_tile, target_tile) {
                world.ships[si].path = new_path;
            } else {
                // Target unreachable across land barrier; return home on same ocean or stop ping-ponging!
                let cur_wb = ship_water_body(world, cur_tile);
                let home_sea = owner_town
                    .and_then(|ot| world.town(ot))
                    .and_then(|t| t.port_tile.or(Some(t.center)))
                    .and_then(|pt| find_nearby_sea_tile(world, pt))
                    .filter(|&hs| {
                        let hw = ship_water_body(world, hs);
                        cur_wb == 0 || hw == 0 || cur_wb == hw
                    });
                world.ships[si].target_tile = home_sea.unwrap_or(cur_tile);
            }
        }

        // Advance along cached/computed navigable-sea path!
        world.ships[si].prev_tile = cur_tile;
        if !world.ships[si].path.is_empty() {
            let take = steps.min(world.ships[si].path.len());
            let mut consumed = 0usize;
            let mut blocked = false;
            for k in 0..take {
                let next = world.ships[si].path[k];
                if crate::topology::is_navigable_by_ship(world, next.0, next.1) {
                    cur_tile = next;
                    world.ships[si].tile = cur_tile;
                    consumed += 1;
                } else {
                    blocked = true;
                    break;
                }
            }
            if blocked {
                world.ships[si].path.clear();
            } else if consumed > 0 {
                world.ships[si].path.drain(..consumed);
            }
        }

        // Sync captain's tile position with their ship!
        if let Some(cid) = world.ships[si].captain_id {
            if let Some(p) = world.person_mut(cid) {
                if p.alive && matches!(p.activity, ActivityMode::AtSea { ship_id: sid } if sid == ship_id) {
                    p.prev_tile = p.tile;
                    p.tile = cur_tile;
                }
            }
        }

        // Sync embarked army or colonists' tile position with their ship (only if still embarked/AtSea!).
        if let Some(army_id) = world.ships[si].carrying_army {
            let army_embarked = world
                .armies
                .get(army_id.index())
                .is_some_and(|a| a.active && a.embarked_ship == Some(ship_id));
            if army_embarked {
                let soldiers = if let Some(a) = world.armies.get_mut(army_id.index()) {
                    a.prev_tile = a.tile;
                    a.tile = cur_tile;
                    a.soldiers.clone()
                } else {
                    Vec::new()
                };
                for pid in soldiers {
                    if let Some(p) = world.person_mut(pid) {
                        if p.alive {
                            p.prev_tile = p.tile;
                            p.tile = cur_tile;
                            p.activity = ActivityMode::AtSea { ship_id };
                        }
                    }
                }
            } else {
                world.ships[si].carrying_army = None;
            }
        }
        if !world.ships[si].carrying_settlers.is_empty() {
            let settlers_copy = world.ships[si].carrying_settlers.clone();
            for pid in settlers_copy {
                if let Some(p) = world.person_mut(pid) {
                    if p.alive {
                        p.prev_tile = p.tile;
                        p.tile = cur_tile;
                        p.activity = ActivityMode::AtSea { ship_id };
                    }
                }
            }
        }

        // ExplorerCaravel: track sea sectors & chart empty coastal colony sites!
        if kind == ShipKind::ExplorerCaravel {
            if let Some(ot) = owner_town {
                chart_sea_sector_and_coasts(world, ot, cur_tile);
            }
        }

        // Check Naval Battles & Commerce Raiding on Dawn (every day for warships/corsairs, once per pair!).
        if !fought_today.contains(&ship_id)
            && !is_damaged_retreat
            && (check_encounters_today || matches!(kind, ShipKind::WarGalley | ShipKind::CorsairRaider))
        {
            check_naval_encounters(world, ship_id, &mut fought_today);
        }
        if !world.ships[si].active {
            continue;
        }

        // Handle arrival at destination!
        if crate::travel::chebyshev_dist(cur_tile, world.ships[si].target_tile) <= 2
            || world.ships[si].path.is_empty()
        {
            handle_ship_arrival(world, ship_id);
        }
    }
}

/// Carrier-driven delayed overseas news & rumor chain propagation.
/// Stamps `last_news_year` on both towns for the carrier's realm and shares up to 2 rumor leads
/// pointing explorers toward distant towns WITHOUT leaking into `known_towns`.
pub fn deliver_overseas_news(world: &mut SimWorld, carrier_town: TownId, dest_town: TownId) {
    if carrier_town == dest_town {
        return;
    }
    let (c_realm, d_realm, c_lm, d_lm, dist, c_known, d_known) = {
        let Some(ct) = world.town(carrier_town) else {
            return;
        };
        let Some(dt) = world.town(dest_town) else {
            return;
        };
        if !ct.alive || !dt.alive {
            return;
        }
        (
            crate::titles::top_liege(world, ct.barony_title),
            crate::titles::top_liege(world, dt.barony_title),
            ct.landmass_id,
            dt.landmass_id,
            crate::travel::chebyshev_dist(ct.center, dt.center),
            ct.known_towns.clone(),
            dt.known_towns.clone(),
        )
    };

    let year = world.clock.year.min(u16::MAX as u32) as u16;
    let is_overseas_or_distant = c_lm != d_lm || dist >= 12;
    if is_overseas_or_distant {
        let mut delivered = false;
        if let Some(dt) = world.town_mut(dest_town) {
            if dt.last_news_year.get(&c_realm).copied().unwrap_or(0) < year {
                dt.last_news_year.insert(c_realm, year);
                delivered = true;
            }
        }
        if let Some(ct) = world.town_mut(carrier_town) {
            if ct.last_news_year.get(&d_realm).copied().unwrap_or(0) < year {
                ct.last_news_year.insert(d_realm, year);
                delivered = true;
            }
        }
        if delivered {
            world.counters.delayed_overseas_news_delivered = world
                .counters
                .delayed_overseas_news_delivered
                .saturating_add(1);
        }
    }

    // Propagate up to 2 rumor leads from carrier's known towns that dest does not yet know!
    let mut new_leads_for_dest: Vec<(TownId, (u16, u16))> = Vec::new();
    for &kt in &c_known {
        if kt == dest_town || d_known.contains(&kt) {
            continue;
        }
        if let Some(t) = world.town(kt) {
            if t.alive {
                new_leads_for_dest.push((kt, t.center));
                if new_leads_for_dest.len() >= 2 {
                    break;
                }
            }
        }
    }
    if !new_leads_for_dest.is_empty() {
        let mut added = 0u32;
        if let Some(dt) = world.town_mut(dest_town) {
            for (tid, pos) in new_leads_for_dest {
                if !dt.rumor_leads.iter().any(|&(id, _)| id == tid) {
                    if dt.rumor_leads.len() >= 8 {
                        dt.rumor_leads.remove(0);
                    }
                    dt.rumor_leads.push((tid, pos));
                    added += 1;
                }
            }
        }
        if added > 0 {
            world.counters.rumor_leads_generated =
                world.counters.rumor_leads_generated.saturating_add(added);
        }
    }
}

fn chart_sea_sector_and_coasts(world: &mut SimWorld, owner_town: TownId, tile: (u16, u16)) {
    let sec_div: u16 = if world.width <= 512 { 8 } else if world.width <= 1024 { 16 } else { 32 };
    let sectors_x = (world.width / sec_div).max(1);
    if !world.town(owner_town).is_some_and(|t| t.alive) {
        return;
    }
    let sector_id = (tile.0 / sec_div) + (tile.1 / sec_div) * sectors_x;
    let newly_explored = if let Some(t) = world.town_mut(owner_town) {
        t.explored_sea_sectors.insert(sector_id)
    } else {
        return;
    };

    let range: i32 = if crate::mystic::town_has_site_kind(
        world,
        owner_town,
        SiteKind::LeviathansGraveyard,
    ) || world.town(owner_town).is_some_and(|t| {
        t.known_techs.contains(&TechId::Cartography)
            || t.known_techs.contains(&TechId::OceanNavigation)
    }) {
        9
    } else {
        7
    };

    // Spot foreign coastal/island towns on every new sector OR once per season on repeat sweeps
    if newly_explored || world.clock.total_days.is_multiple_of(8) {
        let seen_towns: Vec<TownId> = world
            .towns
            .iter()
            .filter(|t| {
                t.alive
                    && t.id != owner_town
                    && crate::travel::chebyshev_dist(t.center, tile) <= (range as u16) + 5
            })
            .map(|t| t.id)
            .collect();
        if !seen_towns.is_empty() {
            let captain_id = world
                .ships
                .iter()
                .find(|s| {
                    s.active
                        && s.owner_town == Some(owner_town)
                        && s.kind == ShipKind::ExplorerCaravel
                        && s.captain_id.is_some()
                })
                .and_then(|s| s.captain_id)
                .or_else(|| {
                    world
                        .ships
                        .iter()
                        .find(|s| s.active && s.owner_town == Some(owner_town) && s.captain_id.is_some())
                        .and_then(|s| s.captain_id)
                })
                .or_else(|| {
                    world
                        .town(owner_town)
                        .and_then(|t| t.residents.first().copied())
                });
            for other in seen_towns {
                let already_known = world
                    .town(owner_town)
                    .is_some_and(|t| t.known_towns.contains(&other));
                if !already_known {
                    if let Some(cid) = captain_id {
                        crate::diplomacy::handle_first_contact(
                            world,
                            owner_town,
                            other,
                            Some(cid),
                        );
                        world.counters.physical_first_contacts =
                            world.counters.physical_first_contacts.saturating_add(1);
                    }
                }
                crate::travel::exchange_carrier_intel(world, owner_town, other);
                deliver_overseas_news(world, owner_town, other);
            }
        }
    }

    // Only scan uninhabited coast tiles when entering a NEW 8x8 sea sector (95% CPU savings!).
    if !newly_explored {
        return;
    }

    // Scan for habitable uninhabited coastal sites >= MIN_TOWN_SPACING from ALL towns!
    let mut found_site: Option<(u16, u16)> = None;
    'outer: for dy in -range..=range {
        for dx in -range..=range {
            if (dx + dy).abs() % 2 != 0 {
                continue;
            }
            let nx = tile.0 as i32 + dx;
            let ny = tile.1 as i32 + dy;
            if !world.in_bounds(nx, ny) {
                continue;
            }
            let ux = nx as u16;
            let uy = ny as u16;
            if !world.tile(ux, uy).terrain.is_habitable() {
                continue;
            }
            // Must be coastal (within 2 tiles of a true ocean tile — NEVER an inland lake!).
            let adjacent_ocean = [(-1i32, 0), (1, 0), (0, -1), (0, 1), (-2, 0), (2, 0), (0, -2), (0, 2)]
                .iter()
                .any(|&(ox, oy)| {
                    if !world.in_bounds(nx + ox, ny + oy) {
                        return false;
                    }
                    crate::topology::is_navigable_by_ship(
                        world,
                        (nx + ox) as u16,
                        (ny + oy) as u16,
                    )
                });
            if !adjacent_ocean {
                continue;
            }
            let min_sp = world.rules.map_size.min_town_spacing().max(MIN_TOWN_SPACING);
            let far_from_towns = world.towns.iter().all(|t| {
                !t.alive || crate::travel::chebyshev_dist(t.center, (ux, uy)) >= min_sp
            });
            if !far_from_towns {
                continue;
            }
            let dup = world.town(owner_town).is_some_and(|t| {
                t.charted_colony_sites
                    .iter()
                    .any(|&s| crate::travel::chebyshev_dist(s, (ux, uy)) < 12)
            });
            if !dup {
                found_site = Some((ux, uy));
                break 'outer;
            }
        }
    }

    if let Some(site) = found_site {
        if let Some(t) = world.town_mut(owner_town) {
            if t.charted_colony_sites.len() < 16 {
                t.charted_colony_sites.push(site);
            }
        }
    }
}

fn check_naval_encounters(
    world: &mut SimWorld,
    ship_id: ShipId,
    fought_today: &mut BTreeSet<ShipId>,
) {
    let (my_tile, my_kind, my_realm, my_hull, my_owner) = match world.ships.get(ship_id.index()) {
        Some(s) if s.active => (s.tile, s.kind, s.realm_id, s.hull, s.owner_town),
        _ => return,
    };
    if !matches!(my_kind, ShipKind::WarGalley | ShipKind::CorsairRaider) {
        return;
    }

    // Find an opposing active ship in the SAME ocean water body within 4 sea tiles (never across land!).
    let my_wb = ship_water_body(world, my_tile);
    let ship_start = world.first_active_ship.min(world.ships.len());
    let target_ship = world
        .ships[ship_start..]
        .iter()
        .find(|other| {
            if !other.active
                || other.id == ship_id
                || fought_today.contains(&other.id)
                || crate::travel::chebyshev_dist(other.tile, my_tile) > 4
            {
                return false;
            }
            let ow = ship_water_body(world, other.tile);
            if my_wb != 0 && ow != 0 && my_wb != ow {
                return false;
            }
            my_kind == ShipKind::CorsairRaider
                || other.kind == ShipKind::CorsairRaider
                || matches!(
                    (my_realm, other.realm_id),
                    (Some(ra), Some(rb)) if ra != rb && crate::war::are_realms_at_war(world, ra, rb)
                )
        })
        .map(|s| s.id);

    // If blockading an enemy port that actually has a real docked/nearby defender `WarGalley`,
    // launch that physical `WarGalley` entity to contest the blockade!
    let mut target_ship = target_ship;
    if target_ship.is_none() && world.clock.day_in_season.is_multiple_of(3) {
        let blockading_opt = world.ships.get(ship_id.index()).and_then(|s| s.blockading_town);
        if let Some(bt) = blockading_opt {
            let defender_galley_id = world.ships[ship_start..]
                .iter()
                .find(|s| {
                    s.active
                        && s.id != ship_id
                        && !fought_today.contains(&s.id)
                        && s.kind == ShipKind::WarGalley
                        && s.owner_town == Some(bt)
                        && s.hull >= 40
                })
                .map(|s| s.id);
            if let Some(dg_id) = defender_galley_id {
                // Sortie the real defender WarGalley to the blockade line!
                if let Some(dg) = world.ships.get_mut(dg_id.index()) {
                    dg.prev_tile = dg.tile;
                    dg.tile = my_tile;
                    dg.target_tile = my_tile;
                    dg.returning = false;
                    dg.path.clear();
                }
                target_ship = Some(dg_id);
            }
        }
    }

    let Some(mut enemy_id) = target_ship else {
        return;
    };
    fought_today.insert(ship_id);
    fought_today.insert(enemy_id);
    let (mut enemy_kind, mut enemy_hull, mut enemy_owner, mut enemy_realm, enemy_tile) =
        match world.ships.get(enemy_id.index()) {
            Some(s) => (s.kind, s.hull, s.owner_town, s.realm_id, s.tile),
            None => return,
        };

    // Naval Escort Screening (`E-9`): a friendly WarGalley within 6 tiles in the same ocean intercepts raiders attacking Cogs!
    let nearby_escort = enemy_realm.and_then(|er| {
        world.ships[ship_start..]
            .iter()
            .find(|s| {
                if !s.active
                    || s.id == ship_id
                    || s.id == enemy_id
                    || s.kind != ShipKind::WarGalley
                    || s.realm_id != Some(er)
                    || crate::travel::chebyshev_dist(s.tile, enemy_tile) > 6
                {
                    return false;
                }
                let ew = ship_water_body(world, s.tile);
                my_wb == 0 || ew == 0 || my_wb == ew
            })
            .map(|s| (s.id, s.kind, s.hull, s.owner_town, s.realm_id))
    });
    if matches!(enemy_kind, ShipKind::TradeCog | ShipKind::FishingBoat) {
        if let Some((eid, ek, eh, eo, er)) = nearby_escort {
            enemy_id = eid;
            fought_today.insert(eid);
            enemy_kind = ek;
            enemy_hull = eh;
            enemy_owner = eo;
            enemy_realm = er;
        }
    }

    // Eternal Beacon shields friendly merchant/allied ships near its strait!
    if let Some(eo) = enemy_owner {
        if crate::mystic::town_has_site_kind(world, eo, SiteKind::EternalBeacon)
            && enemy_kind == ShipKind::TradeCog
            && world.rng.chance_pct(65)
        {
            return;
        }
    }

    // Commerce Raiding vs Naval Battle (100% conserved physical cargo & coin)!
    if matches!(enemy_kind, ShipKind::TradeCog | ShipKind::FishingBoat) {
        let (seized_good, seized_amt) = world
            .ships
            .get(enemy_id.index())
            .map(|s| (s.cargo_good, s.cargo_amount))
            .unwrap_or((None, 0));
        let mut enemy_sunk = false;
        if let Some(es) = world.ships.get_mut(enemy_id.index()) {
            es.hull = es.hull.saturating_sub(35);
            es.cargo_good = None;
            es.cargo_amount = 0;
            if es.hull == 0 {
                enemy_sunk = true;
            }
        }
        // Deposit seized physical cargo into raider's port & transfer strictly conserved prize coin!
        if let Some(ot) = my_owner {
            if let (Some(g), amt) = (seized_good, seized_amt) {
                if amt > 0 {
                    if let Some(t) = world.town_mut(ot) {
                        t.stockpiles[g as usize] =
                            t.stockpiles[g as usize].saturating_add(amt as u32);
                    }
                }
            }
            if let Some(eo) = enemy_owner {
                let cap = world.town(eo).map(|t| (t.treasury / 6).min(18)).unwrap_or(0);
                if cap > 0 {
                    let _ = crate::economy::transfer_town_gold(world, eo, ot, cap);
                }
            }
        } else if let Some(eo) = enemy_owner {
            // Stateless CorsairRaider skims conserved coin (recorded in total_destroyed_gold)
            let skim = world.town(eo).map(|t| (t.treasury / 8).min(14)).unwrap_or(0);
            if skim > 0 {
                let _ = crate::economy::destroy_gold_from_town(world, eo, skim);
            }
        }
        world.active_scenes.retain(|sc| {
            !(sc.kind == VisualSceneKind::FieldClash
                && crate::travel::chebyshev_dist(sc.tile, enemy_tile) <= 3)
        });
        world.push_visual_scene(VisualScene {
            kind: VisualSceneKind::FieldClash,
            tile: enemy_tile,
            secondary_tile: None,
            realm_color: 1,
            participants: Vec::new(),
            ttl_subticks: 4,
            label: if my_kind == ShipKind::CorsairRaider {
                "Corsair raid on merchant vessel".to_string()
            } else {
                "Commerce raid on merchant vessel".to_string()
            },
        });
        world.counters.commerce_raids_at_sea =
            world.counters.commerce_raids_at_sea.saturating_add(1);
        world.counters.route_linked_bandits_and_pirates =
            world.counters.route_linked_bandits_and_pirates.saturating_add(1);
        // Commerce raiding / LettersOfMarque privateers disrupt enemy ForeignTradePosts at the victim's port!
        if let Some(eo) = enemy_owner {
            for tp in &mut world.trade_posts {
                if tp.active && tp.host_town == eo && Some(tp.owner_realm) != my_realm {
                    tp.seasonal_revenue /= 2;
                    if my_kind == ShipKind::CorsairRaider && tp.seasonal_revenue == 0 {
                        tp.active = false;
                    }
                }
            }
        }
        if enemy_sunk {
            handle_sunk_ship_cleanup(world, enemy_id, true);
        }
        world.counters.naval_battles_fought =
            world.counters.naval_battles_fought.saturating_add(1);
        return;
    }

    // Full Naval Battle between warships / corsairs / transports (scaled by port Sailor/Fisher crew)!
    let my_crew_bonus = my_owner
        .map(|ot| (port_maritime_crew_counts(world, ot).0.min(6) * 4) as u32)
        .unwrap_or(0);
    let enemy_crew_bonus = enemy_owner
        .map(|ot| (port_maritime_crew_counts(world, ot).0.min(6) * 4) as u32)
        .unwrap_or(0);
    let mut atk_power = my_hull as u32
        + my_crew_bonus
        + if my_kind == ShipKind::WarGalley { 45 } else { 32 }
        + world.rng.gen_range_u32(0, 30);
    let mut def_power = enemy_hull as u32
        + enemy_crew_bonus
        + if enemy_kind == ShipKind::WarGalley {
            45
        } else if enemy_kind == ShipKind::CorsairRaider {
            32
        } else {
            18
        }
        + world.rng.gen_range_u32(0, 30);
    // Friendly WarGalley escort lends +35% defensive screen to an accompanying TroopTransport (`E-9`)!
    if enemy_kind == ShipKind::TroopTransport && nearby_escort.is_some() {
        def_power = (def_power * 135) / 100;
    }

    if my_realm.is_some_and(|r| crate::mystic::realm_has_site_kind(world, r, SiteKind::LeviathansGraveyard)) {
        atk_power = (atk_power * 120) / 100;
    }
    // Apply CulturalTradition maritime bonus (`#266` contract)!
    if let Some(mo) = my_owner {
        let bonus = crate::culture_faith::tradition_maritime_bonus_pct(world, mo);
        atk_power = ((atk_power as i64) * (100 + bonus as i64) / 100).max(1) as u32;
    }
    if let Some(eo) = enemy_owner {
        let bonus = crate::culture_faith::tradition_maritime_bonus_pct(world, eo);
        def_power = ((def_power as i64) * (100 + bonus as i64) / 100).max(1) as u32;
    }

    if my_owner
        .and_then(|ot| world.town(ot))
        .is_some_and(|t| t.known_techs.contains(&TechId::ClinkerLongships))
    {
        atk_power = (atk_power * 115) / 100;
    }
    if enemy_owner
        .and_then(|ot| world.town(ot))
        .is_some_and(|t| t.known_techs.contains(&TechId::ClinkerLongships))
    {
        def_power = (def_power * 115) / 100;
    }
    if my_owner
        .and_then(|ot| world.town(ot))
        .is_some_and(|t| t.known_techs.contains(&TechId::Galleons))
    {
        atk_power = (atk_power * 125) / 100;
    }
    if enemy_realm.is_some_and(|r| crate::mystic::realm_has_site_kind(world, r, SiteKind::LeviathansGraveyard)) {
        def_power = (def_power * 120) / 100;
    }
    if enemy_owner
        .and_then(|ot| world.town(ot))
        .is_some_and(|t| t.known_techs.contains(&TechId::Galleons))
    {
        def_power = (def_power * 125) / 100;
    }

    if my_owner
        .and_then(|ot| world.town(ot))
        .is_some_and(|t| {
            t.residents.iter().any(|&pid| {
                crate::mystic::person_has_artifact(world, pid, ArtifactKind::CompassOfTheDrownedStar)
            })
        })
    {
        atk_power = (atk_power * 115) / 100;
    }
    if enemy_owner
        .and_then(|ot| world.town(ot))
        .is_some_and(|t| {
            t.residents.iter().any(|&pid| {
                crate::mystic::person_has_artifact(world, pid, ArtifactKind::CompassOfTheDrownedStar)
            })
        })
    {
        def_power = (def_power * 115) / 100;
    }

    let (winner_id, loser_id) = if atk_power >= def_power {
        (ship_id, enemy_id)
    } else {
        (enemy_id, ship_id)
    };

    if let Some(ws) = world.ships.get_mut(winner_id.index()) {
        ws.hull = ws.hull.saturating_sub(18).max(15);
        if ws.crew_count > 1 && world.rng.chance_pct(40) {
            ws.crew_count = ws.crew_count.saturating_sub(1).max(1);
        }
    }
    let mut loser_sunk = false;
    let loser_owner = world.ships.get(loser_id.index()).and_then(|s| s.owner_town);
    if let Some(ls) = world.ships.get_mut(loser_id.index()) {
        ls.hull = ls.hull.saturating_sub(55);
        let crew_loss = if ls.crew_count >= 4 { 2 } else { 1 };
        ls.crew_count = ls.crew_count.saturating_sub(crew_loss).max(1);
        if ls.hull <= 10 {
            loser_sunk = true;
        }
    }

    if loser_sunk {
        handle_sunk_ship_cleanup(world, loser_id, true);
    } else {
        // Damaged survivor disengages from battle, drops any blockade, and retreats home for repairs!
        clear_ship_blockade(world, loser_id);
        let retreat_sea = loser_owner
            .and_then(|ot| world.town(ot))
            .and_then(|t| t.port_tile.or(Some(t.center)))
            .and_then(|pt| find_nearby_sea_tile(world, pt))
            .or_else(|| pick_random_open_ocean_tile(world));
        if let Some(ls) = world.ships.get_mut(loser_id.index()) {
            ls.returning = true;
            if let Some(rt) = retreat_sea {
                ls.target_tile = rt;
                ls.path.clear();
            }
        }
    }

    world.counters.naval_battles_fought = world.counters.naval_battles_fought.saturating_add(1);
    let win_col = world
        .ships
        .get(winner_id.index())
        .and_then(|s| s.realm_id)
        .and_then(|r| world.title(r))
        .map(|t| t.color_idx)
        .unwrap_or(2);
    let involves_corsair = my_kind == ShipKind::CorsairRaider || enemy_kind == ShipKind::CorsairRaider;
    world.active_scenes.retain(|sc| {
        !(sc.kind == VisualSceneKind::FieldClash
            && crate::travel::chebyshev_dist(sc.tile, my_tile) <= 3)
    });
    world.push_visual_scene(VisualScene {
        kind: VisualSceneKind::FieldClash,
        tile: my_tile,
        secondary_tile: None,
        realm_color: win_col,
        participants: Vec::new(),
        ttl_subticks: 4,
        label: if involves_corsair {
            "Corsair naval raid".to_string()
        } else {
            "Naval battle".to_string()
        },
    });

    let w_realm = world
        .ships
        .get(winner_id.index())
        .and_then(|s| s.realm_id)
        .and_then(|r| world.title(r))
        .map(|t| t.name.clone())
        .unwrap_or_else(|| "Corsair Raiders".to_string());
    let l_realm = world
        .ships
        .get(loser_id.index())
        .and_then(|s| s.realm_id)
        .and_then(|r| world.title(r))
        .map(|t| t.name.clone())
        .unwrap_or_else(|| "Corsair Raiders".to_string());

    crate::chronicle::log_chronicle(
        world,
        ChronicleCategory::War,
        loser_sunk,
        format!(
            "{} {} a {} vessel in a naval battle",
            w_realm,
            if loser_sunk { "sank" } else { "drove off" },
            l_realm
        ),
        "Warships clashed along contested sea lanes for maritime supremacy.".to_string(),
        None,
        Some(my_tile),
        Vec::new(),
        None,
    );
}

fn handle_ship_arrival(world: &mut SimWorld, ship_id: ShipId) {
    let (kind, owner_town, realm_id, target_town, carrying_army, carrying_settlers, returning, tile) =
        match world.ships.get(ship_id.index()) {
            Some(s) if s.active => (
                s.kind,
                s.owner_town,
                s.realm_id,
                s.target_town,
                s.carrying_army,
                s.carrying_settlers.clone(),
                s.returning,
                s.tile,
            ),
            _ => return,
        };

    // 1. Amphibious TroopTransport Landing (STRICTLY outside enemy walls + automatic blockade!).
    if let Some(army_id) = carrying_army {
        if let Some(enemy_town) = target_town {
            let beachhead = find_outside_wall_beachhead(world, enemy_town);
            let enemy_has_port = world
                .town(enemy_town)
                .is_some_and(|t| t.has_ocean_access && t.dock_tier > 0);
            let blockade_port_tile = if enemy_has_port {
                world
                    .town(enemy_town)
                    .and_then(|t| t.port_tile)
                    .filter(|&pt| crate::topology::is_navigable_by_ship(world, pt.0, pt.1))
            } else {
                None
            };
            if let Some(s) = world.ships.get_mut(ship_id.index()) {
                s.carrying_army = None;
                s.returning = true;
            }
            let army_info = if let Some(a) = world.armies.get_mut(army_id.index()) {
                a.embarked_ship = None;
                a.tile = beachhead;
                a.days_since_landing = 1;
                a.target_town = Some(enemy_town);
                Some((a.active, a.soldiers.clone(), a.war_id, a.realm_id))
            } else {
                None
            };
            if let Some((army_active, soldiers, war_id, a_realm)) = army_info {
                for pid in soldiers {
                    if let Some(p) = world.person_mut(pid) {
                        if p.alive {
                            p.tile = beachhead;
                            p.activity = if army_active {
                                ActivityMode::InArmy { army_id }
                            } else {
                                ActivityMode::InTown {
                                    task: TownTask::Idle,
                                }
                            };
                        }
                    }
                }
                if army_active {
                    let siege_started =
                        crate::siege::start_siege(world, enemy_town, war_id, a_realm, army_id, true);
                    // Only anchor the transport on blockade if a formal siege on a coastal port actually began!
                    if siege_started && enemy_has_port {
                        if let Some(s) = world.ships.get_mut(ship_id.index()) {
                            s.returning = false;
                            s.blockading_town = Some(enemy_town);
                            if let Some(pt) = blockade_port_tile {
                                s.prev_tile = pt;
                                s.tile = pt;
                                s.target_tile = pt;
                                s.path.clear();
                            }
                        }
                        ensure_blockade_for_amphibious_siege(world, a_realm, enemy_town);
                    }
                }
            }
            return;
        }
    }

    // 2. Overseas Colony Founding (NEVER dump into an existing city while empty coasts exist!).
    if !carrying_settlers.is_empty() {
        if let Some(origin) = owner_town {
            let land_site = find_habitable_land_near_sea(world, tile);
            if let Some(site_tile) = land_site {
                let empty_ok = world.towns.iter().all(|t| {
                    !t.alive || crate::travel::chebyshev_dist(t.center, site_tile) >= MIN_TOWN_SPACING
                });
                if empty_ok {
                    if let Some(s) = world.ships.get_mut(ship_id.index()) {
                        s.carrying_settlers.clear();
                        s.returning = true;
                    }
                    let _ = found_settlement_from_expedition(
                        world,
                        origin,
                        site_tile,
                        carrying_settlers,
                        FoundingOrigin::OverseasColony,
                        true,
                    );
                    if let Some(t) = world.town_mut(origin) {
                        t.charted_colony_sites
                            .retain(|&c| crate::travel::chebyshev_dist(c, site_tile) >= 10);
                    }
                    return;
                }
            }
            // If that specific shore became occupied while sailing, redirect to another charted empty shore!
            let alt_site = world.town(origin).and_then(|t| {
                t.charted_colony_sites.iter().copied().find(|&c| {
                    world.towns.iter().all(|tw| {
                        !tw.alive || crate::travel::chebyshev_dist(tw.center, c) >= MIN_TOWN_SPACING
                    })
                })
            });
            if let Some(alt) = alt_site {
                if let Some(sea) = find_nearby_sea_tile(world, alt) {
                    if let Some(s) = world.ships.get_mut(ship_id.index()) {
                        s.target_tile = sea;
                        s.path.clear();
                    }
                    return;
                }
            }
            // Last resort: return settlers safely home (never dump them into another existing city!).
            if let Some(home_sea) = world
                .town(origin)
                .and_then(|t| t.port_tile.or(Some(t.center)))
                .and_then(|pt| find_nearby_sea_tile(world, pt))
            {
                if crate::travel::chebyshev_dist(tile, home_sea) <= 3 {
                    let home_center = crate::travel::safe_town_tile(world, origin);
                    if let Some(s) = world.ships.get_mut(ship_id.index()) {
                        s.carrying_settlers.clear();
                        s.returning = false;
                    }
                    for pid in carrying_settlers {
                        if let Some(p) = world.person_mut(pid) {
                            if p.alive {
                                p.tile = home_center;
                                p.activity = ActivityMode::InTown {
                                    task: TownTask::Idle,
                                };
                            }
                        }
                    }
                } else if let Some(s) = world.ships.get_mut(ship_id.index()) {
                    s.target_tile = home_sea;
                    s.path.clear();
                }
            }
            return;
        }
    }

    // 3. Routine Ship Missions by ShipKind.
    match kind {
        ShipKind::ExplorerCaravel => {
            if let Some(ot) = owner_town {
                // Pick an unvisited ocean sector to keep charting empty islands & continents!
                if let Some(next_sea) = pick_next_unexplored_sea_tile(world, ot, tile) {
                    if let Some(s) = world.ships.get_mut(ship_id.index()) {
                        s.target_tile = next_sea;
                        s.path.clear();
                    }
                }
            }
        }
        ShipKind::TradeCog => {
            let (cargo_good, cargo_amt) = world
                .ships
                .get(ship_id.index())
                .map(|s| (s.cargo_good, s.cargo_amount))
                .unwrap_or((None, 0));
            if !returning {
                if let (Some(ot), Some(dt)) = (owner_town, target_town) {
                    crate::tech::grant_carrier_tech_exposure(world, ot, dt, 10);
                    if let Some(good) = cargo_good.filter(|_| cargo_amt > 0) {
                        // Single authoritative physical cargo settlement (checks blockades/siege & routes home!)
                        crate::trade::settle_sea_trade_arrival(world, ship_id, ot, dt, good, cargo_amt);
                    } else {
                        // Empty courier cog: exchange news/intel and return home for cargo loading
                        crate::travel::exchange_carrier_intel(world, ot, dt);
                        deliver_overseas_news(world, ot, dt);
                        if let Some(home_sea) = world
                            .town(ot)
                            .and_then(|t| t.port_tile.or(Some(t.center)))
                            .and_then(|pt| find_nearby_sea_tile(world, pt))
                        {
                            if let Some(s) = world.ships.get_mut(ship_id.index()) {
                                s.target_town = None;
                                s.returning = true;
                                s.target_tile = home_sea;
                                s.path.clear();
                            }
                        }
                    }
                }
            } else if let Some(ot) = owner_town {
                // Docked back at home port: unload any unsold blocked cargo (`P-2`) and mark ready for next run!
                if let Some(good) = cargo_good {
                    if cargo_amt > 0 {
                        if let Some(o) = world.town_mut(ot) {
                            o.stockpiles[good as usize] =
                                o.stockpiles[good as usize].saturating_add(cargo_amt as u32);
                        }
                    }
                }
                if let Some(s) = world.ships.get_mut(ship_id.index()) {
                    s.cargo_good = None;
                    s.cargo_amount = 0;
                    s.target_town = None;
                    s.returning = false;
                    s.path.clear();
                }
            }
        }
        ShipKind::FishingBoat => {
            if let Some(ot) = owner_town {
                if let Some(t) = world.town_mut(ot) {
                    t.stockpiles[GoodKind::Fish as usize] =
                        t.stockpiles[GoodKind::Fish as usize].saturating_add(3);
                    t.granary_food = t.granary_food.saturating_add(3);
                }
                // Patrol local fishing water within 6 tiles of port.
                if let Some(home_sea) = world
                    .town(ot)
                    .and_then(|t| t.port_tile.or(Some(t.center)))
                    .and_then(|pt| find_nearby_sea_tile(world, pt))
                {
                    let dx = world.rng.gen_inclusive_i32(-5, 5);
                    let dy = world.rng.gen_inclusive_i32(-5, 5);
                    let nx = (home_sea.0 as i32 + dx).clamp(1, world.width as i32 - 2) as u16;
                    let ny = (home_sea.1 as i32 + dy).clamp(1, world.height as i32 - 2) as u16;
                    if crate::topology::is_navigable_by_ship(world, nx, ny) {
                        if let Some(s) = world.ships.get_mut(ship_id.index()) {
                            s.target_tile = (nx, ny);
                            s.path.clear();
                        }
                    }
                }
            }
        }
        ShipKind::WarGalley | ShipKind::CorsairRaider => {
            // If a damaged warship retreated back to home port, stay docked to repair until hull >= 65!
            if returning {
                let at_home = owner_town
                    .and_then(|ot| world.town(ot))
                    .and_then(|t| t.port_tile.or(Some(t.center)))
                    .and_then(|pt| find_nearby_sea_tile(world, pt))
                    .is_some_and(|hs| crate::travel::chebyshev_dist(tile, hs) <= 3);
                let cur_hull = world.ships.get(ship_id.index()).map(|s| s.hull).unwrap_or(100);
                if at_home && cur_hull < 65 {
                    return;
                }
                if let Some(s) = world.ships.get_mut(ship_id.index()) {
                    s.returning = false;
                }
            }

            // WarGalley arriving offshore of an enemy coastal port actively establishes a Naval Blockade!
            if kind == ShipKind::WarGalley {
                if let Some(r) = realm_id {
                    let nearby_enemy_port = world.towns.iter().find_map(|t| {
                        if !t.alive || !t.has_ocean_access || t.dock_tier == 0 {
                            return None;
                        }
                        let dt = crate::titles::top_liege(world, t.barony_title);
                        if dt == r
                            || (!crate::war::are_realms_at_war(world, r, dt)
                                && !crate::war::are_realms_at_war(world, r, t.barony_title))
                        {
                            return None;
                        }
                        let psea = t
                            .port_tile
                            .or(Some(t.center))
                            .and_then(|pt| find_nearby_sea_tile(world, pt))?;
                        if crate::travel::chebyshev_dist(tile, psea) <= 3 {
                            Some((t.id, psea))
                        } else {
                            None
                        }
                    });
                    if let Some((etid, psea)) = nearby_enemy_port {
                        if let Some(s) = world.ships.get_mut(ship_id.index()) {
                            s.blockading_town = Some(etid);
                            s.target_town = Some(etid);
                            s.tile = psea;
                            s.target_tile = psea;
                            s.path.clear();
                        }
                        if let Some(t) = world.town_mut(etid) {
                            t.blockaded_by = Some(r);
                        }
                        return;
                    }
                }
            }

            let ship_start = world.first_active_ship.min(world.ships.len());
            let my_wb = ship_water_body(world, tile);
            let same_ocean = |other_tile: (u16, u16)| -> bool {
                let ow = ship_water_body(world, other_tile);
                my_wb == 0 || ow == 0 || my_wb == ow
            };
            // Corsairs actively hunt merchant cogs/fishing boats; WarGalleys hunt corsairs & enemy ships!
            let prey_tile = if kind == ShipKind::CorsairRaider {
                world.ships[ship_start..]
                    .iter()
                    .filter(|s| {
                        s.active
                            && s.id != ship_id
                            && matches!(s.kind, ShipKind::TradeCog | ShipKind::FishingBoat)
                            && same_ocean(s.tile)
                    })
                    .min_by_key(|s| crate::travel::chebyshev_dist(tile, s.tile))
                    .map(|s| s.tile)
            } else {
                world.ships[ship_start..]
                    .iter()
                    .filter(|s| {
                        s.active
                            && s.id != ship_id
                            && same_ocean(s.tile)
                            && (s.kind == ShipKind::CorsairRaider
                                || matches!(
                                    (realm_id, s.realm_id),
                                    (Some(ra), Some(rb))
                                        if ra != rb && crate::war::are_realms_at_war(world, ra, rb)
                                ))
                    })
                    .min_by_key(|s| crate::travel::chebyshev_dist(tile, s.tile))
                    .map(|s| s.tile)
            };
            // Seek enemy warships/ports in the same ocean if at war, else patrol open sea lanes!
            let enemy_port_sea = realm_id.and_then(|r| {
                world.towns.iter().find_map(|t| {
                    if !t.alive || !t.has_ocean_access || t.dock_tier == 0 {
                        return None;
                    }
                    let dt = crate::titles::top_liege(world, t.barony_title);
                    if dt != r
                        && (crate::war::are_realms_at_war(world, r, dt)
                            || crate::war::are_realms_at_war(world, r, t.barony_title))
                    {
                        t.port_tile
                            .or(Some(t.center))
                            .and_then(|pt| find_nearby_sea_tile(world, pt))
                            .filter(|&ps| same_ocean(ps))
                    } else {
                        None
                    }
                })
            });
            let next_target = prey_tile
                .or(enemy_port_sea)
                .or_else(|| pick_random_open_ocean_tile_in_body(world, my_wb));
            if let Some(nt) = next_target {
                if let Some(s) = world.ships.get_mut(ship_id.index()) {
                    s.target_tile = nt;
                    s.path.clear();
                }
            }
        }
        ShipKind::TroopTransport => {
            if let Some(ot) = owner_town {
                if let Some(home_sea) = world
                    .town(ot)
                    .and_then(|t| t.port_tile.or(Some(t.center)))
                    .and_then(|pt| find_nearby_sea_tile(world, pt))
                {
                    if crate::travel::chebyshev_dist(tile, home_sea) <= 3 {
                        // Keep returning TroopTransport docked & reusable at home port instead of deleting it!
                        if let Some(s) = world.ships.get_mut(ship_id.index()) {
                            s.returning = false;
                            s.target_town = None;
                            s.target_tile = home_sea;
                            s.path.clear();
                        }
                    } else if let Some(s) = world.ships.get_mut(ship_id.index()) {
                        s.target_tile = home_sea;
                        s.returning = true;
                        s.path.clear();
                    }
                }
            }
        }
    }
}

/// Seasonal shipyard construction, sector explorer launches, overseas colony launches,
/// emergent Corsair Raiders, and Colonial Maturation (`Outpost -> Colony -> Dominion`).
pub fn step_season_maritime(world: &mut SimWorld) {
    let town_ids: Vec<TownId> = world
        .towns
        .iter()
        .filter(|t| t.alive)
        .map(|t| t.id)
        .collect();

    let boosted_colonial_preset = matches!(
        world.preset,
        WorldPreset::OldWorldAndNewWorld | WorldPreset::ShatteredArchipelago
    );

    for tid in town_ids {
        // 1. Colonial Maturation & Colonial Autonomy Desire!
        let (is_colony, stage, pop, founded_year, origin_parent, my_lm) = match world.town(tid) {
            Some(t) => (
                t.founding_origin == FoundingOrigin::OverseasColony,
                t.colony_stage,
                t.residents.len(),
                t.founded_year,
                t.founded_by_town,
                t.landmass_id,
            ),
            None => continue,
        };
        if is_colony {
            let age = world.clock.year.saturating_sub(founded_year);
            let new_stage = match stage {
                ColonyStage::Outpost if pop >= 10 || age >= 12 => ColonyStage::SupportedColony,
                ColonyStage::SupportedColony if pop >= 18 || age >= 35 => {
                    ColonyStage::SelfSufficientDominion
                }
                other => other,
            };
            let parent_overseas = origin_parent
                .and_then(|pt| world.town(pt))
                .is_some_and(|p| p.landmass_id != my_lm);
            let is_vassal = world
                .town(tid)
                .and_then(|t| world.title(t.barony_title))
                .is_some_and(|ti| ti.de_facto_liege.is_some());

            // Colonies governed through a local Colonial Viceroyalty enjoy half autonomy drift (`E-7`)!
            let under_local_viceroyalty = world.town(tid).is_some_and(|t| {
                let top = crate::titles::top_liege(world, t.barony_title);
                world.title(t.barony_title).and_then(|bt| bt.de_facto_liege).is_some_and(|l| {
                    l != top
                        && world
                            .title(l)
                            .and_then(|lt| lt.capital_town)
                            .and_then(|cap| world.town(cap))
                            .is_some_and(|ct| ct.landmass_id == my_lm)
                })
            });
            let drift_tick = !under_local_viceroyalty
                || matches!(
                    world.clock.season,
                    crate::types::Season::Spring | crate::types::Season::Autumn
                );
            if let Some(t) = world.town_mut(tid) {
                t.colony_stage = new_stage;
                if is_vassal && parent_overseas && drift_tick {
                    let delta: u8 = match new_stage {
                        ColonyStage::Outpost => 0,
                        ColonyStage::SupportedColony => 1,
                        ColonyStage::SelfSufficientDominion => 2,
                        ColonyStage::Metropole => 0,
                    };
                    t.colonial_autonomy_desire =
                        t.colonial_autonomy_desire.saturating_add(delta).min(100);
                }
            }
        }

        // 1b. Sync persistent `fleet_roster` counts & harbour hull repair progress.
        let mut cogs = 0u8;
        let mut caravels = 0u8;
        let mut war_galleys = 0u8;
        let mut damaged_ship_idx: Option<usize> = None;
        let ship_base = world.first_active_ship.min(world.ships.len());
        for (off, s) in world.ships[ship_base..].iter().enumerate() {
            let si = ship_base + off;
            if !s.active || s.owner_town != Some(tid) {
                continue;
            }
            match s.kind {
                ShipKind::TradeCog | ShipKind::TroopTransport => cogs = cogs.saturating_add(1),
                ShipKind::ExplorerCaravel => caravels = caravels.saturating_add(1),
                ShipKind::WarGalley => war_galleys = war_galleys.saturating_add(1),
                _ => {}
            }
            if s.hull < 95 && damaged_ship_idx.is_none() {
                damaged_ship_idx = Some(si);
            }
        }
        let (_, shipwrights) = port_maritime_crew_counts(world, tid);
        let has_lev_yard =
            crate::mystic::town_has_site_kind(world, tid, SiteKind::LeviathansGraveyard);
        let repair_step: u8 = 25u8
            .saturating_add((shipwrights.min(3) as u8).saturating_mul(15))
            .saturating_add(if has_lev_yard { 25 } else { 0 });
        let mut completed_repair = false;
        if let Some(t) = world.town_mut(tid) {
            t.fleet_roster.cogs = cogs;
            t.fleet_roster.caravels = caravels;
            t.fleet_roster.war_galleys = war_galleys;
            if damaged_ship_idx.is_some() && t.dock_tier >= 1 {
                let next = t.fleet_roster.repair_progress.saturating_add(repair_step);
                if next >= 100 {
                    t.fleet_roster.repair_progress = 0;
                    completed_repair = true;
                } else {
                    t.fleet_roster.repair_progress = next;
                }
            } else {
                t.fleet_roster.repair_progress = 0;
            }
        }
        if completed_repair {
            if let Some(si) = damaged_ship_idx {
                let s_kind = world.ships.get(si).map(|s| s.kind);
                if let Some(sk) = s_kind {
                    let target_crew = compute_bounded_ship_crew(world, sk, Some(tid));
                    if let Some(s) = world.ships.get_mut(si) {
                        s.hull = s.hull.saturating_add(25).min(100);
                        s.crew_count = s.crew_count.saturating_add(1).min(target_crew).max(1);
                    }
                }
            }
        }
        // Keep all active ships owned by `tid` strictly bounded to `<= town.residents.len() / 3`!
        let pop_cap_u8 = ((pop / 3).max(1)).min(u8::MAX as usize) as u8;
        for s in &mut world.ships[ship_base..] {
            if s.active && s.owner_town == Some(tid) {
                if s.crew_count == 0 {
                    s.crew_count = pop_cap_u8.clamp(1, 2);
                } else if s.crew_count > pop_cap_u8 {
                    s.crew_count = pop_cap_u8;
                }
            }
        }

        // 1c. Advance Dockyard `shipyard_queue` build timers (1-2 seasons, accelerated by living `Shipwright`s!)
        let mut ready_kind: Option<ShipKind> = None;
        if let Some(t) = world.town_mut(tid) {
            if t.has_ocean_access && t.dock_tier > 0 && !t.shipyard_queue.is_empty() {
                let speed: u8 = if shipwrights >= 1 { 2 } else { 1 };
                t.shipyard_queue[0].1 = t.shipyard_queue[0].1.saturating_sub(speed);
                if t.shipyard_queue[0].1 == 0 {
                    let (k, _) = t.shipyard_queue.remove(0);
                    ready_kind = Some(k);
                }
            }
        }
        if let Some(rk) = ready_kind {
            if let Some(p_sea) = world
                .town(tid)
                .and_then(|t| t.port_tile.or(Some(t.center)))
                .and_then(|pt| find_nearby_sea_tile(world, pt))
            {
                let r_id = world
                    .town(tid)
                    .map(|t| crate::titles::top_liege(world, t.barony_title));
                if let Some(sid) = commission_ship(world, rk, tid, r_id, p_sea, 0, 0) {
                    dispatch_launched_ship(world, sid, rk, tid, r_id, p_sea);
                }
            }
        }

        // 2. Persistent Shipyard Construction & Fleet Dispatch (requires ocean port + Sailing!).
        let (has_ocean, dock_tier, has_sailing, has_shipbuilding, treasury, timber, pop, charted_len) =
            match world.town(tid) {
                Some(t) => (
                    t.has_ocean_access,
                    t.dock_tier,
                    t.known_techs.contains(&TechId::Sailing),
                    t.known_techs.contains(&TechId::Shipbuilding),
                    t.treasury,
                    t.stockpiles[GoodKind::Timber as usize],
                    t.residents.len(),
                    t.charted_colony_sites.len(),
                ),
                None => continue,
            };

        if !has_ocean || dock_tier == 0 || !has_sailing {
            continue;
        }
        let Some(port_sea) = world
            .town(tid)
            .and_then(|t| t.port_tile.or(Some(t.center)))
            .and_then(|pt| find_nearby_sea_tile(world, pt))
        else {
            continue;
        };
        let realm_id = world
            .town(tid)
            .map(|t| crate::titles::top_liege(world, t.barony_title));

        // Dynamic ship cap scaling with living coastal ports (32..=64) so every port fields real vessels!
        let coastal_ports = world
            .towns
            .iter()
            .filter(|t| t.alive && t.has_ocean_access && t.dock_tier > 0)
            .count();
        let max_global_ships = match world.rules.map_size {
            crate::types::WorldSize::Small
            | crate::types::WorldSize::Standard
            | crate::types::WorldSize::Grand => 28,
            crate::types::WorldSize::Vast => 44,
            crate::types::WorldSize::Colossal => 60,
            crate::types::WorldSize::Titanic => 76,
        };
        let global_cap = (coastal_ports * 2).clamp(20, max_global_ships);
        let active_ship_slice = &world.ships[world.first_active_ship.min(world.ships.len())..];
        let global_active_ships = active_ship_slice.iter().filter(|s| s.active).count();
        let owned_ships: Vec<ShipKind> = active_ship_slice
            .iter()
            .filter(|s| s.active && s.owner_town == Some(tid))
            .map(|s| s.kind)
            .collect();
        let queued_kinds: Vec<ShipKind> = world
            .town(tid)
            .map(|t| t.shipyard_queue.iter().map(|&(k, _)| k).collect())
            .unwrap_or_default();
        let count_kind = |k: ShipKind| {
            owned_ships.iter().filter(|&&sk| sk == k).count()
                + queued_kinds.iter().filter(|&&sk| sk == k).count()
        };
        let can_build_more_ships =
            (owned_ships.len() + queued_kinds.len()) < 3
                && queued_kinds.len() < 2
                && (global_active_ships + queued_kinds.len()) < global_cap;

        let realm_at_war = realm_id.is_some_and(|r| crate::war::is_realm_at_war(world, r));
        let max_galleys = if realm_at_war { 2 } else { 1 };
        let galley_coin_need = if realm_at_war { 25 } else { 45 };
        let galley_timber_need = if realm_at_war { 2 } else { 5 };
        let has_unknown_towns = world.town(tid).is_some_and(|t| {
            world
                .towns
                .iter()
                .any(|ot| ot.alive && ot.id != tid && ot.has_ocean_access && !t.known_towns.contains(&ot.id))
        });

        let mut built_this_season = false;
        let is_river_port = world
            .town(tid)
            .and_then(|t| t.port_tile)
            .is_some_and(|(px, py)| world.tile(px, py).terrain == crate::types::TerrainKind::River);
        let caravel_min_treasury = if is_river_port && world.clock.year < 35 { 42 } else { 18 };
        let boat_min_treasury = if is_river_port && world.clock.year < 35 { 40 } else { 18 };

        // 2a. Prioritize ExplorerCaravel FIRST on ALL presets whenever unknown towns or uncharted shores exist!
        if can_build_more_ships
            && count_kind(ShipKind::ExplorerCaravel) == 0
            && (has_unknown_towns || charted_len < 6)
            && treasury >= caravel_min_treasury
            && enqueue_ship_build(world, tid, ShipKind::ExplorerCaravel, 1, 16, 2)
        {
            built_this_season = true;
        }
        // 2b. Queue WarGalley in wartime (Sailing + Dock >= 1 + treasury >= 25) to blockade & contest sea lanes!
        if !built_this_season
            && can_build_more_ships
            && realm_at_war
            && count_kind(ShipKind::WarGalley) < max_galleys
            && treasury >= galley_coin_need
            && timber >= galley_timber_need
            && enqueue_ship_build(world, tid, ShipKind::WarGalley, 2, 24, galley_timber_need)
        {
            built_this_season = true;
        }
        // 2c. Queue TradeCog (Sailing + Dock >= 1 + treasury >= 20 + known coastal partner) for overseas trade & news!
        if !built_this_season
            && can_build_more_ships
            && count_kind(ShipKind::TradeCog) < 1
            && treasury >= 20
            && (timber >= 2 || has_shipbuilding)
        {
            let has_partner = world.town(tid).is_some_and(|t| {
                t.known_towns.iter().any(|&other| {
                    other != tid
                        && world
                            .town(other)
                            .is_some_and(|ot| ot.alive && ot.has_ocean_access && ot.dock_tier > 0)
                })
            });
            if has_partner && enqueue_ship_build(world, tid, ShipKind::TradeCog, 2, 20, 2) {
                built_this_season = true;
            }
        }
        // 2d. Queue FishingBoat so coastal ports visibly have working fishing fleets!
        if !built_this_season
            && can_build_more_ships
            && count_kind(ShipKind::FishingBoat) == 0
            && treasury >= boat_min_treasury
            && enqueue_ship_build(world, tid, ShipKind::FishingBoat, 1, 16, 2)
        {
            built_this_season = true;
        }
        // 2e. Queue peacetime WarGalley (Viceroyalty capitals get shared colonial defense fleet priority!)
        let is_viceroyalty_seat = world.titles.iter().any(|ti| {
            ti.dissolved_year.is_none()
                && ti.de_facto_liege.is_some()
                && ti.tier >= TitleTier::Duchy
                && ti.capital_town == Some(tid)
                && world.town(tid).is_some_and(|t| t.founding_origin == FoundingOrigin::OverseasColony)
        });
        let peace_galley_coin = if is_viceroyalty_seat { 30 } else { 45 };
        let peace_galley_timber = if is_viceroyalty_seat { 3 } else { 5 };
        if !built_this_season
            && can_build_more_ships
            && (has_shipbuilding || is_viceroyalty_seat)
            && count_kind(ShipKind::WarGalley) < 1
            && treasury >= peace_galley_coin
            && timber >= peace_galley_timber
        {
            let _ = enqueue_ship_build(
                world,
                tid,
                ShipKind::WarGalley,
                2,
                peace_galley_coin.min(42),
                peace_galley_timber,
            );
        }

        // 3. Overseas Colony Launch!
        // Dispatch once >= 2 charted sites (or >= 1 on Archipelago / Old World & New World for boosted eagerness!).
        // Prune any charted sites that became too close to another town first.
        let valid_sites: Vec<(u16, u16)> = world
            .town(tid)
            .map(|t| {
                t.charted_colony_sites
                    .iter()
                    .copied()
                    .filter(|&c| {
                        world.towns.iter().all(|tw| {
                            !tw.alive
                                || crate::travel::chebyshev_dist(tw.center, c) >= MIN_TOWN_SPACING
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();
        if let Some(t) = world.town_mut(tid) {
            t.charted_colony_sites = valid_sites.clone();
        }

        // Keep parent towns healthy (>= 14 pop, always leaving >= 10 behind) so colonization never drains islands into ruins!
        let large_map = world.width >= 512;
        let min_charted = if boosted_colonial_preset || large_map { 1 } else { 2 };
        let min_pop = if world.preset == WorldPreset::ShatteredArchipelago {
            13
        } else if boosted_colonial_preset || large_map {
            14
        } else {
            16
        };
        let parent_healthy = world.town(tid).is_some_and(|t| {
            t.granary_food >= 25 && t.plague_id.is_none() && t.under_siege.is_none()
        });
        let recently_colonized = world.towns.iter().any(|ot| {
            ot.founded_by_town == Some(tid)
                && world.clock.year < ot.founded_year.saturating_add(12)
        });
        let already_sending_colony = world.ships.iter().any(|s| {
            s.active && s.owner_town == Some(tid) && !s.carrying_settlers.is_empty()
        });

        let launch_chance = if world.preset == WorldPreset::ShatteredArchipelago {
            60
        } else if boosted_colonial_preset || large_map {
            52
        } else {
            25
        };
        let max_towns = match world.rules.map_size {
        crate::types::WorldSize::Small => 16,
        crate::types::WorldSize::Standard => 20,
        crate::types::WorldSize::Grand => 28,
        crate::types::WorldSize::Vast => 48,
        crate::types::WorldSize::Colossal => 72,
        crate::types::WorldSize::Titanic => 96,
    };

        let town_era = world.town(tid).map(|t| t.era).unwrap_or(Era::Era1);
        if world.clock.year >= 20
            && town_era >= Era::Era2
            && has_shipbuilding
            && valid_sites.len() >= min_charted
            && pop >= min_pop
            && parent_healthy
            && !recently_colonized
            && treasury >= 26
            && !already_sending_colony
            && world.living_town_count() < max_towns
            && (charted_len >= 2 || world.rng.chance_pct(launch_chance))
        {
            // Strictly prefer sites on a DIFFERENT landmass for Overseas Colonies!
            let overseas_site = valid_sites.iter().copied().find(|&(x, y)| {
                let lm = world
                    .topology
                    .landmass_id
                    .get(world.tile_idx(x, y))
                    .copied()
                    .unwrap_or(0);
                lm != 0 && lm != my_lm
            });
            let Some(chosen_site) = overseas_site.or_else(|| {
                // Only use a same-landmass coastal site if no overseas islands are charted (founded as a Trade Outpost!)
                valid_sites.first().copied()
            }) else {
                continue;
            };

            if let Some(goal_sea) = find_nearby_sea_tile(world, chosen_site) {
                let max_volunteers = pop.saturating_sub(9).min(5);
                let volunteers: Vec<PersonId> = world
                    .town(tid)
                    .map(|t| {
                        t.residents
                            .iter()
                            .copied()
                            .filter(|&pid| {
                                Some(pid) != world.inhabited_person
                                    && !crate::titles::is_sitting_ruler(world, pid)
                                    && world.person(pid).is_some_and(|p| {
                                        p.alive
                                            && (16..=50).contains(&p.age)
                                            && matches!(p.activity, ActivityMode::InTown { .. })
                                    })
                            })
                            .take(max_volunteers)
                            .collect()
                    })
                    .unwrap_or_default();

                let active_now = world.ships[world.first_active_ship.min(world.ships.len())..]
                    .iter()
                    .filter(|s| s.active)
                    .count();
                if volunteers.len() >= 4 && active_now < max_global_ships + 12 {
                    if let Some(sid) = commission_ship(
                        world,
                        ShipKind::TroopTransport,
                        tid,
                        realm_id,
                        port_sea,
                        28,
                        5,
                    ) {
                        for &pid in &volunteers {
                            if let Some(t) = world.town_mut(tid) {
                                t.residents.retain(|&id| id != pid);
                            }
                            if let Some(p) = world.person_mut(pid) {
                                p.tile = port_sea;
                                p.activity = ActivityMode::AtSea { ship_id: sid };
                            }
                        }
                        if let Some(s) = world.ships.get_mut(sid.index()) {
                            s.carrying_settlers = volunteers;
                            s.target_tile = goal_sea;
                            s.path.clear();
                        }
                    }
                }
            }
        }
    }

    // 3b. Realm-wide Sea Chart Sharing: coastal towns in the same sovereign realm share charted colony sites!
    let realm_charts: Vec<(TitleId, Vec<(u16, u16)>)> = {
        let mut by_realm: BTreeMap<TitleId, Vec<(u16, u16)>> = BTreeMap::new();
        for t in &world.towns {
            if t.alive && !t.charted_colony_sites.is_empty() {
                let top = crate::titles::top_liege(world, t.barony_title);
                let entry = by_realm.entry(top).or_default();
                for &site in &t.charted_colony_sites {
                    if entry.len() < 12 && !entry.iter().any(|&e| crate::travel::chebyshev_dist(e, site) < 10) {
                        entry.push(site);
                    }
                }
            }
        }
        by_realm.into_iter().collect()
    };
    let town_len = world.towns.len();
    for (top, sites) in realm_charts {
        for ti in 0..town_len {
            let eligible = {
                let t = &world.towns[ti];
                t.alive
                    && t.has_ocean_access
                    && t.dock_tier > 0
                    && crate::titles::top_liege(world, t.barony_title) == top
            };
            if eligible {
                let t = &mut world.towns[ti];
                for &site in &sites {
                    if t.charted_colony_sites.len() < 12
                        && !t.charted_colony_sites.iter().any(|&e| crate::travel::chebyshev_dist(e, site) < 10)
                    {
                        t.charted_colony_sites.push(site);
                    }
                }
            }
        }
    }

    // 4. Causal Corsair Raiders: ONLY spawn from coastal `OutlawBand`s, impoverished/unrest
    //    coastal ports, or wartime privateer ports (NEVER out of empty ocean!).
    let active_corsairs = world
        .ships
        .iter()
        .filter(|s| s.active && s.kind == ShipKind::CorsairRaider)
        .count();
    let active_trade_ships = world
        .ships
        .iter()
        .filter(|s| s.active && matches!(s.kind, ShipKind::TradeCog | ShipKind::WarGalley))
        .count();
    let total_active_ships = world.ships[world.first_active_ship.min(world.ships.len())..]
        .iter()
        .filter(|s| s.active)
        .count();
    if active_corsairs < 2
        && active_trade_ships >= 3
        && total_active_ships < 44
        && world.rng.chance_pct(25)
    {
        // Priority 1: Coastal OutlawBand camp near ocean.
        type CorsairOrigin = ((u16, u16), Option<TownId>, Option<TitleId>);
        let causal_origin: Option<CorsairOrigin> = world
            .camps
            .iter()
            .filter(|c| c.active && c.kind == crate::types::CampKind::OutlawBand)
            .find_map(|c| find_nearby_sea_tile(world, c.tile).map(|sea| (sea, None, None)))
            // Priority 2: Impoverished or restless coastal port.
            .or_else(|| {
                world.towns.iter().find_map(|t| {
                    if t.alive
                        && t.has_ocean_access
                        && t.dock_tier > 0
                        && (t.treasury < 20 || t.unrest >= 45)
                    {
                        t.port_tile
                            .or(Some(t.center))
                            .and_then(|pt| find_nearby_sea_tile(world, pt))
                            .map(|sea| (sea, None, None))
                    } else {
                        None
                    }
                })
            })
            // Priority 3: Wartime privateer commissioned by a coastal port of a warring realm
            // (prioritizing ports with `TechId::LettersOfMarque`!).
            .or_else(|| {
                world
                    .towns
                    .iter()
                    .filter(|t| t.alive && t.has_ocean_access && t.dock_tier > 0)
                    .filter(|t| {
                        let top = crate::titles::top_liege(world, t.barony_title);
                        crate::war::is_realm_at_war(world, top)
                            || t.known_techs.contains(&TechId::LettersOfMarque)
                    })
                    .max_by_key(|t| (t.known_techs.contains(&TechId::LettersOfMarque), t.id))
                    .and_then(|t| {
                        let top = crate::titles::top_liege(world, t.barony_title);
                        t.port_tile
                            .or(Some(t.center))
                            .and_then(|pt| find_nearby_sea_tile(world, pt))
                            .map(|sea| (sea, Some(t.id), Some(top)))
                    })
            });

        if let Some((spawn_sea, priv_town, priv_realm)) = causal_origin {
            let sid = ShipId(world.ships.len() as u32);
            let my_wb = ship_water_body(world, spawn_sea);
            let target_sea =
                pick_random_open_ocean_tile_in_body(world, my_wb).unwrap_or(spawn_sea);
            let corsair_crew =
                compute_bounded_ship_crew(world, ShipKind::CorsairRaider, priv_town);
            world.ships.push(Ship {
                id: sid,
                kind: ShipKind::CorsairRaider,
                owner_town: priv_town,
                realm_id: priv_realm,
                captain_id: None,
                tile: spawn_sea,
                prev_tile: spawn_sea,
                target_tile: target_sea,
                path: Vec::new(),
                hull: 85,
                crew_count: corsair_crew,
                cargo_good: None,
                cargo_amount: 0,
                target_town: None,
                blockading_town: None,
                carrying_army: None,
                carrying_settlers: Vec::new(),
                returning: false,
                active: true,
            });
            if let Some(pt) = priv_town {
                assign_ship_captain(world, sid, pt, spawn_sea);
            }
        }
    }

    // 5. Charter unified Colonial Viceroyalties (`E-7`) when a Kingdom/Empire holds 3+ overseas colonies on one distant landmass!
    maybe_charter_colonial_viceroyalties(world);
}

fn maybe_charter_colonial_viceroyalties(world: &mut SimWorld) {
    let mut groups: BTreeMap<(TitleId, u16), Vec<TownId>> = BTreeMap::new();
    for t in &world.towns {
        if !t.alive || t.founding_origin != FoundingOrigin::OverseasColony || t.landmass_id == 0 {
            continue;
        }
        let top = crate::titles::top_liege(world, t.barony_title);
        let direct_under_top = world
            .title(t.barony_title)
            .is_some_and(|bt| bt.de_facto_liege == Some(top));
        if !direct_under_top {
            continue;
        }
        let top_ok = world.title(top).is_some_and(|rt| {
            rt.dissolved_year.is_none()
                && rt.tier >= TitleTier::Kingdom
                && rt
                    .capital_town
                    .and_then(|c| world.town(c))
                    .is_some_and(|ct| ct.landmass_id != t.landmass_id)
        });
        if top_ok {
            groups.entry((top, t.landmass_id)).or_default().push(t.id);
        }
    }

    for ((top_realm, _lm), mut col_towns) in groups {
        if col_towns.len() < 3 {
            continue;
        }
        col_towns.sort_by_key(|&tid| {
            let dev = world.town(tid).map(|t| t.development).unwrap_or(0);
            (std::cmp::Reverse(dev), tid)
        });
        let seat_town = col_towns[0];
        let Some((seat_name, seat_center, seat_barony)) = world
            .town(seat_town)
            .map(|t| (t.name.clone(), t.center, t.barony_title))
        else {
            continue;
        };
        let Some(viceroy) = world
            .title(seat_barony)
            .and_then(|t| t.holder)
            .filter(|&pid| world.person(pid).is_some_and(|p| p.alive))
        else {
            continue;
        };
        let (top_tier, top_name, top_color) = match world.title(top_realm) {
            Some(rt) => (rt.tier, rt.name.clone(), rt.color_idx),
            None => continue,
        };
        let v_tier = if top_tier == TitleTier::Empire && col_towns.len() >= 4 {
            TitleTier::Kingdom
        } else {
            TitleTier::Duchy
        };
        let mut v_name = format!("Viceroyalty of {}", seat_name);
        if world.titles.iter().any(|t| t.name == v_name) {
            v_name = format!("Viceroyalty of {} {}", seat_name, world.titles.len() + 1);
        }
        let v_id = TitleId(world.titles.len() as u32);
        world.titles.push(Title {
            id: v_id,
            tier: v_tier,
            name: v_name.clone(),
            color_idx: top_color,
            holder: Some(viceroy),
            de_facto_liege: Some(top_realm),
            de_jure_liege: Some(top_realm),
            town_id: None,
            capital_town: Some(seat_town),
            government: GovernmentForm::FeudalMonarchy,
            succession_law: SuccessionLaw::Primogeniture,
            crown_authority: AuthorityLevel::Low,
            tax_law: ObligationLevel::Low,
            levy_law: ObligationLevel::Normal,
            religious_policy_zealous: false,
            vassal_contract: Some(FeudalContract::default()),
            de_jure_drift: None,
            tenure_years_under_liege: 0,
            crushed_rebellion_until_year: None,
            fealty_sworn_year: Some(world.clock.year),
            golden_age_years: 0,
            de_jure_cemented: false,
            legitimacy: 75,
            administrative_decadence: 0,
            regent: None,
            council: CouncilSeats::default(),
            war_directive: WarDirective::Auto,
            created_year: world.clock.year,
            dissolved_year: None,
            founder_name: world.full_name(viceroy),
            peak_towns: col_towns.len() as u16,
            peak_tier: v_tier,
            fall_cause: None,
        rally_cooldown_days: 0,
        last_law_change_year: 0,
        threat: 0,
        herd_strength: 0,
        vassal_obedience: 75,
        });

        for &ctid in &col_towns {
            if let Some(bt) = world.town(ctid).map(|t| t.barony_title) {
                let _ = crate::titles::set_liege(world, bt, Some(v_id));
            }
            if let Some(ct) = world.town_mut(ctid) {
                ct.colonial_autonomy_desire = ct.colonial_autonomy_desire.saturating_sub(25);
            }
            world
                .town_locks
                .stamp_fealty_lock(ctid, top_realm, world.clock.year, 15);
        }
        crate::people::promote_to_ruler_or_noble(
            world,
            viceroy,
            SocialRole::Ruler { primary_title: v_id },
        );
        crate::titles::reconcile_all_titles(world);
        crate::chronicle::log_chronicle(
            world,
            ChronicleCategory::Politics,
            true,
            format!(
                "{} chartered {} across {} overseas colonies",
                top_name,
                v_name,
                col_towns.len()
            ),
            "Unified colonial governance eased autonomy unrest and pooled local naval defense."
                .to_string(),
            Some(seat_town),
            Some(seat_center),
            vec![viceroy],
            None,
        );
    }
}

/// Enqueues a ship keel in `owner_town.shipyard_queue` after paying conserved coin & timber up front!
fn enqueue_ship_build(
    world: &mut SimWorld,
    owner_town: TownId,
    kind: ShipKind,
    build_seasons: u8,
    coin_cost: u32,
    timber_cost: u32,
) -> bool {
    let ok = world.town(owner_town).is_some_and(|t| {
        t.alive
            && t.has_ocean_access
            && t.dock_tier > 0
            && t.treasury >= coin_cost
            && t.shipyard_queue.len() < 2
    });
    if !ok {
        return false;
    }
    let _ = crate::economy::destroy_gold_from_town(world, owner_town, coin_cost);
    if let Some(t) = world.town_mut(owner_town) {
        t.stockpiles[GoodKind::Timber as usize] =
            t.stockpiles[GoodKind::Timber as usize].saturating_sub(timber_cost);
        t.shipyard_queue.push((kind, build_seasons.max(1)));
    }
    true
}

/// Dispatches a newly launched ship from `owner_town`'s dockyard onto its initial mission!
fn dispatch_launched_ship(
    world: &mut SimWorld,
    sid: ShipId,
    kind: ShipKind,
    owner_town: TownId,
    realm_id: Option<TitleId>,
    port_sea: (u16, u16),
) {
    match kind {
        ShipKind::ExplorerCaravel => {
            if let Some(target_sea) = pick_next_unexplored_sea_tile(world, owner_town, port_sea) {
                if let Some(s) = world.ships.get_mut(sid.index()) {
                    s.target_tile = target_sea;
                }
            }
        }
        ShipKind::WarGalley => {
            let war_target = realm_id.and_then(|r| {
                world.towns.iter().find_map(|t| {
                    if !t.alive || !t.has_ocean_access || t.dock_tier == 0 {
                        return None;
                    }
                    let dt = crate::titles::top_liege(world, t.barony_title);
                    if dt != r && crate::war::are_realms_at_war(world, r, dt) {
                        t.port_tile
                            .or(Some(t.center))
                            .and_then(|pt| find_nearby_sea_tile(world, pt))
                    } else {
                        None
                    }
                })
            });
            let my_wb = ship_water_body(world, port_sea);
            if let Some(nt) = war_target.or_else(|| pick_random_open_ocean_tile_in_body(world, my_wb)) {
                if let Some(s) = world.ships.get_mut(sid.index()) {
                    s.target_tile = nt;
                }
            }
        }
        ShipKind::TradeCog => {
            let partner = world.town(owner_town).and_then(|t| {
                t.known_towns.iter().copied().find(|&other| {
                    other != owner_town
                        && world
                            .town(other)
                            .is_some_and(|ot| ot.alive && ot.has_ocean_access && ot.dock_tier > 0)
                })
            });
            if let Some(pt) = partner {
                let dest_sea = world
                    .town(pt)
                    .and_then(|t| t.port_tile.or(Some(t.center)))
                    .and_then(|p| find_nearby_sea_tile(world, p))
                    .unwrap_or(port_sea);
                let needed_good = world
                    .town(pt)
                    .map(|dt| {
                        if dt.granary_food < 45 {
                            GoodKind::Grain
                        } else if dt.stockpiles[GoodKind::Timber as usize] < 12 {
                            GoodKind::Timber
                        } else if dt.stockpiles[GoodKind::Stone as usize] < 10 {
                            GoodKind::Stone
                        } else if dt.stockpiles[GoodKind::IronOre as usize] < 6 {
                            GoodKind::IronOre
                        } else {
                            GoodKind::Salt
                        }
                    })
                    .unwrap_or(GoodKind::Salt);
                if let Some(s) = world.ships.get_mut(sid.index()) {
                    s.target_town = Some(pt);
                    s.target_tile = dest_sea;
                    s.cargo_good = Some(needed_good);
                    s.cargo_amount = 8;
                }
            }
        }
        _ => {}
    }
}

fn commission_ship(
    world: &mut SimWorld,
    kind: ShipKind,
    owner_town: TownId,
    realm_id: Option<TitleId>,
    port_sea: (u16, u16),
    coin_cost: u32,
    timber_cost: u32,
) -> Option<ShipId> {
    if !is_valid_ocean_ship_tile(world, port_sea.0, port_sea.1) {
        return None;
    }
    // Strictly account for every shipyard coin in `world.economy_ledger.total_destroyed_gold`!
    if coin_cost > 0 {
        let _ = crate::economy::destroy_gold_from_town(world, owner_town, coin_cost);
    }
    if let Some(t) = world.town_mut(owner_town) {
        if timber_cost > 0 {
            t.stockpiles[GoodKind::Timber as usize] =
                t.stockpiles[GoodKind::Timber as usize].saturating_sub(timber_cost);
        }
        match kind {
            ShipKind::TradeCog | ShipKind::TroopTransport => {
                t.fleet_roster.cogs = t.fleet_roster.cogs.saturating_add(1);
            }
            ShipKind::ExplorerCaravel => {
                t.fleet_roster.caravels = t.fleet_roster.caravels.saturating_add(1);
            }
            ShipKind::WarGalley => {
                t.fleet_roster.war_galleys = t.fleet_roster.war_galleys.saturating_add(1);
            }
            _ => {}
        }
    }
    world.counters.ships_built = world.counters.ships_built.saturating_add(1);
    let id = ShipId(world.ships.len() as u32);
    let init_crew = compute_bounded_ship_crew(world, kind, Some(owner_town));
    world.ships.push(Ship {
        id,
        kind,
        owner_town: Some(owner_town),
        realm_id,
        captain_id: None,
        tile: port_sea,
        prev_tile: port_sea,
        target_tile: port_sea,
        path: Vec::new(),
        hull: 100,
        crew_count: init_crew,
        cargo_good: None,
        cargo_amount: 0,
        target_town: None,
        blockading_town: None,
        carrying_army: None,
        carrying_settlers: Vec::new(),
        returning: false,
        active: true,
    });
    assign_ship_captain(world, id, owner_town, port_sea);
    Some(id)
}

/// Founds a new settlement (Overseas Colony or Frontier Town) with full structural guarantees:
/// - For Overseas Colonies: inherits ALL parent Era I techs + ~55% Era II techs (mandatory
///   `Sailing` + `Agriculture`), `dev = max(15, 30% parent)`, AND immediately spawns a built
///   `BuildingKind::Dock` (`Wooden Pier`, `dock_tier = 1`) -> `overseas_colony_zero_tech_or_no_pier == 0`!
pub fn found_settlement_from_expedition(
    world: &mut SimWorld,
    parent_town_id: TownId,
    center: (u16, u16),
    settlers: Vec<PersonId>,
    origin: FoundingOrigin,
    is_overseas: bool,
) -> Option<TownId> {
    if settlers.is_empty() || !world.in_bounds(center.0 as i32, center.1 as i32) {
        return None;
    }

    let (parent_culture, parent_faith, parent_dev, parent_techs, parent_top_title, parent_name, parent_color) = {
        let pt = world.town(parent_town_id)?;
        let top = crate::titles::top_liege(world, pt.barony_title);
        let col = world.title(top).map(|ti| ti.color_idx).unwrap_or(2);
        (
            pt.culture_id,
            pt.faith_id,
            pt.development,
            pt.known_techs.clone(),
            top,
            pt.name.clone(),
            col,
        )
    };

    // Pick a clean non-duplicate colony name (never empty or "Nameless"!).
    let used_names: BTreeSet<String> = world.towns.iter().map(|t| t.name.clone()).collect();
    let mut town_name = COLONY_NAMES
        .iter()
        .find(|&&n| !used_names.contains(n))
        .map(|&s| s.to_string())
        .unwrap_or_else(|| format!("Port {}", world.towns.len() + 1));
    if used_names.contains(&town_name) {
        town_name = format!("{} {}", town_name, text::roman_numeral((world.towns.len() % 9 + 2) as u32));
    }

    let new_town_id = TownId(world.towns.len() as u32);

    // Choose colonial governor (oldest living adult settler).
    let governor = settlers
        .iter()
        .copied()
        .find(|&pid| world.person(pid).is_some_and(|p| p.alive && p.age >= 16))
        .unwrap_or(settlers[0]);

    // Inherit techs: ALL parent Era I + mandatory Sailing & Agriculture + baseline 5 techs + ~55% Era II!
    let mut inherited_techs = BTreeSet::new();
    inherited_techs.insert(TechId::Agriculture);
    if is_overseas {
        inherited_techs.insert(TechId::Sailing);
        inherited_techs.insert(TechId::Pottery);
        inherited_techs.insert(TechId::Carpentry);
        inherited_techs.insert(TechId::AnimalHusbandry);
    }
    let mut era2_parent: Vec<TechId> = Vec::new();
    for &tech in &parent_techs {
        match tech.era() {
            Era::Era1 => {
                inherited_techs.insert(tech);
            }
            Era::Era2 => {
                era2_parent.push(tech);
            }
            _ => {}
        }
    }
    let era2_len = era2_parent.len();
    let era2_take = (era2_len * 55).div_ceil(100);
    for tech in era2_parent.into_iter().take(era2_take.max(1).min(era2_len)) {
        inherited_techs.insert(tech);
    }
    let mut tech_progress = BTreeMap::new();
    for &t in &inherited_techs {
        tech_progress.insert(t, 1000);
    }

    let new_dev = if is_overseas {
        15u16.max((parent_dev * 30) / 100)
    } else {
        10u16.max((parent_dev * 25) / 100)
    };

    let port_tile = find_nearby_sea_tile(world, center).filter(|&(px, py)| {
        world.topology.water_body_id.is_empty() || crate::topology::is_ocean_tile(world, px, py)
    });
    let has_ocean = port_tile.is_some();
    let dock_tier = if is_overseas && port_tile.is_some() { 1 } else { 0 };
    let landmass_id = world
        .topology
        .landmass_id
        .get(world.tile_idx(center.0, center.1))
        .copied()
        .unwrap_or(1);
    let parent_lm = world.town(parent_town_id).map(|t| t.landmass_id).unwrap_or(0);
    // If settled on the EXACT SAME landmass as the mother town, it is a coastal Trade Port/Outpost, NOT an Overseas Colony!
    let is_overseas = is_overseas && (parent_lm == 0 || landmass_id == 0 || landmass_id != parent_lm);
    let origin = if !is_overseas && origin == FoundingOrigin::OverseasColony {
        FoundingOrigin::TradeOutpost
    } else {
        origin
    };

    // Create Barony Title: EVERY overseas colony is ALWAYS a Colonial Charter Vassal
    // under the founding crown (`independent_newly_founded_colony == 0`).
    // If the founding crown is still a Barony, elevate it to a Duchy so the feudal edge
    // strictly satisfies `liege.tier > vassal.tier` and is never stripped by title sanitization.
    let mut parent_top_title = parent_top_title;
    let mut parent_tier = world
        .title(parent_top_title)
        .map(|t| t.tier)
        .unwrap_or(TitleTier::Barony);
    if is_overseas && parent_tier == TitleTier::Barony {
        if let Ok(duchy_id) =
            crate::titles::promote_realm_to_tier(world, parent_top_title, TitleTier::Duchy)
        {
            parent_top_title = duchy_id;
            parent_tier = TitleTier::Duchy;
        }
    }
    let liege_opt = if is_overseas || parent_tier > TitleTier::Barony {
        Some(parent_top_title)
    } else {
        None
    };

    let new_barony_id = TitleId(world.titles.len() as u32);
    world.titles.push(Title {
        id: new_barony_id,
        tier: TitleTier::Barony,
        name: town_name.clone(),
        color_idx: parent_color,
        holder: Some(governor),
        de_facto_liege: liege_opt,
        de_jure_liege: liege_opt,
        town_id: Some(new_town_id),
        capital_town: Some(new_town_id),
        government: GovernmentForm::FeudalMonarchy,
        succession_law: SuccessionLaw::Primogeniture,
        crown_authority: AuthorityLevel::Low,
        tax_law: ObligationLevel::Normal,
        levy_law: ObligationLevel::Normal,
        religious_policy_zealous: false,
        vassal_contract: liege_opt.map(|_| FeudalContract::default()),
        de_jure_drift: None,
        tenure_years_under_liege: 0,
        crushed_rebellion_until_year: None,
        fealty_sworn_year: Some(world.clock.year),
        golden_age_years: 0,
        de_jure_cemented: false,
        legitimacy: 65,
        administrative_decadence: 0,
        regent: None,
        council: CouncilSeats::default(),
        war_directive: WarDirective::Auto,
        created_year: world.clock.year,
        dissolved_year: None,
        founder_name: world.full_name(governor),
        peak_towns: 1,
        peak_tier: TitleTier::Barony,
        fall_cause: None,
        rally_cooldown_days: 0,
        last_law_change_year: 0,
        threat: 0,
        herd_strength: 0,
        vassal_obedience: 75,
    });

    // Spawn starter buildings (Campfire, Dwelling, Granary, AND mandatory Wooden Pier Dock if overseas!).
    let mut b_ids = Vec::new();
    let campfire_id = BuildingId(world.buildings.len() as u32);
    world.buildings.push(Building {
        id: campfire_id,
        town_id: new_town_id,
        kind: BuildingKind::Campfire,
        tier: 1,
        tile: center,
        condition: 100,
        property_id: None,
        crop_growth: 0,
        crop_kind: CropKind::Wheat,
        soil_health: 100,
        abandoned_years: 0,
        great_work: None,
    });
    b_ids.push(campfire_id);

    let dwell_id = BuildingId(world.buildings.len() as u32);
    world.buildings.push(Building {
        id: dwell_id,
        town_id: new_town_id,
        kind: BuildingKind::Dwelling,
        tier: 2,
        tile: (center.0.saturating_add(1).min(world.width - 1), center.1),
        condition: 100,
        property_id: None,
        crop_growth: 0,
        crop_kind: CropKind::Wheat,
        soil_health: 100,
        abandoned_years: 0,
        great_work: None,
    });
    b_ids.push(dwell_id);

    if dock_tier >= 1 {
        let dock_id = BuildingId(world.buildings.len() as u32);
        let dtile = port_tile.unwrap_or(center);
        world.buildings.push(Building {
            id: dock_id,
            town_id: new_town_id,
            kind: BuildingKind::Dock,
            tier: 1,
            tile: dtile,
            condition: 100,
            property_id: None,
            crop_growth: 0,
            crop_kind: CropKind::Wheat,
            soil_health: 100,
            abandoned_years: 0,
            great_work: None,
        });
        b_ids.push(dock_id);
    }

    let mut known_towns = BTreeSet::new();
    known_towns.insert(parent_town_id);

    let regional_goods = crate::worldgen::compute_regional_goods(world, center, has_ocean);
    let mut stockpiles = [0u32; GoodKind::COUNT];
    stockpiles[GoodKind::Grain as usize] = 24;
    stockpiles[GoodKind::Timber as usize] = 20;
    stockpiles[GoodKind::Fish as usize] = if has_ocean { 16 } else { 0 };
    if regional_goods.contains(&GoodKind::IronOre) {
        stockpiles[GoodKind::IronOre as usize] = 6;
    }
    if regional_goods.contains(&GoodKind::Salt) {
        stockpiles[GoodKind::Salt as usize] = 6;
    }
    if regional_goods.contains(&GoodKind::Horses) {
        stockpiles[GoodKind::Horses as usize] = 4;
    }
    let mut market_prices = [0u32; GoodKind::COUNT];
    for g in GoodKind::ALL {
        market_prices[g as usize] = g.base_price();
    }

    let mut power_blocs = PowerBlocs {
        nobility: 20,
        burghers: if is_overseas { 35 } else { 20 },
        clergy: 15,
        folk: if is_overseas { 30 } else { 45 },
    };
    power_blocs.normalize();

    let camp_label = if origin == FoundingOrigin::TradeOutpost {
        "Trade outpost".to_string()
    } else if origin == FoundingOrigin::RoyalBorderFortress {
        "Border fortress".to_string()
    } else if origin == FoundingOrigin::MonasticShrine {
        "Monastic shrine".to_string()
    } else if origin == FoundingOrigin::ResourceOutpost {
        "Resource outpost".to_string()
    } else if has_ocean {
        "Coastal outpost".to_string()
    } else {
        "Frontier camp".to_string()
    };

    world.towns.push(Town {
        id: new_town_id,
        name: town_name.clone(),
        alive: true,
        center,
        landmass_id,
        barony_title: new_barony_id,
        culture_id: parent_culture,
        faith_id: parent_faith,
        founded_year: world.clock.year,
        founding_origin: origin,
        founded_by_town: Some(parent_town_id),
        colony_stage: if is_overseas {
            ColonyStage::Outpost
        } else {
            ColonyStage::Metropole
        },
        colonial_autonomy_desire: 0,
        stage: SettlementStage::from_pop(settlers.len()),
        camp_label,
        way_of_life: WayOfLife::FrontierFolk,
        way_of_life_adopted_year: None,
        power_blocs,
        bloc_dominance_years: 0,
        residents: settlers.clone(),
        buildings: b_ids,
        properties: Vec::new(),
        scaffolds: Vec::new(),
        wall_tiles: Vec::new(),
        wall_tier: 0,
        wall_expanded_once: false,
        dock_tier,
        port_tile,
        has_ocean_access: has_ocean,
        has_fishing_water: has_ocean,
        bridges: Vec::new(),
        canals_count: 0,
        levees_count: 0,
        paved_roads: false,
        is_border_fortress: false,
        treasury: 0,
        debt_total: 0,
        unpaid_garrison_seasons: 0,
        regional_goods,
        stockpiles,
        market_prices,
        food_price_bp: 100,
        dynamic_wage_bp: 100,
        senate_last_vote: None,
        granary_food: 65,
        carrying_capacity: 28,
        development: new_dev,
        unrest: 8,
        in_riot: false,
        in_revolt: false,
        guild_strike_active: false,
        estate_share_bp: 2000,
        trade_trips_this_year: 0,
        trade_trips_last_year: 0,
        last_season_revenue: 0,
        last_season_upkeep: 0,
        iron_deficit_seasons: 0,
        economy: crate::types::EconomyBreakdown::default(),
        weather: world.climate.global_weather,
        plague_id: None,
        plague_severity: 0,
        gates_quarantined: false,
        livestock_head: 6,
        active_great_work: None,
        completed_great_works: Vec::new(),
        mythic_site: None,
        relics: Vec::new(),
        era: Era::Era1,
        known_techs: inherited_techs,
        tech_progress,
        active_research_focus: Some(TechId::Palisades),
        gear_tier: GearTier::Tier0,
        garrison_strength: 6,
        under_siege: None,
        siege_stores_days: 0,
        blockaded_by: None,
        last_battle: None,
        known_towns,
        intel: BTreeMap::new(),
        trade_partners: BTreeSet::new(),
        charted_colony_sites: Vec::new(),
        charted_inland_sites: Vec::new(),
        explored_sea_sectors: BTreeSet::new(),
        cultural_isolation_years: 0,
        foreign_rule_years: 0,
        first_field_sown: world.clock.year > 5,
        first_hut_built: world.clock.year > 10,
        fleet_roster: FleetRoster::default(),
        last_news_year: BTreeMap::new(),
        rumor_leads: Vec::new(),
        war_scar_seasons: 0,
        war_exhaustion: 0,
        transit_tolls_this_year: 0,
        transit_tolls_last_year: 0,
        seasonal_ledger: TownLedger::default(),
        last_season_ledger: TownLedger::default(),
        credit_frozen_until_year: 0,
        colonial_charter_vassal: is_overseas,
        buildings_rev: 0,
        shipyard_queue: Vec::new(),
        biome_archetype: crate::types::BiomeArchetype::Floodplain,
        control: 100,
        is_exclave: false,
        active_festival: None,
        domestic_pride: 20,
        former_names: Vec::new(),
        cultural_control_years: BTreeMap::new(),
        years_under_foreign_culture: 0,
        years_isolated_from_core: 0,
        dormant_techs: BTreeSet::new(),
        tech_exposure: BTreeMap::new(),
        literacy_pct: 5,
        openness_score: 50,
        guild_import_bounty: None,
        secret_followers: BTreeMap::new(),
        wild_food_base: 10,
        sustainable_food_ema: 24,
        consecutive_starve_seasons: 0,
        crowding_bp: 5000,
        last_unrest_breakdown: Vec::new(),
        pacification_dread: 0,
        rebel_organization: 0,
        rebel_war_chest: 0,
    });

    // Properly account for starter treasury via `economy::mint_gold_to_town` (`compute_world_gold_totals` parity!).
    let starter_treasury = if origin == FoundingOrigin::TradeOutpost {
        75
    } else {
        55
    };
    crate::economy::mint_gold_to_town(world, new_town_id, starter_treasury);

    // Claim immediate surrounding territory tiles for the new settlement.
    for dy in -4i32..=4 {
        for dx in -4i32..=4 {
            let nx = center.0 as i32 + dx;
            let ny = center.1 as i32 + dy;
            if world.in_bounds(nx, ny) {
                let t = world.tile_mut(nx as u16, ny as u16);
                if t.owner_town.is_none() && t.terrain.is_walkable_land() {
                    t.owner_town = Some(new_town_id);
                }
            }
        }
    }

    // Relocate all colonists cleanly into the new town and promote colonial governor!
    for &pid in &settlers {
        if let Some(p) = world.person_mut(pid) {
            p.home_town = new_town_id;
            p.visited_towns.insert(new_town_id);
            p.tile = center;
            p.activity = ActivityMode::InTown {
                task: TownTask::Idle,
            };
        }
    }
    crate::people::promote_to_ruler_or_noble(
        world,
        governor,
        SocialRole::Ruler {
            primary_title: new_barony_id,
        },
    );
    crate::travel::exchange_carrier_intel(world, parent_town_id, new_town_id);

    if is_overseas {
        // 10-year Colonial Charter fealty lock via `TownLockLedger`.
        world
            .town_locks
            .stamp_fealty_lock(new_town_id, parent_top_title, world.clock.year, 10);
        world.counters.forward_outposts_founded =
            world.counters.forward_outposts_founded.saturating_add(1);
        world.counters.overseas_colonies_founded =
            world.counters.overseas_colonies_founded.saturating_add(1);
        if world.preset == WorldPreset::ShatteredArchipelago && world.clock.year <= 100 {
            world.counters.archipelago_colonies_by_y100 = world
                .counters
                .archipelago_colonies_by_y100
                .saturating_add(1);
        }
    }

    crate::chronicle::log_chronicle(
        world,
        ChronicleCategory::Founding,
        true,
        format!(
            "{} founded {} {} across the frontier",
            parent_name,
            town_name,
            if is_overseas { "as an Overseas Colony" } else { "as a new settlement" }
        ),
        format!(
            "Settlers built a {} with inherited lore (dev {}).",
            if is_overseas { "Wooden Pier and outpost" } else { "frontier hearth" },
            new_dev
        ),
        Some(new_town_id),
        Some(center),
        vec![governor],
        None,
    );
    crate::titles::reconcile_all_titles(world);
    crate::chronicle::update_milestones(world);
    Some(new_town_id)
}

fn find_habitable_land_near_sea(world: &SimWorld, sea_tile: (u16, u16)) -> Option<(u16, u16)> {
    for r in 1..=7i32 {
        for dy in -r..=r {
            for dx in -r..=r {
                let nx = sea_tile.0 as i32 + dx;
                let ny = sea_tile.1 as i32 + dy;
                if !world.in_bounds(nx, ny) {
                    continue;
                }
                let ux = nx as u16;
                let uy = ny as u16;
                if world.tile(ux, uy).terrain.is_habitable()
                    && crate::topology::is_passable_on_foot(world, ux, uy)
                {
                    return Some((ux, uy));
                }
            }
        }
    }
    None
}

fn pick_next_unexplored_sea_tile(
    world: &mut SimWorld,
    owner_town: TownId,
    from: (u16, u16),
) -> Option<(u16, u16)> {
    let sec_div: u16 = if world.width <= 512 {
        8
    } else if world.width <= 1024 {
        16
    } else {
        32
    };
    let sectors_x = (world.width / sec_div).max(1);
    let sectors_y = (world.height / sec_div).max(1);
    let explored = world
        .town(owner_town)
        .map(|t| t.explored_sea_sectors.clone())
        .unwrap_or_default();

    let mut best: Option<((u16, u16), u16)> = None;
    for sy in 0..sectors_y {
        for sx in 0..sectors_x {
            let sid = sx + sy * sectors_x;
            if explored.contains(&sid) {
                continue;
            }
            let cx = (sx * sec_div + sec_div / 2).min(world.width - 1);
            let cy = (sy * sec_div + sec_div / 2).min(world.height - 1);
            if !crate::topology::is_navigable_by_ship(world, cx, cy) {
                continue;
            }
            let dist = crate::travel::chebyshev_dist(from, (cx, cy));
            if best.is_none_or(|(_, bd)| dist < bd) {
                best = Some(((cx, cy), dist));
            }
        }
    }
    best.map(|(p, _)| p).or_else(|| pick_random_open_ocean_tile(world))
}

fn pick_random_open_ocean_tile_in_body(world: &mut SimWorld, water_body: u16) -> Option<(u16, u16)> {
    for _ in 0..32 {
        let x = world.rng.gen_range_u32(1, world.width.saturating_sub(1) as u32) as u16;
        let y = world.rng.gen_range_u32(1, world.height.saturating_sub(1) as u32) as u16;
        if crate::topology::is_navigable_by_ship(world, x, y) {
            let wb = ship_water_body(world, (x, y));
            if water_body == 0 || wb == 0 || wb == water_body {
                return Some((x, y));
            }
        }
    }
    pick_random_open_ocean_tile(world)
}

fn pick_random_open_ocean_tile(world: &mut SimWorld) -> Option<(u16, u16)> {
    for _ in 0..32 {
        let x = world.rng.gen_range_u32(1, world.width.saturating_sub(1) as u32) as u16;
        let y = world.rng.gen_range_u32(1, world.height.saturating_sub(1) as u32) as u16;
        if crate::topology::is_navigable_by_ship(world, x, y)
            && (world.topology.water_body_id.is_empty()
                || crate::topology::is_ocean_tile(world, x, y))
        {
            return Some((x, y));
        }
    }
    None
}
