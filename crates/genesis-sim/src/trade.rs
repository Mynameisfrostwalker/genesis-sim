//! Physical land caravans & docked sea Trade Cogs moving real biome-locked surplus goods,
//! `+35` intra-realm partner priority, intra-realm famine relief shipments, New World
//! sibling-colony trade & port tolls, bridge/pass tolls, zero trade through blockaded ports,
//! and carrier intel + trade-hub rumor propagation.
//! Owned in Wave 2B by `sim-world`.

use crate::id::{CaravanId, PersonId, ShipId, TownId};
use crate::types::*;
use crate::world::SimWorld;

/// Daily trade tick: advances physical land caravans, collects bridge/pass tolls,
/// dispatches new surplus arbitrage & intra-realm famine relief caravans, and assigns
/// surplus sea cargo to idle unblockaded Trade Cogs.
pub fn step_day_trade(world: &mut SimWorld) {
    // 1. Advance existing physical land caravans along validated walkable land/bridge paths
    advance_caravans(world);

    // 2. Dispatch new land caravans (amortized daily by town bucket for O(1) flat performance!)
    let bucket = (world.clock.day_in_season.saturating_sub(1)) as usize;
    let active_caravans = world.caravans.iter().filter(|c| c.active).count();
    let max_caravans = match world.rules.map_size {
        WorldSize::Small => 18,
        WorldSize::Standard => 26,
        WorldSize::Grand => 38,
        WorldSize::Vast => 56,
        WorldSize::Colossal => 76,
        WorldSize::Titanic => 96,
    };

    if active_caravans < max_caravans {
        let town_ids: Vec<TownId> = world
            .towns
            .iter()
            .enumerate()
            .filter(|(idx, t)| t.alive && idx % 8 == bucket)
            .map(|(_, t)| t.id)
            .collect();

        for tid in town_ids {
            if world.caravans.iter().filter(|c| c.active).count() >= max_caravans {
                break;
            }
            // Limit 2 active outbound caravans per town
            let from_here = world
                .caravans
                .iter()
                .filter(|c| c.active && c.origin_town == tid)
                .count();
            if from_here >= 2 {
                continue;
            }
            if let Some((target, is_relief)) = pick_best_land_trade_target(world, tid) {
                let _ = dispatch_caravan_internal(world, tid, target, is_relief);
            }
        }
    }

    // 2b. Cohesive Realm Emergency Relief: surplus sister towns immediately supply starving/freezing towns in the same realm!
    if world.clock.day_in_season == 3 {
        dispatch_realm_emergency_relief(world);
    }

    // 3. Assign cargo to idle unblockaded Sea Trade Cogs (and settle arrived Trade Cogs)
    step_sea_trade_cogs(world);
}

/// Cohesive multi-town realm relief: if a Duchy/Kingdom/Empire town faces food or winter firewood
/// shortage while a sister town in the same sovereign realm holds surplus, immediately dispatch
/// an emergency land caravan (same landmass) or coastal sea supply transfer (unblockaded ports).
fn dispatch_realm_emergency_relief(world: &mut SimWorld) {
    let is_winter = world.clock.season == Season::Winter;
    let mut needy: Vec<(TownId, crate::id::TitleId, u16, bool)> = Vec::new();
    for t in &world.towns {
        if !t.alive || t.under_siege.is_some() {
            continue;
        }
        let pop = (t.residents.len() as u32).max(1);
        let food = t.granary_food
            + t.stockpiles[GoodKind::Grain as usize]
            + t.stockpiles[GoodKind::Bread as usize]
            + t.stockpiles[GoodKind::Fish as usize];
        let low_food = food < pop.saturating_mul(2).max(16);
        let low_wood = is_winter && t.stockpiles[GoodKind::Firewood as usize] < pop.max(10);
        if low_food || low_wood {
            let top = crate::titles::top_liege(world, t.barony_title);
            needy.push((t.id, top, t.landmass_id, low_food));
        }
    }

    for (dst_id, top_realm, dst_lm, needs_food) in needy {
        let donor = world
            .towns
            .iter()
            .filter(|t| {
                t.alive
                    && t.id != dst_id
                    && t.under_siege.is_none()
                    && !t.gates_quarantined
                    && crate::titles::top_liege(world, t.barony_title) == top_realm
                    && t.known_towns.contains(&dst_id)
            })
            .filter_map(|t| {
                let pop = (t.residents.len() as u32).max(1);
                let good = if needs_food {
                    [GoodKind::Grain, GoodKind::Bread, GoodKind::Fish]
                        .into_iter()
                        .find(|&g| t.stockpiles[g as usize] >= (pop * 2).max(20))?
                } else if t.stockpiles[GoodKind::Firewood as usize] >= (pop * 2).max(20) {
                    GoodKind::Firewood
                } else {
                    return None;
                };
                let same_land = t.landmass_id != 0 && t.landmass_id == dst_lm;
                let sea_ok = !same_land
                    && t.has_ocean_access
                    && t.dock_tier > 0
                    && t.blockaded_by.is_none()
                    && world.town(dst_id).is_some_and(|dt| {
                        dt.has_ocean_access && dt.dock_tier > 0 && dt.blockaded_by.is_none()
                    });
                if !same_land && !sea_ok {
                    return None;
                }
                let avail = t.stockpiles[good as usize];
                Some((t.id, good, avail, same_land))
            })
            .max_by_key(|&(_, _, avail, same_land)| (same_land, avail));

        let Some((src_id, good, avail, same_land)) = donor else {
            continue;
        };
        let qty = (avail / 4).clamp(6, 24);
        if same_land {
            // Avoid stacking multiple simultaneous relief caravans to the exact same town
            let already_en_route = world.caravans.iter().any(|c| {
                c.active && !c.returning && c.origin_town == src_id && c.target_town == dst_id
            });
            if !already_en_route {
                let _ = dispatch_caravan_internal(world, src_id, dst_id, true);
            }
        } else {
            // Physical cross-island sea relief (`S-3`): load onto an idle unblockaded TradeCog!
            let ship_start = world.first_active_ship.min(world.ships.len());
            let already_sailing = world.ships[ship_start..].iter().any(|s| {
                s.active
                    && s.kind == ShipKind::TradeCog
                    && !s.returning
                    && s.owner_town == Some(src_id)
                    && s.target_town == Some(dst_id)
            });
            if already_sailing {
                continue;
            }
            let idle_cog = world.ships[ship_start..]
                .iter()
                .find(|s| {
                    s.active
                        && s.kind == ShipKind::TradeCog
                        && s.owner_town == Some(src_id)
                        && s.target_town.is_none()
                        && s.cargo_good.is_none()
                        && s.path.is_empty()
                })
                .map(|s| (s.id, s.tile));
            if let Some((cog_id, cur_tile)) = idle_cog {
                if let Some(sea_path) = crate::topology::find_town_sea_route(world, src_id, dst_id) {
                    let moved = world
                        .town_mut(src_id)
                        .map(|s| {
                            let take = qty.min(s.stockpiles[good as usize]);
                            s.stockpiles[good as usize] -= take;
                            take
                        })
                        .unwrap_or(0);
                    if moved > 0 {
                        if let Some(ship) = world.ships.get_mut(cog_id.index()) {
                            ship.cargo_good = Some(good);
                            ship.cargo_amount = moved as u16;
                            ship.target_town = Some(dst_id);
                            ship.target_tile = *sea_path.last().unwrap_or(&cur_tile);
                            ship.path = sea_path;
                            ship.returning = false;
                        }
                        world.counters.intra_realm_relief_shipments =
                            world.counters.intra_realm_relief_shipments.saturating_add(1);
                    }
                }
            }
        }
    }
}

/// Public helper to dispatch a physical land caravan between two known same-landmass towns.
pub fn dispatch_caravan(
    world: &mut SimWorld,
    origin: TownId,
    target: TownId,
) -> Option<CaravanId> {
    dispatch_caravan_internal(world, origin, target, false)
}

fn dispatch_caravan_internal(
    world: &mut SimWorld,
    origin: TownId,
    target: TownId,
    is_relief: bool,
) -> Option<CaravanId> {
    if !crate::diplomacy::can_towns_interact(world, origin, target, false, false) {
        return None;
    }
    let (Some(o_town), Some(t_town)) = (world.town(origin), world.town(target)) else {
        return None;
    };
    if !o_town.alive
        || !t_town.alive
        || o_town.under_siege.is_some()
        || t_town.under_siege.is_some()
        || o_town.gates_quarantined
        || t_town.gates_quarantined
        || o_town.guild_strike_active
    {
        return None;
    }

    // Require at least 2 buildings (established settlement) and a real discovery before dispatching caravans!
    if o_town.known_towns.is_empty() || o_town.buildings.len() < 2 {
        return None;
    }

    let realm_o = crate::titles::top_liege(world, o_town.barony_title);
    let realm_t = crate::titles::top_liege(world, t_town.barony_title);
    if crate::war::are_realms_at_war(world, realm_o, realm_t) {
        return None;
    }
    let year_now = world.clock.year;
    let is_embargoed = world.town_locks.is_embargoed(realm_t, realm_o, year_now)
        || world.town_locks.is_embargoed(realm_o, realm_t, year_now);
    let is_blockaded = t_town.blockaded_by.is_some();

    let target_has_scaffolds = !t_town.scaffolds.is_empty();
    let target_at_war = crate::war::is_realm_at_war(world, realm_t);
    let (good, amount) = if is_relief {
        pick_famine_relief_cargo(o_town)?
    } else {
        pick_best_surplus_good(
            o_town,
            t_town,
            world.clock.season,
            target_has_scaffolds,
            target_at_war,
        )?
    };
    let scarce_contraband = matches!(
        good,
        GoodKind::IronOre
            | GoodKind::Arms
            | GoodKind::Salt
            | GoodKind::Spice
            | GoodKind::Horses
            | GoodKind::Grain
            | GoodKind::Bread
    );
    let is_smuggler = (is_embargoed || is_blockaded) && scarce_contraband;
    if is_embargoed && !is_smuggler {
        return None;
    }
    if amount < 4 {
        return None;
    }

    let path = crate::topology::find_town_land_route(world, origin, target)?;
    if path.len() < 2 {
        return None;
    }

    // Check origin actually has >= 4 units of `good` BEFORE assigning merchant (`zero_cargo_outbound_caravans == 0`)!
    if world
        .town(origin)
        .is_none_or(|o| o.stockpiles[good as usize] < 4)
    {
        return None;
    }

    // ALWAYS assign a real living Trader (prefer Burgher::Merchant, fallback to highest-trading non-ruler adult InTown).
    // Keep at least 4 adults home so small camps never empty out!
    let (merchant_id, in_town_adults) = match world.town(origin) {
        Some(t) => {
            let mut adults = 0usize;
            let mut best_merchant: Option<PersonId> = None;
            let mut best_fallback: Option<(u8, PersonId)> = None;
            for &pid in &t.residents {
                let Some(p) = world.person(pid) else {
                    continue;
                };
                if !p.alive || p.age < 16 {
                    continue;
                }
                if !matches!(p.activity, ActivityMode::InTown { .. }) {
                    continue;
                }
                adults += 1;
                if matches!(p.role, SocialRole::Ruler { .. }) || p.occupation_locked {
                    continue;
                }
                if matches!(
                    p.role,
                    SocialRole::Burgher {
                        craft: CraftKind::Merchant,
                        ..
                    }
                ) {
                    if best_merchant.is_none() {
                        best_merchant = Some(pid);
                    }
                } else if matches!(p.role, SocialRole::Commoner { .. }) {
                    let score = p.skills.trading;
                    if best_fallback.is_none_or(|(bs, _)| score > bs) {
                        best_fallback = Some((score, pid));
                    }
                }
            }
            (best_merchant.or_else(|| best_fallback.map(|(_, id)| id)), adults)
        }
        None => (None, 0),
    };
    if in_town_adults < 4 {
        return None;
    }
    let merchant_id = merchant_id?;

    // Deduct real cargo from origin town stockpile (strictly >= 4 units!)
    let actual_amount = {
        let o = world.town_mut(origin)?;
        let take = (amount as u32).min(o.stockpiles[good as usize]);
        if take < 4 {
            return None;
        }
        o.stockpiles[good as usize] -= take;
        take as u16
    };

    // Advance a tiny toll purse (conserved from origin treasury -> caravan -> bridge/pass owners -> origin)
    let purse = world
        .town_mut(origin)
        .map(|t| {
            let p = 8u32.min(t.treasury / 4);
            t.treasury -= p;
            p
        })
        .unwrap_or(0);

    // Outfit caravan with real town Horse if available (moves much faster across Vast/Colossal maps!)
    let mounted = world
        .town_mut(origin)
        .is_some_and(|t| {
            if t.stockpiles[GoodKind::Horses as usize] >= 1 {
                t.stockpiles[GoodKind::Horses as usize] -= 1;
                true
            } else {
                false
            }
        });

    // Hire armed mercenary/watch escort (2 guards for 6g conserved) for high-value or wealthy-town caravans!
    let high_value_cargo = matches!(
        good,
        GoodKind::IronOre
            | GoodKind::Arms
            | GoodKind::Spice
            | GoodKind::Luxuries
            | GoodKind::Horses
            | GoodKind::Tools
    );
    let mut escort_guards = 0u8;
    let can_hire_escort = world
        .town(origin)
        .is_some_and(|t| t.treasury >= 24 && (high_value_cargo || t.treasury >= 120));
    if can_hire_escort {
        let merc_camp = world
            .camps
            .iter()
            .find(|c| c.active && c.kind == CampKind::MercenaryCompany)
            .map(|c| c.id);
        let paid = if let Some(cid) = merc_camp {
            crate::economy::transfer_town_camp_gold(world, origin, cid, 6, true)
        } else {
            let watch_id = world.town(origin).and_then(|t| {
                t.residents.iter().copied().find(|&pid| {
                    world.person(pid).is_some_and(|p| {
                        p.alive
                            && matches!(
                                p.role,
                                SocialRole::Commoner {
                                    work: CommonerWork::Watchman
                                }
                            )
                    })
                })
            });
            if let Some(wid) = watch_id {
                crate::economy::transfer_person_town_gold(world, wid, origin, 6, false)
            } else {
                0
            }
        };
        if paid >= 4 {
            escort_guards = 2;
        }
    }

    let start_tile = path[0];
    let target_tile = *path.last().unwrap_or(&start_tile);
    let carry = carry_for_good(good);

    // Move the real Trader into FieldMissionKind::TradeCaravan visibly on the map
    if let Some(p) = world.person_mut(merchant_id) {
        p.prev_tile = p.tile;
        p.tile = start_tile;
        p.walk_target = None;
        p.walk_path.clear();
        p.carrying = carry;
        p.activity = ActivityMode::InFieldMission {
            mission: FieldMission {
                kind: FieldMissionKind::TradeCaravan,
                origin_town: origin,
                target_tile,
                rations_days: 45,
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

    let cid = CaravanId(
        world
            .caravans
            .iter()
            .map(|c| c.id.0)
            .max()
            .map_or(0, |m| m + 1),
    );
    world.caravans.push(Caravan {
        id: cid,
        origin_town: origin,
        target_town: target,
        merchant_id: Some(merchant_id),
        tile: start_tile,
        prev_tile: start_tile,
        path,
        good,
        amount: actual_amount,
        sold_good: None,
        sold_amount: 0,
        profit_earned: 0,
        starting_purse: purse,
        return_cargo_cost: 0,
        tolls_and_losses: 0,
        mounted,
        escort_guards,
        is_smuggler,
        gold_carried: purse,
        returning: false,
        active: true,
        vis_x: start_tile.0 as f32 + 0.5,
        vis_y: start_tile.1 as f32 + 0.5,
        vis_initialized: false,
    });

    if is_relief {
        world.counters.intra_realm_relief_shipments =
            world.counters.intra_realm_relief_shipments.saturating_add(1);
    }
    Some(cid)
}

#[inline]
fn carry_for_good(good: GoodKind) -> CarryKind {
    match good {
        GoodKind::Grain | GoodKind::Bread | GoodKind::Fish | GoodKind::Salt | GoodKind::Spice => {
            CarryKind::Grain
        }
        GoodKind::Timber | GoodKind::Firewood | GoodKind::Stone | GoodKind::IronOre => {
            CarryKind::Timber
        }
        _ => CarryKind::Scroll,
    }
}

fn return_trader_to_town(world: &mut SimWorld, merchant_id: Option<PersonId>, origin: TownId) {
    let Some(mid) = merchant_id else {
        return;
    };
    let safe_tile = world.town(origin).map(|t| t.center).unwrap_or((0, 0));
    if let Some(p) = world.person_mut(mid) {
        if !p.alive {
            return;
        }
        if matches!(
            p.activity,
            ActivityMode::InFieldMission {
                mission: FieldMission {
                    kind: FieldMissionKind::TradeCaravan,
                    ..
                }
            }
        ) {
            p.prev_tile = p.tile;
            p.tile = safe_tile;
            p.carrying = CarryKind::None;
            p.walk_target = None;
            p.walk_path.clear();
            p.activity = ActivityMode::InTown {
                task: TownTask::Trading,
            };
        }
    }
}

fn pick_best_land_trade_target(world: &SimWorld, origin: TownId) -> Option<(TownId, bool)> {
    let o_town = world.town(origin)?;
    if o_town.under_siege.is_some()
        || o_town.gates_quarantined
        || o_town.known_towns.is_empty()
        || o_town.buildings.len() < 2
    {
        return None;
    }
    let realm_o = crate::titles::top_liege(world, o_town.barony_title);
    let o_pop = o_town.residents.len() as u32;
    let o_food = o_town.granary_food
        + o_town.stockpiles[GoodKind::Grain as usize]
        + o_town.stockpiles[GoodKind::Bread as usize]
        + o_town.stockpiles[GoodKind::Fish as usize];
    let can_send_relief = o_food >= o_pop.saturating_mul(4).max(35);

    let mut best: Option<(i32, TownId, bool)> = None;
    for &other in &o_town.known_towns {
        if other == origin {
            continue;
        }
        let Some(t_town) = world.town(other) else {
            continue;
        };
        if !t_town.alive
            || t_town.landmass_id == 0
            || t_town.landmass_id != o_town.landmass_id
            || t_town.under_siege.is_some()
            || t_town.gates_quarantined
        {
            continue;
        }
        let realm_t = crate::titles::top_liege(world, t_town.barony_title);
        if crate::war::are_realms_at_war(world, realm_o, realm_t) {
            continue;
        }
        let embargoed = world.town_locks.is_embargoed(realm_t, realm_o, world.clock.year)
            || world.town_locks.is_embargoed(realm_o, realm_t, world.clock.year);
        if embargoed && !(world.clock.total_days + origin.0 + other.0).is_multiple_of(3) {
            continue;
        }

        let same_realm = realm_o == realm_t;
        let t_pop = t_town.residents.len() as u32;
        let t_food = t_town.granary_food
            + t_town.stockpiles[GoodKind::Grain as usize]
            + t_town.stockpiles[GoodKind::Bread as usize]
            + t_town.stockpiles[GoodKind::Fish as usize];

        // Priority 1: Emergency Famine Relief shipment (same-realm OR friendly/neutral partner when acute shortage!)
        let acute_famine = t_town.consecutive_starve_seasons > 0
            || t_food < t_pop.saturating_mul(2).max(16)
            || t_town.food_price_bp >= 240;
        let mild_shortage = same_realm && t_food < t_pop.saturating_mul(3).max(20);
        if can_send_relief
            && (acute_famine || mild_shortage)
            && pick_famine_relief_cargo(o_town).is_some()
        {
            let score = if acute_famine {
                if same_realm { 270 } else { 245 }
            } else {
                200
            };
            if best.is_none_or(|(bs, _, _)| score > bs) {
                best = Some((score, other, true));
            }
            continue;
        }

        // Priority 2: Need-driven surplus arbitrage with +35 intra-realm priority!
        let target_scaffolds = !t_town.scaffolds.is_empty();
        let target_at_war = crate::war::is_realm_at_war(world, realm_t);
        if let Some((good, _)) = pick_best_surplus_good(
            o_town,
            t_town,
            world.clock.season,
            target_scaffolds,
            target_at_war,
        ) {
            let spread = t_town.market_prices[good as usize] as i32
                - o_town.market_prices[good as usize] as i32;
            let mut score = spread * 8 + 15;
            // Dynamic food_price_bp elasticity bonus: merchants rush food to hungry towns!
            if matches!(good, GoodKind::Grain | GoodKind::Bread | GoodKind::Fish)
                && t_town.food_price_bp > 150
            {
                score += ((t_town.food_price_bp as i32 - 100) / 4).min(100);
            }
            if same_realm {
                score += 35; // Explicit +35 intra-realm trade priority!
            }
            if crate::titles::realm_capital_town(world, realm_t) == Some(other)
                && world
                    .title(realm_t)
                    .is_some_and(|ti| ti.tier >= TitleTier::Kingdom)
            {
                score += 25; // Kingdom & Empire capitals act as major regional trade magnets!
            }
            if is_new_world_colony_pair(world, origin, other) {
                score += 20; // Encourage intra-colony New World trade!
            }
            if t_town.founding_origin == crate::types::FoundingOrigin::TradeOutpost
                || o_town.founding_origin == crate::types::FoundingOrigin::TradeOutpost
            {
                score += 25; // Trade Outposts actively attract overland caravans!
            }
            let dist = (o_town.center.0.abs_diff(t_town.center.0)
                + o_town.center.1.abs_diff(t_town.center.1)) as i32;
            // MAPI Spatial Bulk Friction: bulky staples incur steep distance friction, compact luxuries travel far!
            score -= mapi_bulk_friction(good, dist);
            if best.is_none_or(|(bs, _, _)| score > bs) {
                best = Some((score, other, false));
            }
        }
    }

    best.map(|(_, tid, relief)| (tid, relief))
}

/// Picks 2–3x larger Emergency Famine Relief cargo (`16..=48` units of Grain/Bread/Fish)
/// so wealthy starving towns can import enough food to recover quickly!
fn pick_famine_relief_cargo(origin: &Town) -> Option<(GoodKind, u16)> {
    for good in [GoodKind::Grain, GoodKind::Bread, GoodKind::Fish] {
        let stock = origin.stockpiles[good as usize];
        if stock >= 14 {
            let qty = ((stock / 2).clamp(16, 48) as u16).min(stock as u16);
            return Some((good, qty));
        }
    }
    None
}

fn pick_best_surplus_good(
    origin: &Town,
    target: &Town,
    season: Season,
    target_has_scaffolds: bool,
    target_at_war: bool,
) -> Option<(GoodKind, u16)> {
    let t_pop = target.residents.len() as u32;
    let t_food = target.granary_food
        + target.stockpiles[GoodKind::Grain as usize]
        + target.stockpiles[GoodKind::Bread as usize]
        + target.stockpiles[GoodKind::Fish as usize];
    let target_hungry = target.food_price_bp > 150 || t_food < t_pop.saturating_mul(4).max(24);
    let target_cold = season == Season::Winter
        && target.stockpiles[GoodKind::Firewood as usize] < t_pop.max(12);

    let mut best: Option<(i32, GoodKind, u16)> = None;
    for g in GoodKind::ALL {
        let stock = origin.stockpiles[g as usize];
        let min_surplus = match g {
            GoodKind::Grain | GoodKind::Bread | GoodKind::Firewood | GoodKind::Timber => 16,
            _ => 8,
        };
        if stock < min_surplus {
            continue;
        }
        let qty = (stock / 4).clamp(4, 16) as u16;
        if (qty as u32) > stock || qty < 4 {
            continue;
        }
        let origin_p = origin.market_prices[g as usize].max(1) as i32;
        let target_p = target.market_prices[g as usize].max(1) as i32;
        let spread = target_p - origin_p;
        let mut need_bonus = 0i32;
        // Speculative price-arbitrage bonus (`E-2`): merchants chase >= +50% regional price spikes!
        if spread >= (origin_p / 2).max(2) {
            need_bonus += (spread * 6).min(55);
        }
        if target_hungry && matches!(g, GoodKind::Bread | GoodKind::Grain | GoodKind::Fish) {
            need_bonus += 45;
        }
        if target_cold && matches!(g, GoodKind::Firewood | GoodKind::Cloth | GoodKind::Wool) {
            need_bonus += if g == GoodKind::Firewood { 40 } else { 26 };
        }
        if matches!(season, Season::Autumn | Season::Winter)
            && g == GoodKind::Salt
            && target.stockpiles[GoodKind::Salt as usize] < 6
        {
            need_bonus += 24;
        }
        if target.guild_import_bounty == Some(g) {
            need_bonus += 65; // Merchants actively fulfill active Guild import bounties!
        }
        if target.plague_id.is_some() && g == GoodKind::Herbs {
            need_bonus += 50;
        }
        if target_has_scaffolds
            && matches!(g, GoodKind::Timber | GoodKind::Stone)
            && target.stockpiles[g as usize] < 24
        {
            need_bonus += 32;
        }
        if (target_at_war || target.stockpiles[GoodKind::Arms as usize] < 6)
            && matches!(g, GoodKind::IronOre | GoodKind::Tools | GoodKind::Arms | GoodKind::Horses)
        {
            need_bonus += 32;
        }
        // Regional specialty & scarcity export priority: iron/salt/spice/horses/herbs/cloth/tools flow to towns lacking them!
        let origin_specialty = origin.regional_goods.contains(&g);
        let target_produces = target.regional_goods.contains(&g);
        if origin_specialty && !target_produces && target.stockpiles[g as usize] < 12 {
            need_bonus += 45;
        } else if matches!(
            g,
            GoodKind::IronOre
                | GoodKind::Salt
                | GoodKind::Spice
                | GoodKind::Horses
                | GoodKind::Herbs
                | GoodKind::Tools
                | GoodKind::Cloth
                | GoodKind::Luxuries
        ) && target.stockpiles[g as usize] < 4
        {
            need_bonus += 28;
        }
        if spread >= 1 || need_bonus > 0 || (stock >= min_surplus * 2 && target.stockpiles[g as usize] < 6) {
            let score = spread * 4 + need_bonus + (stock as i32 / 14);
            if best.is_none_or(|(bs, _, _)| score > bs) {
                best = Some((score, g, qty));
            }
        }
    }
    best.map(|(_, g, q)| (g, q))
}

/// Visual subtick hook (`1x–5x`): intentionally leaves authoritative `Caravan` simulation state
/// untouched so `1x` vs `100x` `state_hash()` remains 100% bit-exact (`advance_caravans` moves
/// caravans on the authoritative daily tick and updates `prev_tile -> tile` for smooth rendering).
pub fn step_subtick_caravans(_world: &mut SimWorld) {}

/// Continuous 60-FPS purely visual caravan steering (`#[serde(skip)] vis_x/vis_y` ONLY!).
/// Steers each active caravan smoothly toward `(tile + 0.5)` at `2.4 tiles/s * speed_mult`
/// (snapping only if dist > 8) and keeps its merchant driver smoothly beside `(vis_x - 0.3, vis_y)`.
/// NEVER mutates authoritative `tile`/`prev_tile` or `world.rng`!
pub fn step_subtick_caravans_visual(world: &mut SimWorld, dt_secs: f32, speed_mult: f32) {
    let dt = dt_secs.clamp(0.0, 0.1);
    if dt <= 0.0 || world.caravans.is_empty() {
        return;
    }
    let step_max = 2.4 * speed_mult.clamp(0.25, 6.0) * dt;
    let clen = world.caravans.len();
    for i in 0..clen {
        if !world.caravans[i].active {
            continue;
        }
        let tx = world.caravans[i].tile.0 as f32 + 0.5;
        let ty = world.caravans[i].tile.1 as f32 + 0.5;
        if !world.caravans[i].vis_initialized {
            world.caravans[i].vis_x = tx;
            world.caravans[i].vis_y = ty;
            world.caravans[i].vis_initialized = true;
        } else {
            let dx = tx - world.caravans[i].vis_x;
            let dy = ty - world.caravans[i].vis_y;
            let dist = (dx * dx + dy * dy).sqrt();
            if dist > 8.0 || dist <= step_max {
                world.caravans[i].vis_x = tx;
                world.caravans[i].vis_y = ty;
            } else if dist > 0.001 {
                world.caravans[i].vis_x += (dx / dist) * step_max;
                world.caravans[i].vis_y += (dy / dist) * step_max;
            }
        }
        let vx = world.caravans[i].vis_x;
        let vy = world.caravans[i].vis_y;
        if let Some(mid) = world.caravans[i].merchant_id {
            if let Some(p) = world.people.get_mut(mid.index()) {
                if p.alive {
                    p.vis.x = vx - 0.3;
                    p.vis.y = vy;
                    p.vis.initialized = true;
                }
            }
        }
    }
}

fn step_caravan_one_tile(world: &mut SimWorld, i: usize) -> bool {
    if !world.caravans[i].active {
        return false;
    }
    if world.caravans[i].path.is_empty() {
        settle_caravan_leg(world, i);
        return false;
    }
    let next_tile = world.caravans[i].path[0];
    // Turn back outside walls if destination town fell under siege or quarantine mid-route (`B-11`)!
    let dest_tid = if world.caravans[i].returning {
        world.caravans[i].origin_town
    } else {
        world.caravans[i].target_town
    };
    let dest_locked = world
        .town(dest_tid)
        .is_some_and(|t| t.under_siege.is_some() || t.gates_quarantined);
    if dest_locked && crate::travel::is_inside_town_perimeter(world, dest_tid, next_tile) {
        if !world.caravans[i].returning {
            let orig = world.caravans[i].origin_town;
            let cur = world.caravans[i].tile;
            let orig_center = world.town(orig).map(|t| t.center).unwrap_or(cur);
            if let Some(ret_path) = crate::topology::find_land_route(world, cur, orig_center) {
                world.caravans[i].returning = true;
                world.caravans[i].path = ret_path;
                return true;
            }
        }
        refund_and_close_caravan(world, i);
        return false;
    }
    // Strictly enforce zero water-walking (e.g., if a timber bridge burned mid-route!)
    if !crate::topology::is_passable_on_foot(world, next_tile.0, next_tile.1) {
        if !world.caravans[i].returning {
            let orig = world.caravans[i].origin_town;
            let cur = world.caravans[i].tile;
            let orig_center = world.town(orig).map(|t| t.center).unwrap_or(cur);
            if let Some(ret_path) = crate::topology::find_land_route(world, cur, orig_center) {
                world.caravans[i].returning = true;
                world.caravans[i].path = ret_path;
                return true;
            }
        }
        refund_and_close_caravan(world, i);
        return false;
    }

    let prev = world.caravans[i].tile;
    world.caravans[i].prev_tile = prev;
    world.caravans[i].path.remove(0);
    world.caravans[i].tile = next_tile;

    // Keep Trader person synced tile-for-tile with their caravan & record visited towns (every 3 steps or arrival)
    if let Some(mid) = world.caravans[i].merchant_id {
        let carry = carry_for_good(world.caravans[i].good);
        let mut near_buf = [TownId(0); 8];
        let mut near_len = 0usize;
        if world.caravans[i].path.is_empty() || world.caravans[i].path.len().is_multiple_of(3) {
            for t in &world.towns {
                if t.alive
                    && t.center.0.abs_diff(next_tile.0) <= 4
                    && t.center.1.abs_diff(next_tile.1) <= 4
                    && near_len < 8
                {
                    near_buf[near_len] = t.id;
                    near_len += 1;
                }
            }
        }
        if let Some(p) = world.person_mut(mid) {
            if p.alive {
                p.prev_tile = prev;
                p.tile = next_tile;
                p.carrying = carry;
                for &tid in &near_buf[..near_len] {
                    if !p.visited_towns.contains(&tid) {
                        p.visited_towns.insert(tid);
                    }
                }
            }
        }
    }

    // Organic road wear driving Dirt -> Cobble -> Paved Highway (never trample FarmPlots!)
    if world.in_bounds(next_tile.0 as i32, next_tile.1 as i32) {
        let tidx = world.tile_idx(next_tile.0, next_tile.1);
        let is_farm = world.tiles[tidx].building.is_some_and(|bid| {
            world
                .buildings
                .get(bid.index())
                .is_some_and(|b| b.kind == BuildingKind::FarmPlot)
        });
        if !is_farm {
            world.tiles[tidx].road_traffic = world.tiles[tidx].road_traffic.saturating_add(1);
            if tidx < world.road_wear.len() {
                world.road_wear[tidx] = world.road_wear[tidx].saturating_add(3);
            }
            if world.tiles[tidx].road == RoadTier::None && world.tiles[tidx].road_traffic >= 8 {
                world.tiles[tidx].road = RoadTier::Dirt;
            }
        }
    }

    // Collect Bridge & Mountain Pass tolls (conserved coin!)
    collect_transit_tolls(world, i, next_tile);

    // Dynamic route-linked bandit ambush on high-value active trade roads outside towns
    maybe_route_bandit_ambush(world, i, next_tile);

    if world.caravans[i].path.is_empty() {
        settle_caravan_leg(world, i);
        return false;
    }
    true
}

fn maybe_route_bandit_ambush(world: &mut SimWorld, cidx: usize, pos: (u16, u16)) {
    let (gold_avail, origin, target, guards) = {
        let c = &world.caravans[cidx];
        (c.gold_carried, c.origin_town, c.target_town, c.escort_guards)
    };
    if gold_avail < 20 || !world.rng.chance_bp(45) {
        return;
    }
    // Hired armed escort guards visibly fight off road bandits (80% repel rate)!
    if guards > 0 && world.rng.chance_pct(80) {
        if world.rng.chance_pct(15) {
            world.caravans[cidx].escort_guards = guards.saturating_sub(1);
        }
        world.push_visual_scene(VisualScene {
            kind: VisualSceneKind::FieldClash,
            tile: pos,
            secondary_tile: None,
            realm_color: 2,
            participants: world.caravans[cidx].merchant_id.into_iter().collect(),
            ttl_subticks: 6,
            label: "Caravan escort repelled bandits".to_string(),
        });
        return;
    }
    let far_from_towns = world
        .town(origin)
        .is_some_and(|t| t.center.0.abs_diff(pos.0).max(t.center.1.abs_diff(pos.1)) >= 6)
        && world
            .town(target)
            .is_some_and(|t| t.center.0.abs_diff(pos.0).max(t.center.1.abs_diff(pos.1)) >= 6);
    if !far_from_towns {
        return;
    }
    let camp_start = world.first_active_camp.min(world.camps.len());
    let nearby_camp = world.camps[camp_start..]
        .iter()
        .position(|c| {
            c.active
                && c.kind == CampKind::OutlawBand
                && c.tile.0.abs_diff(pos.0).max(c.tile.1.abs_diff(pos.1)) <= 14
        })
        .map(|off| camp_start + off);
    let loot = (gold_avail / 4).clamp(3, 18);
    if let Some(ci) = nearby_camp {
        world.caravans[cidx].gold_carried -= loot;
        world.caravans[cidx].tolls_and_losses =
            world.caravans[cidx].tolls_and_losses.saturating_add(loot);
        world.camps[ci].treasury = world.camps[ci].treasury.saturating_add(loot);
        world.counters.route_linked_bandits_and_pirates =
            world.counters.route_linked_bandits_and_pirates.saturating_add(1);
        return;
    }
    let active_outlaws = world
        .camps
        .iter()
        .filter(|c| c.active && c.kind == CampKind::OutlawBand)
        .count();
    if active_outlaws < 6 {
        // Pick an OFF-ROAD dry walkable wilderness tile 2..=4 tiles to the side of the road
        // strictly >= 6 tiles from ALL living towns (`camp_inside_town_or_on_road == 0`)!
        let mut camp_tile_opt: Option<(u16, u16)> = None;
        'find_offroad: for r in 2i32..=4 {
            for (dx, dy) in [
                (r, 0), (-r, 0), (0, r), (0, -r),
                (r, r), (-r, r), (r, -r), (-r, -r),
            ] {
                let nx = pos.0 as i32 + dx;
                let ny = pos.1 as i32 + dy;
                if !world.in_bounds(nx, ny) {
                    continue;
                }
                let cand = (nx as u16, ny as u16);
                let tile = world.tile(cand.0, cand.1);
                if tile.road != RoadTier::None
                    || tile.building.is_some()
                    || tile.wall != WallKind::None
                    || !tile.terrain.is_walkable_land()
                {
                    continue;
                }
                if crate::politics::is_valid_wilderness_camp_tile(world, cand.0, cand.1) {
                    camp_tile_opt = Some(cand);
                    break 'find_offroad;
                }
            }
        }
        // Require >= 2 free living Outcasts (`one_member_camps == 0`) before spawning a new OutlawBand!
        let p_start = world.first_alive_person.min(world.people.len());
        let outcasts: Vec<PersonId> = world
            .people[p_start..]
            .iter()
            .filter(|p| {
                p.alive
                    && matches!(p.role, SocialRole::Outcast { .. })
                    && !world.camps[camp_start..]
                        .iter()
                        .any(|c| c.active && c.members.contains(&p.id))
            })
            .map(|p| p.id)
            .take(4)
            .collect();
        if let (Some(camp_tile), true) = (camp_tile_opt, outcasts.len() >= 2) {
            let origin_town = world.caravans[cidx].origin_town;
            world.caravans[cidx].gold_carried -= loot;
            world.caravans[cidx].tolls_and_losses =
                world.caravans[cidx].tolls_and_losses.saturating_add(loot);
            let leader_id = outcasts[0];
            let cid = crate::id::CampId(world.camps.len() as u32);
            let bandit_name = crate::politics::generate_bandit_company_name(world, origin_town);
            world.camps.push(LandlessCamp {
                id: cid,
                name: bandit_name,
                kind: CampKind::OutlawBand,
                leader_id,
                members: outcasts,
                tile: camp_tile,
                target_tile: camp_tile,
                treasury: loot,
                rations_days: 20,
                hired_by: None,
                unpaid_seasons: 0,
                active_contract: None,
                active: true,
            });
            world.counters.route_linked_bandits_and_pirates =
                world.counters.route_linked_bandits_and_pirates.saturating_add(1);
        }
    }
}

fn advance_caravans(world: &mut SimWorld) {
    let clen = world.caravans.len();
    for i in 0..clen {
        if !world.caravans[i].active {
            continue;
        }
        // Mounted caravans & Cobblestone/Paved Highways move much faster (vital on Vast/Colossal maps!)
        let cur = world.caravans[i].tile;
        let on_good_road = world.in_bounds(cur.0 as i32, cur.1 as i32)
            && matches!(
                world.tile(cur.0, cur.1).road,
                RoadTier::Cobble | RoadTier::PavedHighway
            );
        let is_mounted = world.caravans[i].mounted;
        let large_map_bonus = if world.width >= 512 { 1 } else { 0 };
        let steps = if is_mounted {
            (if on_good_road { 7 } else { 6 }) + large_map_bonus
        } else if on_good_road {
            4
        } else {
            3
        };
        for _ in 0..steps {
            if !step_caravan_one_tile(world, i) {
                break;
            }
        }
    }
    // O(active): compact completed caravans so `world.caravans` stays <= 38 entries forever!
    world.caravans.retain(|c| c.active);
}

fn collect_transit_tolls(world: &mut SimWorld, cidx: usize, pos: (u16, u16)) {
    if !world.in_bounds(pos.0 as i32, pos.1 as i32) {
        return;
    }
    let tile = *world.tile(pos.0, pos.1);
    let is_chokepoint = matches!(tile.bridge, BridgeMaterial::Timber | BridgeMaterial::StoneArch)
        || tile.terrain == TerrainKind::MountainPass
        || matches!(tile.wall, WallKind::Gatehouse | WallKind::TimberGate);
    if is_chokepoint {
        let holder_town = world
            .bridges
            .iter()
            .find(|b| b.tiles.contains(&pos))
            .map(|b| b.town_id)
            .or(tile.owner_town);
        if let Some(ht) = holder_town {
            let orig_t = world.caravans[cidx].origin_town;
            if ht != orig_t {
                let holder_realm = world
                    .town(ht)
                    .map(|t| crate::titles::top_liege(world, t.barony_title));
                let orig_realm = world
                    .town(orig_t)
                    .map(|t| crate::titles::top_liege(world, t.barony_title));
                if let (Some(hr), Some(or)) = (holder_realm, orig_realm) {
                    if world.town_locks.is_embargoed(hr, or, world.clock.year) {
                        if world.caravans[cidx].is_smuggler {
                            // High-risk smuggling: 22% chance watchmen seize contraband at the chokepoint!
                            if !world.caravans[cidx].returning
                                && world.caravans[cidx].amount > 0
                                && world.rng.chance_pct(22)
                            {
                                let seized_good = world.caravans[cidx].good;
                                let seized_amt = world.caravans[cidx].amount;
                                let fine = world.caravans[cidx].gold_carried.min(12);
                                world.caravans[cidx].amount = 0;
                                world.caravans[cidx].gold_carried -= fine;
                                world.caravans[cidx].tolls_and_losses =
                                    world.caravans[cidx].tolls_and_losses.saturating_add(fine);
                                world.caravans[cidx].returning = true;
                                if let Some(htown) = world.town_mut(ht) {
                                    htown.stockpiles[seized_good as usize] = htown.stockpiles
                                        [seized_good as usize]
                                        .saturating_add(seized_amt as u32);
                                    htown.treasury = htown.treasury.saturating_add(fine);
                                }
                                let hname = world.town(ht).map(|t| t.name.clone()).unwrap_or_default();
                                crate::chronicle::log_chronicle(
                                    world,
                                    ChronicleCategory::Economy,
                                    false,
                                    format!(
                                        "Watchmen in {} seized {} smuggled {}",
                                        hname,
                                        seized_amt,
                                        seized_good.label()
                                    ),
                                    "Chokepoint patrols intercepted a smuggler dodging the trade embargo.".to_string(),
                                    Some(ht),
                                    Some(pos),
                                    world.caravans[cidx].merchant_id.into_iter().collect(),
                                    None,
                                );
                                let orig_c = world.town(orig_t).map(|t| t.center).unwrap_or(pos);
                                if let Some(rp) = crate::topology::find_land_route(world, pos, orig_c) {
                                    world.caravans[cidx].path = rp;
                                } else {
                                    refund_and_close_caravan(world, cidx);
                                }
                            }
                            return; // Smugglers never pay normal tolls
                        } else if !world.caravans[cidx].returning {
                            // Lawful embargoed caravan turned back at the chokepoint!
                            world.caravans[cidx].returning = true;
                            let orig_c = world.town(orig_t).map(|t| t.center).unwrap_or(pos);
                            if let Some(rp) = crate::topology::find_land_route(world, pos, orig_c) {
                                world.caravans[cidx].path = rp;
                            } else {
                                refund_and_close_caravan(world, cidx);
                            }
                            return;
                        }
                    }
                }
            }
        }
    }

    let gold_avail = world.caravans[cidx].gold_carried;
    if gold_avail == 0 {
        return;
    }

    // 1. Bridge toll collection (2-6g)
    if matches!(tile.bridge, BridgeMaterial::Timber | BridgeMaterial::StoneArch) {
        let bridge_match = world
            .bridges
            .iter()
            .enumerate()
            .find(|(_, b)| b.tiles.contains(&pos))
            .map(|(bi, b)| (bi, b.town_id));
        if let Some((bi, b_town)) = bridge_match {
            if b_town != world.caravans[cidx].origin_town {
                let has_great_bridge = world.town(b_town).is_some_and(|t| {
                    t.completed_great_works
                        .contains(&GreatWorkKind::GreatTollBridge)
                });
                let base_toll = if has_great_bridge {
                    6
                } else if tile.bridge == BridgeMaterial::StoneArch {
                    4
                } else {
                    3
                };
                let toll = base_toll.min(gold_avail);
                if toll > 0 {
                    world.caravans[cidx].gold_carried -= toll;
                    world.caravans[cidx].tolls_and_losses =
                        world.caravans[cidx].tolls_and_losses.saturating_add(toll);
                    if let Some(bt) = world.town_mut(b_town) {
                        bt.treasury = bt.treasury.saturating_add(toll);
                        bt.transit_tolls_this_year = bt.transit_tolls_this_year.saturating_add(toll);
                        bt.seasonal_ledger.toll_income =
                            bt.seasonal_ledger.toll_income.saturating_add(toll as i32);
                    }
                    world.bridges[bi].tolls_this_year =
                        world.bridges[bi].tolls_this_year.saturating_add(toll);
                    world.economy_ledger.total_tolls_collected += toll as u64;
                    world.counters.transit_tolls_collected =
                        world.counters.transit_tolls_collected.saturating_add(1);
                }
            }
        }
    } else if tile.terrain == TerrainKind::MountainPass
        || matches!(tile.wall, WallKind::Gatehouse | WallKind::TimberGate)
    {
        // 2. Mountain Pass & Chokepoint Gatehouse toll collection (2-4g)
        if let Some(owner_tid) = tile.owner_town {
            if owner_tid != world.caravans[cidx].origin_town {
                let base_toll = if tile.terrain == TerrainKind::MountainPass { 3 } else { 2 };
                let toll = base_toll.min(gold_avail);
                if toll > 0 {
                    world.caravans[cidx].gold_carried -= toll;
                    world.caravans[cidx].tolls_and_losses =
                        world.caravans[cidx].tolls_and_losses.saturating_add(toll);
                    if let Some(ot) = world.town_mut(owner_tid) {
                        ot.treasury = ot.treasury.saturating_add(toll);
                        ot.transit_tolls_this_year = ot.transit_tolls_this_year.saturating_add(toll);
                        ot.seasonal_ledger.toll_income =
                            ot.seasonal_ledger.toll_income.saturating_add(toll as i32);
                    }
                    world.economy_ledger.total_tolls_collected += toll as u64;
                    world.counters.transit_tolls_collected =
                        world.counters.transit_tolls_collected.saturating_add(1);
                }
            }
        }
    }
}

fn settle_caravan_leg(world: &mut SimWorld, cidx: usize) {
    let (origin, target, good, amount, returning, gold_carried, merchant_id) = {
        let c = &world.caravans[cidx];
        (
            c.origin_town,
            c.target_town,
            c.good,
            c.amount,
            c.returning,
            c.gold_carried,
            c.merchant_id,
        )
    };

    if !returning {
        // Reached target town: deliver goods, receive real market payment, exchange intel & rumors!
        let dest_ok = world
            .town(target)
            .is_some_and(|t| t.alive && t.under_siege.is_none());
        if dest_ok {
            let unit_price = world
                .town(target)
                .map(|t| t.market_prices[good as usize])
                .unwrap_or_else(|| good.base_price());
            let mut gross = unit_price.saturating_mul(amount as u32).clamp(8, 140);
            if world
                .town(origin)
                .is_some_and(|t| t.known_techs.contains(&TechId::Coinage))
            {
                gross = (gross * 120) / 100;
            }
            if world
                .town(origin)
                .is_some_and(|t| t.known_techs.contains(&TechId::DoubleEntryBookkeeping))
            {
                gross = (gross * 115) / 100; // Double-Entry Bookkeeping +15% trade profit!
            }
            if world.caravans[cidx].is_smuggler {
                gross = ((gross * 165) / 100).min(220); // Steep +65% black-market smuggling markup!
            }
            // Conserved town payment + local private market-stall coin (when town treasury is low,
            // townsfolk still buy food/tools with local private coin, bounded cleanly!)
            let is_emergency_food = matches!(good, GoodKind::Grain | GoodKind::Bread | GoodKind::Fish);
            let (treasury_paid, market_paid) = world
                .town_mut(target)
                .map(|t| {
                    t.stockpiles[good as usize] =
                        t.stockpiles[good as usize].saturating_add(amount as u32);
                    t.trade_trips_this_year = t.trade_trips_this_year.saturating_add(1);
                    t.trade_partners.insert(origin);
                    let spend_pct = if is_emergency_food
                        && (t.consecutive_starve_seasons > 0 || t.food_price_bp >= 240)
                    {
                        70
                    } else {
                        45
                    };
                    let from_t = gross.min((t.treasury * spend_pct) / 100);
                    t.treasury -= from_t;
                    (from_t, gross.saturating_sub(from_t).min(18))
                })
                .unwrap_or((0, 0));
            // Pull private buyer coin from wealthiest local residents in target (conserved!)
            let mut private_paid = 0u32;
            if market_paid > 0 {
                let buyers: Vec<PersonId> = world
                    .town(target)
                    .map(|t| {
                        t.residents
                            .iter()
                            .copied()
                            .filter(|&pid| world.person(pid).is_some_and(|p| p.alive && p.wealth >= 12))
                            .take(6)
                            .collect()
                    })
                    .unwrap_or_default();
                let mut rem = market_paid;
                for bid in buyers {
                    if rem == 0 {
                        break;
                    }
                    if let Some(p) = world.person_mut(bid) {
                        let pay = rem.min(p.wealth / 4).min(6);
                        p.wealth -= pay;
                        private_paid += pay;
                        rem -= pay;
                    }
                }
            }
            let paid = treasury_paid.saturating_add(private_paid);

            world.caravans[cidx].gold_carried = world.caravans[cidx].gold_carried.saturating_add(paid);
            world.caravans[cidx].sold_good = Some(good);
            world.caravans[cidx].sold_amount = amount;
            world.caravans[cidx].profit_earned = paid;
            world.caravans[cidx].amount = 0;
            world.economy_ledger.total_trade_volume_gold += paid as u64;

            if let Some(o) = world.town_mut(origin) {
                o.trade_trips_this_year = o.trade_trips_this_year.saturating_add(1);
                o.trade_partners.insert(target);
            }

            if is_new_world_colony_pair(world, origin, target) {
                world.counters.new_world_intra_colony_trades =
                    world.counters.new_world_intra_colony_trades.saturating_add(1);
            }

            crate::travel::exchange_carrier_intel(world, origin, target);
            sync_carrier_intel_and_rumors(world, origin, target);
            crate::tech::grant_carrier_tech_exposure(world, origin, target, 8);
            crate::tech::grant_experiential_tech_progress(world, origin, TechId::Coinage, 3);
            crate::tech::grant_experiential_tech_progress(world, target, TechId::Mathematics, 3);

            // Claim active Guild Import Bounty (15g conserved from Guild chest or town treasury!)
            if crate::politics::active_guild_import_bounty(world, target) == Some(good) {
                let mut bounty_paid = 0u32;
                if let Some(gid) = world
                    .guilds
                    .iter()
                    .find(|g| g.chapters.contains(&target) && g.treasury >= 15)
                    .map(|g| g.id)
                {
                    if let Some(g) = world.guilds.get_mut(gid.index()) {
                        g.treasury -= 15;
                        bounty_paid = 15;
                    }
                } else if let Some(tt) = world.town_mut(target) {
                    let take = 15u32.min(tt.treasury / 4);
                    tt.treasury -= take;
                    bounty_paid = take;
                }
                if bounty_paid > 0 {
                    world.caravans[cidx].gold_carried =
                        world.caravans[cidx].gold_carried.saturating_add(bounty_paid);
                }
                if let Some(tt) = world.town_mut(target) {
                    tt.guild_import_bounty = None;
                }
            }
        }

        if !dest_ok {
            world.caravans[cidx].returning = true;
            world.caravans[cidx].vis_initialized = false;
            if let Some(ret_path) = crate::topology::find_town_land_route(world, target, origin) {
                world.caravans[cidx].path = ret_path;
            } else {
                refund_and_close_caravan(world, cidx);
            }
            return;
        }

        // Purchase return cargo (>= 4 units) with conserved gold if target has surplus needed by origin
        let orig_has_scaffolds = world.town(origin).is_some_and(|o| !o.scaffolds.is_empty());
        let orig_realm = world
            .town(origin)
            .map(|o| crate::titles::top_liege(world, o.barony_title));
        let orig_at_war = orig_realm.is_some_and(|r| crate::war::is_realm_at_war(world, r));
        let ret_cargo = match (world.town(target), world.town(origin)) {
            (Some(t), Some(o)) if t.alive && o.alive => pick_best_surplus_good(
                t,
                o,
                world.clock.season,
                orig_has_scaffolds,
                orig_at_war,
            ),
            _ => None,
        };
        world.caravans[cidx].amount = 0;
        if let Some((rg, rqty)) = ret_cargo {
            let buy_price = world
                .town(target)
                .map(|t| t.market_prices[rg as usize])
                .unwrap_or_else(|| rg.base_price());
            let avail_gold = world.caravans[cidx].gold_carried;
            let max_afford = (avail_gold / 2)
                .checked_div(buy_price)
                .unwrap_or(rqty as u32);
            if max_afford >= 4 {
                if let Some(t) = world.town_mut(target) {
                    let take = (rqty as u32).min(t.stockpiles[rg as usize]).min(max_afford);
                    if take >= 4 {
                        let cost = (take * buy_price).min(avail_gold / 2);
                        t.stockpiles[rg as usize] -= take;
                        t.treasury = t.treasury.saturating_add(cost);
                        t.seasonal_ledger.trade_profit =
                            t.seasonal_ledger.trade_profit.saturating_add(cost as i32);
                        world.caravans[cidx].gold_carried -= cost;
                        world.caravans[cidx].return_cargo_cost = cost;
                        world.caravans[cidx].good = rg;
                        world.caravans[cidx].amount = take as u16;
                        world.economy_ledger.total_trade_volume_gold += cost as u64;
                    }
                }
            }
        }
        world.caravans[cidx].returning = true;
        world.caravans[cidx].vis_initialized = false;
        if let Some(ret_path) = crate::topology::find_town_land_route(world, target, origin) {
            world.caravans[cidx].path = ret_path;
        } else {
            refund_and_close_caravan(world, cidx);
        }
    } else {
        // Returned home to origin: repay toll advance first, then split net cash profit strictly conserved:
        // 25% merchant / 35% real local producers of `sold_good` / 15% guild / 25% Town Commons!
        let repay_advance = world.caravans[cidx].starting_purse.min(gold_carried);
        let net_cash = gold_carried.saturating_sub(repay_advance);
        let sold_good_opt = world.caravans[cidx].sold_good;
        let mut merchant_cut = 0u32;
        let mut producer_cut_paid = 0u32;
        let mut guild_cut = 0u32;
        if let Some(mid) = merchant_id {
            if world.person(mid).is_some_and(|p| p.alive) && net_cash >= 2 {
                merchant_cut = ((net_cash * 35) / 100).max(1).min(net_cash);
                if let Some(p) = world.person_mut(mid) {
                    p.wealth = p.wealth.saturating_add(merchant_cut);
                }
            }
        }
        if let Some(sg) = sold_good_opt {
            let rem_after_m = net_cash.saturating_sub(merchant_cut);
            let prod_budget = ((net_cash * 25) / 100).min(rem_after_m);
            if prod_budget > 0 {
                producer_cut_paid = pay_local_producers_conserved(world, origin, sg, prod_budget);
            }
        }
        let guild_id = world
            .guilds
            .iter()
            .find(|g| g.chapters.contains(&origin))
            .map(|g| g.id);
        if let Some(gid) = guild_id {
            let rem = net_cash.saturating_sub(merchant_cut + producer_cut_paid);
            guild_cut = ((net_cash * 15) / 100).min(rem);
            if let Some(g) = world.guilds.get_mut(gid.index()) {
                g.treasury = g.treasury.saturating_add(guild_cut);
            }
        }
        let town_profit = net_cash.saturating_sub(merchant_cut + producer_cut_paid + guild_cut);
        let to_treasury = repay_advance.saturating_add(town_profit);
        let had_mount = world.caravans[cidx].mounted;
        if let Some(o) = world.town_mut(origin) {
            o.treasury = o.treasury.saturating_add(to_treasury);
            o.seasonal_ledger.trade_profit =
                o.seasonal_ledger.trade_profit.saturating_add(town_profit as i32);
            if amount > 0 {
                o.stockpiles[good as usize] =
                    o.stockpiles[good as usize].saturating_add(amount as u32);
            }
            if had_mount {
                o.stockpiles[GoodKind::Horses as usize] =
                    o.stockpiles[GoodKind::Horses as usize].saturating_add(1);
            }
        }
        sync_carrier_intel_and_rumors(world, target, origin);
        return_trader_to_town(world, merchant_id, origin);
        world.caravans[cidx].gold_carried = 0;
        world.caravans[cidx].amount = 0;
        world.caravans[cidx].active = false;
    }
}

fn refund_and_close_caravan(world: &mut SimWorld, cidx: usize) {
    let (origin, good, amount, gold, merchant_id) = {
        let c = &world.caravans[cidx];
        (c.origin_town, c.good, c.amount, c.gold_carried, c.merchant_id)
    };
    let had_mount = world.caravans[cidx].mounted;
    if let Some(o) = world.town_mut(origin) {
        o.treasury = o.treasury.saturating_add(gold);
        if amount > 0 {
            o.stockpiles[good as usize] = o.stockpiles[good as usize].saturating_add(amount as u32);
        }
        if had_mount {
            o.stockpiles[GoodKind::Horses as usize] =
                o.stockpiles[GoodKind::Horses as usize].saturating_add(1);
        }
    }
    return_trader_to_town(world, merchant_id, origin);
    world.caravans[cidx].gold_carried = 0;
    world.caravans[cidx].amount = 0;
    world.caravans[cidx].active = false;
}

// ============================================================================
// Sea Trade Cogs Integration (Respects Blockades, Ocean Routing & Port Tolls!)
// ============================================================================

fn step_sea_trade_cogs(world: &mut SimWorld) {
    let ship_count = world.ships.len();
    let start_s = world.first_active_ship.min(ship_count);
    for s_idx in start_s..ship_count {
        let (active, kind, owner_opt, target_opt, cargo_good, cargo_amt, path_empty, tile, sid) = {
            let s = &world.ships[s_idx];
            (
                s.active,
                s.kind,
                s.owner_town,
                s.target_town,
                s.cargo_good,
                s.cargo_amount,
                s.path.is_empty(),
                s.tile,
                s.id,
            )
        };
        if !active || kind != ShipKind::TradeCog || !path_empty {
            continue;
        }
        let Some(origin) = owner_opt else {
            continue;
        };

        // If a returning Trade Cog brought unsold cargo back to home port, unload it cleanly!
        if target_opt.is_none() {
            if let Some(good) = cargo_good {
                if cargo_amt > 0 {
                    if let Some(o) = world.town_mut(origin) {
                        o.stockpiles[good as usize] =
                            o.stockpiles[good as usize].saturating_add(cargo_amt as u32);
                    }
                }
                if let Some(ship) = world.ships.get_mut(sid.index()) {
                    ship.cargo_good = None;
                    ship.cargo_amount = 0;
                    ship.returning = false;
                }
            }
        }

        // If the Trade Cog has arrived at target town with cargo, settle trade (unless blockaded!)
        if let (Some(dest), Some(good)) = (target_opt, cargo_good) {
            if cargo_amt > 0 {
                let dest_port = world.town(dest).and_then(|t| t.port_tile);
                if dest_port.is_some_and(|dp| {
                    dp.0.abs_diff(tile.0) <= 3 && dp.1.abs_diff(tile.1) <= 3
                }) {
                    settle_sea_trade_arrival(world, sid, origin, dest, good, cargo_amt);
                    continue;
                }
            }
        }

        // If idle at home port with no target & no cargo, dispatch on an unblockaded ocean trade run (amortized every 4 days)!
        if target_opt.is_none()
            && cargo_good.is_none()
            && (s_idx + world.clock.total_days as usize).is_multiple_of(4)
        {
            let origin_ok = world.town(origin).is_some_and(|t| {
                t.alive
                    && t.has_ocean_access
                    && t.dock_tier > 0
                    && t.blockaded_by.is_none()
                    && !t.gates_quarantined
                    && t.under_siege.is_none()
            });
            if !origin_ok {
                continue;
            }
            if let Some((dest, good, qty, is_relief)) = pick_best_sea_trade_target(world, origin) {
                if let Some(sea_path) = crate::topology::find_town_sea_route(world, origin, dest) {
                    if let Some(o) = world.town_mut(origin) {
                        let take = (qty as u32).min(o.stockpiles[good as usize]);
                        if take > 0 {
                            o.stockpiles[good as usize] -= take;
                            if let Some(ship) = world.ships.get_mut(sid.index()) {
                                ship.cargo_good = Some(good);
                                ship.cargo_amount = take as u16;
                                ship.target_town = Some(dest);
                                ship.target_tile = *sea_path.last().unwrap_or(&tile);
                                ship.path = sea_path;
                                ship.returning = false;
                            }
                            if is_relief {
                                world.counters.intra_realm_relief_shipments =
                                    world.counters.intra_realm_relief_shipments.saturating_add(1);
                            }
                        }
                    }
                }
            }
        }
    }
}

fn pick_best_sea_trade_target(
    world: &SimWorld,
    origin: TownId,
) -> Option<(TownId, GoodKind, u16, bool)> {
    let o_town = world.town(origin)?;
    let realm_o = crate::titles::top_liege(world, o_town.barony_title);
    let o_pop = o_town.residents.len() as u32;
    let o_food = o_town.granary_food
        + o_town.stockpiles[GoodKind::Grain as usize]
        + o_town.stockpiles[GoodKind::Bread as usize]
        + o_town.stockpiles[GoodKind::Fish as usize];
    let can_send_relief = o_food >= o_pop.saturating_mul(4).max(35);

    let mut best: Option<(i32, TownId, GoodKind, u16, bool)> = None;
    for &other in &o_town.known_towns {
        if other == origin {
            continue;
        }
        let Some(t_town) = world.town(other) else {
            continue;
        };
        // STRICT: ZERO trade through blockaded or quarantined ports!
        if !t_town.alive
            || !t_town.has_ocean_access
            || t_town.dock_tier == 0
            || t_town.blockaded_by.is_some()
            || t_town.gates_quarantined
            || t_town.under_siege.is_some()
        {
            continue;
        }
        let realm_t = crate::titles::top_liege(world, t_town.barony_title);
        if crate::war::are_realms_at_war(world, realm_o, realm_t) {
            continue;
        }
        let same_realm = realm_o == realm_t;
        let t_pop = t_town.residents.len() as u32;
        let t_food = t_town.granary_food
            + t_town.stockpiles[GoodKind::Grain as usize]
            + t_town.stockpiles[GoodKind::Bread as usize]
            + t_town.stockpiles[GoodKind::Fish as usize];

        let acute_famine = t_town.consecutive_starve_seasons > 0
            || t_food < t_pop.saturating_mul(2).max(16)
            || t_town.food_price_bp >= 240;
        let mild_shortage = same_realm && t_food < t_pop.saturating_mul(3).max(20);
        if can_send_relief && (acute_famine || mild_shortage) {
            if let Some((fg, fq)) = pick_famine_relief_cargo(o_town) {
                let score = if acute_famine {
                    if same_realm { 275 } else { 250 }
                } else {
                    210
                };
                if best.is_none_or(|(bs, _, _, _, _)| score > bs) {
                    best = Some((score, other, fg, fq, true));
                }
                continue;
            }
        }
        if same_realm
            && world.clock.season == Season::Winter
            && t_town.stockpiles[GoodKind::Firewood as usize] < t_pop.max(10)
            && o_town.stockpiles[GoodKind::Firewood as usize] >= (o_pop * 2).max(20)
        {
            let fw_qty = (o_town.stockpiles[GoodKind::Firewood as usize] / 4).clamp(6, 20) as u16;
            let score = 205;
            if best.is_none_or(|(bs, _, _, _, _)| score > bs) {
                best = Some((score, other, GoodKind::Firewood, fw_qty, true));
            }
            continue;
        }

        let target_scaffolds = !t_town.scaffolds.is_empty();
        let target_at_war = crate::war::is_realm_at_war(world, realm_t);
        if let Some((good, qty)) = pick_best_surplus_good(
            o_town,
            t_town,
            world.clock.season,
            target_scaffolds,
            target_at_war,
        ) {
            let spread = t_town.market_prices[good as usize] as i32
                - o_town.market_prices[good as usize] as i32;
            let mut score = spread * 9 + 18;
            if matches!(good, GoodKind::Grain | GoodKind::Bread | GoodKind::Fish)
                && t_town.food_price_bp > 150
            {
                score += ((t_town.food_price_bp as i32 - 100) / 4).min(100);
            }
            if same_realm {
                score += 35; // +35 intra-realm priority!
            }
            if is_new_world_colony_pair(world, origin, other) {
                score += 28; // New World sibling-colony sea trade!
            }
            if t_town.founding_origin == crate::types::FoundingOrigin::TradeOutpost
                || o_town.founding_origin == crate::types::FoundingOrigin::TradeOutpost
            {
                score += 20; // Trade Outposts actively attract sea trade cogs!
            }
            let sea_dist = (o_town.center.0.abs_diff(t_town.center.0)
                + o_town.center.1.abs_diff(t_town.center.1)) as i32;
            // Sea transport cuts MAPI bulk friction in half compared to overland haulage
            score -= mapi_bulk_friction(good, sea_dist) / 2;
            if best.is_none_or(|(bs, _, _, _, _)| score > bs) {
                best = Some((score, other, good, qty, false));
            }
        }
    }
    best.map(|(_, d, g, q, r)| (d, g, q, r))
}

/// Settles an arriving sea Trade Cog cleanly (blocked if destination port is blockaded!).
pub fn settle_sea_trade_arrival(
    world: &mut SimWorld,
    ship_id: ShipId,
    origin: TownId,
    dest: TownId,
    good: GoodKind,
    amount: u16,
) {
    let dest_open = world.town(dest).is_some_and(|t| {
        t.alive && t.blockaded_by.is_none() && !t.gates_quarantined && t.under_siege.is_none()
    });
    if dest_open {
        let unit_price = world
            .town(dest)
            .map(|t| t.market_prices[good as usize])
            .unwrap_or_else(|| good.base_price());
        let mut gross = unit_price.saturating_mul(amount as u32);
        if world
            .town(origin)
            .is_some_and(|t| t.known_techs.contains(&TechId::DoubleEntryBookkeeping))
        {
            gross = (gross * 115) / 100;
        }
        if world
            .town(origin)
            .is_some_and(|t| t.known_techs.contains(&TechId::CharteredCompanies))
        {
            gross = (gross * 120) / 100;
        }
        let paid = world
            .town_mut(dest)
            .map(|t| {
                t.stockpiles[good as usize] =
                    t.stockpiles[good as usize].saturating_add(amount as u32);
                t.trade_trips_this_year = t.trade_trips_this_year.saturating_add(1);
                t.trade_partners.insert(origin);
                let pay = gross.min(t.treasury / 3);
                t.treasury -= pay;
                pay
            })
            .unwrap_or(0);

        // Collect harbor port toll (2-6g, stays in destination treasury, rest goes to origin!)
        let port_toll = (paid / 10).clamp(2, 6).min(paid);
        if port_toll > 0 {
            if let Some(dt) = world.town_mut(dest) {
                dt.treasury = dt.treasury.saturating_add(port_toll);
                dt.transit_tolls_this_year = dt.transit_tolls_this_year.saturating_add(port_toll);
                dt.seasonal_ledger.toll_income =
                    dt.seasonal_ledger.toll_income.saturating_add(port_toll as i32);
            }
            world.economy_ledger.total_tolls_collected += port_toll as u64;
            world.counters.transit_tolls_collected =
                world.counters.transit_tolls_collected.saturating_add(1);
        }
        // Sea-lane pirate ambush ONLY when an active CorsairRaider actually patrols the seas (`E-9`)!
        let mut net_origin = paid.saturating_sub(port_toll);
        let ship_start = world.first_active_ship.min(world.ships.len());
        let corsair_owner_opt = world.ships[ship_start..]
            .iter()
            .find(|s| s.active && s.kind == ShipKind::CorsairRaider)
            .map(|s| s.owner_town);
        let escorted_near = world.ships.get(ship_id.index()).is_some_and(|me| {
            world.ships[ship_start..].iter().any(|s| {
                s.active
                    && s.kind == ShipKind::WarGalley
                    && s.realm_id == me.realm_id
                    && crate::travel::chebyshev_dist(s.tile, me.tile) <= 10
            })
        });
        if corsair_owner_opt.is_some() && !escorted_near && net_origin >= 28 && world.rng.chance_bp(35) {
            let pirate_skim = (net_origin / 5).clamp(3, 14);
            net_origin = net_origin.saturating_sub(pirate_skim);
            if let Some(Some(priv_town)) = corsair_owner_opt {
                if let Some(pt) = world.town_mut(priv_town) {
                    pt.treasury = pt.treasury.saturating_add(pirate_skim);
                }
            } else {
                world.economy_ledger.total_destroyed_gold = world
                    .economy_ledger
                    .total_destroyed_gold
                    .saturating_add(pirate_skim as u64);
            }
            if let Some(s_tile) = world.ships.get(ship_id.index()).map(|s| s.tile) {
                world.push_visual_scene(VisualScene {
                    kind: VisualSceneKind::FieldClash,
                    tile: s_tile,
                    secondary_tile: None,
                    realm_color: 1,
                    participants: Vec::new(),
                    ttl_subticks: 6,
                    label: "Corsairs raided trade cog".to_string(),
                });
            }
            world.counters.route_linked_bandits_and_pirates =
                world.counters.route_linked_bandits_and_pirates.saturating_add(1);
        }
        // Profit split: 25% captain, 30% local producers of exported good, 15% guild chest, 30% town treasury!
        let captain_id = world.ships.get(ship_id.index()).and_then(|s| s.captain_id);
        let mut cap_cut = 0u32;
        let mut prod_cut = 0u32;
        let mut guild_cut = 0u32;
        if let Some(cid) = captain_id {
            if world.person(cid).is_some_and(|p| p.alive) && net_origin >= 4 {
                cap_cut = ((net_origin * 35) / 100).max(2).min(net_origin);
                if let Some(p) = world.person_mut(cid) {
                    p.wealth = p.wealth.saturating_add(cap_cut);
                }
            }
        }
        let prod_budget = ((net_origin * 25) / 100).min(net_origin.saturating_sub(cap_cut));
        if prod_budget > 0 {
            prod_cut = pay_local_producers_conserved(world, origin, good, prod_budget);
        }
        if let Some(gid) = world
            .guilds
            .iter()
            .find(|g| g.chapters.contains(&origin))
            .map(|g| g.id)
        {
            let rem = net_origin.saturating_sub(cap_cut + prod_cut);
            guild_cut = ((net_origin * 15) / 100).min(rem);
            if let Some(g) = world.guilds.get_mut(gid.index()) {
                g.treasury = g.treasury.saturating_add(guild_cut);
            }
        }
        let town_cut = net_origin.saturating_sub(cap_cut + prod_cut + guild_cut);
        if let Some(o) = world.town_mut(origin) {
            o.treasury = o.treasury.saturating_add(town_cut);
            o.seasonal_ledger.trade_profit =
                o.seasonal_ledger.trade_profit.saturating_add(town_cut as i32);
            o.trade_trips_this_year = o.trade_trips_this_year.saturating_add(1);
            o.trade_partners.insert(dest);
        }
        world.economy_ledger.total_trade_volume_gold += paid as u64;

        if is_new_world_colony_pair(world, origin, dest) {
            world.counters.new_world_intra_colony_trades =
                world.counters.new_world_intra_colony_trades.saturating_add(1);
        }

        // Calm unrest on intra-realm relief deliveries (`S-3`)
        let same_realm = world.town(origin).zip(world.town(dest)).is_some_and(|(o, d)| {
            crate::titles::top_liege(world, o.barony_title)
                == crate::titles::top_liege(world, d.barony_title)
        });
        if same_realm && matches!(good, GoodKind::Grain | GoodKind::Bread | GoodKind::Fish | GoodKind::Firewood) {
            if let Some(d) = world.town_mut(dest) {
                d.unrest = d.unrest.saturating_sub(4);
            }
        }
        if let Some(pid) = world.town(origin).and_then(|t| t.plague_id) {
            crate::plague::expose_town_to_plague(world, dest, pid, "sea trade cogs");
        }
        crate::travel::exchange_carrier_intel(world, origin, dest);
        crate::maritime::deliver_overseas_news(world, origin, dest);
        sync_carrier_intel_and_rumors(world, origin, dest);
        crate::tech::grant_carrier_tech_exposure(world, origin, dest, 10);
        crate::tech::grant_experiential_tech_progress(world, origin, TechId::Cartography, 3);
        crate::tech::grant_experiential_tech_progress(world, dest, TechId::Shipbuilding, 3);

        // Claim active Guild Import Bounty on sea cog arrival (15g conserved!)
        if crate::politics::active_guild_import_bounty(world, dest) == Some(good) {
            let mut bounty_paid = 0u32;
            if let Some(gid) = world
                .guilds
                .iter()
                .find(|g| g.chapters.contains(&dest) && g.treasury >= 15)
                .map(|g| g.id)
            {
                if let Some(g) = world.guilds.get_mut(gid.index()) {
                    g.treasury -= 15;
                    bounty_paid = 15;
                }
            }
            if bounty_paid > 0 {
                if let Some(cid) = captain_id.filter(|&c| world.person(c).is_some_and(|p| p.alive)) {
                    if let Some(p) = world.person_mut(cid) {
                        p.wealth = p.wealth.saturating_add(bounty_paid);
                    }
                } else if let Some(o) = world.town_mut(origin) {
                    o.treasury = o.treasury.saturating_add(bounty_paid);
                }
            }
            if let Some(dt) = world.town_mut(dest) {
                dt.guild_import_bounty = None;
            }
        }
    }

    // Clear sold cargo (or keep unsold cargo onboard if destination was blocked!) & send Trade Cog home
    if let Some(ship) = world.ships.get_mut(ship_id.index()) {
        if dest_open {
            ship.cargo_good = None;
            ship.cargo_amount = 0;
        }
        ship.target_town = None;
        ship.returning = true;
    }
    if let Some(home_path) = crate::topology::find_town_sea_route(world, dest, origin) {
        if let Some(ship) = world.ships.get_mut(ship_id.index()) {
            ship.target_tile = *home_path.last().unwrap_or(&ship.tile);
            ship.path = home_path;
        }
    }
}

/// MAPI Spatial Bulk Friction: heavy raw staples incur steep overland distance penalties,
/// while compact high-value luxuries/spices/tools/cloth travel profitably across continents.
fn mapi_bulk_friction(good: GoodKind, manhattan_dist: i32) -> i32 {
    let d = manhattan_dist.max(0);
    match good {
        GoodKind::Grain | GoodKind::Timber | GoodKind::Firewood | GoodKind::Stone => (d * 4) / 10,
        GoodKind::Bread | GoodKind::Fish | GoodKind::Wool | GoodKind::Brew | GoodKind::Horses => {
            (d * 2) / 10
        }
        GoodKind::Luxuries
        | GoodKind::Spice
        | GoodKind::Salt
        | GoodKind::Tools
        | GoodKind::Arms
        | GoodKind::IronOre
        | GoodKind::Cloth
        | GoodKind::Herbs => d / 15,
    }
}

/// Distributes a conserved export revenue share directly to living local producers of `good`
/// in `town_id`. Returns exact gold paid to producers (caller routes any remainder to Town Commons).
fn pay_local_producers_conserved(
    world: &mut SimWorld,
    town_id: TownId,
    good: GoodKind,
    budget: u32,
) -> u32 {
    if budget == 0 {
        return 0;
    }
    let producers: Vec<PersonId> = world
        .town(town_id)
        .map(|t| {
            t.residents
                .iter()
                .copied()
                .filter(|&pid| {
                    world.person(pid).is_some_and(|p| {
                        p.alive
                            && p.age >= 16
                            && matches!(
                                (good, p.role),
                                (
                                    GoodKind::Grain,
                                    SocialRole::Commoner {
                                        work: CommonerWork::FreeholderFarmer
                                            | CommonerWork::TenantFarmer
                                    }
                                ) | (
                                    GoodKind::Bread,
                                    SocialRole::Burgher {
                                        craft: CraftKind::Miller,
                                        ..
                                    }
                                ) | (
                                    GoodKind::Fish,
                                    SocialRole::Commoner {
                                        work: CommonerWork::Fisher | CommonerWork::Sailor
                                    }
                                ) | (
                                    GoodKind::Timber | GoodKind::Firewood,
                                    SocialRole::Commoner {
                                        work: CommonerWork::Woodcutter
                                    }
                                ) | (
                                    GoodKind::Stone | GoodKind::IronOre | GoodKind::Salt,
                                    SocialRole::Commoner {
                                        work: CommonerWork::Miner
                                    }
                                ) | (
                                    GoodKind::Tools | GoodKind::Arms,
                                    SocialRole::Burgher {
                                        craft: CraftKind::Blacksmith,
                                        ..
                                    }
                                ) | (
                                    GoodKind::Wool | GoodKind::Horses,
                                    SocialRole::Commoner {
                                        work: CommonerWork::Shepherd
                                            | CommonerWork::FreeholderFarmer
                                    }
                                ) | (
                                    GoodKind::Cloth,
                                    SocialRole::Burgher {
                                        craft: CraftKind::Weaver,
                                        ..
                                    }
                                ) | (
                                    GoodKind::Brew,
                                    SocialRole::Burgher {
                                        craft: CraftKind::Tavernkeep,
                                        ..
                                    }
                                ) | (
                                    GoodKind::Luxuries | GoodKind::Spice,
                                    SocialRole::Burgher {
                                        craft: CraftKind::Weaver
                                            | CraftKind::PotterKiln
                                            | CraftKind::Merchant,
                                        ..
                                    }
                                ) | (
                                    GoodKind::Herbs,
                                    SocialRole::Burgher {
                                        craft: CraftKind::Apothecary,
                                        ..
                                    }
                                )
                            )
                    })
                })
                .take(8)
                .collect()
        })
        .unwrap_or_default();
    if producers.is_empty() {
        return 0;
    }
    let share = budget / (producers.len() as u32);
    if share == 0 {
        return 0;
    }
    let mut paid = 0u32;
    for pid in producers {
        if let Some(p) = world.person_mut(pid) {
            p.wealth = p.wealth.saturating_add(share);
            paid += share;
        }
    }
    paid
}

fn is_new_world_colony_pair(world: &SimWorld, a: TownId, b: TownId) -> bool {
    let (Some(ta), Some(tb)) = (world.town(a), world.town(b)) else {
        return false;
    };
    let both_overseas = ta.founding_origin == FoundingOrigin::OverseasColony
        && tb.founding_origin == FoundingOrigin::OverseasColony;
    let east_cutoff = ((world.width as f32) * 0.56) as u16;
    let both_new_world = world.preset == WorldPreset::OldWorldAndNewWorld
        && ta.center.0 >= east_cutoff
        && tb.center.0 >= east_cutoff;
    both_overseas || both_new_world
}

/// Physical carrier intel update + trade-hub second-hand rumor propagation (ZERO fog leaks!).
/// Updates `to_town.intel[from_town]` with direct contact facts, and records second-hand
/// `is_rumor_only = true` entries for distant towns known to `from_town` without unlocking
/// omniscient `known_towns` diplomacy!
pub fn sync_carrier_intel_and_rumors(world: &mut SimWorld, from_town: TownId, to_town: TownId) {
    if from_town == to_town {
        return;
    }
    let year = world.clock.year;
    if world.town(to_town).is_some_and(|dt| {
        dt.intel
            .get(&from_town)
            .is_some_and(|rec| rec.last_updated_year == year && !rec.is_rumor_only)
    }) {
        return;
    }
    let Some((from_barony, from_plague, from_known)) = world.town(from_town).map(|t| {
        (
            t.barony_title,
            t.plague_id.is_some(),
            t.known_towns.clone(),
        )
    }) else {
        return;
    };
    let from_top = crate::titles::top_liege(world, from_barony);
    let from_ruler = world.title(from_barony).and_then(|t| t.holder);
    let from_at_war = world.active_wars.iter().any(|w| w.involves(from_top));

    if let Some(dest) = world.town_mut(to_town) {
        dest.intel.insert(
            from_town,
            IntelRecord {
                target_town: from_town,
                last_updated_year: year,
                last_known_ruler: from_ruler,
                last_known_realm: Some(from_top),
                last_known_at_war: from_at_war,
                last_known_plague: from_plague,
                is_rumor_only: false,
            },
        );
    }

    // Second-hand rumor propagation: `to_town` hears rumors of `C` known to `from_town`
    for third in from_known {
        if third == to_town || third == from_town {
            continue;
        }
        let already_direct = world
            .town(to_town)
            .is_some_and(|t| t.known_towns.contains(&third));
        if already_direct {
            continue;
        }
        let third_info = world.town(third).and_then(|t| {
            if !t.alive {
                return None;
            }
            let top = crate::titles::top_liege(world, t.barony_title);
            let ruler = world.title(t.barony_title).and_then(|ti| ti.holder);
            let war = world.active_wars.iter().any(|w| w.involves(top));
            Some((ruler, top, war, t.plague_id.is_some()))
        });
        if let Some((ruler, top, war, plague)) = third_info {
            let mut is_new_rumor = false;
            if let Some(dest) = world.town_mut(to_town) {
                is_new_rumor = !dest.intel.contains_key(&third);
                dest.intel.insert(
                    third,
                    IntelRecord {
                        target_town: third,
                        last_updated_year: year,
                        last_known_ruler: ruler,
                        last_known_realm: Some(top),
                        last_known_at_war: war,
                        last_known_plague: plague,
                        is_rumor_only: true,
                    },
                );
            }
            if is_new_rumor {
                world.counters.rumor_leads_generated =
                    world.counters.rumor_leads_generated.saturating_add(1);
            }
        }
    }
}
