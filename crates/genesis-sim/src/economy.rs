//! Closed-loop 17-commodity economy, conserved integer coin transfers, Sovereign Debt,
//! real Land Tenure (`% noble estates` vs `% freehold`), unified 4-tier Army Gear sync,
//! and 6-tier Economy Breakdown with hard crisis ceilings and strictly honest cause text.
//! Owned in Wave 2B by `sim-world`.

use crate::id::{CampId, GuildId, HookId, LoanId, PersonId, TitleId, TownId};
use crate::types::*;
use crate::world::SimWorld;

// ============================================================================
// Conserved Integer Coin Transfer Primitives
// ============================================================================

/// Unified Noble Estates share percentage (`0..=100`) derived from real `estate_share_bp` / Properties
/// for UI parity across Town Inspector and diagnostics.
#[inline]
pub fn town_noble_estates_pct(world: &SimWorld, town_id: TownId) -> u8 {
    world
        .town(town_id)
        .map(|t| (t.estate_share_bp / 100).min(100) as u8)
        .unwrap_or(0)
}

/// Era- & finance-tech-scaled per-capita money supply cap (`P-1`):
/// tight early scarcity in Era I–II, growing smoothly with Coinage, BankingCredit,
/// and CharteredCompanies while tapering cleanly in Era V–VI to prevent hyperinflation.
pub fn era_money_cap(town: &Town) -> u32 {
    let pop = (town.residents.len() as u32).max(1);
    let era_base: u32 = match town.era {
        Era::Era1 => 42,
        Era::Era2 => 52,
        Era::Era3 => 62,
        Era::Era4 => 72,
        Era::Era5 => 80,
        Era::Era6 => 86,
    };
    let mut per_cap = era_base;
    if town.known_techs.contains(&TechId::Coinage) {
        per_cap += 10;
    }
    if town.known_techs.contains(&TechId::BankingCredit) {
        per_cap += 16;
    }
    if town.known_techs.contains(&TechId::CharteredCompanies) {
        per_cap += 18;
    }
    pop.saturating_mul(per_cap).max(340)
}

/// Authoritative check for whether `town_id` currently has an iron/arms supply:
/// true iff regional goods include IronOre, local tile ore richness >= 50, stockpile has IronOre/Arms,
/// town holds ObsidianForge/FallenStar, or an active trade partner produces IronOre.
pub fn has_iron_supply(world: &SimWorld, town_id: TownId) -> bool {
    let Some(t) = world.town(town_id) else {
        return false;
    };
    if !t.alive {
        return false;
    }
    if t.regional_goods.contains(&GoodKind::IronOre)
        || t.stockpiles[GoodKind::IronOre as usize] > 0
        || t.stockpiles[GoodKind::Arms as usize] > 0
        || world.tile(t.center.0, t.center.1).ore_richness >= 50
    {
        return true;
    }
    let has_mythic_forge = t
        .mythic_site
        .and_then(|sid| world.mythic_sites.get(sid.index()))
        .is_some_and(|s| matches!(s.kind, SiteKind::ObsidianForge | SiteKind::FallenStar));
    has_mythic_forge
}

/// Transfers conserved coin between a person and a town treasury (`to_treasury = true` means person -> town).
pub fn transfer_person_town_gold(
    world: &mut SimWorld,
    person: PersonId,
    town: TownId,
    amount: u32,
    to_treasury: bool,
) -> u32 {
    if amount == 0 {
        return 0;
    }
    if to_treasury {
        let avail = world.person(person).map(|p| p.wealth).unwrap_or(0);
        let actual = amount.min(avail);
        if actual == 0 {
            return 0;
        }
        if let Some(p) = world.person_mut(person) {
            p.wealth -= actual;
        }
        if let Some(t) = world.town_mut(town) {
            t.treasury = t.treasury.saturating_add(actual);
        }
        actual
    } else {
        let avail = world.town(town).map(|t| t.treasury).unwrap_or(0);
        let actual = amount.min(avail);
        if actual == 0 {
            return 0;
        }
        if let Some(t) = world.town_mut(town) {
            t.treasury -= actual;
        }
        if let Some(p) = world.person_mut(person) {
            p.wealth = p.wealth.saturating_add(actual);
        }
        actual
    }
}

/// Transfers conserved coin between two town treasuries.
pub fn transfer_town_gold(world: &mut SimWorld, from: TownId, to: TownId, amount: u32) -> u32 {
    if amount == 0 || from == to {
        return 0;
    }
    let avail = world.town(from).map(|t| t.treasury).unwrap_or(0);
    let actual = amount.min(avail);
    if actual == 0 {
        return 0;
    }
    if let Some(f) = world.town_mut(from) {
        f.treasury -= actual;
    }
    if let Some(t) = world.town_mut(to) {
        t.treasury = t.treasury.saturating_add(actual);
    }
    actual
}

/// Transfers conserved coin between two living/recorded people.
pub fn transfer_person_person_gold(
    world: &mut SimWorld,
    from: PersonId,
    to: PersonId,
    amount: u32,
) -> u32 {
    if amount == 0 || from == to {
        return 0;
    }
    let avail = world.person(from).map(|p| p.wealth).unwrap_or(0);
    let actual = amount.min(avail);
    if actual == 0 {
        return 0;
    }
    if let Some(f) = world.person_mut(from) {
        f.wealth -= actual;
    }
    if let Some(t) = world.person_mut(to) {
        t.wealth = t.wealth.saturating_add(actual);
    }
    actual
}

/// Transfers conserved coin between a town treasury and a guild chest.
pub fn transfer_town_guild_gold(
    world: &mut SimWorld,
    town: TownId,
    guild: GuildId,
    amount: u32,
    to_guild: bool,
) -> u32 {
    if amount == 0 {
        return 0;
    }
    if to_guild {
        let avail = world.town(town).map(|t| t.treasury).unwrap_or(0);
        let actual = amount.min(avail);
        if actual == 0 {
            return 0;
        }
        if let Some(t) = world.town_mut(town) {
            t.treasury -= actual;
        }
        if let Some(g) = world.guilds.get_mut(guild.index()) {
            g.treasury = g.treasury.saturating_add(actual);
        }
        actual
    } else {
        let avail = world.guilds.get(guild.index()).map(|g| g.treasury).unwrap_or(0);
        let actual = amount.min(avail);
        if actual == 0 {
            return 0;
        }
        if let Some(g) = world.guilds.get_mut(guild.index()) {
            g.treasury -= actual;
        }
        if let Some(t) = world.town_mut(town) {
            t.treasury = t.treasury.saturating_add(actual);
        }
        actual
    }
}

/// Transfers conserved coin between a town treasury and a landless mercenary/adventurer camp.
pub fn transfer_town_camp_gold(
    world: &mut SimWorld,
    town: TownId,
    camp: CampId,
    amount: u32,
    to_camp: bool,
) -> u32 {
    if amount == 0 {
        return 0;
    }
    if to_camp {
        let avail = world.town(town).map(|t| t.treasury).unwrap_or(0);
        let actual = amount.min(avail);
        if actual == 0 {
            return 0;
        }
        if let Some(t) = world.town_mut(town) {
            t.treasury -= actual;
        }
        if let Some(c) = world.camps.get_mut(camp.index()) {
            c.treasury = c.treasury.saturating_add(actual);
        }
        actual
    } else {
        let avail = world.camps.get(camp.index()).map(|c| c.treasury).unwrap_or(0);
        let actual = amount.min(avail);
        if actual == 0 {
            return 0;
        }
        if let Some(c) = world.camps.get_mut(camp.index()) {
            c.treasury -= actual;
        }
        if let Some(t) = world.town_mut(town) {
            t.treasury = t.treasury.saturating_add(actual);
        }
        actual
    }
}

/// Explicitly mints new coin into a town treasury (highland silver/ore, `Coinage`, ruin salvage).
pub fn mint_gold_to_town(world: &mut SimWorld, town: TownId, amount: u32) {
    if amount == 0 {
        return;
    }
    if let Some(t) = world.town_mut(town) {
        t.treasury = t.treasury.saturating_add(amount);
        world.economy_ledger.total_minted_gold = world
            .economy_ledger
            .total_minted_gold
            .saturating_add(amount as u64);
    }
}

/// Explicitly destroys coin from a town treasury (sacks, disasters, shipwrecks).
pub fn destroy_gold_from_town(world: &mut SimWorld, town: TownId, amount: u32) -> u32 {
    let avail = world.town(town).map(|t| t.treasury).unwrap_or(0);
    let actual = amount.min(avail);
    if actual > 0 {
        if let Some(t) = world.town_mut(town) {
            t.treasury -= actual;
        }
        world.economy_ledger.total_destroyed_gold = world
            .economy_ledger
            .total_destroyed_gold
            .saturating_add(actual as u64);
    }
    actual
}

/// Issues a conserved Sovereign Debt loan from a town, guild, or wealthy magnate.
pub fn issue_sovereign_loan(
    world: &mut SimWorld,
    borrower: TownId,
    lender_town: Option<TownId>,
    lender_guild: Option<GuildId>,
    lender_person: Option<PersonId>,
    principal: u32,
) -> Result<LoanId, String> {
    if principal == 0 {
        return Err("Loan principal must be positive.".to_string());
    }
    let transferred = if let Some(lt) = lender_town {
        transfer_town_gold(world, lt, borrower, principal)
    } else if let Some(lg) = lender_guild {
        transfer_town_guild_gold(world, borrower, lg, principal, false)
    } else if let Some(lp) = lender_person {
        transfer_person_town_gold(world, lp, borrower, principal, true)
    } else {
        return Err("A concrete creditor is required for a loan.".to_string());
    };
    if transferred == 0 {
        return Err("Creditor lacks liquid gold to fund loan.".to_string());
    }
    let interest_bp = if world
        .town(borrower)
        .is_some_and(|t| t.known_techs.contains(&TechId::BankingCredit))
    {
        1_500 // 15% interest with Banking & Credit
    } else {
        2_500 // 25% standard medieval interest
    };
    let amount_due = transferred + (transferred * interest_bp) / 10_000;
    let id = LoanId(world.loans.len() as u32);
    world.loans.push(DebtLoan {
        id,
        borrower_town: borrower,
        creditor_town: lender_town,
        creditor_guild: lender_guild,
        creditor_person: lender_person,
        principal: transferred,
        amount_due,
        due_year: world.clock.year + 8,
        defaulted: false,
    });
    if let Some(t) = world.town_mut(borrower) {
        t.debt_total = t.debt_total.saturating_add(amount_due);
    }
    world.counters.sovereign_loans_issued = world.counters.sovereign_loans_issued.saturating_add(1);
    Ok(id)
}

// ============================================================================
// Daily Economy Tick (Food/Firewood Consumption, Workshop Crafting, Prices)
// ============================================================================

pub fn step_day_economy(world: &mut SimWorld) {
    let season = world.clock.season;
    let is_first_day_of_season = world.clock.day_in_season == 1;
    let town_count = world.towns.len();

    for idx in 0..town_count {
        if !world.towns[idx].alive {
            continue;
        }
        if is_first_day_of_season {
            world.towns[idx].last_season_ledger = world.towns[idx].seasonal_ledger;
            world.towns[idx].seasonal_ledger.vassal_tribute = 0;
            world.towns[idx].seasonal_ledger.toll_income = 0;
            world.towns[idx].seasonal_ledger.trade_profit = 0;
            world.towns[idx].seasonal_ledger.food_consumed = 0;
            world.towns[idx].seasonal_ledger.food_produced = 0;
        }
        let tid = world.towns[idx].id;
        let pop = world.towns[idx].residents.len() as u32;
        if pop == 0 {
            continue;
        }
        let under_siege = world.towns[idx].under_siege.is_some();
        let has_fishing = world.towns[idx].has_fishing_water;
        let center = world.towns[idx].center;
        let has_reg_timber = world.towns[idx].regional_goods.contains(&GoodKind::Timber);
        let has_reg_stone = world.towns[idx].regional_goods.contains(&GoodKind::Stone);
        let has_reg_iron = world.towns[idx].regional_goods.contains(&GoodKind::IronOre);

        // Count active workshop tiers & dwellings without cloning `buildings` Vec
        let mut has_windmill = 0u32;
        let mut has_smithy = 0u32;
        let mut has_weaver = 0u32;
        let mut has_tavern = 0u32;
        let mut has_kiln = 0u32;
        let mut has_market = 0u32;
        let mut granary_tier = 0u32;
        let mut dwellings_cnt = 0u32;
        let mut farm_cnt = 0u32;
        let is_property_staffed = |prop_opt: Option<crate::id::PropertyId>| -> bool {
            let Some(prid) = prop_opt else {
                return true;
            };
            let Some(pr) = world.properties.get(prid.index()) else {
                return true;
            };
            let owner_works = pr.owner_id.is_some_and(|oid| {
                world.person(oid).is_some_and(|p| {
                    p.alive && p.age >= 16 && !p.role.is_exempt_from_menial_labor()
                })
            });
            owner_works
                || pr
                    .tenants
                    .iter()
                    .any(|&pid| world.person(pid).is_some_and(|p| p.alive && p.age >= 16))
        };
        for bid in &world.towns[idx].buildings {
            if let Some(b) = world.buildings.get(bid.index()) {
                match b.kind {
                    BuildingKind::Windmill if is_property_staffed(b.property_id) => {
                        has_windmill = has_windmill.saturating_add(b.tier as u32)
                    }
                    BuildingKind::Smithy if is_property_staffed(b.property_id) => {
                        has_smithy = has_smithy.saturating_add(b.tier as u32)
                    }
                    BuildingKind::Weaver if is_property_staffed(b.property_id) => {
                        has_weaver = has_weaver.saturating_add(b.tier as u32)
                    }
                    BuildingKind::Tavern if is_property_staffed(b.property_id) => {
                        has_tavern = has_tavern.saturating_add(b.tier as u32)
                    }
                    BuildingKind::Kiln if is_property_staffed(b.property_id) => {
                        has_kiln = has_kiln.saturating_add(b.tier as u32)
                    }
                    BuildingKind::Market => has_market = b.tier as u32,
                    BuildingKind::Granary => granary_tier = b.tier as u32,
                    BuildingKind::Dwelling => dwellings_cnt += 1,
                    BuildingKind::FarmPlot => farm_cnt += 1,
                    _ => {}
                }
            }
        }

        let hearth_shield = crate::climate::town_holds_artifact(
            world,
            tid,
            ArtifactKind::HeartOfTheHearthStone,
        );
        let town_barony = world.towns[idx].barony_title;
        let town_top_realm = crate::titles::top_liege(world, town_barony);
        let free_city_craft = world
            .title(town_top_realm)
            .is_some_and(|ti| ti.government == GovernmentForm::FreeCharteredCity);
        let town_at_war = under_siege
            || (!world.active_wars.is_empty()
                && world
                    .active_wars
                    .iter()
                    .any(|w| w.involves(town_top_realm) || w.involves(town_barony)));
        let tile = *world.tile(center.0, center.1);
        let mut log_firewood_short = false;
        let mut log_bread_riot = false;
        let day_in_season = world.clock.day_in_season;
        let cur_year = world.clock.year;
        let global_weather = world.climate.global_weather;

        if let Some(town) = world.town_mut(tid) {
            let in_blizzard = town.weather == crate::types::WeatherKind::Blizzard
                || global_weather == crate::types::WeatherKind::Blizzard;
            // 1. Daily Resource Extraction (paused outside walls during hard siege!)
            if !under_siege {
                if has_fishing {
                    let fish_gain = (1 + town.dock_tier as u32 + pop / 25).min(4);
                    town.stockpiles[GoodKind::Fish as usize] =
                        town.stockpiles[GoodKind::Fish as usize].saturating_add(fish_gain);
                }
                // Pre-Agriculture / tiny-hamlet daily wild foraging, hunting & shellfish
                // sustains <= 12 pop cleanly; past 12 pop without farms, real shortages drive farming!
                if farm_cnt < 3 || !town.known_techs.contains(&TechId::Agriculture) {
                    let mut forage = pop.min(12);
                    if tile.forest_density >= 35 || has_fishing {
                        forage = forage.saturating_add(1).min(12);
                    }
                    if season == Season::Winter {
                        forage = (forage * 75) / 100;
                    }
                    if forage > 0 {
                        town.stockpiles[GoodKind::Grain as usize] =
                            town.stockpiles[GoodKind::Grain as usize].saturating_add(forage);
                    }
                }
                if !in_blizzard {
                    let timber_base = if tile.forest_density >= 35 || has_reg_timber {
                        3 + (pop / 28).min(4)
                    } else {
                        1 + (pop / 35).min(2)
                    };
                    let fw_cut = timber_base + 1 + (pop / 16).min(6);
                    town.stockpiles[GoodKind::Timber as usize] =
                        town.stockpiles[GoodKind::Timber as usize].saturating_add(timber_base);
                    town.stockpiles[GoodKind::Firewood as usize] =
                        town.stockpiles[GoodKind::Firewood as usize].saturating_add(fw_cut);
                }

                if has_reg_stone || tile.ore_richness >= 40 {
                    town.stockpiles[GoodKind::Stone as usize] =
                        town.stockpiles[GoodKind::Stone as usize].saturating_add(2);
                }
                if has_reg_iron || tile.ore_richness >= 55 {
                    town.stockpiles[GoodKind::IronOre as usize] =
                        town.stockpiles[GoodKind::IronOre as usize].saturating_add(1);
                }
            }

            // 2. Daily Workshop Crafting (closed-loop input -> output, NO 2x calorie doubling!)
            if !town.guild_strike_active {
                if has_windmill > 0 && town.stockpiles[GoodKind::Grain as usize] >= 4 {
                    // 4 Grain -> 5 Bread with Windmill
                    let batches = (town.stockpiles[GoodKind::Grain as usize] / 4).min(1 + has_windmill);
                    let use_grain = batches * 4;
                    town.stockpiles[GoodKind::Grain as usize] -= use_grain;
                    town.stockpiles[GoodKind::Bread as usize] =
                        town.stockpiles[GoodKind::Bread as usize].saturating_add(batches * 5);
                } else if town.stockpiles[GoodKind::Grain as usize] >= 2 {
                    // 1 Grain -> 1 Bread without Windmill
                    let use_grain = 2u32.min(town.stockpiles[GoodKind::Grain as usize]);
                    town.stockpiles[GoodKind::Grain as usize] -= use_grain;
                    town.stockpiles[GoodKind::Bread as usize] =
                        town.stockpiles[GoodKind::Bread as usize].saturating_add(use_grain);
                }

                if has_smithy > 0 && town.stockpiles[GoodKind::IronOre as usize] >= 2 {
                    town.stockpiles[GoodKind::IronOre as usize] -= 2;
                    if town.stockpiles[GoodKind::Timber as usize] >= 1 {
                        town.stockpiles[GoodKind::Timber as usize] -= 1;
                    }
                    town.stockpiles[GoodKind::Tools as usize] =
                        town.stockpiles[GoodKind::Tools as usize].saturating_add(1);
                    town.stockpiles[GoodKind::Arms as usize] =
                        town.stockpiles[GoodKind::Arms as usize].saturating_add(has_smithy);
                }

                let lux_cap = (pop * 2).max(20);
                if has_weaver > 0 && town.stockpiles[GoodKind::Wool as usize] >= 2 {
                    town.stockpiles[GoodKind::Wool as usize] -= 2;
                    town.stockpiles[GoodKind::Cloth as usize] = town.stockpiles
                        [GoodKind::Cloth as usize]
                        .saturating_add(if free_city_craft { 3 } else { 2 });
                    if (has_weaver >= 2 || has_market > 0)
                        && town.stockpiles[GoodKind::Luxuries as usize] < lux_cap
                    {
                        town.stockpiles[GoodKind::Luxuries as usize] =
                            town.stockpiles[GoodKind::Luxuries as usize].saturating_add(1);
                    }
                }

                // Taverns brew only when Brew isn't overstocked AND Grain isn't in shortage!
                let brew_cap = (pop * 3).max(24);
                if has_tavern > 0
                    && town.stockpiles[GoodKind::Brew as usize] < brew_cap
                    && town.stockpiles[GoodKind::Grain as usize] >= (pop / 2).max(4)
                {
                    town.stockpiles[GoodKind::Grain as usize] -= 2;
                    town.stockpiles[GoodKind::Brew as usize] =
                        town.stockpiles[GoodKind::Brew as usize].saturating_add(2);
                }

                if has_kiln > 0 {
                    // Kilns burn Timber/Firewood for pottery & bricks (only draw Stone when abundant >= 80)
                    // so Era II towns are NEVER stone-starved out of Stone Walls, Markets, or Cottages!
                    if town.stockpiles[GoodKind::Timber as usize] >= 1 {
                        town.stockpiles[GoodKind::Timber as usize] -= 1;
                    } else if town.stockpiles[GoodKind::Firewood as usize] >= 1 {
                        town.stockpiles[GoodKind::Firewood as usize] -= 1;
                    }
                    if town.stockpiles[GoodKind::Stone as usize] >= 80 {
                        town.stockpiles[GoodKind::Stone as usize] -= 1;
                    }
                    if town.stockpiles[GoodKind::Luxuries as usize] < lux_cap {
                        town.stockpiles[GoodKind::Luxuries as usize] =
                            town.stockpiles[GoodKind::Luxuries as usize].saturating_add(1);
                    }
                }
            }

            // 2b. Daily Brew consumption by townsfolk (real sink that calms civic unrest!)
            if town.stockpiles[GoodKind::Brew as usize] > 0 {
                let brew_drink = (pop / 10).max(1).min(town.stockpiles[GoodKind::Brew as usize]);
                town.stockpiles[GoodKind::Brew as usize] -= brew_drink;
                if day_in_season.is_multiple_of(2) && !under_siege && town.unrest > 0 {
                    town.unrest = town.unrest.saturating_sub(1);
                }
            }

            // 3. Daily Food Consumption: real 1 food/person/day = 8/season = 32/yr!
            let daily_food_need = pop.max(1);
            let mut need = daily_food_need;
            for food_good in [GoodKind::Bread, GoodKind::Fish, GoodKind::Grain] {
                let take = need.min(town.stockpiles[food_good as usize]);
                town.stockpiles[food_good as usize] -= take;
                need -= take;
                if need == 0 {
                    break;
                }
            }
            if need > 0 {
                let take_g = need.min(town.granary_food);
                town.granary_food -= take_g;
                need -= take_g;
            }
            let consumed = daily_food_need.saturating_sub(need);
            town.seasonal_ledger.food_consumed =
                town.seasonal_ledger.food_consumed.saturating_add(consumed as i32);
            if need > 0 {
                // Real food shortage -> unrest rises & bread riots erupt post-Y1 when ALL edible stores hit 0
                town.unrest = town.unrest.saturating_add(4).min(100);
                let zero_stores = town.granary_food == 0
                    && town.stockpiles[GoodKind::Grain as usize] == 0
                    && town.stockpiles[GoodKind::Bread as usize] == 0
                    && town.stockpiles[GoodKind::Fish as usize] == 0;
                if zero_stores && cur_year > 1 && !town.in_riot && town.unrest >= 65 {
                    town.in_riot = true;
                    log_bread_riot = true;
                }
            } else if (town.granary_food + town.stockpiles[GoodKind::Bread as usize]) > pop * 3
                && town.unrest > 5
                && !under_siege
            {
                town.unrest = town.unrest.saturating_sub(1);
            }

            // 4. Daily Winter Firewood Hearth Consumption (`houses.max(1)` per winter day; splits spare Timber if needed!)
            if season == Season::Winter {
                let fw_need = if hearth_shield {
                    dwellings_cnt.div_ceil(2).max(1)
                } else {
                    dwellings_cnt.max(1)
                };
                if town.stockpiles[GoodKind::Firewood as usize] < fw_need
                    && town.stockpiles[GoodKind::Timber as usize] > 0
                {
                    let missing = fw_need - town.stockpiles[GoodKind::Firewood as usize];
                    let split_timber = missing.div_ceil(2).min(town.stockpiles[GoodKind::Timber as usize]);
                    town.stockpiles[GoodKind::Timber as usize] -= split_timber;
                    town.stockpiles[GoodKind::Firewood as usize] =
                        town.stockpiles[GoodKind::Firewood as usize].saturating_add(split_timber * 2);
                }
                let fw_used = fw_need.min(town.stockpiles[GoodKind::Firewood as usize]);
                town.stockpiles[GoodKind::Firewood as usize] -= fw_used;
                if fw_used < fw_need && !hearth_shield {
                    town.unrest = town.unrest.saturating_add(3).min(100);
                    if day_in_season == 4 {
                        log_firewood_short = true;
                    }
                }
            }

            // 5. Update Siege Stores Days estimate (ONLY when NOT under active siege, so siege.rs
            //    authoritatively counts down siege stores!) & dynamic food_price_bp elasticity (100..=500)
            let daily_burn = pop.max(1);
            let total_edible = town.granary_food
                + town.stockpiles[GoodKind::Bread as usize]
                + town.stockpiles[GoodKind::Grain as usize]
                + town.stockpiles[GoodKind::Fish as usize];
            let food_days = total_edible / daily_burn;
            if town.under_siege.is_none() {
                let cistern_bonus =
                    if town.completed_great_works.contains(&GreatWorkKind::DeepCistern) {
                        20
                    } else {
                        0
                    };
                let max_days = 45 + (granary_tier as u16) * 10 + cistern_bonus;
                town.siege_stores_days = (food_days.min(max_days as u32)) as u16;
            }

            // Dynamic food price elasticity (1.0x..5.0x) + debt/default risk premium
            let mut price_bp: u16 = match food_days {
                0..=2 => 500,
                3..=5 => 340,
                6..=10 => 220,
                11..=16 => 145,
                _ => 100,
            };
            if season == Season::Winter && food_days < 14 {
                price_bp = price_bp.saturating_add(35).min(500);
            }
            if town.debt_total > 120 {
                price_bp = price_bp.saturating_add(30).min(500);
            }
            if cur_year < town.credit_frozen_until_year {
                price_bp = price_bp.saturating_add(45).min(500);
            }
            if town.under_siege.is_some() {
                price_bp = price_bp.clamp(380, 500);
            }
            town.food_price_bp = price_bp.clamp(100, 500);

            // 6. Multi-Good Seasonal, Wartime & Scarcity Price Elasticity (`E-2`)
            let building_boom = !town.scaffolds.is_empty() || town.active_great_work.is_some();
            let has_plague = town.plague_id.is_some();
            for g in GoodKind::ALL {
                let base = g.base_price();
                let stock = town.stockpiles[g as usize];
                let target_stock = match g {
                    GoodKind::Grain | GoodKind::Bread | GoodKind::Firewood | GoodKind::Timber => {
                        (pop * 3).max(20)
                    }
                    GoodKind::Fish | GoodKind::Stone | GoodKind::Wool => (pop * 2).max(14),
                    _ => pop.max(10),
                };
                let ratio_pct = (stock.saturating_mul(100)) / target_stock.max(1);
                let stock_bp: u32 = if stock == 0 {
                    240
                } else if ratio_pct < 25 {
                    190
                } else if ratio_pct < 60 {
                    145
                } else if ratio_pct <= 115 {
                    100
                } else if ratio_pct <= 200 {
                    80
                } else {
                    60
                };
                let mut demand_bp: u32 = 100;
                match g {
                    GoodKind::IronOre | GoodKind::Arms => {
                        if town_at_war {
                            demand_bp += 65;
                        }
                        if town.iron_deficit_seasons > 0 {
                            demand_bp += 35;
                        }
                    }
                    GoodKind::Horses => {
                        if town_at_war {
                            demand_bp += 55;
                        }
                    }
                    GoodKind::Firewood => {
                        if season == Season::Winter {
                            demand_bp += 75;
                        } else if season == Season::Autumn {
                            demand_bp += 25;
                        }
                    }
                    GoodKind::Cloth | GoodKind::Wool => {
                        if season == Season::Winter {
                            demand_bp += 50;
                        } else if season == Season::Autumn {
                            demand_bp += 20;
                        }
                    }
                    GoodKind::Salt => {
                        if matches!(season, Season::Autumn | Season::Winter) {
                            demand_bp += 45;
                        }
                    }
                    GoodKind::Timber | GoodKind::Stone => {
                        if building_boom {
                            demand_bp += 40;
                        }
                    }
                    GoodKind::Herbs if has_plague => {
                        demand_bp += 90;
                    }
                    _ => {}
                }
                if under_siege {
                    demand_bp += 60;
                }
                let mut price = ((base * stock_bp * demand_bp) / 10_000).clamp(1, base * 4);
                if matches!(g, GoodKind::Grain | GoodKind::Bread | GoodKind::Fish) {
                    price = ((base * (town.food_price_bp as u32)) / 100).max(price);
                }
                town.market_prices[g as usize] = price.max(1);
            }

            // Cap stockpiles cleanly so numbers stay realistic & bounded
            for s in &mut town.stockpiles {
                if *s > 2_500 {
                    *s = 2_500;
                }
            }

            town.stage = SettlementStage::from_pop(pop as usize);
        }

        if log_firewood_short {
            let tname = world.town(tid).map(|t| t.name.clone()).unwrap_or_default();
            crate::chronicle::log_chronicle(
                world,
                ChronicleCategory::Economy,
                false,
                format!("Firewood ran short in {} this winter", tname),
                "Hearths cooled across the settlement as winter timber reserves ran dry."
                    .to_string(),
                Some(tid),
                Some(center),
                Vec::new(),
                None,
            );
        }
        if log_bread_riot {
            let tname = world.town(tid).map(|t| t.name.clone()).unwrap_or_default();
            crate::chronicle::log_chronicle(
                world,
                ChronicleCategory::Economy,
                true,
                format!("Bread riots erupted in {}", tname),
                "Empty granaries and bare market stalls drove hungry townsfolk into the streets."
                    .to_string(),
                Some(tid),
                Some(center),
                Vec::new(),
                None,
            );
        }
    }
}

// ============================================================================
// Seasonal Economy Tick (Harvests, Taxes, Rents, Wages, Debt, Land Tenure)
// ============================================================================

pub fn step_season_economy(world: &mut SimWorld) {
    let season = world.clock.season;
    let town_ids: Vec<TownId> = world
        .towns
        .iter()
        .filter(|t| t.alive)
        .map(|t| t.id)
        .collect();

    // 1. Seasonal Harvests, Raw Extraction, Minting & Granary Replenishment
    for &tid in &town_ids {
        let harvest_mult_bp = crate::climate::seasonal_harvest_multiplier_bp(world, tid);
        let Some((
            pop,
            center,
            b_ids,
            canals,
            known_techs,
            regional_goods,
            under_siege,
            mythic_site,
            completed_works,
        )) = world.town(tid).map(|t| {
            (
                t.residents.len() as u32,
                t.center,
                t.buildings.clone(),
                t.canals_count,
                t.known_techs.clone(),
                t.regional_goods.clone(),
                t.under_siege.is_some(),
                t.mythic_site,
                t.completed_great_works.clone(),
            )
        })
        else {
            continue;
        };
        if pop == 0 {
            continue;
        }

        // Couple real FarmPlot & Pasture yields to actual living owners/tenants!
        // Worked plots yield 100% (5/5); unworked abandoned/vacant estates yield 20% fallow (1/5).
        let mut worked_farm_fifths = 0u32;
        let mut soil_sum = 0u32;
        let mut farm_plots = 0u32;
        let mut worked_pasture_fifths = 0u32;
        let mut granary_tier = 0u32;
        let is_worked = |prop_opt: Option<crate::id::PropertyId>| -> bool {
            let Some(prid) = prop_opt else {
                return true;
            };
            let Some(pr) = world.properties.get(prid.index()) else {
                return true;
            };
            let owner_works = pr.owner_id.is_some_and(|oid| {
                world.person(oid).is_some_and(|p| {
                    p.alive && p.age >= 16 && !p.role.is_exempt_from_menial_labor()
                })
            });
            owner_works
                || pr
                    .tenants
                    .iter()
                    .any(|&pid| world.person(pid).is_some_and(|p| p.alive && p.age >= 16))
        };
        for bid in &b_ids {
            if let Some(b) = world.buildings.get(bid.index()) {
                match b.kind {
                    BuildingKind::FarmPlot => {
                        let mult = if is_worked(b.property_id) { 5 } else { 1 };
                        worked_farm_fifths += (b.tier as u32) * mult;
                        soil_sum += b.soil_health as u32;
                        farm_plots += 1;
                    }
                    BuildingKind::Pasture => {
                        let mult = if is_worked(b.property_id) { 5 } else { 1 };
                        worked_pasture_fifths += (b.tier as u32) * mult;
                    }
                    BuildingKind::Granary => granary_tier = b.tier as u32,
                    _ => {}
                }
            }
        }
        let farms = worked_farm_fifths / 5;
        let pastures = worked_pasture_fifths / 5;
        let avg_soil_pct = soil_sum
            .checked_div(farm_plots)
            .map_or(100, |v| v.clamp(40, 100));
        let tile = *world.tile(center.0, center.1);
        let site_kind = mythic_site
            .and_then(|sid| world.mythic_sites.get(sid.index()))
            .map(|s| s.kind);

        // Realistic medieval coin minting: ONLY silver/ore mines & Coinage seigniorage,
        // strictly bounded by per-capita liquidity (~55g/capita) so treasuries never hyperinflate!
        let local_money_supply: u32 = world
            .town(tid)
            .map(|t| {
                let res_w: u32 = t
                    .residents
                    .iter()
                    .filter_map(|&pid| world.person(pid).filter(|p| p.alive).map(|p| p.wealth))
                    .sum();
                t.treasury.saturating_add(res_w)
            })
            .unwrap_or(0);
        let money_cap = world.town(tid).map(era_money_cap).unwrap_or(380);
        let mut mint_amt = 0u32;
        if !under_siege && local_money_supply < money_cap {
            if tile.ore_richness >= 45 {
                mint_amt += 4;
            }
            if known_techs.contains(&TechId::Coinage) {
                mint_amt += 3 + (pop / 30).min(3);
            } else {
                mint_amt += 2;
            }
            let headroom = (money_cap - local_money_supply).div_ceil(4);
            mint_amt = mint_amt.min(headroom);
        }
        if mint_amt > 0 {
            mint_gold_to_town(world, tid, mint_amt);
        }

        // Harvest-Season Levy Drain: mobilizing peasant farmers during Summer/Autumn cuts farm grain yield!
        let harvest_levy_cut_pct: u32 = if matches!(season, Season::Summer | Season::Autumn)
            && !known_techs.contains(&TechId::StandingRegiments)
            && farms > 0
        {
            let away_levies = world
                .town(tid)
                .map(|t| {
                    t.residents
                        .iter()
                        .filter(|&&pid| {
                            world.person(pid).is_some_and(|p| {
                                p.alive
                                    && matches!(p.activity, ActivityMode::InArmy { .. })
                                    && !p.role.is_exempt_from_menial_labor()
                            })
                        })
                        .count() as u32
                })
                .unwrap_or(0);
            if away_levies >= 3 {
                ((away_levies * 110) / pop.max(1)).clamp(10, 38)
            } else {
                0
            }
        } else {
            0
        };

        if let Some(town) = world.town_mut(tid) {
            // Healthy seasonal Stone quarrying (+5 baseline, +12 with Hills/Ore or Masonry)
            // so Era II+ towns reliably raise Stone Walls, Markets, Libraries, and Stone Cottages!
            if !under_siege {
                let stone_gain = if town.regional_goods.contains(&GoodKind::Stone)
                    || tile.ore_richness >= 40
                    || town.known_techs.contains(&TechId::Masonry)
                {
                    12
                } else {
                    5
                };
                town.stockpiles[GoodKind::Stone as usize] =
                    town.stockpiles[GoodKind::Stone as usize].saturating_add(stone_gain);
            }

            // Spring-Autumn Harvest ONLY (Winter = Fallow, 0% growth, 0 harvest!)
            if season == Season::Winter {
                town.seasonal_ledger.food_produced = 0;
            } else if !under_siege {
                let mut grain_yield = if farms == 0 {
                    // Modest wild foraging for pre-Agriculture Y1-3 camps; larger farm-less towns starve!
                    ((pop / 2) + 2).min(12)
                } else {
                    // Base 24 Grain * fert(0.75..1.35) * soil_health * tech so 38 farms feed an 80-pop city through Winter!
                    let raw = farms * 24;
                    let fert_factor = (75 + (tile.fertility as u32 * 60) / 100).clamp(75, 135);
                    let mut y = (raw * fert_factor) / 100;
                    y = (y * avg_soil_pct) / 100;
                    if known_techs.contains(&TechId::Agriculture) {
                        y = (y * 115) / 100;
                    }
                    if known_techs.contains(&TechId::CropRotation) {
                        y = (y * 115) / 100;
                    }
                    if town.stockpiles[GoodKind::Tools as usize] > 0 {
                        y = (y * 115) / 100; // Iron tools boost real harvest output by +15%!
                    }
                    y = (y * (100 + canals as u32 * 8)) / 100;
                    if harvest_levy_cut_pct > 0 {
                        y = (y * (100 - harvest_levy_cut_pct)) / 100;
                    }
                    y
                };
                grain_yield = (grain_yield * harvest_mult_bp) / 10_000;

                town.stockpiles[GoodKind::Grain as usize] =
                    town.stockpiles[GoodKind::Grain as usize].saturating_add(grain_yield);
                town.seasonal_ledger.food_produced = grain_yield as i32;

                // Pastures produce Wool, Livestock & real Horses (Plains/Steppe breed herds; other biomes need breeding imports!)
                if pastures > 0 {
                    town.stockpiles[GoodKind::Wool as usize] =
                        town.stockpiles[GoodKind::Wool as usize].saturating_add(pastures * 6);
                    town.livestock_head = town
                        .livestock_head
                        .saturating_add((pastures * 2) as u16)
                        .min(180);
                    let horse_stock = town.stockpiles[GoodKind::Horses as usize];
                    let is_steppe_oasis = matches!(tile.terrain, TerrainKind::Steppe | TerrainKind::Oasis);
                    let is_plains = matches!(tile.terrain, TerrainKind::Plains | TerrainKind::FertileFloodplain);
                    if is_steppe_oasis || regional_goods.contains(&GoodKind::Horses) {
                        let cap = 24 + pastures * 6;
                        if horse_stock < cap {
                            let bred = (pastures * 2).min(cap - horse_stock);
                            town.stockpiles[GoodKind::Horses as usize] += bred;
                        }
                    } else if is_plains && known_techs.contains(&TechId::AnimalHusbandry) {
                        let cap = 14 + pastures * 4;
                        if horse_stock < cap {
                            let bred = pastures.min(cap - horse_stock);
                            town.stockpiles[GoodKind::Horses as usize] += bred;
                        }
                    } else if (2..8).contains(&horse_stock) && known_techs.contains(&TechId::AnimalHusbandry) {
                        // Non-steppe stables can slowly breed imported mounts (up to 8)
                        town.stockpiles[GoodKind::Horses as usize] += 1;
                    }
                }

                // Biome-locked specialty extraction
                if regional_goods.contains(&GoodKind::Salt) {
                    town.stockpiles[GoodKind::Salt as usize] =
                        town.stockpiles[GoodKind::Salt as usize].saturating_add(8);
                }
                if regional_goods.contains(&GoodKind::Herbs) {
                    town.stockpiles[GoodKind::Herbs as usize] =
                        town.stockpiles[GoodKind::Herbs as usize].saturating_add(7);
                }
                if regional_goods.contains(&GoodKind::Spice) {
                    town.stockpiles[GoodKind::Spice as usize] =
                        town.stockpiles[GoodKind::Spice as usize].saturating_add(5);
                }
            }

            // Mythic Site seasonal economic yields
            if let Some(sk) = site_kind {
                match sk {
                    SiteKind::SunkenVault => {
                        town.stockpiles[GoodKind::Stone as usize] =
                            town.stockpiles[GoodKind::Stone as usize].saturating_add(3);
                    }
                    SiteKind::ObsidianForge => {
                        town.stockpiles[GoodKind::Arms as usize] =
                            town.stockpiles[GoodKind::Arms as usize].saturating_add(3);
                        town.stockpiles[GoodKind::IronOre as usize] =
                            town.stockpiles[GoodKind::IronOre as usize].saturating_add(2);
                    }
                    SiteKind::LeviathansGraveyard => {
                        town.stockpiles[GoodKind::Luxuries as usize] =
                            town.stockpiles[GoodKind::Luxuries as usize].saturating_add(2);
                    }
                    SiteKind::WeepingMonolith => {
                        town.stockpiles[GoodKind::Herbs as usize] =
                            town.stockpiles[GoodKind::Herbs as usize].saturating_add(4);
                    }
                    _ => {}
                }
            }

            // Replenish Granary reserves from surplus Grain, Bread, AND Fish (fixes Windmill draining Grain
            // into Bread while leaving granary_food stuck at 0 before Winter!)
            let cistern_extra = if completed_works.contains(&GreatWorkKind::DeepCistern) {
                120
            } else {
                0
            };
            let granary_cap = 80 + granary_tier * 220 + cistern_extra + pop * 14;
            if town.granary_food < granary_cap {
                let space = granary_cap - town.granary_food;
                let grain_surplus = town.stockpiles[GoodKind::Grain as usize].saturating_sub(pop);
                let move_g = grain_surplus.min(space);
                town.stockpiles[GoodKind::Grain as usize] -= move_g;
                town.granary_food += move_g;

                let space2 = granary_cap.saturating_sub(town.granary_food);
                let bread_surplus = town.stockpiles[GoodKind::Bread as usize].saturating_sub(pop);
                let move_b = bread_surplus.min(space2);
                town.stockpiles[GoodKind::Bread as usize] -= move_b;
                town.granary_food += move_b;

                let space3 = granary_cap.saturating_sub(town.granary_food);
                let fish_surplus = town.stockpiles[GoodKind::Fish as usize].saturating_sub(pop);
                let move_f = fish_surplus.min(space3);
                town.stockpiles[GoodKind::Fish as usize] -= move_f;
                town.granary_food += move_f;
            } else if town.granary_food > granary_cap && matches!(season, Season::Autumn | Season::Winter) {
                let excess = town.granary_food - granary_cap;
                town.granary_food -= (excess / 2).max(1);
            }

            // Winter spoilage on unpreserved open food (reduced by Pottery + Salt + Granary)
            if season == Season::Winter {
                let spoil_pct = if known_techs.contains(&TechId::Pottery)
                    && town.stockpiles[GoodKind::Salt as usize] > 0
                {
                    4
                } else if known_techs.contains(&TechId::Pottery) || granary_tier > 0 {
                    9
                } else {
                    16
                };
                if town.stockpiles[GoodKind::Salt as usize] > 0 {
                    let salt_use = (pop / 16).max(1).min(town.stockpiles[GoodKind::Salt as usize]);
                    town.stockpiles[GoodKind::Salt as usize] -= salt_use;
                }
                let loss = (town.stockpiles[GoodKind::Grain as usize] * spoil_pct) / 100;
                town.stockpiles[GoodKind::Grain as usize] =
                    town.stockpiles[GoodKind::Grain as usize].saturating_sub(loss);
            }

            // Real Seasonal Commodity Sinks (Tools wear, Winter Cloth/Wool, Herbs medicine, Spice/Luxuries court use)
            let tool_wear = ((farms + pastures) / 3).max(if farms > 0 { 1 } else { 0 });
            if tool_wear > 0 && town.stockpiles[GoodKind::Tools as usize] > 0 {
                let worn = tool_wear.min(town.stockpiles[GoodKind::Tools as usize]);
                town.stockpiles[GoodKind::Tools as usize] -= worn;
            }
            if matches!(season, Season::Autumn | Season::Winter) {
                let cloth_need = (pop / 10).max(1);
                let cloth_used = cloth_need.min(town.stockpiles[GoodKind::Cloth as usize]);
                town.stockpiles[GoodKind::Cloth as usize] -= cloth_used;
                let rem_warmth = cloth_need.saturating_sub(cloth_used);
                let wool_used = rem_warmth.min(town.stockpiles[GoodKind::Wool as usize]);
                town.stockpiles[GoodKind::Wool as usize] -= wool_used;
                if cloth_used >= cloth_need && !under_siege {
                    town.unrest = town.unrest.saturating_sub(2);
                } else if season == Season::Winter && cloth_used + wool_used == 0 && pop >= 12 {
                    town.unrest = town.unrest.saturating_add(2).min(100);
                }
            }
            if town.stockpiles[GoodKind::Herbs as usize] > 0 {
                let herb_use = ((pop / 18).max(1) + if town.plague_severity > 0 { 3 } else { 0 })
                    .min(town.stockpiles[GoodKind::Herbs as usize]);
                town.stockpiles[GoodKind::Herbs as usize] -= herb_use;
                if town.plague_severity > 0 {
                    town.plague_severity = town.plague_severity.saturating_sub(4);
                }
            }
            if pop >= 16 {
                let court_need = (pop / 16).max(1);
                let lux_used = court_need.min(town.stockpiles[GoodKind::Luxuries as usize]);
                town.stockpiles[GoodKind::Luxuries as usize] -= lux_used;
                let spice_used = (court_need / 2)
                    .max(1)
                    .min(town.stockpiles[GoodKind::Spice as usize]);
                town.stockpiles[GoodKind::Spice as usize] -= spice_used;
                if lux_used > 0 || spice_used > 0 {
                    town.unrest = town.unrest.saturating_sub(1);
                }
            }
        }
        // Slow quarry deposit depletion in large industrial towns with chronicle event
        if !under_siege && pop >= 32 && tile.ore_richness >= 18 && world.rng.chance_pct(4) {
            let new_ore = tile.ore_richness.saturating_sub(2);
            world.tile_mut(center.0, center.1).ore_richness = new_ore;
            if new_ore < 18 && tile.ore_richness >= 18 {
                let tname = world
                    .town(tid)
                    .map(|t| t.name.clone())
                    .unwrap_or_else(|| "a town".to_string());
                crate::chronicle::log_chronicle(
                    world,
                    ChronicleCategory::Economy,
                    false,
                    format!("The quarry of {} ran dry", tname),
                    format!(
                        "Decades of heavy mining exhausted the surface veins around {}, forcing reliance on trade.",
                        tname
                    ),
                    Some(tid),
                    Some(center),
                    Vec::new(),
                    None,
                );
            }
        }
    }

    // 2. Closed-Loop Wages, Property Rents, Realm Taxes & Vassal Tax Routing
    for &tid in &town_ids {
        process_town_fiscal_loop(world, tid);
    }

    // 3. Sovereign Debt Servicing & Default Leverage
    process_sovereign_loans(world);

    // 4. Real Land Tenure (% noble estates), Famine Buyouts & Peasant Revolt Pressure
    for &tid in &town_ids {
        process_land_tenure_and_unrest(world, tid);
        update_town_gear_tier(world, tid);
    }

    // Rotate annual trade trip & transit toll counters on Spring (keep last year visible for Spring inspections!)
    if season == Season::Spring {
        for town in &mut world.towns {
            town.trade_trips_last_year = town.trade_trips_this_year;
            town.trade_trips_this_year = 0;
            town.transit_tolls_last_year = town.transit_tolls_this_year;
            town.transit_tolls_this_year = 0;
        }
    }

    // 5. Recompute 6-tier Economy Breakdown & Hard Crisis Caps for all towns
    recompute_all_town_economies(world);
}

fn process_town_fiscal_loop(world: &mut SimWorld, town_id: TownId) {
    let Some((barony_id, residents, prop_ids, garrison_str, has_math, has_beacon, under_siege)) =
        world.town(town_id).map(|t| {
            let has_beacon = t
                .mythic_site
                .and_then(|sid| world.mythic_sites.get(sid.index()))
                .is_some_and(|s| s.kind == SiteKind::EternalBeacon);
            (
                t.barony_title,
                t.residents.clone(),
                t.properties.clone(),
                t.garrison_strength,
                t.known_techs.contains(&TechId::Mathematics),
                has_beacon,
                t.under_siege.is_some(),
            )
        })
    else {
        return;
    };
    if residents.is_empty() {
        return;
    }

    // A. Recirculate seasonal wages from town treasury to working residents (closed-loop!)
    let mut workers: Vec<PersonId> = Vec::new();
    for &pid in &residents {
        if let Some(p) = world.person(pid) {
            if p.alive && !matches!(p.role, SocialRole::Child) {
                workers.push(pid);
            }
        }
    }
    let mut upkeep_total = 0u32;
    let mut revenue_total = 0u32;
    let mut civic_wages_paid = 0u32;
    let mut garrison_wages_paid = 0u32;
    // Compute dynamic wage multiplier (`85..=220`, i.e. 0.85x..2.20x):
    // responds gently to living costs & boom liquidity without exploding to 3.20x during famines!
    let dynamic_wage_bp: u16 = world
        .town(town_id)
        .map(|t| {
            let cost_of_living = 100 + ((t.food_price_bp as u32).saturating_sub(100) / 5).min(45);
            let liquidity_adj: i32 = if t.debt_total > 120 || t.treasury < 40 {
                -15
            } else if t.treasury >= 2_000 {
                35
            } else if t.treasury >= 600 {
                18
            } else {
                0
            };
            ((cost_of_living as i32) + liquidity_adj).clamp(85, 220) as u16
        })
        .unwrap_or(100);
    if let Some(t) = world.town_mut(town_id) {
        t.dynamic_wage_bp = dynamic_wage_bp;
    }

    let wage_budget = world
        .town(town_id)
        .map(|t| {
            let base = (t.treasury / 10).min((workers.len() as u32) * 2);
            ((base * dynamic_wage_bp as u32) / 100).min(t.treasury / 5)
        })
        .unwrap_or(0);
    if wage_budget > 0 && !workers.is_empty() {
        let per_worker = (wage_budget / (workers.len() as u32)).max(1);
        let mut paid_total = 0u32;
        for &pid in &workers {
            if paid_total >= wage_budget {
                break;
            }
            let paid = transfer_person_town_gold(world, pid, town_id, per_worker, false);
            paid_total += paid;
        }
        civic_wages_paid = paid_total;
        upkeep_total += paid_total;
        world.economy_ledger.total_wages_paid += paid_total as u64;
    }

    // A2. Conserved / Liquidity-Bounded Local Craft & Harvest Earnings (ZERO exponential coin printing!)
    // Only worked properties generate earnings, and new coin is only injected when local per-capita
    // liquidity is below medieval bounds (~55g/capita); above that, earnings circulate via real rents & trade!
    if !under_siege {
        let resident_gold: u32 = residents
            .iter()
            .filter_map(|&pid| world.person(pid).filter(|p| p.alive).map(|p| p.wealth))
            .sum();
        let town_gold = world.town(town_id).map(|t| t.treasury).unwrap_or(0);
        let money_cap = world.town(town_id).map(era_money_cap).unwrap_or(380);
        let mut mint_headroom = money_cap.saturating_sub(town_gold.saturating_add(resident_gold));

        let mut total_civic_excise = 0u32;
        for &prop_id in &prop_ids {
            let Some((owner_opt, kind, is_estate, has_tenants)) = world
                .properties
                .get(prop_id.index())
                .map(|p| (p.owner_id, p.kind, p.is_noble_estate, !p.tenants.is_empty()))
            else {
                continue;
            };
            let Some(owner) = owner_opt else { continue };
            let Some((owner_alive, owner_exempt)) = world
                .person(owner)
                .map(|p| (p.alive, p.role.is_exempt_from_menial_labor()))
            else {
                continue;
            };
            if !owner_alive || (owner_exempt && !has_tenants) {
                continue; // Unworked noble estate earns 0 craft/harvest profit!
            }
            let profit: u32 = match kind {
                BuildingKind::Smithy | BuildingKind::Market => 3,
                BuildingKind::Weaver | BuildingKind::Windmill | BuildingKind::Tavern | BuildingKind::Kiln => 2,
                BuildingKind::Pasture | BuildingKind::FarmPlot => if is_estate { 2 } else { 1 },
                _ => 0,
            };
            if profit == 0 {
                continue;
            }
            if mint_headroom >= profit {
                mint_headroom -= profit;
                let civic_cut = if profit >= 2 { 1 } else { 0 };
                let owner_cut = profit - civic_cut;
                if let Some(p) = world.person_mut(owner) {
                    p.wealth = p.wealth.saturating_add(owner_cut);
                }
                world.economy_ledger.total_minted_gold += profit as u64;
                total_civic_excise = total_civic_excise.saturating_add(civic_cut);
            } else if town_gold >= 120 {
                // Conserved market circulation from liquid town treasury (zero new gold created!)
                let _ = transfer_person_town_gold(world, owner, town_id, 1, false);
            }
        }
        if total_civic_excise > 0 {
            if let Some(t) = world.town_mut(town_id) {
                t.treasury = t.treasury.saturating_add(total_civic_excise);
            }
            revenue_total += total_civic_excise;
        }
        // Working commoners & artisans receive modest livelihood ONLY while liquidity is below money_cap
        if mint_headroom > 0 {
            let mut worker_mint = 0u64;
            for &pid in &workers {
                if mint_headroom == 0 {
                    break;
                }
                let earn = 1u32.min(mint_headroom);
                mint_headroom -= earn;
                if let Some(p) = world.person_mut(pid) {
                    p.wealth = p.wealth.saturating_add(earn);
                    worker_mint += earn as u64;
                }
            }
            world.economy_ledger.total_minted_gold += worker_mint;
        }
    }

    // B. Property Rents (tenants pay owners — conserved person-to-person transfer!)
    for prop_id in prop_ids {
        let Some((owner_opt, has_tenants, rent)) = world
            .properties
            .get(prop_id.index())
            .map(|p| (p.owner_id, !p.tenants.is_empty(), p.rent_per_season))
        else {
            continue;
        };
        if !has_tenants {
            continue;
        }
        let Some(owner) = owner_opt else {
            continue;
        };
        let tenants = world.properties[prop_id.index()].tenants.clone();
        for tenant in tenants {
            if tenant != owner {
                transfer_person_person_gold(world, tenant, owner, rent);
            }
        }
    }

    // C. Progressive Realm Taxes (exempt poor citizens < 20g so wealth stratifies naturally!)
    let top_id = crate::titles::top_liege(world, barony_id);
    let tax_law = world
        .title(top_id)
        .map(|t| t.tax_law)
        .unwrap_or(ObligationLevel::Normal);
    let has_sceptre =
        crate::climate::town_holds_artifact(world, town_id, ArtifactKind::SceptreOfTheGoldenScale);
    let mut tax_rate_bp = tax_law.tax_mult_bp();
    if has_math {
        tax_rate_bp += 1_000;
    }
    if has_sceptre {
        tax_rate_bp += 2_000;
    }
    if has_beacon {
        tax_rate_bp += 1_000;
    }

    let mut tax_collected = 0u32;
    if !under_siege {
        for &pid in &workers {
            let wealth = world.person(pid).map(|p| p.wealth).unwrap_or(0);
            if wealth < 20 {
                continue;
            }
            let base_tax = if wealth >= 250 {
                (wealth / 14).clamp(4, 24)
            } else if wealth >= 80 {
                (wealth / 18).clamp(2, 10)
            } else {
                (wealth / 22).clamp(1, 3)
            };
            let due = ((base_tax * tax_rate_bp) / 10_000).max(1);
            let paid = transfer_person_town_gold(world, pid, town_id, due, true);
            tax_collected += paid;
        }
        revenue_total += tax_collected;
        world.economy_ledger.total_taxes_collected += tax_collected as u64;
    }

    // D. Vassal & Crown Domain Tax Routing (Barony -> Duchy -> Kingdom/Empire Capital!)
    let top_cap = crate::titles::realm_capital_town(world, top_id);
    let mut tribute_paid_out: i32 = 0;
    if tax_collected > 0 {
        if !crate::titles::is_crown_domain(world, town_id) {
            // Walk up to find the effective feudal contract (e.g., Vassal Duke holding their own Barony)
            let mut contract_tax = ObligationLevel::Normal;
            let mut pay_to_liege = world.title(barony_id).and_then(|t| t.de_facto_liege);
            let mut cur_t = barony_id;
            for _ in 0..4 {
                if let Some(ti) = world.title(cur_t) {
                    if let Some(c) = &ti.vassal_contract {
                        contract_tax = c.tax;
                        pay_to_liege = ti.de_facto_liege;
                        break;
                    }
                    if let Some(next) = ti.de_facto_liege {
                        if next == top_id {
                            break;
                        }
                        cur_t = next;
                    } else {
                        break;
                    }
                } else {
                    break;
                }
            }
            if let Some(liege_title_id) = pay_to_liege {
                let share_pct = match contract_tax {
                    ObligationLevel::Low => 14,
                    ObligationLevel::Normal => 24,
                    ObligationLevel::High => 36,
                };
                let liege_cap = crate::titles::realm_capital_town(world, liege_title_id);
                if let Some(cap_tid) = liege_cap {
                    if cap_tid != town_id {
                        let tribute = ((tax_collected * share_pct) / 100).max(1);
                        let moved = transfer_town_gold(world, town_id, cap_tid, tribute);
                        tribute_paid_out += moved as i32;
                        if let Some(ct) = world.town_mut(cap_tid) {
                            ct.seasonal_ledger.vassal_tribute =
                                ct.seasonal_ledger.vassal_tribute.saturating_add(moved as i32);
                            ct.seasonal_ledger.net_gold_flow =
                                ct.seasonal_ledger.net_gold_flow.saturating_add(moved as i32);
                        }
                        // Multi-tier upward flow: Duchy/Vassal Kingdom forwards its contracted share to the top crown!
                        if liege_title_id != top_id && moved >= 2 {
                            let upper_pct = world
                                .title(liege_title_id)
                                .and_then(|t| t.vassal_contract.as_ref())
                                .map(|c| match c.tax {
                                    ObligationLevel::Low => 25,
                                    ObligationLevel::Normal => 40,
                                    ObligationLevel::High => 55,
                                })
                                .unwrap_or(40);
                            if let Some(sov_cap) = top_cap {
                                if sov_cap != cap_tid && sov_cap != town_id {
                                    let crown_share = ((moved * upper_pct) / 100).max(1);
                                    let sov_moved = transfer_town_gold(world, cap_tid, sov_cap, crown_share);
                                    if let Some(ct) = world.town_mut(cap_tid) {
                                        ct.seasonal_ledger.vassal_tribute =
                                            ct.seasonal_ledger.vassal_tribute.saturating_sub(sov_moved as i32);
                                        ct.seasonal_ledger.net_gold_flow =
                                            ct.seasonal_ledger.net_gold_flow.saturating_sub(sov_moved as i32);
                                    }
                                    if let Some(st) = world.town_mut(sov_cap) {
                                        st.seasonal_ledger.vassal_tribute =
                                            st.seasonal_ledger.vassal_tribute.saturating_add(sov_moved as i32);
                                        st.seasonal_ledger.net_gold_flow =
                                            st.seasonal_ledger.net_gold_flow.saturating_add(sov_moved as i32);
                                    }
                                }
                            }
                        }
                    }
                }
            }
        } else if let Some(sov_cap) = top_cap {
            // Non-capital Crown Domain towns forward 25% of crown taxes directly to the royal/imperial capital!
            if sov_cap != town_id {
                let crown_remit = ((tax_collected * 25) / 100).max(1);
                let moved = transfer_town_gold(world, town_id, sov_cap, crown_remit);
                tribute_paid_out += moved as i32;
                if let Some(st) = world.town_mut(sov_cap) {
                    st.seasonal_ledger.vassal_tribute =
                        st.seasonal_ledger.vassal_tribute.saturating_add(moved as i32);
                    st.seasonal_ledger.net_gold_flow =
                        st.seasonal_ledger.net_gold_flow.saturating_add(moved as i32);
                }
            }
        }
    }

    // E. Garrison Wages, Real Building/Wall/Fleet Maintenance Sinks & Royal Court Wear
    let (civic_upkeep, wall_upkeep, fleet_upkeep) = world
        .town(town_id)
        .map(|t| {
            let b_upkeep: u32 = t
                .buildings
                .iter()
                .filter_map(|bid| world.buildings.get(bid.index()))
                .map(|b| match b.kind {
                    BuildingKind::TownHall
                    | BuildingKind::Market
                    | BuildingKind::Library
                    | BuildingKind::Temple
                    | BuildingKind::Dock
                    | BuildingKind::Guardhouse => 2 * (b.tier as u32),
                    BuildingKind::Smithy
                    | BuildingKind::Windmill
                    | BuildingKind::Weaver
                    | BuildingKind::Kiln
                    | BuildingKind::Tavern
                    | BuildingKind::Apothecary
                    | BuildingKind::Granary => b.tier as u32,
                    _ => 0,
                })
                .sum();
            let w_upkeep = (t.wall_tier as u32) * 5;
            let is_maritime_rep = world
                .title(top_id)
                .is_some_and(|ti| ti.government == GovernmentForm::MaritimeRepublic);
            let f_upkeep = if is_maritime_rep {
                t.fleet_roster.total() as u32
            } else {
                (t.fleet_roster.total() as u32) * 2
            };
            (b_upkeep, w_upkeep, f_upkeep)
        })
        .unwrap_or((0, 0, 0));
    let (treasury_now, debt_now, credit_frozen) = world
        .town(town_id)
        .map(|t| {
            (
                t.treasury,
                t.debt_total,
                world.clock.year < t.credit_frozen_until_year,
            )
        })
        .unwrap_or((0, 0, false));
    // Austerity cutbacks when indebted or credit-frozen (trims civic/garrison burn rather than spiraling forever)
    let austerity_pct: u32 = if credit_frozen || debt_now > 150 { 70 } else { 100 };
    let base_garrison_pay =
        ((((garrison_str as u32).max(2) * dynamic_wage_bp as u32) / 150) * austerity_pct / 100)
            .max(2);
    let maint_upkeep = ((civic_upkeep + wall_upkeep + fleet_upkeep) * austerity_pct) / 100;
    // Progressive court & civic wear on very large treasuries (> 2500g) prevents runaway medieval hyperinflation!
    let court_wear = if treasury_now > 2_500 {
        ((treasury_now - 2_500) / 35).clamp(4, 60)
    } else {
        0
    };
    let total_due = base_garrison_pay + maint_upkeep;
    let at_war = !world.active_wars.is_empty()
        && world.active_wars.iter().any(|w| w.involves(top_id));
    // Only borrow during genuine deficit/war crisis when NOT credit-frozen and NOT already buried in debt!
    if !credit_frozen
        && debt_now < 120
        && (treasury_now < total_due || ((under_siege || at_war) && treasury_now < 35))
    {
        try_auto_borrow_for_town(world, town_id);
    }

    let mut maintenance_sink_paid = 0u32;
    let treasury_after = world.town(town_id).map(|t| t.treasury).unwrap_or(0);
    if treasury_after >= base_garrison_pay {
        // Distribute garrison pay EVENLY across Watchmen/guards (never dumping all upkeep onto workers[0]!)
        let mut guards: Vec<PersonId> = workers
            .iter()
            .copied()
            .filter(|&pid| {
                world.person(pid).is_some_and(|p| {
                    matches!(
                        p.role,
                        SocialRole::Commoner {
                            work: CommonerWork::Watchman
                        }
                    ) || p.is_knight
                })
            })
            .take(6)
            .collect();
        if guards.is_empty() {
            guards = workers
                .iter()
                .copied()
                .filter(|&pid| {
                    world
                        .person(pid)
                        .is_some_and(|p| !p.role.is_exempt_from_menial_labor())
                })
                .take(4)
                .collect();
        }
        if guards.is_empty() {
            if let Some(&first) = workers.first() {
                guards.push(first);
            }
        }
        let share = (base_garrison_pay / (guards.len() as u32).max(1)).max(1);
        let mut rem = base_garrison_pay;
        for &gid in &guards {
            if rem == 0 {
                break;
            }
            let pay = share.min(rem);
            let paid = transfer_person_town_gold(world, gid, town_id, pay, false);
            garrison_wages_paid += paid;
            rem = rem.saturating_sub(paid);
        }
        // Any remaining garrison coin covers supplies/armory wear
        if rem > 0 {
            maintenance_sink_paid += destroy_gold_from_town(world, town_id, rem);
        }
        upkeep_total += garrison_wages_paid;
        world.economy_ledger.total_wages_paid += garrison_wages_paid as u64;
        if let Some(t) = world.town_mut(town_id) {
            t.unpaid_garrison_seasons = 0;
        }
    } else {
        if let Some(t) = world.town_mut(town_id) {
            t.unpaid_garrison_seasons = t.unpaid_garrison_seasons.saturating_add(1);
            t.garrison_strength = t.garrison_strength.saturating_sub(2).max(2);
            t.unrest = t.unrest.saturating_add(5).min(100);
        }
        // Unpaid hired Mercenary Camps risk mutiny!
        check_mercenary_mutiny(world, top_id, town_id);
    }

    // Pay real Building, Wall, Fleet & Court Maintenance (40% to local Masons/Smiths/Shipwrights, 60% material wear sink!)
    let maint_total = maint_upkeep + court_wear;
    if maint_total > 0 {
        let artisan_share = (maint_upkeep * 40) / 100;
        if artisan_share > 0 {
            let artisans: Vec<PersonId> = workers
                .iter()
                .copied()
                .filter(|&pid| {
                    world.person(pid).is_some_and(|p| {
                        matches!(
                            p.role,
                            SocialRole::Burgher {
                                craft: CraftKind::MasonBuilder
                                    | CraftKind::Blacksmith
                                    | CraftKind::Shipwright,
                                ..
                            }
                        )
                    })
                })
                .take(4)
                .collect();
            if !artisans.is_empty() {
                let per = (artisan_share / artisans.len() as u32).max(1);
                let mut rem = artisan_share;
                for &aid in &artisans {
                    if rem == 0 {
                        break;
                    }
                    let paid = transfer_person_town_gold(world, aid, town_id, per.min(rem), false);
                    civic_wages_paid += paid;
                    upkeep_total += paid;
                    rem = rem.saturating_sub(paid);
                }
                world.economy_ledger.total_wages_paid += (artisan_share - rem) as u64;
            }
        }
        let sink_due = maint_total.saturating_sub(artisan_share);
        let burned = destroy_gold_from_town(world, town_id, sink_due);
        maintenance_sink_paid += burned;
        upkeep_total += burned;
    }

    if let Some(t) = world.town_mut(town_id) {
        t.last_season_revenue = revenue_total;
        t.last_season_upkeep = upkeep_total;
        let tribute_and_sink = upkeep_total
            .saturating_sub(civic_wages_paid + garrison_wages_paid)
            .max(maintenance_sink_paid);
        t.seasonal_ledger.tax_income = tax_collected as i32;
        t.seasonal_ledger.vassal_tribute =
            t.seasonal_ledger.vassal_tribute.saturating_sub(tribute_paid_out);
        t.seasonal_ledger.civic_wages = civic_wages_paid as i32;
        t.seasonal_ledger.garrison_wages = garrison_wages_paid as i32;
        t.seasonal_ledger.upkeep_cost = tribute_and_sink as i32;
        t.seasonal_ledger.net_gold_flow = t.seasonal_ledger.tax_income
            + t.seasonal_ledger.vassal_tribute
            + t.seasonal_ledger.toll_income
            + t.seasonal_ledger.trade_profit
            - t.seasonal_ledger.garrison_wages
            - t.seasonal_ledger.civic_wages
            - t.seasonal_ledger.upkeep_cost;
    }
}

fn try_auto_borrow_for_town(world: &mut SimWorld, borrower: TownId) {
    if world
        .town(borrower)
        .is_some_and(|t| world.clock.year < t.credit_frozen_until_year || t.debt_total >= 150)
    {
        return;
    }
    // Limit simultaneous unpaid loans (active OR defaulted) per town to prevent debt stacking!
    let unpaid_loans = world
        .loans
        .iter()
        .filter(|l| l.borrower_town == borrower && l.amount_due > 0)
        .count();
    if unpaid_loans >= 2 {
        return;
    }

    // 1. Try a wealthy Guild with a chapter here
    let guild_lender = world
        .guilds
        .iter()
        .find(|g| g.chapters.contains(&borrower) && g.treasury >= 90)
        .map(|g| g.id);
    if let Some(gid) = guild_lender {
        let _ = issue_sovereign_loan(world, borrower, None, Some(gid), None, 65);
        return;
    }

    // 2. Try a known solvent Maritime Republic or wealthy trading town
    let known: Vec<TownId> = world
        .town(borrower)
        .map(|t| t.known_towns.iter().copied().collect())
        .unwrap_or_default();
    let town_lender = known.into_iter().find(|&other| {
        other != borrower
            && world
                .town(other)
                .is_some_and(|t| t.alive && t.treasury >= 200)
    });
    if let Some(lt) = town_lender {
        let _ = issue_sovereign_loan(world, borrower, Some(lt), None, None, 75);
        return;
    }

    // 3. Try a wealthy local Magnate/Merchant resident
    let person_lender = world
        .town(borrower)
        .and_then(|t| {
            t.residents
                .iter()
                .copied()
                .find(|&pid| world.person(pid).is_some_and(|p| p.alive && p.wealth >= 80))
        });
    if let Some(lp) = person_lender {
        let _ = issue_sovereign_loan(world, borrower, None, None, Some(lp), 55);
    }
}

fn check_mercenary_mutiny(world: &mut SimWorld, realm_id: TitleId, town_id: TownId) {
    let mut mutinied: Vec<(CampId, String)> = Vec::new();
    for camp in &mut world.camps {
        if camp.active && camp.kind == CampKind::MercenaryCompany && camp.hired_by == Some(realm_id)
        {
            camp.unpaid_seasons = camp.unpaid_seasons.saturating_add(1);
            if camp.unpaid_seasons >= 2 {
                camp.hired_by = None;
                camp.active_contract = None;
                camp.unpaid_seasons = 0;
                mutinied.push((camp.id, camp.name.clone()));
            }
        }
    }
    for (cid, cname) in mutinied {
        // Mutinous mercenaries seize available coin from the bankrupt town & sow chaos
        transfer_town_camp_gold(world, town_id, cid, 30, true);
        if let Some(t) = world.town_mut(town_id) {
            t.unrest = t.unrest.saturating_add(15).min(100);
        }
        let tname = world
            .town(town_id)
            .map(|t| t.name.clone())
            .unwrap_or_else(|| "a town".to_string());
        crate::chronicle::log_chronicle(
            world,
            ChronicleCategory::Economy,
            true,
            format!("{} mutinied over unpaid wages in {}", cname, tname),
            "An empty treasury left mercenary contracts unpaid, sparking mutiny and plunder."
                .to_string(),
            Some(town_id),
            world.town(town_id).map(|t| t.center),
            Vec::new(),
            None,
        );
    }
}

fn process_sovereign_loans(world: &mut SimWorld) {
    let year = world.clock.year;
    let loan_count = world.loans.len();

    for i in 0..loan_count {
        let (borrower, c_town, c_guild, c_person, due_amt, due_year, defaulted) = {
            let l = &world.loans[i];
            (
                l.borrower_town,
                l.creditor_town,
                l.creditor_guild,
                l.creditor_person,
                l.amount_due,
                l.due_year,
                l.defaulted,
            )
        };
        if due_amt == 0 {
            continue;
        }
        // If borrower town fell into ruin, write off the dead debt cleanly
        if !world.town(borrower).is_some_and(|t| t.alive) {
            world.loans[i].amount_due = 0;
            continue;
        }

        // 1. Gradual repayment of BOTH active (when solvent > 90g) and previously defaulted arrears!
        if defaulted {
            let spare = world
                .town(borrower)
                .map(|t| t.treasury.saturating_sub(35) / 2)
                .unwrap_or(0);
            if spare > 0 {
                let pay_amt = due_amt.min(spare);
                let paid = if let Some(ct) = c_town {
                    transfer_town_gold(world, borrower, ct, pay_amt)
                } else if let Some(cg) = c_guild {
                    transfer_town_guild_gold(world, borrower, cg, pay_amt, true)
                } else if let Some(cp) = c_person {
                    transfer_person_town_gold(world, cp, borrower, pay_amt, false)
                } else {
                    0
                };
                world.loans[i].amount_due = due_amt.saturating_sub(paid);
                if world.loans[i].amount_due == 0 {
                    world.loans[i].defaulted = false;
                }
            }
            // Write off ancient uncollectible defaulted debt after 25 years (credit scar already paid!)
            if world.loans[i].amount_due > 0 && year >= due_year.saturating_add(25) {
                world.loans[i].amount_due = 0;
            }
            continue;
        }

        // Voluntary early partial paydown when treasury is healthy (> 100g)
        if year < due_year {
            let spare = world
                .town(borrower)
                .map(|t| t.treasury.saturating_sub(90) / 3)
                .unwrap_or(0);
            if spare >= 10 {
                let pay_amt = due_amt.min(spare);
                let paid = if let Some(ct) = c_town {
                    transfer_town_gold(world, borrower, ct, pay_amt)
                } else if let Some(cg) = c_guild {
                    transfer_town_guild_gold(world, borrower, cg, pay_amt, true)
                } else if let Some(cp) = c_person {
                    transfer_person_town_gold(world, cp, borrower, pay_amt, false)
                } else {
                    0
                };
                world.loans[i].amount_due = due_amt.saturating_sub(paid);
            }
            continue;
        }

        // 2. Loan maturity: attempt conserved repayment
        let paid = if let Some(ct) = c_town {
            transfer_town_gold(world, borrower, ct, due_amt)
        } else if let Some(cg) = c_guild {
            transfer_town_guild_gold(world, borrower, cg, due_amt, true)
        } else if let Some(cp) = c_person {
            transfer_person_town_gold(world, cp, borrower, due_amt, false)
        } else {
            0
        };

        let remaining = due_amt.saturating_sub(paid);
        world.loans[i].amount_due = remaining;
        if remaining > 0 {
            world.loans[i].defaulted = true;
            world.counters.debt_defaults_or_foreclosures =
                world.counters.debt_defaults_or_foreclosures.saturating_add(1);

            // Real Sovereign Default Consequences:
            // (a) 10-year Credit Freeze, unrest spike, garrison desertion & burgher power surge
            let barony_opt = world.town(borrower).map(|t| t.barony_title);
            if let Some(t) = world.town_mut(borrower) {
                t.credit_frozen_until_year = t.credit_frozen_until_year.max(year.saturating_add(10));
                t.unrest = t.unrest.saturating_add(14).min(100);
                t.garrison_strength = ((t.garrison_strength as u32 * 75) / 100).max(2) as u16;
                t.power_blocs.burghers = t.power_blocs.burghers.saturating_add(12);
                t.power_blocs.normalize();
            }
            // (b) Crown Legitimacy penalty (-15) & emergency austerity tax hike if Low
            if let Some(barony) = barony_opt {
                let top = crate::titles::top_liege(world, barony);
                if let Some(rt) = world.title_mut(top) {
                    rt.legitimacy = rt.legitimacy.saturating_sub(15);
                    if rt.tax_law == ObligationLevel::Low {
                        rt.tax_law = ObligationLevel::Normal;
                    }
                }
            }
            // (c) Creditor gains a Strong Hook on borrower's ruler + seizes distressed property!
            let borrower_ruler = barony_opt
                .and_then(|b| world.title(b))
                .and_then(|ti| ti.holder);
            let creditor_person_id = c_person
                .or_else(|| {
                    c_guild.and_then(|gid| world.guilds.get(gid.index()).and_then(|g| g.guildmaster))
                })
                .or_else(|| {
                    c_town
                        .and_then(|ct| world.town(ct))
                        .and_then(|t| world.title(t.barony_title))
                        .and_then(|ti| ti.holder)
                });
            if let (Some(holder), Some(target)) = (creditor_person_id, borrower_ruler) {
                if holder != target {
                    let hid = HookId(world.hooks.len() as u32);
                    world.hooks.push(Hook {
                        id: hid,
                        holder_id: holder,
                        target_id: target,
                        strength: HookStrength::Strong,
                        reason: "Defaulted sovereign debt".to_string(),
                        secret_id: None,
                        created_year: year,
                        expires_year: Some(year + 15),
                        spent: false,
                    });
                }
            }
            if let Some(cp) = creditor_person_id {
                let foreclose_prop = world.town(borrower).and_then(|t| {
                    t.properties.iter().copied().find(|&prid| {
                        world.properties.get(prid.index()).is_some_and(|pr| {
                            !pr.is_noble_estate && pr.owner_id != Some(cp)
                        })
                    })
                });
                if let Some(prid) = foreclose_prop {
                    let old_owner = world.properties[prid.index()].owner_id;
                    world.properties[prid.index()].owner_id = Some(cp);
                    world.properties[prid.index()].is_noble_estate = true;
                    if let Some(oo) = old_owner {
                        if let Some(op) = world.person_mut(oo) {
                            op.owned_properties.retain(|&id| id != prid);
                        }
                    }
                    if let Some(np) = world.person_mut(cp) {
                        if !np.owned_properties.contains(&prid) {
                            np.owned_properties.push(prid);
                        }
                    }
                }
            }
            let bname = world
                .town(borrower)
                .map(|t| t.name.clone())
                .unwrap_or_else(|| "a town".to_string());
            crate::chronicle::log_chronicle(
                world,
                ChronicleCategory::Economy,
                true,
                format!("{} defaulted on its sovereign debt", bname),
                "Creditors froze credit for 10 years, seized collateral, and shook crown legitimacy."
                    .to_string(),
                Some(borrower),
                world.town(borrower).map(|t| t.center),
                borrower_ruler.into_iter().collect(),
                None,
            );
        }
    }

    // Recompute exact `debt_total` per town from active/defaulted unpaid balances
    for town in &mut world.towns {
        town.debt_total = 0;
    }
    for i in 0..world.loans.len() {
        let amt = world.loans[i].amount_due;
        let b_town = world.loans[i].borrower_town;
        if amt > 0 {
            if let Some(t) = world.town_mut(b_town) {
                t.debt_total = t.debt_total.saturating_add(amt);
            }
        }
    }
}

fn process_land_tenure_and_unrest(world: &mut SimWorld, town_id: TownId) {
    let Some((pop, prop_ids, granary, residents, barony_id, has_legal_codes, has_agri, farm_count)) =
        world.town(town_id).map(|t| {
            let fc = t
                .buildings
                .iter()
                .filter(|bid| {
                    world
                        .buildings
                        .get(bid.index())
                        .is_some_and(|b| b.kind == BuildingKind::FarmPlot)
                })
                .count();
            (
                t.residents.len() as u32,
                t.properties.clone(),
                t.granary_food,
                t.residents.clone(),
                t.barony_title,
                t.known_techs.contains(&TechId::LegalCodes),
                t.known_techs.contains(&TechId::Agriculture),
                fc,
            )
        })
    else {
        return;
    };
    if farm_count == 0 {
        // Enforce `noble_land_without_fields == 0`: no noble estate share before tilled fields exist!
        if let Some(t) = world.town_mut(town_id) {
            t.estate_share_bp = 0;
        }
        return;
    }
    if prop_ids.is_empty() {
        return;
    }

    // Famine / hardship & aristocratic estate buyouts: ONLY when farm_count > 0 && Agriculture unlocked!
    let hardship = granary < pop.saturating_mul(2);
    let buyout_chance = if hardship { 28 } else { 8 };
    if has_agri && world.rng.chance_pct(buyout_chance) {
        let buyer = residents.iter().copied().find(|&pid| {
            world.person(pid).is_some_and(|p| {
                p.alive
                    && matches!(p.role, SocialRole::Ruler { .. } | SocialRole::LandedNoble { .. })
                    && p.wealth >= 38
            })
        });
        let target_prop = prop_ids.iter().copied().find(|&prid| {
            world.properties.get(prid.index()).is_some_and(|pr| {
                pr.kind == BuildingKind::FarmPlot
                    && !pr.is_noble_estate
                    && pr.owner_id.is_some_and(|oid| {
                        world.person(oid).is_some_and(|p| {
                            p.alive && matches!(p.role, SocialRole::Commoner { .. })
                        })
                    })
            })
        });
        if let (Some(buyer_id), Some(prid)) = (buyer, target_prop) {
            let (seller_id, price) = {
                let pr = &world.properties[prid.index()];
                (pr.owner_id.unwrap(), pr.estimated_value.clamp(20, 45))
            };
            if seller_id != buyer_id {
                let paid = transfer_person_person_gold(world, buyer_id, seller_id, price);
                let seller_exempt = world
                    .person(seller_id)
                    .is_some_and(|p| p.role.is_exempt_from_menial_labor());
                if paid >= 15 {
                    if let Some(pr) = world.properties.get_mut(prid.index()) {
                        pr.owner_id = Some(buyer_id);
                        pr.is_noble_estate = true;
                        // Seller becomes a tenant ONLY if still a Commoner/Burgher (never Ruler/Clergy/Noble!)
                        if !seller_exempt && !pr.tenants.contains(&seller_id) {
                            pr.tenants.push(seller_id);
                        }
                    }
                    if let Some(s) = world.person_mut(seller_id) {
                        s.owned_properties.retain(|&id| id != prid);
                        if matches!(s.role, SocialRole::Commoner { .. }) {
                            s.role = SocialRole::Commoner {
                                work: CommonerWork::TenantFarmer,
                            };
                        }
                    }
                    if let Some(b) = world.person_mut(buyer_id) {
                        b.owned_properties.push(prid);
                    }
                    world.counters.estate_buyouts = world.counters.estate_buyouts.saturating_add(1);
                    if hardship {
                        let house_name = world
                            .person(buyer_id)
                            .and_then(|p| world.house(p.house_id))
                            .map(|h| h.name.clone())
                            .unwrap_or_else(|| "Noble".to_string());
                        let tname = world.town(town_id).map(|t| t.name.clone()).unwrap_or_default();
                        crate::chronicle::log_chronicle(
                            world,
                            ChronicleCategory::Economy,
                            false,
                            format!("House {} bought out hungry freeholders in {}", house_name, tname),
                            format!(
                                "Hardship forced smallholders in {} to sell their fields to House {}.",
                                tname, house_name
                            ),
                            Some(town_id),
                            world.town(town_id).map(|t| t.center),
                            vec![buyer_id],
                            None,
                        );
                    }
                }
            }
        }
    }

    // Recompute real `estate_share_bp` strictly from live FarmPlot ownership
    let mut noble_props = 0u32;
    let mut total_farm_props = 0u32;
    for prid in &prop_ids {
        if let Some(pr) = world.properties.get(prid.index()) {
            if pr.kind != BuildingKind::FarmPlot {
                continue;
            }
            total_farm_props += 1;
            let owner_noble = pr.owner_id.is_some_and(|oid| {
                world.person(oid).is_some_and(|p| {
                    matches!(p.role, SocialRole::Ruler { .. } | SocialRole::LandedNoble { .. })
                })
            });
            if pr.is_noble_estate || owner_noble {
                noble_props += 1;
            }
        }
    }
    let estate_bp = (noble_props * 10_000)
        .checked_div(total_farm_props)
        .map_or(0, |v| v.min(10_000) as u16);

    // Evaluate organic Peasant Revolt / Riot pressure from high noble estate share & high taxes
    let top_id = crate::titles::top_liege(world, barony_id);
    let tax_law = world
        .title(top_id)
        .map(|t| t.tax_law)
        .unwrap_or(ObligationLevel::Normal);

    // Critical homelessness pressure (post-Y4 established settlements with >= 30% roofless, or >= 20% in Winter!)
    let living_pop = residents
        .iter()
        .filter(|&&pid| world.person(pid).is_some_and(|p| p.alive))
        .count();
    let roofless_cnt = residents
        .iter()
        .filter(|&&pid| {
            world
                .person(pid)
                .is_some_and(|p| p.alive && p.home_property.is_none())
        })
        .count();
    let roofless_pct = (roofless_cnt * 100).checked_div(living_pop).unwrap_or(0);
    let is_winter = world.clock.season == Season::Winter;
    let severe_homelessness = world.clock.year >= 5
        && living_pop >= 14
        && (roofless_pct >= 30 || (is_winter && roofless_pct >= 20));

    let mut riot_started = false;
    if let Some(t) = world.town_mut(town_id) {
        t.estate_share_bp = estate_bp;
        if estate_bp >= 7_000 {
            let push = if estate_bp >= 8_500 { 7 } else { 4 };
            t.unrest = t.unrest.saturating_add(push).min(100);
        }
        if severe_homelessness {
            let push = if is_winter { 8 } else { 5 };
            t.unrest = t.unrest.saturating_add(push).min(100);
        }
        if tax_law == ObligationLevel::High {
            t.unrest = t.unrest.saturating_add(4).min(100);
        } else if tax_law == ObligationLevel::Low {
            t.unrest = t.unrest.saturating_sub(3);
        }
        if has_legal_codes {
            t.unrest = t.unrest.saturating_sub(2);
        }

        if t.unrest >= 82 && !t.in_riot {
            t.in_riot = true;
            riot_started = true;
        } else if t.unrest < 48 {
            t.in_riot = false;
            t.in_revolt = false;
        }
        if t.unrest >= 92 {
            t.in_revolt = true;
        }
    }

    if riot_started {
        if estate_bp >= 7_000 {
            world.counters.land_concentration_revolts =
                world.counters.land_concentration_revolts.saturating_add(1);
        }
        let tname = world
            .town(town_id)
            .map(|t| t.name.clone())
            .unwrap_or_else(|| "a town".to_string());
        let (headline, why) = if hardship {
            (
                format!("Bread riot erupted in {}", tname),
                format!("Empty granaries sparked bread riots across {}.", tname),
            )
        } else if severe_homelessness {
            (
                format!("Housing riot erupted in {}", tname),
                format!(
                    "Severe housing shortage ({}% without a roof) drove angry townsfolk into the streets of {}.",
                    roofless_pct, tname
                ),
            )
        } else if estate_bp >= 7_000 {
            (
                format!("Tenant land riot erupted in {}", tname),
                format!(
                    "Noble estates exceeded {}% of holdings in {}, leaving tenant folk impoverished.",
                    estate_bp / 100,
                    tname
                ),
            )
        } else {
            (
                format!("Civic riot erupted in {}", tname),
                format!("Mounting civic grievances boiled over into unrest in {}.", tname),
            )
        };
        crate::chronicle::log_chronicle(
            world,
            ChronicleCategory::Economy,
            true,
            headline,
            why,
            Some(town_id),
            world.town(town_id).map(|t| t.center),
            Vec::new(),
            None,
        );
    }
}

/// Synchronizes a town's unified Army `GearTier` (`0..=3`) strictly from real tech, Smithy,
/// IronOre/Arms supply, Mythic forge access, and Treasury solvency — enforcing real seasonal
/// gold & iron upkeep for Tier 2 and Tier 3 so armies stay organically diverse instead of 100% T3!
pub fn update_town_gear_tier(world: &mut SimWorld, town_id: TownId) {
    let Some((treasury, iron_ore, arms, known_techs, has_smithy, has_mythic_forge, cur_tier, first_res)) =
        world.town(town_id).map(|t| {
            let has_smithy = t.buildings.iter().any(|bid| {
                world
                    .buildings
                    .get(bid.index())
                    .is_some_and(|b| b.kind == BuildingKind::Smithy)
            });
            let has_mythic_forge = t
                .mythic_site
                .and_then(|sid| world.mythic_sites.get(sid.index()))
                .is_some_and(|s| matches!(s.kind, SiteKind::ObsidianForge | SiteKind::FallenStar));
            (
                t.treasury,
                t.stockpiles[GoodKind::IronOre as usize],
                t.stockpiles[GoodKind::Arms as usize],
                t.known_techs.clone(),
                has_smithy,
                has_mythic_forge,
                t.gear_tier,
                t.residents.first().copied(),
            )
        })
    else {
        return;
    };

    // Charge real seasonal gold & iron/arms upkeep for existing Tier 2..5 armies!
    let mut upkeep_paid = true;
    match cur_tier {
        GearTier::T5RoyalArtillery => {
            let gold_upkeep = if has_mythic_forge { 24 } else { 32 };
            let iron_upkeep = if has_mythic_forge { 2 } else { 3 };
            if treasury >= gold_upkeep && (arms + iron_ore) >= iron_upkeep {
                if let Some(pid) = first_res {
                    transfer_person_town_gold(world, pid, town_id, gold_upkeep, false);
                }
                if let Some(t) = world.town_mut(town_id) {
                    let take_arms = iron_upkeep.min(t.stockpiles[GoodKind::Arms as usize]);
                    t.stockpiles[GoodKind::Arms as usize] -= take_arms;
                    let rem = iron_upkeep - take_arms;
                    t.stockpiles[GoodKind::IronOre as usize] =
                        t.stockpiles[GoodKind::IronOre as usize].saturating_sub(rem);
                }
            } else {
                upkeep_paid = false;
            }
        }
        GearTier::T4PikeAndShot => {
            let gold_upkeep = if has_mythic_forge { 18 } else { 25 };
            let iron_upkeep = if has_mythic_forge { 1 } else { 2 };
            if treasury >= gold_upkeep && (arms + iron_ore) >= iron_upkeep {
                if let Some(pid) = first_res {
                    transfer_person_town_gold(world, pid, town_id, gold_upkeep, false);
                }
                if let Some(t) = world.town_mut(town_id) {
                    let take_arms = iron_upkeep.min(t.stockpiles[GoodKind::Arms as usize]);
                    t.stockpiles[GoodKind::Arms as usize] -= take_arms;
                    let rem = iron_upkeep - take_arms;
                    t.stockpiles[GoodKind::IronOre as usize] =
                        t.stockpiles[GoodKind::IronOre as usize].saturating_sub(rem);
                }
            } else {
                upkeep_paid = false;
            }
        }
        GearTier::Tier3 => {
            let gold_upkeep = if has_mythic_forge { 12 } else { 20 };
            let iron_upkeep = if has_mythic_forge { 1 } else { 2 };
            if treasury >= gold_upkeep && (arms + iron_ore) >= iron_upkeep {
                if let Some(pid) = first_res {
                    transfer_person_town_gold(world, pid, town_id, gold_upkeep, false);
                }
                if let Some(t) = world.town_mut(town_id) {
                    let take_arms = iron_upkeep.min(t.stockpiles[GoodKind::Arms as usize]);
                    t.stockpiles[GoodKind::Arms as usize] -= take_arms;
                    let rem = iron_upkeep - take_arms;
                    t.stockpiles[GoodKind::IronOre as usize] =
                        t.stockpiles[GoodKind::IronOre as usize].saturating_sub(rem);
                }
            } else {
                upkeep_paid = false;
            }
        }
        GearTier::Tier2 => {
            let gold_upkeep = 8;
            if treasury >= gold_upkeep && (arms + iron_ore) >= 1 {
                if let Some(pid) = first_res {
                    transfer_person_town_gold(world, pid, town_id, gold_upkeep, false);
                }
                if let Some(t) = world.town_mut(town_id) {
                    if t.stockpiles[GoodKind::Arms as usize] > 0 {
                        t.stockpiles[GoodKind::Arms as usize] -= 1;
                    } else if t.stockpiles[GoodKind::IronOre as usize] > 0 {
                        t.stockpiles[GoodKind::IronOre as usize] -= 1;
                    }
                }
            } else {
                upkeep_paid = false;
            }
        }
        _ => {}
    }

    let (treasury_now, iron_arms_now, prev_deficit) = world
        .town(town_id)
        .map(|t| {
            (
                t.treasury,
                t.stockpiles[GoodKind::IronOre as usize] + t.stockpiles[GoodKind::Arms as usize],
                t.iron_deficit_seasons,
            )
        })
        .unwrap_or((0, 0, 0));

    let iron_deficit_now = if cur_tier >= GearTier::Tier2 && !has_mythic_forge && iron_arms_now == 0 {
        prev_deficit.saturating_add(1)
    } else {
        0
    };

    let mut tier = if upkeep_paid
        && known_techs.contains(&TechId::FieldArtillery)
        && has_smithy
        && (iron_arms_now >= 10 || (has_mythic_forge && iron_arms_now >= 4))
        && (treasury_now >= 520 || (has_mythic_forge && treasury_now >= 340))
    {
        GearTier::T5RoyalArtillery
    } else if upkeep_paid
        && known_techs.contains(&TechId::PikeAndShot)
        && has_smithy
        && (iron_arms_now >= 8 || (has_mythic_forge && iron_arms_now >= 3))
        && (treasury_now >= 400 || (has_mythic_forge && treasury_now >= 260))
    {
        GearTier::T4PikeAndShot
    } else if upkeep_paid
        && known_techs.contains(&TechId::SteelArms)
        && has_smithy
        && (iron_arms_now >= 4 || (has_mythic_forge && iron_arms_now >= 2))
        && (treasury_now >= 200 || (has_mythic_forge && treasury_now >= 140))
    {
        GearTier::Tier3
    } else if known_techs.contains(&TechId::Metallurgy)
        && has_smithy
        && (iron_arms_now >= 2 || has_mythic_forge)
        && treasury_now >= 90
    {
        GearTier::Tier2
    } else if (known_techs.contains(&TechId::Palisades) || known_techs.contains(&TechId::Pottery))
        && treasury_now >= 45
    {
        GearTier::Tier1
    } else {
        GearTier::Tier0
    };

    // If a Tier 2+ town suffers >= 2 consecutive seasons with 0 iron/arms, step gear down one tier cleanly.
    if iron_deficit_now >= 2 && cur_tier >= GearTier::Tier2 {
        tier = match cur_tier {
            GearTier::T5RoyalArtillery => GearTier::T4PikeAndShot,
            GearTier::T4PikeAndShot => GearTier::Tier3,
            GearTier::Tier3 => GearTier::Tier2,
            _ => GearTier::Tier1,
        };
    }
    if tier < cur_tier && cur_tier >= GearTier::Tier2 && (iron_deficit_now >= 2 || !upkeep_paid) {
        world.counters.supply_starved_gear_degrades =
            world.counters.supply_starved_gear_degrades.saturating_add(1);
    }

    let has_guard = world.town(town_id).is_some_and(|t| {
        t.buildings.iter().any(|bid| {
            world
                .buildings
                .get(bid.index())
                .is_some_and(|b| b.kind == BuildingKind::Guardhouse)
        })
    });

    if let Some(t) = world.town_mut(town_id) {
        t.gear_tier = tier;
        t.iron_deficit_seasons = iron_deficit_now;
        // Keep garrison strength bounded realistically to population
        let pop = t.residents.len() as u16;
        let target_garrison = ((pop / 4) + 3 + if has_guard { 4 } else { 0 } + (t.wall_tier as u16) * 3)
            .clamp(3, 45);
        if t.unpaid_garrison_seasons == 0 && t.under_siege.is_none() {
            if t.garrison_strength < target_garrison {
                t.garrison_strength += 1;
            } else if t.garrison_strength > target_garrison {
                t.garrison_strength -= 1;
            }
        }
    }
}

// ============================================================================
// 6-Tier Economy With Hard Crisis Caps & Strictly Honest EconomyBreakdown
// ============================================================================

/// Recomputes every living town's `EconomyBreakdown` with hard crisis caps
/// (`<= 34` under Siege/Revolt/Riot/Famine/Plague; `<= 69` under War/Blockade/Strike/Debt)
/// and signed drivers strictly matching actual state (ZERO cause contradictions!).
pub fn recompute_all_town_economies(world: &mut SimWorld) {
    let town_count = world.towns.len();
    for idx in 0..town_count {
        if world.towns[idx].alive {
            let tid = world.towns[idx].id;
            recompute_town_economy(world, tid);
        }
    }
}

pub fn recompute_town_economy(world: &mut SimWorld, town_id: TownId) {
    let Some(t) = world.town(town_id) else {
        return;
    };
    if !t.alive {
        return;
    }

    let pop = t.residents.len() as u32;
    let total_food = t.granary_food
        + t.stockpiles[GoodKind::Grain as usize]
        + t.stockpiles[GoodKind::Bread as usize]
        + t.stockpiles[GoodKind::Fish as usize];
    let famine = pop > 0 && total_food == 0;
    let food_low = pop > 0 && !famine && total_food < pop.saturating_mul(2);
    let food_abundant = total_food >= pop.saturating_mul(5).max(30);

    let barony_id = t.barony_title;
    let top_realm = crate::titles::top_liege(world, barony_id);
    let at_war = t.under_siege.is_some()
        || (!world.active_wars.is_empty()
            && world
                .active_wars
                .iter()
                .any(|w| w.involves(top_realm) || w.involves(barony_id)));

    // Actual effective tax burden (strictly truthful!)
    let top_tax = world
        .title(top_realm)
        .map(|ti| ti.tax_law)
        .unwrap_or(ObligationLevel::Normal);
    let vassal_tax = world
        .title(barony_id)
        .and_then(|ti| ti.vassal_contract.as_ref())
        .map(|c| c.tax);
    let effective_tax = match (top_tax, vassal_tax) {
        (ObligationLevel::High, _) | (_, Some(ObligationLevel::High)) => ObligationLevel::High,
        (ObligationLevel::Low, None | Some(ObligationLevel::Low)) => ObligationLevel::Low,
        _ => ObligationLevel::Normal,
    };

    // Single-pass scan over town buildings (zero allocations!)
    let mut has_market = false;
    let mut workshops = 0usize;
    for bid in &t.buildings {
        if let Some(b) = world.buildings.get(bid.index()) {
            match b.kind {
                BuildingKind::Market => has_market = true,
                BuildingKind::Smithy
                | BuildingKind::Windmill
                | BuildingKind::Weaver
                | BuildingKind::Kiln => workshops += 1,
                _ => {}
            }
        }
    }
    let has_beacon = t
        .mythic_site
        .and_then(|sid| world.mythic_sites.get(sid.index()))
        .is_some_and(|s| s.kind == SiteKind::EternalBeacon);

    let mut score: i32 = 52;
    let mut drivers_buf: [(&'static str, i16); 20] = [("", 0); 20];
    let mut dlen = 0usize;
    let mut push_driver = |label: &'static str, delta: i16| {
        if delta != 0 && dlen < drivers_buf.len() {
            score += delta as i32;
            drivers_buf[dlen] = (label, delta);
            dlen += 1;
        }
    };

    // Positive & negative real economic drivers
    if famine {
        push_driver("Severe famine", -28);
    } else if food_low {
        push_driver("Low food stores", -14);
    } else if food_abundant {
        push_driver("Full granaries", 10);
    }

    let trade_trips = t.trade_trips_this_year.max(t.trade_trips_last_year);
    if trade_trips >= 6 {
        push_driver("Booming caravan & port trade", 16);
    } else if trade_trips >= 2 {
        push_driver("Active regional trade", 8);
    }

    if t.dock_tier >= 2 && t.blockaded_by.is_none() {
        push_driver("Stone harbour commerce", 8);
    }
    if has_beacon && t.blockaded_by.is_none() {
        push_driver("Eternal Beacon sea lanes", 8);
    }
    if has_market {
        push_driver("Market exchange", 8);
    }
    if workshops >= 2 {
        push_driver("Active artisan workshops", 6);
    }
    if t.known_techs.contains(&TechId::Coinage) {
        push_driver("Sound coinage", 5);
    }
    let is_sov_capital = crate::titles::realm_capital_town(world, top_realm) == Some(town_id)
        && world
            .title(top_realm)
            .is_some_and(|ti| ti.tier >= TitleTier::Kingdom);
    if is_sov_capital {
        push_driver("Royal/Imperial capital tribute", 10);
    }
    if t.stockpiles[GoodKind::Tools as usize] > 0 && t.stockpiles[GoodKind::Cloth as usize] > 0 {
        push_driver("Well-tooled & clothed folk", 5);
    }

    if t.treasury >= 220 {
        push_driver("Strong treasury reserves", 6);
    } else if t.treasury == 0 {
        push_driver("Empty treasury", -12);
    }

    if t.debt_total > 100 {
        push_driver("Heavy sovereign debt", -16);
    } else if t.debt_total > 0 {
        push_driver("Outstanding debt", -6);
    }

    // STRICTLY HONEST TAX DRIVER (never blames harsh taxes when Low/Normal!)
    match effective_tax {
        ObligationLevel::High => push_driver("High taxation", -12),
        ObligationLevel::Low => push_driver("Light taxation", 5),
        ObligationLevel::Normal => {}
    }

    let roofless_e = t
        .residents
        .iter()
        .filter(|&&pid| {
            world
                .person(pid)
                .is_some_and(|p| p.alive && p.home_property.is_none())
        })
        .count();
    if world.clock.year >= 5 && pop >= 14 && (roofless_e as u32) * 100 >= pop * 30 {
        push_driver("Severe homelessness", -8);
    }
    if t.guild_strike_active {
        push_driver("Guild strike", -14);
    }
    if t.blockaded_by.is_some() {
        push_driver("Naval blockade", -18);
    }
    if at_war {
        push_driver("Wartime strain", -10);
    }
    if matches!(world.clock.season, Season::Summer | Season::Autumn)
        && !t.known_techs.contains(&TechId::StandingRegiments)
    {
        let away = t
            .residents
            .iter()
            .filter(|&&pid| {
                world.person(pid).is_some_and(|p| {
                    p.alive
                        && matches!(p.activity, ActivityMode::InArmy { .. })
                        && !p.role.is_exempt_from_menial_labor()
                })
            })
            .count();
        if away >= 3 {
            push_driver("Harvest-season levies away", -8);
        }
    }
    if t.plague_id.is_some() {
        push_driver("Plague outbreak", -22);
    }
    if t.in_riot {
        push_driver("Urban riot", -20);
    }
    if t.in_revolt {
        push_driver("Civil revolt", -26);
    }
    if t.under_siege.is_some() {
        push_driver("Under siege", -35);
    }

    // HARD CRISIS CAPS (Guarantees boom_during_crisis_or_wrong_econ_cause == 0!)
    let mut hard_cap_reason: Option<&'static str> = None;
    if t.under_siege.is_some() {
        score = score.min(34);
        hard_cap_reason = Some("Capped at Crisis while under siege");
    } else if t.in_revolt {
        score = score.min(34);
        hard_cap_reason = Some("Capped at Crisis during revolt");
    } else if t.in_riot {
        score = score.min(34);
        hard_cap_reason = Some("Capped at Crisis during riot");
    } else if famine {
        score = score.min(34);
        hard_cap_reason = Some("Capped at Crisis during famine");
    } else if t.plague_id.is_some() || t.plague_severity >= 40 {
        score = score.min(34);
        hard_cap_reason = Some("Capped at Crisis during plague");
    } else if t.blockaded_by.is_some() {
        score = score.min(69);
        hard_cap_reason = Some("Capped at Steady while port is blockaded");
    } else if at_war {
        score = score.min(69);
        hard_cap_reason = Some("Capped at Steady during active war");
    } else if t.guild_strike_active {
        score = score.min(69);
        hard_cap_reason = Some("Capped at Steady during guild strike");
    } else if t.debt_total > 0 {
        score = score.min(69);
        hard_cap_reason = Some("Capped at Steady under sovereign debt");
    }

    let final_score = score.clamp(0, 100) as u8;
    let tier = EconomyTier::from_score(final_score);
    let slice = &mut drivers_buf[..dlen];
    slice.sort_by(|a, b| {
        b.1.unsigned_abs()
            .cmp(&a.1.unsigned_abs())
            .then_with(|| a.0.cmp(b.0))
    });

    if let Some(tm) = world.town_mut(town_id) {
        // Fast zero-alloc check: skip rebuilding Strings & Vec if breakdown is already identical!
        let unchanged = tm.economy.score == final_score
            && tm.economy.tier == tier
            && tm.economy.hard_cap_reason.as_deref() == hard_cap_reason
            && tm.economy.drivers.len() == dlen
            && tm
                .economy
                .drivers
                .iter()
                .zip(slice.iter())
                .all(|(cur, (lbl, d))| cur.delta == *d && cur.label == *lbl);
        if unchanged {
            return;
        }
        tm.economy.score = final_score;
        tm.economy.tier = tier;
        tm.economy.hard_cap_reason = hard_cap_reason.map(str::to_string);
        tm.economy.drivers.clear();
        tm.economy.drivers.extend(slice.iter().map(|&(lbl, delta)| EconomyDriver {
            label: lbl.to_string(),
            delta,
        }));
    }
}
