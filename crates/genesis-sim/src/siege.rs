//! Hard Siege Lockdown, Granary Stores, Starvation, Siege Plague, Bread Riots,
//! Open-Harbour Sea Supply vs Naval Blockades, and Siegecraft Breach/Surrender Resolution.
//! Owned in Wave 2B by `sim-war-mystic`.

use crate::id::{ArmyId, TitleId, TownId, WarId};
use crate::types::{
    ActivityMode, ArtifactKind, BattleRecord, BuildingKind, ChronicleCategory, DeathCause,
    GoodKind, GreatWorkKind, Siege, SiteKind, TechId, TownTask, VisualScene, VisualSceneKind,
};
use crate::world::SimWorld;

/// Returns a guaranteed foot-passable land tile strictly OUTSIDE `town_id`'s outer wall ring
/// and directly adjacent (`chebyshev_dist == 1`) to a tile in `town.wall_tiles`, preferring the
/// side closest to `preferred`. Falls back to distance 2 outside the ring, then
/// `travel::find_outside_town_walkable_tile`.
pub fn find_adjacent_outer_wall_tile(
    world: &SimWorld,
    town_id: TownId,
    preferred: (u16, u16),
) -> (u16, u16) {
    let Some((center, town_lm, wall_tiles)) = world
        .town(town_id)
        .map(|t| (t.center, t.landmass_id, t.wall_tiles.clone()))
    else {
        return crate::travel::find_outside_town_walkable_tile(world, town_id, 1);
    };
    if wall_tiles.is_empty() {
        return crate::travel::find_outside_town_walkable_tile(world, town_id, 1);
    }

    let true_wall_r = wall_tiles
        .iter()
        .map(|&wt| crate::travel::chebyshev_dist(center, wt))
        .max()
        .unwrap_or(4);

    let is_valid_outer = |ux: u16, uy: u16| -> bool {
        if !crate::topology::is_passable_on_foot(world, ux, uy) {
            return false;
        }
        if crate::travel::is_inside_town_perimeter(world, town_id, (ux, uy)) {
            return false;
        }
        if crate::travel::chebyshev_dist(center, (ux, uy)) <= true_wall_r {
            return false;
        }
        if wall_tiles.contains(&(ux, uy)) {
            return false;
        }
        let lm = world
            .topology
            .landmass_id
            .get(world.tile_idx(ux, uy))
            .copied()
            .unwrap_or(0);
        town_lm == 0 || lm == 0 || lm == town_lm
    };

    // Pass 1: directly adjacent (dist == 1) to an outer wall tile, strictly outside the wall ring!
    let mut best: Option<(u16, (u16, u16))> = None;
    for &(wx, wy) in &wall_tiles {
        for dy in -1i32..=1 {
            for dx in -1i32..=1 {
                if dx == 0 && dy == 0 {
                    continue;
                }
                let nx = wx as i32 + dx;
                let ny = wy as i32 + dy;
                if !world.in_bounds(nx, ny) {
                    continue;
                }
                let cand = (nx as u16, ny as u16);
                if !is_valid_outer(cand.0, cand.1) {
                    continue;
                }
                let d = crate::travel::chebyshev_dist(cand, preferred);
                if best.is_none_or(|(bd, bp)| d < bd || (d == bd && cand < bp)) {
                    best = Some((d, cand));
                }
            }
        }
    }
    if let Some((_, tile)) = best {
        return tile;
    }

    // Pass 2: within distance 2 of an outer wall tile, strictly outside the wall ring.
    for &(wx, wy) in &wall_tiles {
        for dy in -2i32..=2 {
            for dx in -2i32..=2 {
                if dx.abs().max(dy.abs()) != 2 {
                    continue;
                }
                let nx = wx as i32 + dx;
                let ny = wy as i32 + dy;
                if !world.in_bounds(nx, ny) {
                    continue;
                }
                let cand = (nx as u16, ny as u16);
                if !is_valid_outer(cand.0, cand.1) {
                    continue;
                }
                let d = crate::travel::chebyshev_dist(cand, preferred);
                if best.is_none_or(|(bd, bp)| d < bd || (d == bd && cand < bp)) {
                    best = Some((d, cand));
                }
            }
        }
    }
    if let Some((_, tile)) = best {
        return tile;
    }

    crate::travel::find_outside_town_walkable_tile(world, town_id, 1)
}

/// Returns `true` if `tile` is properly camped strictly outside `town_id`'s outer wall ring
/// and adjacent (`<= 2` tiles from a wall tile, or `true_wall_r + 1` when wall_tiles is empty).
fn is_besieger_well_positioned(world: &SimWorld, town_id: TownId, tile: (u16, u16)) -> bool {
    if !crate::topology::is_passable_on_foot(world, tile.0, tile.1)
        || crate::travel::is_inside_town_perimeter(world, town_id, tile)
    {
        return false;
    }
    let Some(t) = world.town(town_id) else {
        return false;
    };
    if t.wall_tiles.is_empty() {
        return crate::travel::chebyshev_dist(t.center, tile) <= 6;
    }
    let true_wall_r = t
        .wall_tiles
        .iter()
        .map(|&wt| crate::travel::chebyshev_dist(t.center, wt))
        .max()
        .unwrap_or(4);
    crate::travel::chebyshev_dist(t.center, tile) > true_wall_r
        && !t.wall_tiles.contains(&tile)
        && t.wall_tiles
            .iter()
            .any(|&wt| crate::travel::chebyshev_dist(tile, wt) <= 2)
}

fn place_besieger_at_outer_wall(world: &mut SimWorld, army_id: ArmyId, town_id: TownId) {
    let Some(atile) = world.armies.get(army_id.index()).map(|a| a.tile) else {
        return;
    };
    if is_besieger_well_positioned(world, town_id, atile) {
        return;
    }
    let outside = find_adjacent_outer_wall_tile(world, town_id, atile);
    let soldiers = world
        .armies
        .get(army_id.index())
        .map(|a| a.soldiers.clone())
        .unwrap_or_default();
    if let Some(a) = world.armies.get_mut(army_id.index()) {
        a.prev_tile = a.tile;
        a.tile = outside;
        a.target_tile = outside;
        a.path.clear();
    }
    for pid in soldiers {
        if let Some(p) = world.person_mut(pid) {
            if p.alive {
                p.prev_tile = p.tile;
                p.tile = outside;
            }
        }
    }
}

/// Begins a formal siege on `town_id` by `besieger_army` in `war_id`.
/// Enforces hard perimeter lockdown, computes calibrated Granary siege stores
/// (`18..=45d` normal, `50..=75d` upgraded Granary + Deep Cistern + skilled Steward),
/// checks `Siegecraft`-gated engines, and enforces automatic Naval Blockade for amphibious sieges!
pub fn start_siege(
    world: &mut SimWorld,
    town_id: TownId,
    war_id: WarId,
    attacker_realm: TitleId,
    besieger_army: ArmyId,
    is_amphibious: bool,
) -> bool {
    // Never allow a siege if the war is not active or if belligerents share an active truce!
    let Some(war) = world.active_wars.iter().find(|w| w.id == war_id).cloned() else {
        return false;
    };
    if !war.involves(attacker_realm) {
        return false;
    }
    let defender_belligerent = crate::war::town_war_belligerent(world, &war, town_id);
    if crate::war::have_active_truce(world, attacker_realm, defender_belligerent) {
        return false;
    }
    let (held_by_enemy, is_liberation) =
        crate::war::is_town_held_by_enemy(world, &war, attacker_realm, town_id);
    if !held_by_enemy {
        return false;
    }
    if world.sieges.iter().any(|s| s.town_id == town_id) {
        return true;
    }

    let Some((alive, has_ocean_port, granary_food, food_stock, has_cistern, barony_title)) =
        world.town(town_id).map(|t| {
            let fs = t.stockpiles[GoodKind::Grain as usize]
                + t.stockpiles[GoodKind::Bread as usize]
                + t.stockpiles[GoodKind::Fish as usize];
            (
                t.alive,
                t.has_ocean_access && t.dock_tier > 0,
                t.granary_food,
                fs,
                t.completed_great_works
                    .contains(&GreatWorkKind::DeepCistern),
                t.barony_title,
            )
        })
    else {
        return false;
    };
    if !alive {
        return false;
    }
    // Unwalled settlements do not undergo multi-week sieges; they fall via immediate garrison clash!
    if world.town(town_id).is_some_and(|t| t.wall_tier == 0) {
        if is_liberation {
            crate::war::resolve_liberation_assault(world, besieger_army, town_id);
        } else {
            crate::war::resolve_unwalled_garrison_assault(world, besieger_army, town_id);
        }
        return false;
    }
    // Guarantee the besieging army camps directly adjacent to (and strictly OUTSIDE) the outer wall ring!
    place_besieger_at_outer_wall(world, besieger_army, town_id);

    let granary_tier = world
        .buildings
        .iter()
        .filter(|b| b.town_id == town_id && b.kind == BuildingKind::Granary)
        .map(|b| b.tier)
        .max()
        .unwrap_or(0);
    let steward_skill = world
        .title(crate::titles::top_liege(world, barony_title))
        .and_then(|ti| ti.council.steward)
        .and_then(|pid| world.person(pid))
        .map(|p| p.skills.trading.max(p.skills.farming))
        .unwrap_or(20);

    // Calibrated Granary siege stores: 18-45d normal, 50-75d upgraded Granary + Deep Cistern + Steward.
    let base_stores = 18u16
        .saturating_add((granary_food / 6).min(18) as u16)
        .saturating_add((food_stock / 5).min(9) as u16);
    let upgraded_bonus = if granary_tier >= 2 { 10 } else { 0 }
        + if has_cistern { 12 } else { 0 }
        + if steward_skill >= 55 { 8 } else { 0 };
    let stores_days = if upgraded_bonus >= 18 {
        (base_stores + upgraded_bonus).clamp(50, 75)
    } else {
        (base_stores + upgraded_bonus).clamp(18, 45)
    };

    let has_engines = world
        .armies
        .get(besieger_army.index())
        .is_some_and(|a| a.has_siege_engines);

    // Amphibious Siege Blockade: attempt to station an EXISTING attacker warship on blockade
    // (zero magic ship spawns!). Only mark `port_blockaded` if an actual ship is blockading!
    let mut port_blockaded = world
        .ships
        .iter()
        .any(|s| s.active && s.blockading_town == Some(town_id));
    if is_amphibious && has_ocean_port && !port_blockaded {
        crate::maritime::ensure_blockade_for_amphibious_siege(
            world,
            attacker_realm,
            town_id,
        );
        port_blockaded = world
            .ships
            .iter()
            .any(|s| s.active && s.blockading_town == Some(town_id));
    }

    if let Some(t) = world.town_mut(town_id) {
        t.under_siege = Some(war_id);
        t.siege_stores_days = stores_days;
        if port_blockaded {
            t.blockaded_by = Some(attacker_realm);
        }
    }

    // Hard perimeter lockdown: pull any civilian currently InTown right inside center so none breach walls!
    let center = crate::travel::safe_town_tile(world, town_id);
    let residents = world
        .town(town_id)
        .map(|t| t.residents.clone())
        .unwrap_or_default();
    for pid in residents {
        if let Some(p) = world.person_mut(pid) {
            if p.alive && matches!(p.activity, ActivityMode::InTown { .. }) {
                p.tile = center;
            }
        }
    }

    world.sieges.push(Siege {
        town_id,
        war_id,
        attacker_realm,
        besieger_army,
        progress: 0,
        breach_level: 0,
        days_elapsed: 0,
        has_engines,
        port_blockaded,
        siege_plague_active: false,
        bread_riot_pressure: 0,
        origin_chronicle_id: None,
    });

    let tname = world
        .town(town_id)
        .map(|t| t.name.clone())
        .unwrap_or_else(|| "a town".to_string());
    let aname = world
        .title(attacker_realm)
        .map(|t| t.name.clone())
        .unwrap_or_else(|| "besiegers".to_string());
    let atk_color = world.title(attacker_realm).map(|t| t.color_idx).unwrap_or(1);
    world.push_visual_scene(VisualScene {
        kind: VisualSceneKind::SiegeAssault,
        tile: center,
        secondary_tile: world.armies.get(besieger_army.index()).map(|a| a.tile),
        realm_color: atk_color,
        participants: Vec::new(),
        ttl_subticks: 20,
        label: if is_liberation {
            format!("Liberation siege of {}", tname)
        } else {
            format!("Siege of {}", tname)
        },
    });

    let siege_cid = crate::chronicle::log_chronicle(
        world,
        ChronicleCategory::War,
        false,
        if is_liberation {
            format!("{} began a liberation siege of {}", aname, tname)
        } else {
            format!("{} laid siege to {}", aname, tname)
        },
        format!(
            "Gates locked ({} days of granary stores{}; {}).",
            stores_days,
            if port_blockaded {
                ", harbour blockaded"
            } else if has_ocean_port {
                ", open harbour receiving sea food runs"
            } else {
                ""
            },
            if has_engines {
                "Siegecraft trebuchets & rams deployed"
            } else {
                "encirclement without siege engines"
            }
        ),
        Some(town_id),
        Some(center),
        Vec::new(),
        war.origin_chronicle_id,
    );
    if let Some(last_s) = world.sieges.last_mut() {
        if last_s.town_id == town_id && last_s.war_id == war_id {
            last_s.origin_chronicle_id = Some(siege_cid);
        }
    }
    true
}

/// Daily siege tick: enforces truce/war consistency, drains granary stores (slowed by open
/// unblockaded harbours), advances Siegecraft breach progress, triggers starvation, Siege Plague,
/// Bread Riots, and resolves town fall / Gate Surrender (`sieges_fallen >= 3` over 200 yrs!).
pub fn step_day_sieges(world: &mut SimWorld) {
    let mut fallen_sieges: Vec<Siege> = Vec::new();
    let mut invalid_towns: Vec<TownId> = Vec::new();

    let siege_count = world.sieges.len();
    for si in 0..siege_count {
        let (town_id, war_id, attacker_realm, army_id) = {
            let s = &world.sieges[si];
            (s.town_id, s.war_id, s.attacker_realm, s.besieger_army)
        };

        // 1. Invariant Guard: zero active siege if war ended, town fell, army gone, or truce active!
        let war_opt = world.active_wars.iter().find(|w| w.id == war_id).cloned();
        let town_alive = world.town(town_id).is_some_and(|t| t.alive);
        let army_ok = world
            .armies
            .get(army_id.index())
            .is_some_and(|a| a.active && !a.soldiers.is_empty() && a.embarked_ship.is_none());
        let (still_valid_target, is_liberation, truce_exists) = if let Some(ref war) = war_opt {
            let def_b = crate::war::town_war_belligerent(world, war, town_id);
            let (held, lib) = crate::war::is_town_held_by_enemy(world, war, attacker_realm, town_id);
            let truce = crate::war::have_active_truce(world, attacker_realm, def_b);
            (held, lib, truce)
        } else {
            (false, false, false)
        };

        if war_opt.is_none() || !town_alive || !army_ok || truce_exists || !still_valid_target {
            invalid_towns.push(town_id);
            continue;
        }

        // Unwalled settlements skip formal siege waiting: resolve immediately via garrison clash!
        if world.town(town_id).is_some_and(|t| t.wall_tier == 0) {
            invalid_towns.push(town_id);
            if is_liberation {
                crate::war::resolve_liberation_assault(world, army_id, town_id);
            } else {
                crate::war::resolve_unwalled_garrison_assault(world, army_id, town_id);
            }
            continue;
        }

        // Keep besieging army strictly adjacent to and outside the outer wall ring!
        place_besieger_at_outer_wall(world, army_id, town_id);

        // Physical Siegecraft: requires `Siegecraft` or `Blackpowder` tech AND real `Timber` (4) +
        // `IronOre` (2) drawn from the attacker's supply/capital town; living `MasonBuilder`/`Blacksmith` speeds assembly!
        let days_next = world.sieges[si].days_elapsed.saturating_add(1);
        let supply_town_opt = world
            .title(attacker_realm)
            .and_then(|t| t.capital_town.or(t.town_id))
            .filter(|&tid| world.town(tid).is_some_and(|t| t.alive))
            .or_else(|| {
                world
                    .armies
                    .get(army_id.index())
                    .and_then(|a| a.source_towns.iter().copied().find(|&tid| world.town(tid).is_some_and(|t| t.alive)))
            });
        let has_siege_artisan = world.armies.get(army_id.index()).is_some_and(|a| {
            a.soldiers.iter().any(|&pid| {
                world.person(pid).is_some_and(|p| {
                    p.alive
                        && matches!(
                            p.role,
                            crate::types::SocialRole::Burgher {
                                craft: crate::types::CraftKind::MasonBuilder
                                    | crate::types::CraftKind::Blacksmith,
                                ..
                            }
                        )
                })
            })
        }) || supply_town_opt.is_some_and(|st| {
            world.town(st).is_some_and(|t| {
                t.residents.iter().any(|&pid| {
                    world.person(pid).is_some_and(|p| {
                        p.alive
                            && matches!(
                                p.role,
                                crate::types::SocialRole::Burgher {
                                    craft: crate::types::CraftKind::MasonBuilder
                                        | crate::types::CraftKind::Blacksmith,
                                    ..
                                }
                            )
                    })
                })
            })
        });
        let build_delay: u16 = if has_siege_artisan { 1 } else { 3 };
        let atk_has_siege_tech = supply_town_opt
            .and_then(|tid| world.town(tid))
            .is_some_and(|t| {
                t.known_techs.contains(&TechId::Siegecraft)
                    || t.known_techs.contains(&TechId::Blackpowder)
            });
        let army_engines = world
            .armies
            .get(army_id.index())
            .is_some_and(|a| a.has_siege_engines);
        let mut has_engines = army_engines;
        if !has_engines && atk_has_siege_tech && days_next >= build_delay {
            if let Some(st) = supply_town_opt {
                let has_mats = world.town(st).is_some_and(|t| {
                    t.stockpiles[GoodKind::Timber as usize] >= 4
                        && t.stockpiles[GoodKind::IronOre as usize] >= 2
                });
                if has_mats {
                    if let Some(t) = world.town_mut(st) {
                        t.stockpiles[GoodKind::Timber as usize] -= 4;
                        t.stockpiles[GoodKind::IronOre as usize] -= 2;
                    }
                    has_engines = true;
                    if let Some(a) = world.armies.get_mut(army_id.index()) {
                        a.has_siege_engines = true;
                    }
                }
            }
        }
        let has_ocean_port = world
            .town(town_id)
            .is_some_and(|t| t.has_ocean_access && t.dock_tier > 0);
        let active_ship_blockade = world
            .ships
            .iter()
            .any(|s| s.active && s.blockading_town == Some(town_id));
        let port_blockaded = active_ship_blockade;

        world.sieges[si].days_elapsed = days_next;
        world.sieges[si].has_engines = has_engines;
        world.sieges[si].port_blockaded = port_blockaded;
        let days_elapsed = days_next;

        // Depleting Siege Camp Foraging: strips local radius fertility over ~25-30 days ->
        // requires friendly supply depot or offshore sea supply, else camp starvation/dysentery!
        let army_tile_opt = world.armies.get(army_id.index()).map(|a| a.tile);
        if let Some(atile) = army_tile_opt {
            if let Some(a) = world.armies.get_mut(army_id.index()) {
                a.camped_tonight = true;
            }
            let has_depot = supply_town_opt.is_some_and(|st| {
                world.town(st).is_some_and(|t| {
                    t.alive
                        && t.under_siege.is_none()
                        && crate::travel::chebyshev_dist(t.center, atile) <= 10
                        && (t.granary_food
                            + t.stockpiles[GoodKind::Grain as usize]
                            + t.stockpiles[GoodKind::Bread as usize])
                            >= 18
                })
            });
            let has_sea_supply = world.ships[world.first_active_ship.min(world.ships.len())..]
                .iter()
                .any(|s| {
                    s.active
                        && s.realm_id == Some(attacker_realm)
                        && crate::travel::chebyshev_dist(s.tile, atile) <= 5
                });
            let cur_rations = world
                .armies
                .get(army_id.index())
                .map(|a| a.rations_days)
                .unwrap_or(0);
            if cur_rations <= 6 {
                if has_depot {
                    if let Some(st) = supply_town_opt {
                        if let Some(dt) = world.town_mut(st) {
                            let draw = 2u32.min(dt.stockpiles[GoodKind::Grain as usize].saturating_sub(10));
                            dt.stockpiles[GoodKind::Grain as usize] -= draw;
                        }
                    }
                    if let Some(a) = world.armies.get_mut(army_id.index()) {
                        a.rations_days = a.rations_days.saturating_add(8).min(20);
                    }
                } else if has_sea_supply {
                    if let Some(a) = world.armies.get_mut(army_id.index()) {
                        a.rations_days = a.rations_days.saturating_add(6).min(18);
                    }
                } else {
                    // Forage off the siege camp tile until stripped (fertility <= 12 -> 0 yield!).
                    let tidx = world.tile_idx(atile.0, atile.1);
                    if world.tiles[tidx].fertility > 12 {
                        world.tiles[tidx].fertility =
                            world.tiles[tidx].fertility.saturating_sub(7).max(12);
                        for (dx, dy) in [(-1i32, 0), (1, 0), (0, -1), (0, 1)] {
                            let nx = atile.0 as i32 + dx;
                            let ny = atile.1 as i32 + dy;
                            if world.in_bounds(nx, ny) {
                                let nidx = world.tile_idx(nx as u16, ny as u16);
                                if world.tiles[nidx].fertility > 12 {
                                    world.tiles[nidx].fertility =
                                        world.tiles[nidx].fertility.saturating_sub(3).max(12);
                                }
                            }
                        }
                        if let Some(a) = world.armies.get_mut(army_id.index()) {
                            a.rations_days = a.rations_days.saturating_add(5).min(16);
                        }
                        world.counters.army_forages =
                            world.counters.army_forages.saturating_add(1);
                    } else if cur_rations == 0 {
                        // Stripped siege ring without depot/sea supply -> camp starvation & dysentery!
                        if let Some(a) = world.armies.get_mut(army_id.index()) {
                            a.morale = a.morale.saturating_sub(5).max(12);
                        }
                        let victim = world.armies.get(army_id.index()).and_then(|a| {
                            if a.soldiers.len() > 3 && days_elapsed.is_multiple_of(4) {
                                a.soldiers.last().copied().filter(|&pid| {
                                    Some(pid) != world.inhabited_person
                                        && world.person(pid).is_some_and(|p| p.alive)
                                })
                            } else {
                                None
                            }
                        });
                        if let Some(v) = victim {
                            crate::people::on_person_died(world, v, DeathCause::SiegeStarvation);
                            if let Some(a) = world.armies.get_mut(army_id.index()) {
                                a.soldiers.retain(|&id| id != v);
                            }
                        }
                    }
                }
            }
        }

        // 2. Granary Siege Store Countdown (Open-Harbour Sea Food Runs vs Naval Blockade).
        let open_sea_supply = has_ocean_port && !port_blockaded;
        let burn_today = if open_sea_supply {
            days_elapsed.is_multiple_of(2)
        } else {
            true
        };
        let stores_left = if let Some(t) = world.town_mut(town_id) {
            if burn_today && t.siege_stores_days > 0 {
                t.siege_stores_days -= 1;
                if !open_sea_supply {
                    t.granary_food = t.granary_food.saturating_sub(1);
                }
            }
            // Open unblockaded harbours receive steady sea food runs from fishing boats & friendly cogs!
            if open_sea_supply {
                if days_elapsed.is_multiple_of(4) && t.siege_stores_days <= 12 {
                    t.siege_stores_days = t.siege_stores_days.saturating_add(2).min(14);
                }
                if t.siege_stores_days == 0 {
                    t.siege_stores_days = 2;
                }
                t.granary_food = t.granary_food.max(10);
            }
            if port_blockaded {
                t.blockaded_by = Some(attacker_realm);
            }
            t.siege_stores_days
        } else {
            0
        };

        // 3. Fast Unwalled Occupation (+ Hall garrison resistance) vs Walled Siege Lockout & Artillery/Siegecraft Breaches!
        let (wall_tier, garrison_str, has_star_fort) = world
            .town(town_id)
            .map(|t| {
                (
                    t.wall_tier,
                    t.garrison_strength,
                    t.known_techs.contains(&TechId::StarFortifications)
                        || t.known_techs.contains(&TechId::StarFortresses),
                )
            })
            .unwrap_or((0, 4, false));
        let atk_has_gunpowder = world
            .armies
            .get(army_id.index())
            .is_some_and(|a| {
                a.gear_tier >= crate::types::GearTier::T4PikeAndShot
                    || a.source_towns.iter().any(|&st| {
                        world.town(st).is_some_and(|t| {
                            t.known_techs.contains(&TechId::Blackpowder)
                                || t.known_techs.contains(&TechId::FieldArtillery)
                        })
                    })
            });
        let has_aegis = world.town(town_id).is_some_and(|t| {
            t.residents.iter().any(|&pid| {
                crate::mystic::person_has_artifact(world, pid, ArtifactKind::AegisOfTheFirstWall)
            })
        });

        let mut daily_progress: u8 = match (wall_tier, has_engines || atk_has_gunpowder) {
            (0, _) => {
                // Fast unwalled occupation moderated by Hall garrison!
                if garrison_str >= 12 { 9 } else { 15 }
            }
            (1, true) => 6,   // Timber palisades vs Siegecraft rams / blackpowder
            (1, false) => 3,  // Timber palisades
            (_, true) => if atk_has_gunpowder { 6 } else { 4 }, // Stone Walls breached by Artillery / Trebuchets!
            (_, false) => 2,  // Stone Walls without Siegecraft rely on starvation
        };
        if has_engines && has_siege_artisan {
            daily_progress = daily_progress.saturating_add(1);
        }
        // Regional Struggle `Hostility` phase boosts siege zeal & levy morale (+1 daily breach progress)!
        let siege_region = world
            .town(town_id)
            .map(|t| world.tile(t.center.0, t.center.1).region_id);
        if siege_region.is_some_and(|rid| {
            crate::struggles::active_struggle_phase_for_region(world, rid)
                == Some(crate::types::StrugglePhase::Hostility)
        }) {
            daily_progress = daily_progress.saturating_add(1);
        }
        // Era V Gunpowder Wall Obsolescence vs StarFortresses:
        // Gunpowder bombards tear down medieval walls (+3 daily breach) unless neutralized by StarFortresses!
        if atk_has_gunpowder && wall_tier >= 1 && !has_star_fort {
            daily_progress = daily_progress.saturating_add(3);
        }
        if has_star_fort && wall_tier >= 2 {
            daily_progress = daily_progress.saturating_sub(1).max(1);
        }
        // Active SpyNetwork inside the besieged town sabotages gate locks & sally ports (+2 progress)!
        let has_spy_sabotage = world.spy_networks.iter().any(|sn| {
            !sn.compromised
                && sn.owner_realm == attacker_realm
                && sn.target_town == town_id
                && sn.strength >= 40
        });
        if has_spy_sabotage {
            daily_progress = daily_progress.saturating_add(2);
        }
        if open_sea_supply {
            daily_progress = daily_progress.saturating_sub(1).max(1);
        }
        if has_aegis && !is_liberation {
            daily_progress = ((daily_progress as u16 * 75) / 100).max(1) as u8;
        }
        if is_liberation {
            // Sympathetic citizens inside an enemy-occupied friendly town aid the liberators!
            daily_progress = daily_progress.saturating_add(4);
        }

        // Maintain active VisualSceneKind::SiegeAssault on every active siege tile!
        if let Some(tcenter) = world.town(town_id).map(|t| t.center) {
            let has_siege_scene = world.active_scenes.iter().any(|s| {
                s.kind == VisualSceneKind::SiegeAssault
                    && crate::travel::chebyshev_dist(s.tile, tcenter) <= 2
            });
            if !has_siege_scene {
                let atk_col = world
                    .title(attacker_realm)
                    .map(|t| t.color_idx)
                    .unwrap_or(1);
                world.push_visual_scene(VisualScene {
                    kind: VisualSceneKind::SiegeAssault,
                    tile: tcenter,
                    secondary_tile: world.armies.get(army_id.index()).map(|a| a.tile),
                    realm_color: atk_col,
                    participants: Vec::new(),
                    ttl_subticks: 10,
                    label: "Active Siege".to_string(),
                });
            }
        }

        // 4. Starvation, Siege Plague & Bread Riots once Granary Stores hit 0!
        // (During a Liberation Siege of a friendly town, citizens resist the enemy garrison rather than starving!)
        if stores_left == 0 && !is_liberation {
            daily_progress = daily_progress.saturating_add(4);
            world.sieges[si].bread_riot_pressure =
                world.sieges[si].bread_riot_pressure.saturating_add(12).min(100);
            if let Some(t) = world.town_mut(town_id) {
                t.unrest = t.unrest.saturating_add(4).min(100);
            }

            // Starvation mortality every 5th day of empty granaries (protect towns <= 10 from wipeout).
            if days_elapsed.is_multiple_of(5) {
                let victim = world.town(town_id).and_then(|t| {
                    if t.residents.len() <= 10 {
                        return None;
                    }
                    t.residents
                        .iter()
                        .copied()
                        .find(|&pid| {
                            Some(pid) != world.inhabited_person
                                && !crate::titles::is_sitting_ruler(world, pid)
                                && world.person(pid).is_some_and(|p| p.alive)
                        })
                });
                if let Some(v) = victim {
                    crate::people::on_person_died(world, v, DeathCause::SiegeStarvation);
                }
            }

            // Siege Plague outbreak during prolonged squalor!
            let has_plague_ward = crate::mystic::town_has_site_kind(world, town_id, SiteKind::HollowOak)
                || world.town(town_id).is_some_and(|t| {
                    t.residents.iter().any(|&pid| {
                        crate::mystic::person_has_artifact(world, pid, ArtifactKind::LanternOfTheDawn)
                    })
                });
            if days_elapsed >= 16
                && !world.sieges[si].siege_plague_active
                && !has_plague_ward
                && world.rng.chance_pct(15)
            {
                world.sieges[si].siege_plague_active = true;
                crate::plague::spawn_plague_at_town(
                    world,
                    town_id,
                    Some("Siege Flux".to_string()),
                    30,
                    "Starvation and overcrowding inside locked siege walls sparked Siege Plague.",
                );
            }

            // Bread Riots forcing desperate Gate Surrender + VisualSceneKind::RiotMob!
            if world.sieges[si].bread_riot_pressure >= 55 {
                let was_rioting = world.town(town_id).is_some_and(|t| t.in_riot);
                if let Some(t) = world.town_mut(town_id) {
                    t.in_riot = true;
                }
                if !was_rioting {
                    let center = crate::travel::safe_town_tile(world, town_id);
                    world.push_visual_scene(VisualScene {
                        kind: VisualSceneKind::RiotMob,
                        tile: center,
                        secondary_tile: None,
                        realm_color: 0,
                        participants: Vec::new(),
                        ttl_subticks: 16,
                        label: "Bread riot at the gates".to_string(),
                    });
                }
                daily_progress = daily_progress.saturating_add(14);
            }
        }

        // Update breach level visually for Stone/Timber walls (`0..=3`).
        world.sieges[si].progress = world.sieges[si].progress.saturating_add(daily_progress).min(100);
        let prog = world.sieges[si].progress;
        world.sieges[si].breach_level = if prog >= 85 {
            3
        } else if prog >= 55 {
            2
        } else if prog >= 30 {
            1
        } else {
            0
        };

        if prog >= 100 {
            fallen_sieges.push(world.sieges[si].clone());
        }
    }

    // Lift invalidated sieges cleanly (clearing scenes & ship blockades!).
    if !invalid_towns.is_empty() {
        for tid in &invalid_towns {
            if let Some(t) = world.town_mut(*tid) {
                t.under_siege = None;
                t.blockaded_by = None;
                t.in_riot = false;
            }
            if let Some(c) = world.town(*tid).map(|t| t.center) {
                world.active_scenes.retain(|sc| {
                    !(sc.kind == VisualSceneKind::SiegeAssault
                        && crate::travel::chebyshev_dist(sc.tile, c) <= 5)
                });
            }
        }
        for ship in &mut world.ships {
            if ship.active
                && ship
                    .blockading_town
                    .is_some_and(|bt| invalid_towns.contains(&bt))
            {
                ship.blockading_town = None;
            }
        }
        world.sieges.retain(|s| !invalid_towns.contains(&s.town_id));
    }

    // Resolve fallen towns!
    for siege in fallen_sieges {
        resolve_siege_fall(world, siege);
    }
}

fn resolve_siege_fall(world: &mut SimWorld, siege: Siege) {
    world.sieges.retain(|s| s.town_id != siege.town_id);

    let (town_name, center, loot_gold, is_capital, def_gear, def_barony, stores_remaining) = match world.town(siege.town_id) {
        Some(t) => (
            t.name.clone(),
            t.center,
            (t.treasury / 4).min(90),
            world
                .title(crate::titles::top_liege(world, t.barony_title))
                .is_some_and(|top| top.capital_town == Some(siege.town_id)),
            t.gear_tier,
            t.barony_title,
            t.siege_stores_days,
        ),
        None => return,
    };

    let is_liberation = world
        .active_wars
        .iter()
        .find(|w| w.id == siege.war_id)
        .is_some_and(|w| {
            crate::war::is_town_held_by_enemy(world, w, siege.attacker_realm, siege.town_id).1
        });
    let occupier_realm_opt = world
        .active_wars
        .iter()
        .find(|w| w.id == siege.war_id)
        .and_then(|w| w.occupied_by.get(&siege.town_id).copied());

    if let Some(t) = world.town_mut(siege.town_id) {
        t.under_siege = None;
        t.blockaded_by = None;
        t.in_riot = false;
        t.siege_stores_days = 0;
        if !is_liberation {
            t.war_scar_seasons = t.war_scar_seasons.max(8);
            t.garrison_strength = (t.garrison_strength / 3).max(2);
        } else {
            t.garrison_strength = t.garrison_strength.max(4);
        }
    }
    for ship in &mut world.ships {
        if ship.active && ship.blockading_town == Some(siege.town_id) {
            ship.blockading_town = None;
        }
    }

    if is_liberation {
        // Friendly Liberation Siege victory: restore control cleanly without looting or sacking own city!
        let atk_name = world
            .title(siege.attacker_realm)
            .map(|t| t.name.clone())
            .unwrap_or_else(|| "Liberators".to_string());
        let occ_name = occupier_realm_opt
            .and_then(|r| world.title(r))
            .map(|t| t.name.clone())
            .unwrap_or_else(|| "Occupying Garrison".to_string());
        let atk_gear = world
            .armies
            .get(siege.besieger_army.index())
            .map(|a| a.gear_tier)
            .unwrap_or(crate::types::GearTier::Tier0);
        let atk_count = world
            .armies
            .get(siege.besieger_army.index())
            .map(|a| (a.soldiers.len() as u16).max(1))
            .unwrap_or(6);
        let atk_comp = world
            .armies
            .get(siege.besieger_army.index())
            .map(|a| a.composition)
            .unwrap_or(crate::types::ArmyComposition {
                infantry: atk_count,
                cavalry: 0,
                archers_marines: 0,
            });
        let mut atk_losses = 0u16;
        if atk_count >= 5 {
            if let Some(s_id) = world
                .armies
                .get(siege.besieger_army.index())
                .and_then(|a| {
                    a.soldiers
                        .iter()
                        .rev()
                        .copied()
                        .find(|&pid| Some(pid) != world.inhabited_person && world.person(pid).is_some_and(|p| p.alive))
                })
            {
                crate::people::on_person_died(world, s_id, DeathCause::Battle);
                if let Some(a) = world.armies.get_mut(siege.besieger_army.index()) {
                    a.soldiers.retain(|&id| id != s_id);
                    a.horses_mounted =
                        a.horses_mounted.min(a.soldiers.len().min(u16::MAX as usize) as u16);
                }
                atk_losses = 1;
            }
        }
        let def_garrison_cnt = world
            .town(siege.town_id)
            .map(|t| t.garrison_strength.max(4))
            .unwrap_or(4);
        let def_losses = (def_garrison_cnt / 2).clamp(1, 4);
        let terrain = world.tile(center.0, center.1).terrain;
        let real_atk_power = world
            .armies
            .get(siege.besieger_army.index())
            .map(|a| crate::war::compute_army_power(world, a, terrain, 0))
            .filter(|&p| p > 0)
            .unwrap_or((atk_count as u32) * 140);
        let real_def_power = ((def_garrison_cnt as f32 * 18.0 * def_gear.multiplier()) * 10.0)
            .round()
            .max(10.0) as u32;

        world.active_scenes.retain(|sc| {
            !(sc.kind == VisualSceneKind::SiegeAssault
                && crate::travel::chebyshev_dist(sc.tile, center) <= 5)
        });

        let battle_rec = BattleRecord {
            year: world.clock.year,
            season: world.clock.season,
            location: center,
            town_id: Some(siege.town_id),
            attacker_name: atk_name.clone(),
            defender_name: occ_name.clone(),
            attacker_count: atk_count,
            defender_count: def_garrison_cnt,
            attacker_inf: atk_comp.infantry,
            attacker_cav: atk_comp.cavalry,
            attacker_arch: atk_comp.archers_marines,
            defender_inf: def_garrison_cnt,
            defender_cav: 0,
            defender_arch: 0,
            attacker_power_x10: real_atk_power,
            defender_power_x10: real_def_power,
            attacker_gear: atk_gear,
            defender_gear: def_gear,
            attacker_cmd_bonus_pct: 10,
            defender_cmd_bonus_pct: 0,
            wall_bonus_pct: 0,
            terrain_bonus_pct: 0,
            attacker_roll_pct: 8,
            defender_roll_pct: -6,
            attacker_casualties: atk_losses,
            defender_casualties: def_losses,
            prisoners_taken: 0,
            attacker_won: true,
            summary_line: format!(
                "{} liberated {} from {} after {} days of siege — losses {}-{}.",
                atk_name, town_name, occ_name, siege.days_elapsed, atk_losses, def_losses
            ),
        };
        if let Some(war) = world.active_wars.iter_mut().find(|w| w.id == siege.war_id) {
            war.battles.push(battle_rec.clone());
        }
        let decisive_peace = crate::war::apply_liberation_war_score(
            world,
            siege.war_id,
            siege.town_id,
            siege.attacker_realm,
        );
        if let Some(t) = world.town_mut(siege.town_id) {
            t.last_battle = Some(battle_rec);
        }
        world.counters.sieges_fallen = world.counters.sieges_fallen.saturating_add(1);
    crate::struggles::record_catalyst(
        world,
        world.tile(center.0, center.1).region_id,
        crate::types::StruggleCatalyst::SiegeFall,
        10,
    );
        if let Some(a) = world.armies.get_mut(siege.besieger_army.index()) {
            a.camped_tonight = false;
            a.target_town = None;
        }
        let war_origin = world
            .active_wars
            .iter()
            .find(|w| w.id == siege.war_id)
            .and_then(|w| w.origin_chronicle_id);
        let sparked = siege.origin_chronicle_id.or(war_origin);
        crate::war::sync_town_garrison_strength(world, siege.town_id);
        crate::chronicle::log_chronicle(
            world,
            ChronicleCategory::War,
            true,
            format!(
                "{} liberated {} from {} after {} days of siege",
                atk_name, town_name, occ_name, siege.days_elapsed
            ),
            "Citizens threw open the gates as the occupying garrison was driven out.".to_string(),
            Some(siege.town_id),
            Some(center),
            Vec::new(),
            sparked,
        );
        if let Some(outcome) = decisive_peace {
            crate::war::end_war(world, siege.war_id, outcome);
        }
        return;
    }

    // Transfer conserved siege loot to attacker's capital town!
    let atk_capital = world
        .title(siege.attacker_realm)
        .and_then(|t| t.capital_town.or(t.town_id));
    if let Some(cap) = atk_capital {
        if cap != siege.town_id && loot_gold > 0 {
            let _ = crate::economy::transfer_town_gold(world, siege.town_id, cap, loot_gold);
        }
    }

    // Final assault / surrender casualties (proportional to breach violence; protect small towns <= 10!).
    let mut def_losses = 0u16;
    let mut atk_losses = 0u16;
    let def_kill_cap: usize = if siege.breach_level >= 2 { 3 } else { 1 };
    for _ in 0..def_kill_cap {
        let defender_victim = world.town(siege.town_id).and_then(|t| {
            if t.residents.len() <= 10 {
                return None;
            }
            t.residents.iter().copied().find(|&pid| {
                Some(pid) != world.inhabited_person
                    && !crate::titles::is_sitting_ruler(world, pid)
                    && world.person(pid).is_some_and(|p| p.alive && p.age >= 16)
            })
        });
        if let Some(v) = defender_victim {
            crate::people::on_person_died(world, v, DeathCause::Battle);
            def_losses += 1;
        } else {
            break;
        }
    }
    if def_losses == 0 {
        def_losses = 1;
    }

    let atk_gear = world
        .armies
        .get(siege.besieger_army.index())
        .map(|a| a.gear_tier)
        .unwrap_or(crate::types::GearTier::Tier0);
    let atk_count = world
        .armies
        .get(siege.besieger_army.index())
        .map(|a| (a.soldiers.len() as u16).max(1))
        .unwrap_or(6);
    let atk_kill_cap: usize = if siege.breach_level >= 2 && atk_count >= 8 {
        2
    } else if atk_count > 3 && world.rng.chance_pct(55) {
        1
    } else {
        0
    };
    for _ in 0..atk_kill_cap {
        if let Some(s_id) = world
            .armies
            .get(siege.besieger_army.index())
            .and_then(|a| {
                a.soldiers
                    .iter()
                    .rev()
                    .copied()
                    .find(|&pid| Some(pid) != world.inhabited_person && world.person(pid).is_some_and(|p| p.alive))
            })
        {
            crate::people::on_person_died(world, s_id, DeathCause::Battle);
            if let Some(a) = world.armies.get_mut(siege.besieger_army.index()) {
                a.soldiers.retain(|&id| id != s_id);
            }
            atk_losses += 1;
        }
    }

    // Siege Loot: 45% chance to seize a Mythic Artifact held inside the fallen town!
    let commander_or_ruler = world
        .armies
        .get(siege.besieger_army.index())
        .and_then(|a| a.commander)
        .or_else(|| world.title(siege.attacker_realm).and_then(|t| t.holder));
    if let Some(victor) = commander_or_ruler {
        let lootable_art = world.town(siege.town_id).and_then(|t| {
            t.residents.iter().find_map(|&pid| {
                world.person(pid).and_then(|p| {
                    p.artifacts
                        .iter()
                        .copied()
                        .find(|&aid| world.artifacts.get(aid.index()).is_some_and(|a| a.is_mythic))
                })
            })
        });
        if let Some(aid) = lootable_art {
            if world.rng.chance_pct(55) {
                crate::mystic::transfer_artifact(
                    world,
                    aid,
                    victor,
                    &format!("the sack of {}", town_name),
                );
                let vname = world.full_name(victor);
                let yr = world.clock.year;
                if let Some(art) = world.artifacts.get_mut(aid.index()) {
                    art.provenance.push(crate::types::ProvenanceHop {
                        year: yr,
                        holder_name: vname,
                        town_name: town_name.clone(),
                        reason: format!("Looted in the sack of {}", town_name),
                    });
                    if art.provenance.len() > 5 {
                        let excess = art.provenance.len() - 5;
                        art.provenance.drain(..excess);
                    }
                }
            }
        }
    }

    let war_origin = world
        .active_wars
        .iter()
        .find(|w| w.id == siege.war_id)
        .and_then(|w| w.origin_chronicle_id);
    let siege_sparked = siege.origin_chronicle_id.or(war_origin);

    // Lootable Relic seizure on sack: relocate a sacred Relic housed in the fallen town to the
    // captor's capital Temple + Chronicle!
    if let Some(cap) = atk_capital {
        if cap != siege.town_id && world.town(cap).is_some_and(|t| t.alive) {
            if let Some(ri) = world
                .relics
                .iter()
                .position(|r| r.housed_in_town == siege.town_id)
            {
                let relic_name = world.relics[ri].name.clone();
                world.relics[ri].housed_in_town = cap;
                let cap_name = world
                    .town(cap)
                    .map(|t| t.name.clone())
                    .unwrap_or_else(|| "the captor capital".to_string());
                let cap_has_temple = world.town(cap).is_some_and(|t| {
                    t.buildings.iter().any(|bid| {
                        world
                            .buildings
                            .get(bid.index())
                            .is_some_and(|b| b.kind == BuildingKind::Temple)
                    })
                });
                let atk_title_name = world
                    .title(siege.attacker_realm)
                    .map(|t| t.name.clone())
                    .unwrap_or_else(|| "The victors".to_string());
                crate::chronicle::log_chronicle(
                    world,
                    ChronicleCategory::Faith,
                    true,
                    format!(
                        "{} seized the sacred relic {} from {} and bore it to {}",
                        atk_title_name, relic_name, town_name, cap_name
                    ),
                    format!(
                        "Carried off as a trophy during the sack of {} and enshrined in {}{}.",
                        town_name,
                        cap_name,
                        if cap_has_temple { "'s Temple" } else { "" }
                    ),
                    Some(cap),
                    world.town(cap).map(|t| t.center),
                    Vec::new(),
                    siege_sparked,
                );
            }
        }
    }

    // Sack genuinely damages or burns the Library, destroying manuscripts and slowing regional lore!
    crate::tech::sack_town_library_lore(world, siege.town_id, atk_capital);
    let lib_bid = world
        .town(siege.town_id)
        .and_then(|t| {
            t.buildings.iter().copied().find(|bid| {
                world
                    .buildings
                    .get(bid.index())
                    .is_some_and(|b| b.kind == BuildingKind::Library && b.condition > 0)
            })
        });
    if let Some(bid) = lib_bid {
        if world.rng.chance_pct(60) {
            let mut destroyed_lib = false;
            let mut lib_tile = center;
            if let Some(b) = world.buildings.get_mut(bid.index()) {
                lib_tile = b.tile;
                b.condition = b.condition.saturating_sub(55);
                if b.condition == 0 {
                    destroyed_lib = true;
                }
            }
            if destroyed_lib {
                if world.in_bounds(lib_tile.0 as i32, lib_tile.1 as i32)
                    && world.tile(lib_tile.0, lib_tile.1).building == Some(bid)
                {
                    world.tile_mut(lib_tile.0, lib_tile.1).building = None;
                }
                if let Some(t) = world.town_mut(siege.town_id) {
                    t.buildings.retain(|&id| id != bid);
                }
            }
            if let Some(t) = world.town_mut(siege.town_id) {
                // Burn half of unfinished research manuscripts
                for prog in t.tech_progress.values_mut() {
                    *prog /= 2;
                }
            }
            let lost_tech_lbl = if destroyed_lib {
                crate::tech::apply_dark_age_sack_regression(world, siege.town_id)
                    .map(|tech| tech.label())
            } else {
                None
            };
            crate::chronicle::log_chronicle(
                world,
                ChronicleCategory::Tech,
                true,
                format!(
                    "The Library of {} {} during the sack",
                    town_name,
                    if destroyed_lib { "burned to ashes" } else { "was looted and scorched" }
                ),
                format!(
                    "Unfinished manuscripts were destroyed{} and regional scholarship suffered.",
                    lost_tech_lbl
                        .map(|l| format!(" (lore of {} lost)", l))
                        .unwrap_or_default()
                ),
                Some(siege.town_id),
                Some(lib_tile),
                Vec::new(),
                siege_sparked,
            );
        }
    }

    // Skilled Refugee Brain Drain out of the fallen city!
    crate::plague::trigger_refugee_brain_drain(world, siege.town_id, &format!("the fall of {}", town_name));

    world.active_scenes.retain(|sc| {
        !(sc.kind == VisualSceneKind::SiegeAssault
            && crate::travel::chebyshev_dist(sc.tile, center) <= 5)
    });

    // Update War Occupation & War Goal Score!
    let atk_name = world
        .title(siege.attacker_realm)
        .map(|t| t.name.clone())
        .unwrap_or_else(|| "Attackers".to_string());
    let def_top = crate::titles::top_liege(world, def_barony);
    let def_name = if def_top == siege.attacker_realm {
        world
            .title(def_barony)
            .map(|t| t.name.clone())
            .filter(|n| n != &atk_name)
            .unwrap_or_else(|| format!("Garrison of {}", town_name))
    } else {
        world
            .title(def_top)
            .map(|t| t.name.clone())
            .unwrap_or_else(|| town_name.clone())
    };

    let cause_text = if siege.bread_riot_pressure >= 55 {
        "starving citizens threw open the gates in bread riots"
    } else if siege.has_engines && siege.breach_level >= 2 {
        "Siegecraft trebuchets and rams breached the ramparts"
    } else if siege.siege_plague_active {
        "siege sickness broke the defending garrison"
    } else if stores_remaining > 0 {
        "prolonged sapping and assaults forced the defenders to yield"
    } else {
        "depleted granaries forced an honourable gate surrender"
    };

    let atk_comp = world
        .armies
        .get(siege.besieger_army.index())
        .map(|a| a.composition)
        .unwrap_or(crate::types::ArmyComposition {
            infantry: atk_count,
            cavalry: 0,
            archers_marines: 0,
        });
    let terrain = world.tile(center.0, center.1).terrain;
    let real_atk_power = world
        .armies
        .get(siege.besieger_army.index())
        .map(|a| crate::war::compute_army_power(world, a, terrain, 0))
        .filter(|&p| p > 0)
        .unwrap_or((atk_count as u32) * 140);
    let def_garrison_cnt = def_losses.saturating_add(4);
    let real_def_power = ((def_garrison_cnt as f32 * 18.0 * def_gear.multiplier()) * 10.0)
        .round()
        .max(10.0) as u32;

    let battle_rec = BattleRecord {
        year: world.clock.year,
        season: world.clock.season,
        location: center,
        town_id: Some(siege.town_id),
        attacker_name: atk_name.clone(),
        defender_name: def_name.clone(),
        attacker_count: atk_count,
        defender_count: def_garrison_cnt,
        attacker_inf: atk_comp.infantry,
        attacker_cav: atk_comp.cavalry,
        attacker_arch: atk_comp.archers_marines,
        defender_inf: def_garrison_cnt,
        defender_cav: 0,
        defender_arch: 0,
        attacker_power_x10: real_atk_power,
        defender_power_x10: real_def_power,
        attacker_gear: atk_gear,
        defender_gear: def_gear,
        attacker_cmd_bonus_pct: 10,
        defender_cmd_bonus_pct: 0,
        wall_bonus_pct: 0,
        terrain_bonus_pct: 0,
        attacker_roll_pct: 8,
        defender_roll_pct: -6,
        attacker_casualties: atk_losses,
        defender_casualties: def_losses,
        prisoners_taken: 0,
        attacker_won: true,
        summary_line: format!(
            "{} fell to {} ({}): {} ({}) vs {} ({}), losses {}-{}.",
            town_name,
            atk_name,
            cause_text,
            atk_name,
            atk_gear.short_label(),
            def_name,
            def_gear.short_label(),
            atk_losses,
            def_losses
        ),
    };

    let _ = is_capital;
    if let Some(war) = world.active_wars.iter_mut().find(|w| w.id == siege.war_id) {
        war.battles.push(battle_rec.clone());
    }
    let decisive_peace = crate::war::apply_occupation_war_score(
        world,
        siege.war_id,
        siege.town_id,
        siege.attacker_realm,
    );
    if let Some(t) = world.town_mut(siege.town_id) {
        t.last_battle = Some(battle_rec);
    }

    world.counters.sieges_fallen = world.counters.sieges_fallen.saturating_add(1);
    crate::struggles::record_catalyst(
        world,
        world.tile(center.0, center.1).region_id,
        crate::types::StruggleCatalyst::SiegeFall,
        10,
    );

    // Clear army camping flag so victorious army can advance to next target!
    if let Some(a) = world.armies.get_mut(siege.besieger_army.index()) {
        a.camped_tonight = false;
        a.target_town = None;
    }
    crate::war::sync_town_garrison_strength(world, siege.town_id);

    crate::chronicle::log_chronicle(
        world,
        ChronicleCategory::War,
        true,
        format!("{} fell to {} after {} days of siege", town_name, atk_name, siege.days_elapsed),
        format!(
            "Occupied after {} ({}g looted).",
            cause_text, loot_gold
        ),
        Some(siege.town_id),
        Some(center),
        Vec::new(),
        siege_sparked,
    );

    if let Some(outcome) = decisive_peace {
        crate::war::end_war(world, siege.war_id, outcome);
    }
}

/// Atomically lifts any active siege conducted by `army_id`, clearing `Town::under_siege`,
/// `Town::blockaded_by`, and lingering `SiegeAssault` scenes (`B-13`).
pub fn lift_sieges_for_army(world: &mut SimWorld, army_id: ArmyId) {
    let freed_towns: Vec<TownId> = world
        .sieges
        .iter()
        .filter(|s| s.besieger_army == army_id)
        .map(|s| s.town_id)
        .collect();
    if freed_towns.is_empty() {
        return;
    }
    world.sieges.retain(|s| s.besieger_army != army_id);
    for tid in &freed_towns {
        if let Some(t) = world.town_mut(*tid) {
            t.under_siege = None;
            t.blockaded_by = None;
            t.in_riot = false;
        }
        if let Some(c) = world.town(*tid).map(|t| t.center) {
            world.active_scenes.retain(|sc| {
                !(sc.kind == VisualSceneKind::SiegeAssault
                    && crate::travel::chebyshev_dist(sc.tile, c) <= 5)
            });
        }
    }
    for ship in &mut world.ships {
        if ship.active
            && ship
                .blockading_town
                .is_some_and(|bt| freed_towns.contains(&bt))
        {
            ship.blockading_town = None;
        }
    }
}

/// Atomically lifts all sieges associated with `war_id`, clears `Town::under_siege` and
/// `Town::blockaded_by`, and lifts all naval blockades for `war_id`.
pub fn lift_sieges_for_war(world: &mut SimWorld, war_id: WarId) {
    let affected_towns: Vec<TownId> = world
        .sieges
        .iter()
        .filter(|s| s.war_id == war_id)
        .map(|s| s.town_id)
        .collect();
    world.sieges.retain(|s| s.war_id != war_id);
    for town in &mut world.towns {
        if town.under_siege == Some(war_id) || affected_towns.contains(&town.id) {
            town.under_siege = None;
            town.blockaded_by = None;
            town.in_riot = false;
        }
    }
    let centers: Vec<(u16, u16)> = affected_towns
        .iter()
        .filter_map(|tid| world.town(*tid).map(|t| t.center))
        .collect();
    if !centers.is_empty() {
        world.active_scenes.retain(|sc| {
            !(sc.kind == VisualSceneKind::SiegeAssault
                && centers
                    .iter()
                    .any(|&c| crate::travel::chebyshev_dist(sc.tile, c) <= 5))
        });
    }
    crate::maritime::lift_blockades_for_war(world, war_id);
}

/// Helper: returns `true` if a civilian attempting to enter/leave `town_id` would breach a locked siege.
pub fn is_civilian_blocked_by_siege(world: &SimWorld, town_id: TownId) -> bool {
    world.town(town_id).is_some_and(|t| t.under_siege.is_some())
}

/// Safety guard: ensures no town retains a dead `InTown` task outside walls during siege.
pub fn enforce_siege_lockdown_for_person(
    world: &mut SimWorld,
    person_id: crate::id::PersonId,
    town_id: TownId,
) {
    if !is_civilian_blocked_by_siege(world, town_id) {
        return;
    }
    let center = crate::travel::safe_town_tile(world, town_id);
    if let Some(p) = world.person_mut(person_id) {
        if matches!(p.activity, ActivityMode::InTown { .. }) {
            p.tile = center;
            p.activity = ActivityMode::InTown {
                task: TownTask::Idle,
            };
        }
    }
}
