//! Pure local carrying-capacity demography (ZERO global magic birth faucet!),
//! aging, age-16 adulthood & immediate regency exit (`adult_under_child_regent == 0`),
//! winter firewood hearth needs, natural old-age mortality, marriages, and overcrowding
//! frontier colony dispatches.
//! Owned in Wave 2B by `sim-world`.

use crate::id::{BuildingId, CultureId, FaithId, HouseId, PersonId, PropertyId, TitleId, TownId};
use crate::types::*;
use crate::world::SimWorld;
use std::collections::{BTreeMap, BTreeSet};

/// Computes a town's real local carrying capacity from housing slots, farms, pastures,
/// fisheries, granary reserves, Windmill, and Crop Rotation (ZERO global magic caps!).
pub fn compute_carrying_capacity(world: &SimWorld, town_id: TownId) -> u16 {
    let Some(town) = world.town(town_id) else {
        return 12;
    };
    if !town.alive {
        return 0;
    }

    let mut dwellings: u32 = 0;
    let mut farms: u32 = 0;
    let mut housing_slots: u32 = 0;
    let mut food_slots: u32 = 0;

    for bid in &town.buildings {
        if let Some(b) = world.buildings.get(bid.index()) {
            match b.kind {
                BuildingKind::Dwelling => {
                    dwellings += 1;
                    housing_slots += match b.tier {
                        1 => 3,
                        2 => 4,
                        3 => 5,
                        _ => 6,
                    };
                }
                BuildingKind::FarmPlot => {
                    farms += 1;
                    food_slots += 3 * (b.tier as u32);
                }
                BuildingKind::Pasture => food_slots += 3 * (b.tier as u32),
                BuildingKind::Granary => food_slots += 4 * (b.tier as u32),
                BuildingKind::Windmill => food_slots += 5,
                BuildingKind::TownHall => housing_slots += 2 * (b.tier as u32),
                BuildingKind::Dock => food_slots += 3 * (b.tier as u32),
                _ => {}
            }
        }
    }
    if dwellings == 0 {
        housing_slots += 6;
    }
    food_slots += if farms == 0 { 10 } else { 4 };

    if town.has_fishing_water {
        food_slots += 3;
    }
    if town.known_techs.contains(&TechId::CropRotation) {
        food_slots += 6;
    }
    if town.known_techs.contains(&TechId::GrandCanals) {
        food_slots += 12;
    }
    food_slots += (town.canals_count as u32) * 4;
    if town.completed_great_works.contains(&GreatWorkKind::DeepCistern) {
        food_slots += 6;
    }
    if town.granary_food >= 120 {
        food_slots += 4;
    }

    // Tighter of housing and food capacity governs local carrying capacity smoothly
    let max_cap = match world.rules.map_size {
        WorldSize::Small | WorldSize::Standard | WorldSize::Grand => 128,
        WorldSize::Vast => 185,
        WorldSize::Colossal => 225,
        WorldSize::Titanic => 260,
    };
    let cap = housing_slots.min(food_slots + 6).clamp(8, max_cap);
    cap as u16
}

/// Daily health, starvation, winter firewood exposure, and crowding tick (zero heap allocations!).
pub fn step_day_demography(world: &mut SimWorld) {
    let season = world.clock.season;
    let day = world.clock.day_in_season;
    let town_count = world.towns.len();
    let mut deaths: Vec<(PersonId, DeathCause)> = Vec::new();

    for t_idx in 0..town_count {
        if !world.towns[t_idx].alive {
            continue;
        }
        let tid = world.towns[t_idx].id;
        let res_count = world.towns[t_idx].residents.len();
        if res_count == 0 {
            world.towns[t_idx].carrying_capacity = 14;
            continue;
        }

        // Single-pass scan over buildings for carrying capacity + Apothecary + Well!
        let mut dwellings: u32 = 0;
        let mut farms: u32 = 0;
        let mut housing_slots: u32 = 0;
        let mut food_slots: u32 = 0;
        let mut has_apothecary = false;
        let mut has_well = false;
        for bid in &world.towns[t_idx].buildings {
            if let Some(b) = world.buildings.get(bid.index()) {
                match b.kind {
                    BuildingKind::Dwelling => {
                        dwellings += 1;
                        housing_slots += match b.tier {
                            1 => 3,
                            2 => 4,
                            3 => 5,
                            _ => 6,
                        };
                    }
                    BuildingKind::FarmPlot => {
                        farms += 1;
                        food_slots += 3 * (b.tier as u32);
                    }
                    BuildingKind::Pasture => food_slots += 3 * (b.tier as u32),
                    BuildingKind::Granary => food_slots += 4 * (b.tier as u32),
                    BuildingKind::Windmill => food_slots += 5,
                    BuildingKind::TownHall => housing_slots += 2 * (b.tier as u32),
                    BuildingKind::Dock => food_slots += 3 * (b.tier as u32),
                    BuildingKind::Apothecary => has_apothecary = true,
                    BuildingKind::Well => has_well = true,
                    _ => {}
                }
            }
        }
        if dwellings == 0 {
            housing_slots += 6;
        }
        food_slots += if farms == 0 { 10 } else { 4 };
        {
            let t = &world.towns[t_idx];
            if t.has_fishing_water {
                food_slots += 3;
            }
            if t.known_techs.contains(&TechId::CropRotation) {
                food_slots += 6;
            }
            if t.known_techs.contains(&TechId::GrandCanals) {
                food_slots += 12;
            }
            food_slots += (t.canals_count as u32) * 4;
            if t.completed_great_works.contains(&GreatWorkKind::DeepCistern) {
                food_slots += 6;
            }
            if t.granary_food >= 120 {
                food_slots += 4;
            }
        }
        let max_cap = match world.rules.map_size {
        WorldSize::Small | WorldSize::Standard | WorldSize::Grand => 128,
        WorldSize::Vast => 185,
        WorldSize::Colossal => 225,
        WorldSize::Titanic => 260,
    };
    let cap = housing_slots.min(food_slots + 6).clamp(8, max_cap) as u16;
        world.towns[t_idx].carrying_capacity = cap;

        let hearth_shield = season == Season::Winter
            && world.towns[t_idx].stockpiles[GoodKind::Firewood as usize] == 0
            && crate::climate::town_holds_artifact(world, tid, ArtifactKind::HeartOfTheHearthStone);

        let pop = res_count as u32;
        let (
            total_food,
            starving,
            cold_no_wood,
            severe_cold,
            has_winter_clothes,
            water_scarce,
            in_drought,
            under_siege,
            crowded,
            has_hollow_oak,
            has_hospitals,
        ) = {
            let t = &world.towns[t_idx];
            let total_food = t.granary_food
                + t.stockpiles[GoodKind::Grain as usize]
                + t.stockpiles[GoodKind::Bread as usize]
                + t.stockpiles[GoodKind::Fish as usize];
            let has_oak = t
                .mythic_site
                .and_then(|sid| world.mythic_sites.get(sid.index()))
                .is_some_and(|s| s.kind == SiteKind::HollowOak);
            let drought = t.weather == crate::types::WeatherKind::DroughtHeat
                || world.climate.global_weather == crate::types::WeatherKind::DroughtHeat;
            let blizzard = t.weather == crate::types::WeatherKind::Blizzard
                || world.climate.global_weather == crate::types::WeatherKind::Blizzard;
            let clothes = t.stockpiles[GoodKind::Cloth as usize] > 0
                || t.stockpiles[GoodKind::Wool as usize] > 0;
            let siege = t.under_siege.is_some();
            (
                total_food,
                total_food == 0,
                season == Season::Winter
                    && t.stockpiles[GoodKind::Firewood as usize] == 0
                    && !hearth_shield,
                blizzard,
                clothes,
                (drought && !has_well) || (siege && !has_well),
                drought,
                siege,
                pop > ((cap as u32) * 115) / 100,
                has_oak,
                t.known_techs.contains(&TechId::PublicHospitals),
            )
        };

        // Run detailed health updates on a clean 1/4 daily slice with ZERO Vec clones!
        let mut town_deaths = 0usize;
        let day_mod = (day as usize) % 4;
        for r_idx in 0..res_count {
            if (r_idx % 4) != day_mod {
                continue;
            }
            let pid = world.towns[t_idx].residents[r_idx];
            let Some(p) = world.people.get_mut(pid.index()) else {
                continue;
            };
            if !p.alive {
                continue;
            }

            // Real dehydration path during severe drought / no-well / extreme thirst
            // Note: each resident is ticked once every 4 days (1/4 daily slice), so damage reflects 4 days of exposure!
            if water_scarce {
                let thirst_drop = if in_drought { 20 } else { 14 };
                p.thirst = p.thirst.saturating_sub(thirst_drop);
            } else if !starving {
                p.thirst = p.thirst.saturating_add(16).min(100);
            }
            if p.thirst <= 15 {
                let dehyd_dmg = if p.thirst == 0 { 16 } else { 10 };
                p.health = p.health.saturating_sub(dehyd_dmg);
                if p.health == 0 {
                    town_deaths += 1;
                    deaths.push((pid, DeathCause::Dehydration));
                    continue;
                }
            }

            let acute_starving = starving || (p.hunger <= 5 && total_food <= pop);
            if acute_starving {
                p.hunger = p.hunger.saturating_sub(14);
                // Sustained famine genuinely starves villagers (1/4 daily slice = 4 full days of famine per tick),
                // while keeping a 5-survivor wild-foraging floor on unbesieged camps unless already in acute hunger=0.
                let dmg = if under_siege {
                    12
                } else if p.hunger == 0 {
                    15
                } else if p.hunger <= 20 || p.age >= 55 {
                    10
                } else {
                    6
                };
                let floor = if !under_siege
                    && p.hunger > 0
                    && res_count.saturating_sub(town_deaths) <= 5
                {
                    18
                } else {
                    0
                };
                p.health = p.health.saturating_sub(dmg).max(floor);
                if p.health == 0 {
                    town_deaths += 1;
                    deaths.push((
                        pid,
                        if under_siege {
                            DeathCause::SiegeStarvation
                        } else {
                            DeathCause::Starvation
                        },
                    ));
                }
            } else {
                p.hunger = p.hunger.saturating_add(14).min(100);
                let unsheltered = p.home_property.is_none();
                let severe_blizzard_exposed = season == Season::Winter
                    && severe_cold
                    && !hearth_shield
                    && unsheltered
                    && !has_winter_clothes;
                if cold_no_wood || severe_blizzard_exposed {
                    // Healthy adults exposed to severe winter cold without shelter/fuel/winter clothing
                    // can genuinely die of WinterExposure (1/4 daily slice = 4 full days of exposure per tick!).
                    let unprotected = unsheltered || !has_winter_clothes;
                    let mut cold_dmg: u8 = if severe_cold {
                        if unsheltered && !has_winter_clothes {
                            20
                        } else if unprotected {
                            15
                        } else {
                            8
                        }
                    } else if unsheltered && !has_winter_clothes {
                        12
                    } else if unprotected {
                        8
                    } else {
                        4
                    };
                    if p.age >= 60 || p.age < 8 {
                        cold_dmg = cold_dmg.saturating_add(4);
                    }
                    p.health = p.health.saturating_sub(cold_dmg);
                    if p.health == 0 {
                        town_deaths += 1;
                        deaths.push((pid, DeathCause::WinterExposure));
                    }
                } else if crowded {
                    if p.health > 65 {
                        p.health = p.health.saturating_sub(1);
                    }
                } else if !water_scarce && p.thirst > 15 {
                    let heal = 3
                        + if has_apothecary { 2 } else { 0 }
                        + if has_well { 1 } else { 0 }
                        + if has_hollow_oak { 2 } else { 0 }
                        + if has_hospitals { 2 } else { 0 };
                    p.health = p.health.saturating_add(heal).min(100);
                }
            }
        }
    }

    for (pid, cause) in deaths {
        crate::people::on_person_died(world, pid, cause);
    }
}

/// Annual aging, age-16 coming-of-age & regency exit, natural old-age mortality,
/// local marriages, pure carrying-capacity births, and overcrowding frontier colonies.
pub fn step_year_demography(world: &mut SimWorld) {
    let year = world.clock.year;

    // 1. Age every living person, enforce age-16 adulthood, and roll natural old-age mortality
    let mut old_age_deaths: Vec<PersonId> = Vec::new();
    let mut came_of_age: Vec<PersonId> = Vec::new();
    let people_len = world.people.len();
    let start_i = world.first_alive_person.min(people_len);

    for i in start_i..people_len {
        let (pid, alive, age, health, home_town, role) = {
            let p = &world.people[i];
            (p.id, p.alive, p.age, p.health, p.home_town, p.role)
        };
        if !alive {
            continue;
        }

        let new_age = age.saturating_add(1);
        world.people[i].age = new_age;

        // Coming of age at 16!
        if new_age >= 16 && matches!(role, SocialRole::Child) {
            came_of_age.push(pid);
        }

        // Natural old-age mortality curve starting gently after 58 (NEVER artificial culling!)
        if new_age >= 58 {
            let has_oak = world
                .town(home_town)
                .and_then(|t| t.mythic_site)
                .and_then(|sid| world.mythic_sites.get(sid.index()))
                .is_some_and(|s| s.kind == SiteKind::HollowOak);
            let mut death_bp: u32 = match new_age {
                58..=64 => 450,  // 4.5%/yr
                65..=71 => 1100, // 11%/yr
                72..=79 => 2400, // 24%/yr
                80..=87 => 4500, // 45%/yr
                _ => 7200,       // 72%/yr
            };
            if has_oak {
                death_bp = (death_bp * 75) / 100;
            }
            if health < 45 {
                death_bp = (death_bp * 135) / 100;
            }
            if world.rng.chance_bp(death_bp) {
                old_age_deaths.push(pid);
            }
        }
    }

    // Transition age-16 youth into adult vocations & clear guardian/ward links cleanly
    for pid in came_of_age {
        transition_youth_to_adult(world, pid);
    }

    // CRITICAL INVARIANT (`adult_under_child_regent == 0`):
    // Immediately exit any regency where the title holder is now age >= 16 (and not imprisoned),
    // or where the regent is dead or underage!
    reconcile_adult_regencies(world);

    for pid in old_age_deaths {
        crate::people::on_person_died(world, pid, DeathCause::OldAge);
    }

    // 2. Per-town local marriages, pure carrying-capacity births, and overcrowding colonies
    let town_ids: Vec<TownId> = world
        .towns
        .iter()
        .filter(|t| t.alive)
        .map(|t| t.id)
        .collect();

    for tid in town_ids {
        let cap = compute_carrying_capacity(world, tid);
        if let Some(t) = world.town_mut(tid) {
            t.carrying_capacity = cap;
        }
        arrange_local_marriages(world, tid);
        process_local_births(world, tid, year);
        try_dispatch_overcrowded_colony(world, tid);
    }
}

fn transition_youth_to_adult(world: &mut SimWorld, pid: PersonId) {
    let Some((
        home_town,
        house_id,
        father,
        mother,
        guardian_opt,
        occupied_locked,
        is_hostage,
        person_faith,
        zeal_axis,
        is_zealous,
        is_cynical,
        scholarship,
    )) = world.person(pid).map(|p| {
        (
            p.home_town,
            p.house_id,
            p.father,
            p.mother,
            p.guardian,
            p.occupation_locked,
            p.is_diplomatic_hostage_of.is_some(),
            p.faith_id,
            p.mind.zealous_vs_cynical,
            p.traits.contains(&crate::types::Trait::Zealous),
            p.traits.contains(&crate::types::Trait::Cynical),
            p.skills.scholarship,
        )
    }) else {
        return;
    };

    // Release diplomatic hostage (returning them cleanly to their home realm!) or normal guardian/ward link
    if is_hostage {
        crate::people::release_diplomatic_hostage(world, pid);
    } else if let Some(g) = guardian_opt {
        if let Some(gp) = world.person_mut(g) {
            gp.wards.retain(|&w| w != pid);
        }
        if let Some(p) = world.person_mut(pid) {
            p.guardian = None;
        }
    }
    // Refresh home_town in case a released diplomatic hostage returned home!
    let home_town = world.person(pid).map(|p| p.home_town).unwrap_or(home_town);

    // If this youth already holds an active title, ensure Ruler role; otherwise inherit social stratum
    let new_role = if let Some(primary) = crate::titles::primary_title(world, pid) {
        SocialRole::Ruler {
            primary_title: primary,
        }
    } else {
        let ruler_parent = father
            .and_then(|f| world.person(f))
            .is_some_and(|p| matches!(p.role, SocialRole::Ruler { .. }))
            || mother
                .and_then(|m| world.person(m))
                .is_some_and(|p| matches!(p.role, SocialRole::Ruler { .. }));
        let town_stats = world.town(home_town).map(|t| {
            let mut adults = 0usize;
            let mut nobles = 0usize;
            let mut clergy = 0usize;
            for &rid in &t.residents {
                if let Some(rp) = world.person(rid) {
                    if rp.alive && rp.age >= 16 {
                        adults += 1;
                        if matches!(rp.role, SocialRole::Ruler { .. } | SocialRole::LandedNoble { .. }) {
                            nobles += 1;
                        } else if matches!(rp.role, SocialRole::Clergy { .. }) {
                            clergy += 1;
                        }
                    }
                }
            }
            let temple_tiers: u32 = t
                .buildings
                .iter()
                .filter_map(|bid| world.buildings.get(bid.index()))
                .filter(|b| b.kind == BuildingKind::Temple && b.condition > 0)
                .map(|b| b.tier.max(1) as u32)
                .sum();
            (
                adults,
                nobles,
                clergy,
                t.faith_id,
                temple_tiers,
                t.founding_origin == FoundingOrigin::MonasticShrine,
                t.power_blocs.clergy,
            )
        });
        let can_be_landed_noble = ruler_parent
            && town_stats.is_none_or(|(adults, nobles, _, _, _, _, _)| {
                nobles < 5 && nobles * 5 <= adults.max(5)
            });

        // Organic Clergy recruitment weighted by town faith, shrines/temples/monasteries, MonasticShrine origin & piety
        let recruit_clergy_faith = if !can_be_landed_noble {
            town_stats.and_then(
                |(adults, _, clergy, t_faith, temple_tiers, is_monastic, clergy_bloc)| {
                    let faith = t_faith.or(person_faith)?;
                    let max_clergy = if is_monastic {
                        ((adults * 45) / 100).max(4)
                    } else {
                        ((adults * 18) / 100).max(2 + (temple_tiers as usize) * 2)
                    };
                    if clergy >= max_clergy {
                        return None;
                    }
                    let mut pct: i32 = if is_monastic {
                        32
                    } else if temple_tiers > 0 {
                        10 + (temple_tiers.min(4) as i32) * 4
                    } else if clergy < 2 {
                        5
                    } else {
                        2
                    };
                    if clergy == 0 && (temple_tiers > 0 || is_monastic) {
                        pct += 22;
                    }
                    if clergy_bloc >= 50 {
                        pct += 12;
                    } else if clergy_bloc >= 35 {
                        pct += 6;
                    }
                    if is_zealous {
                        pct += 12;
                    }
                    if is_cynical {
                        pct -= 12;
                    }
                    if zeal_axis >= 25 {
                        pct += 8;
                    } else if zeal_axis <= -25 {
                        pct -= 6;
                    }
                    if scholarship >= 25 {
                        pct += 5;
                    }
                    let chance = pct.clamp(0, 65) as u32;
                    if chance > 0 && world.rng.gen_range_u32(0, 100) < chance {
                        Some(faith)
                    } else {
                        None
                    }
                },
            )
        } else {
            None
        };

        if can_be_landed_noble {
            SocialRole::LandedNoble { house: house_id }
        } else if let Some(faith) = recruit_clergy_faith {
            if let Some(p) = world.person_mut(pid) {
                if p.faith_id.is_none() {
                    p.faith_id = Some(faith);
                }
            }
            SocialRole::Clergy {
                faith,
                is_head: false,
            }
        } else {
            let has_fishing = world
                .town(home_town)
                .is_some_and(|t| t.has_fishing_water);
            let roll = world.rng.gen_range_u32(0, 100);
            if roll < 30 {
                let crafts = [
                    CraftKind::Blacksmith,
                    CraftKind::MasonBuilder,
                    CraftKind::Merchant,
                    CraftKind::Weaver,
                    CraftKind::Miller,
                    CraftKind::Scholar,
                ];
                let craft = crafts[world.rng.gen_range_usize(crafts.len())];
                SocialRole::Burgher {
                    craft,
                    rank: BurgherRank::Apprentice,
                }
            } else if roll < 42 && has_fishing {
                SocialRole::Commoner {
                    work: CommonerWork::Fisher,
                }
            } else if roll < 68 {
                SocialRole::Commoner {
                    work: CommonerWork::FreeholderFarmer,
                }
            } else if roll < 82 {
                SocialRole::Commoner {
                    work: CommonerWork::Woodcutter,
                }
            } else if roll < 92 {
                SocialRole::Commoner {
                    work: CommonerWork::Miner,
                }
            } else {
                SocialRole::Commoner {
                    work: CommonerWork::Watchman,
                }
            }
        }
    };

    if !occupied_locked {
        crate::people::promote_to_ruler_or_noble(world, pid, new_role);
        // Attach new Burgher Apprentices to an active local workshop so they can inherit Master rank (`E-3`)!
        if matches!(
            new_role,
            SocialRole::Burgher {
                rank: BurgherRank::Apprentice,
                ..
            }
        ) {
            let workshop_opt = world.town(home_town).and_then(|t| {
                t.properties.iter().copied().find_map(|prid| {
                    let pr = world.properties.get(prid.index())?;
                    if pr.apprentices.len() < 2
                        && pr.owner_id.is_some_and(|oid| {
                            oid != pid && world.person(oid).is_some_and(|op| op.alive)
                        })
                        && matches!(
                            pr.kind,
                            BuildingKind::Smithy
                                | BuildingKind::Weaver
                                | BuildingKind::Windmill
                                | BuildingKind::Kiln
                                | BuildingKind::Tavern
                                | BuildingKind::Market
                                | BuildingKind::Apothecary
                        )
                    {
                        Some((prid, pr.owner_id.unwrap()))
                    } else {
                        None
                    }
                })
            });
            if let Some((prid, master_id)) = workshop_opt {
                if let Some(pr) = world.properties.get_mut(prid.index()) {
                    if !pr.apprentices.contains(&pid) {
                        pr.apprentices.push(pid);
                    }
                }
                crate::people::set_relationship(
                    world,
                    pid,
                    master_id,
                    RelationshipKind::Apprentice,
                );
            }
        }
    }
    if let Some(p) = world.person_mut(pid) {
        p.guardian = None;
        p.is_diplomatic_hostage_of = None;
    }
}

/// Ensures zero adult non-imprisoned rulers remain under a regent, and zero invalid/child regents persist.
pub fn reconcile_adult_regencies(world: &mut SimWorld) {
    let title_count = world.titles.len();
    for i in 0..title_count {
        if world.titles[i].dissolved_year.is_some() {
            world.titles[i].regent = None;
            continue;
        }
        let Some(reg) = world.titles[i].regent.clone() else {
            continue;
        };
        let regent_valid = world
            .person(reg.regent_id)
            .is_some_and(|rp| rp.alive && rp.age >= 16);
        let holder_is_free_adult = world.titles[i].holder.is_some_and(|hid| {
            world.person(hid).is_some_and(|h| {
                h.alive
                    && h.age >= 16
                    && !matches!(h.activity, ActivityMode::Imprisoned { .. })
            })
        });
        if !regent_valid || holder_is_free_adult {
            world.titles[i].regent = None;
        }
    }
}

fn arrange_local_marriages(world: &mut SimWorld, town_id: TownId) {
    let Some(residents) = world.town(town_id).map(|t| t.residents.clone()) else {
        return;
    };
    let mut males: Vec<PersonId> = Vec::new();
    let mut females: Vec<PersonId> = Vec::new();

    for &pid in &residents {
        // Clear stale dead spouse references so widows & widowers can remarry!
        let dead_spouse = world
            .person(pid)
            .and_then(|p| p.spouse)
            .is_some_and(|sp| !world.person(sp).is_some_and(|s| s.alive));
        if dead_spouse {
            if let Some(p) = world.person_mut(pid) {
                p.spouse = None;
            }
        }

        let Some(p) = world.person(pid) else {
            continue;
        };
        if !p.alive
            || p.age < 17
            || p.age > 48
            || p.spouse.is_some()
            || matches!(p.role, SocialRole::Clergy { .. } | SocialRole::Child)
            || matches!(p.activity, ActivityMode::Imprisoned { .. })
        {
            continue;
        }
        match p.gender {
            Gender::Male => males.push(pid),
            Gender::Female => females.push(pid),
        }
    }

    // Noble Marriage Bias: sort by social estate so rulers & nobles strongly pair with nobility/gentry!
    let stratum = |pid: PersonId| -> u8 {
        match world.person(pid).map(|p| p.role) {
            Some(SocialRole::Ruler { .. } | SocialRole::LandedNoble { .. }) => 0,
            Some(SocialRole::ImpoverishedGentry { .. }) => 1,
            Some(SocialRole::Burgher { .. }) => 2,
            _ => 3,
        }
    };
    males.sort_by_key(|&pid| (stratum(pid), pid.0));
    females.sort_by_key(|&pid| (stratum(pid), pid.0));

    let small_town = residents.len() < 26;
    let pairs = males.len().min(females.len()).min(6);
    for idx in 0..pairs {
        let m = males[idx];
        let f = females[idx];
        let close_kin = {
            let pm = &world.people[m.index()];
            let pf = &world.people[f.index()];
            (pm.father.is_some() && pm.father == pf.father)
                || (pm.mother.is_some() && pm.mother == pf.mother)
                || pm.father == Some(f)
                || pm.mother == Some(f)
                || pf.father == Some(m)
                || pf.mother == Some(m)
                || (!small_town && pm.house_id == pf.house_id && pm.age.abs_diff(pf.age) < 8)
        };
        if close_kin {
            continue;
        }
        if world.rng.chance_pct(76) {
            let m_home = world.people[m.index()].home_property;
            let f_home = world.people[f.index()].home_property;
            let shared_home = m_home.or(f_home);
            world.people[m.index()].spouse = Some(f);
            world.people[f.index()].spouse = Some(m);
            if shared_home.is_some() {
                world.people[m.index()].home_property = shared_home;
                world.people[f.index()].home_property = shared_home;
            }
        }
    }
}

fn process_local_births(world: &mut SimWorld, town_id: TownId, year: u32) {
    let Some((pop, cap, under_siege, granary, total_food, residents, culture_id, faith_id)) =
        world.town(town_id).map(|t| {
            let food = t.granary_food
                + t.stockpiles[GoodKind::Grain as usize]
                + t.stockpiles[GoodKind::Bread as usize]
                + t.stockpiles[GoodKind::Fish as usize];
            (
                t.residents.len() as u32,
                t.carrying_capacity.max(16) as u32,
                t.under_siege.is_some(),
                t.granary_food,
                food,
                t.residents.clone(),
                t.culture_id,
                t.faith_id,
            )
        })
    else {
        return;
    };

    if under_siege || total_food < pop / 2 {
        return;
    }

    let fill_pct = (pop * 100) / cap.max(1);
    if fill_pct >= 108 {
        return;
    }

    // Pure local carrying-capacity birth probability (NO global magic population cutoff!)
    // Gently tapers as towns mature so Standard worlds settle around 450-900 pop & Grand around 900-1600!
    let base_bp: u32 = if fill_pct < 50 {
        3_600
    } else if fill_pct < 75 {
        2_100
    } else if fill_pct < 92 {
        1_050
    } else {
        350
    };
    let size_dampen = if pop >= 95 {
        50
    } else if pop >= 65 {
        70
    } else {
        100
    };
    let food_bonus = if granary >= pop * 2 { 350 } else { 0 };
    let birth_bp = (((base_bp + food_bonus) * size_dampen) / 100).min(4_200);

    let mut births_this_year = 0u32;
    let max_births_per_town = ((cap / 14) + 2).min(6);

    for &pid in &residents {
        if births_this_year >= max_births_per_town {
            break;
        }
        let Some((spouse_opt, living_kids, house_id, p_culture, p_faith, bloodline, home_prop)) =
            world.person(pid).and_then(|p| {
                if !p.alive || p.gender != Gender::Female || p.age < 17 || p.age > 43 {
                    return None;
                }
                let sp = p.spouse?;
                if !world.person(sp).is_some_and(|s| s.alive) {
                    return None;
                }
                let kids = p
                    .children
                    .iter()
                    .filter(|&&c| world.person(c).is_some_and(|cp| cp.alive))
                    .count();
                Some((
                    Some(sp),
                    kids,
                    world.person(sp).map(|s| s.house_id).unwrap_or(p.house_id),
                    p.culture_id,
                    p.faith_id,
                    p.bloodline.or_else(|| world.person(sp).and_then(|s| s.bloodline)),
                    p.home_property,
                ))
            })
        else {
            continue;
        };
        if living_kids >= 6 {
            continue;
        }
        if world.rng.chance_bp(birth_bp) {
            let father_id = spouse_opt.unwrap();
            let child_gender = if world.rng.chance_pct(50) {
                Gender::Male
            } else {
                Gender::Female
            };
            let child_id = spawn_new_person(
                world,
                town_id,
                house_id,
                p_culture,
                p_faith,
                child_gender,
                0,
                SocialRole::Child,
                Some(father_id),
                Some(pid),
                bloodline,
                home_prop,
                year,
            );
            if let Some(f) = world.person_mut(father_id) {
                f.children.push(child_id);
            }
            if let Some(m) = world.person_mut(pid) {
                m.children.push(child_id);
            }
            births_this_year += 1;
        }
    }

    // Organic rural countryside recovery: if a living unbesieged town with food dipped below 12 pop
    // after war/plague (few remaining fertile couples), 1-2 homesteading families move in from nearby farms!
    if pop > 0 && pop < 12 && births_this_year == 0 && total_food >= pop * 2 && world.rng.chance_pct(45) {
        let house_id = HouseId(world.houses.len() as u32);
        let hname = crate::worldgen::pick_house_name(&mut world.rng);
        let m_id = PersonId(world.people.len() as u32);
        world.houses.push(House {
            id: house_id,
            name: hname,
            color_idx: (world.houses.len() % 24) as u8,
            founder_id: m_id,
            head_id: Some(m_id),
            parent_house: None,
            founded_year: year,
            prestige: 5,
            bloodline: None,
            legacy_renown: BTreeMap::new(),
            unlocked_legacies: BTreeSet::new(),
            house_memories: Vec::new(),
            blood_feuds: BTreeSet::new(),
        });
        let husband = spawn_new_person(
            world,
            town_id,
            house_id,
            culture_id,
            faith_id,
            Gender::Male,
            22,
            SocialRole::Commoner {
                work: CommonerWork::FreeholderFarmer,
            },
            None,
            None,
            None,
            None,
            year.saturating_sub(22),
        );
        let wife = spawn_new_person(
            world,
            town_id,
            house_id,
            culture_id,
            faith_id,
            Gender::Female,
            20,
            SocialRole::Commoner {
                work: CommonerWork::FreeholderFarmer,
            },
            None,
            None,
            None,
            None,
            year.saturating_sub(20),
        );
        if let Some(h) = world.person_mut(husband) {
            h.spouse = Some(wife);
        }
        if let Some(w) = world.person_mut(wife) {
            w.spouse = Some(husband);
        }
    }
}

/// Spawns a fully initialized living `Person` in `town_id` (zero `"Nameless"` names!).
#[allow(clippy::too_many_arguments)]
pub fn spawn_new_person(
    world: &mut SimWorld,
    town_id: TownId,
    house_id: HouseId,
    culture_id: CultureId,
    faith_id: Option<FaithId>,
    gender: Gender,
    age: u16,
    role: SocialRole,
    father: Option<PersonId>,
    mother: Option<PersonId>,
    bloodline: Option<crate::id::BloodlineId>,
    home_property: Option<PropertyId>,
    birth_year: u32,
) -> PersonId {
    let pid = PersonId(world.people.len() as u32);
    let first_name = crate::worldgen::pick_person_name(gender, &mut world.rng);
    let (mind, traits) = crate::worldgen::generate_mind_and_traits(&mut world.rng);
    let appearance = crate::worldgen::random_appearance(&mut world.rng);
    let center = world.town(town_id).map(|t| t.center).unwrap_or((10, 10));

    let skills = Skills {
        combat: world.rng.gen_range_u32(10, 45) as u8,
        leadership: world.rng.gen_range_u32(10, 45) as u8,
        diplomacy: world.rng.gen_range_u32(10, 45) as u8,
        intrigue: world.rng.gen_range_u32(10, 45) as u8,
        scholarship: world.rng.gen_range_u32(10, 45) as u8,
        trading: world.rng.gen_range_u32(10, 45) as u8,
        farming: world.rng.gen_range_u32(15, 50) as u8,
        crafting: world.rng.gen_range_u32(12, 48) as u8,
        foraging: world.rng.gen_range_u32(15, 50) as u8,
        exploration: world.rng.gen_range_u32(12, 48) as u8,
    };

    let effective_role = if age < 16 { SocialRole::Child } else { role };
    let person = Person {
        id: pid,
        first_name,
        house_id,
        gender,
        birth_year,
        age,
        alive: true,
        appearance,
        home_town: town_id,
        tile: center,
        prev_tile: center,
        walk_target: None,
        walk_path: Vec::new(),
        carrying: CarryKind::None,
        vis: PersonVisState::default(),
        culture_id,
        faith_id,
        role: effective_role,
        occupation_locked: false,
        daily_order: DailyOrder::WorkFocus,
        activity: ActivityMode::InTown {
            task: TownTask::Idle,
        },
        health: world.rng.gen_range_u32(82, 100) as u8,
        hunger: 92,
        thirst: 95,
        energy: 92,
        company: 75,
        stress: 0,
        mind,
        traits,
        coping_traits: Vec::new(),
        skills,
        wealth: 0,
        prestige: 0,
        gold_debt: 0,
        father,
        mother,
        spouse: None,
        betrothal: None,
        children: Vec::new(),
        guardian: None,
        wards: Vec::new(),
        is_diplomatic_hostage_of: None,
        is_bastard: false,
        is_knight: false,
        traitor_revocation_cause: false,
        exiled_from: None,
        child_of_prophecy: false,
        blessed_until_year: None,
        plague_immune: BTreeSet::new(),
        bloodline,
        relations: BTreeMap::new(),
        opinion_modifiers: BTreeMap::new(),
        claims: Vec::new(),
        owned_properties: Vec::new(),
        home_property,
        artifacts: Vec::new(),
        life_path: None,
        ambition: None,
        ambition_progress: 0,
        memories: Vec::new(),
        epitaph: None,
        cooldowns: BTreeMap::new(),
        visited_towns: BTreeSet::from([town_id]),
    };
    world.people.push(person);
    if let Some(t) = world.town_mut(town_id) {
        t.residents.push(pid);
    }
    pid
}

/// Organically dispatches an overland Overcrowded Colony on the same landmass (`>= 23` tile
/// spacing) when a thriving town exceeds 82% local carrying capacity.
fn try_dispatch_overcrowded_colony(world: &mut SimWorld, parent_id: TownId) {
    let max_living_towns = match world.rules.map_size {
        WorldSize::Small => 16,
        WorldSize::Standard => 26,
        WorldSize::Grand => 42,
        WorldSize::Vast => 64,
        WorldSize::Colossal => 90,
        WorldSize::Titanic => 120,
    };
    if world.living_town_count() >= max_living_towns {
        return;
    }

    let Some((pop, cap, under_siege, total_food, treasury, land_id, center, culture_id, faith_id, barony_id, techs, charted_sites)) =
        world.town(parent_id).map(|t| {
            let edible = t.granary_food
                + t.stockpiles[GoodKind::Grain as usize]
                + t.stockpiles[GoodKind::Bread as usize]
                + t.stockpiles[GoodKind::Fish as usize];
            (
                t.residents.len(),
                t.carrying_capacity as usize,
                t.under_siege.is_some(),
                edible,
                t.treasury,
                t.landmass_id,
                t.center,
                t.culture_id,
                t.faith_id,
                t.barony_title,
                t.known_techs.clone(),
                t.charted_inland_sites.clone(),
            )
        })
    else {
        return;
    };

    let has_charted = !charted_sites.is_empty();
    let min_pop = if has_charted { 16 } else { 20 };
    let min_fill_pct = if has_charted { 50 } else { 62 };

    // Keep parent town viable (>= 11 remaining), but allow early/mid-game overland expansion!
    if under_siege
        || pop < min_pop
        || cap == 0
        || (pop * 100) / cap < min_fill_pct
        || total_food < (pop as u32) * 2
        || treasury < 35
    {
        return;
    }
    if !world.rng.chance_pct(if has_charted { 48 } else { 34 }) {
        return;
    }

    // Priority 0 (`P-3`): Prioritize resettling a fertile unclaimed HistoricalRuin on the same landmass!
    let spacing = world.rules.map_size.min_town_spacing() as u32;
    let min_sq = (spacing + 2).pow(2);
    let mut chosen_site: Option<((u16, u16), FoundingOrigin, bool)> = None;
    let mut resettling_ruin_idx: Option<usize> = None;
    if let Some((r_idx, r_tile)) = world.ruins.iter().enumerate().find_map(|(ri, r)| {
        if r.resettled
            || !world.in_bounds(r.tile.0 as i32, r.tile.1 as i32)
            || crate::topology::landmass_at(world, r.tile.0, r.tile.1) != land_id
        {
            return None;
        }
        let tile = world.tile(r.tile.0, r.tile.1);
        let live_building_blocking = tile.building.is_some_and(|bid| {
            world
                .buildings
                .get(bid.index())
                .is_some_and(|b| b.condition > 0 && world.town(b.town_id).is_some_and(|t| t.alive))
        });
        if !tile.terrain.is_habitable() || live_building_blocking {
            return None;
        }
        let far_enough = world.towns.iter().filter(|t| t.alive).all(|t| {
            let tdx = t.center.0.abs_diff(r.tile.0) as u32;
            let tdy = t.center.1.abs_diff(r.tile.1) as u32;
            tdx * tdx + tdy * tdy >= min_sq
        });
        if far_enough { Some((ri, r.tile)) } else { None }
    }) {
        chosen_site = Some((r_tile, FoundingOrigin::ResettledRuin, false));
        resettling_ruin_idx = Some(r_idx);
    }

    // Priority 1: Consume a scouted `charted_inland_sites` entry if still valid & spaced!
    let has_charted = has_charted && chosen_site.is_none();
    if has_charted {
        let mut valid_idx: Option<usize> = None;
        for (idx, &(sx, sy, origin_kind)) in charted_sites.iter().enumerate() {
            if !world.in_bounds(sx as i32, sy as i32) {
                continue;
            }
            if crate::topology::landmass_at(world, sx, sy) != land_id {
                continue;
            }
            let tile = world.tile(sx, sy);
            if !tile.terrain.is_habitable() || tile.building.is_some() || tile.site.is_some() {
                continue;
            }
            let far_enough = world.towns.iter().filter(|t| t.alive).all(|t| {
                let tdx = t.center.0.abs_diff(sx) as u32;
                let tdy = t.center.1.abs_diff(sy) as u32;
                tdx * tdx + tdy * tdy >= min_sq
            });
            if far_enough {
                chosen_site = Some(((sx, sy), origin_kind, true));
                valid_idx = Some(idx);
                break;
            }
        }
        // Prune consumed or stale entries from parent's `charted_inland_sites`
        if let Some(pt) = world.town_mut(parent_id) {
            if let Some(rm) = valid_idx {
                if rm < pt.charted_inland_sites.len() {
                    pt.charted_inland_sites.remove(rm);
                }
            } else {
                pt.charted_inland_sites.clear();
            }
        }
    }

    // Priority 2: Organic overland frontier site on the EXACT SAME landmass after Year 8
    if chosen_site.is_none() && world.clock.year >= 8 {
        if let Some((pos, origin_pick)) =
            find_overland_colony_site(world, parent_id, center, land_id, faith_id.is_some())
        {
            chosen_site = Some((pos, origin_pick, false));
        }
    }

    let Some((new_center, founding_origin, _used_charted_site)) = chosen_site else {
        return;
    };

    // Pick 6 volunteer non-ruler, non-inhabited adult commoners/burghers from parent town
    let volunteers: Vec<PersonId> = world
        .town(parent_id)
        .map(|t| {
            t.residents
                .iter()
                .copied()
                .filter(|&pid| {
                    Some(pid) != world.inhabited_person
                        && world.person(pid).is_some_and(|p| {
                            p.alive
                                && p.age >= 18
                                && p.age <= 42
                                && !p.role.is_exempt_from_menial_labor()
                                && matches!(p.activity, ActivityMode::InTown { .. })
                        })
                })
                .take(6)
                .collect()
        })
        .unwrap_or_default();
    if volunteers.len() < 5 {
        return;
    }

    let new_tid = TownId(world.towns.len() as u32);
    let old_ruin_name = resettling_ruin_idx
        .and_then(|ri| world.ruins.get(ri))
        .map(|r| r.old_town_name.clone());
    let new_name = if let Some(ref old_nm) = old_ruin_name {
        let base_old = old_nm.strip_prefix("New ").unwrap_or(old_nm);
        let cand = format!("New {}", base_old);
        if !world.towns.iter().any(|t| t.name == cand) {
            cand
        } else {
            crate::worldgen::pick_town_name(&world.towns, &mut world.rng)
        }
    } else {
        crate::worldgen::pick_town_name(&world.towns, &mut world.rng)
    };
    let new_barony_id = TitleId(world.titles.len() as u32);

    // Check real ocean & fishing access at new site
    let mut port_tile = None;
    let mut has_fishing = false;
    for dy in -5i32..=5 {
        for dx in -5i32..=5 {
            let nx = new_center.0 as i32 + dx;
            let ny = new_center.1 as i32 + dy;
            if !world.in_bounds(nx, ny) {
                continue;
            }
            let (ux, uy) = (nx as u16, ny as u16);
            if crate::topology::is_fishing_water_tile(world, ux, uy) {
                has_fishing = true;
            }
            if port_tile.is_none()
                && crate::topology::is_ocean_tile(world, ux, uy)
                && crate::topology::tile_touches_landmass(world, ux, uy, land_id)
            {
                port_tile = Some((ux, uy));
            }
        }
    }
    let has_ocean = port_tile.is_some();
    if has_ocean {
        has_fishing = true;
    }
    let camp_label = crate::worldgen::choose_camp_label(world, new_center, has_fishing);
    let regional_goods = crate::worldgen::compute_regional_goods(world, new_center, has_fishing);

    // Inherit Era I techs from mother town
    let inherited_techs: BTreeSet<TechId> = techs
        .into_iter()
        .filter(|t| t.era() == Era::Era1)
        .collect();

    let mut stockpiles = [0u32; GoodKind::COUNT];
    stockpiles[GoodKind::Grain as usize] = 55;
    stockpiles[GoodKind::Bread as usize] = 25;
    stockpiles[GoodKind::Timber as usize] = 45;
    stockpiles[GoodKind::Firewood as usize] = 40;
    stockpiles[GoodKind::Stone as usize] = 15;
    if regional_goods.contains(&GoodKind::IronOre) {
        stockpiles[GoodKind::IronOre as usize] = 8;
    }
    if regional_goods.contains(&GoodKind::Salt) {
        stockpiles[GoodKind::Salt as usize] = 8;
    }
    if regional_goods.contains(&GoodKind::Horses) {
        stockpiles[GoodKind::Horses as usize] = 5;
    }
    let mut market_prices = [0u32; GoodKind::COUNT];
    for g in GoodKind::ALL {
        market_prices[g as usize] = g.base_price();
    }

    let top_realm = crate::titles::top_liege(world, barony_id);
    let top_tier = world
        .title(top_realm)
        .map(|t| t.tier)
        .unwrap_or(TitleTier::Barony);
    let parent_gov = world
        .title(top_realm)
        .map(|t| t.government)
        .unwrap_or(GovernmentForm::TribalChiefdom);
    let parent_color = world.title(top_realm).map(|t| t.color_idx).unwrap_or(4);
    let leader_id = volunteers[0];
    let leader_name = world.full_name(leader_id);

    // Strict TitleGraph law: ONLY set `de_facto_liege = Some(top_realm)` if `top_realm.tier > Barony`!
    let (liege_opt, contract_opt) = if top_tier > TitleTier::Barony {
        (Some(top_realm), Some(FeudalContract::default()))
    } else {
        (None, None)
    };

    let year = world.clock.year;
    let town = Town {
        id: new_tid,
        name: new_name.clone(),
        alive: true,
        center: new_center,
        landmass_id: land_id,
        barony_title: new_barony_id,
        culture_id,
        faith_id,
        founded_year: year,
        founding_origin,
        founded_by_town: Some(parent_id),
        colony_stage: ColonyStage::Metropole,
        colonial_autonomy_desire: 0,
        stage: SettlementStage::Camp,
        camp_label,
        way_of_life: WayOfLife::FrontierFolk,
        way_of_life_adopted_year: None,
        power_blocs: if founding_origin == FoundingOrigin::MonasticShrine {
            PowerBlocs {
                nobility: 10,
                burghers: 12,
                clergy: 53,
                folk: 25,
            }
        } else {
            PowerBlocs {
                nobility: 15,
                burghers: 15,
                clergy: 10,
                folk: 60,
            }
        },
        bloc_dominance_years: 0,
        residents: Vec::new(),
        buildings: Vec::new(),
        properties: Vec::new(),
        scaffolds: Vec::new(),
        wall_tiles: Vec::new(),
        wall_tier: 0,
        wall_expanded_once: false,
        dock_tier: 0,
        port_tile,
        has_ocean_access: has_ocean,
        has_fishing_water: has_fishing,
        bridges: Vec::new(),
        canals_count: 0,
        levees_count: 0,
        paved_roads: false,
        is_border_fortress: founding_origin == FoundingOrigin::RoyalBorderFortress,
        treasury: 0,
        debt_total: 0,
        unpaid_garrison_seasons: 0,
        regional_goods,
        stockpiles,
        market_prices,
        granary_food: 80,
        carrying_capacity: 22,
        development: 10,
        unrest: 6,
        in_riot: false,
        in_revolt: false,
        guild_strike_active: false,
        estate_share_bp: 1500,
        trade_trips_this_year: 0,
        trade_trips_last_year: 0,
        last_season_revenue: 0,
        last_season_upkeep: 0,
        iron_deficit_seasons: 0,
        economy: EconomyBreakdown::default(),
        weather: world.climate.global_weather,
        plague_id: None,
        plague_severity: 0,
        gates_quarantined: false,
        livestock_head: 10,
        active_great_work: None,
        completed_great_works: Vec::new(),
        mythic_site: None,
        relics: Vec::new(),
        era: Era::Era1,
        known_techs: inherited_techs,
        tech_progress: BTreeMap::new(),
        active_research_focus: None,
        gear_tier: GearTier::Tier0,
        garrison_strength: 5,
        under_siege: None,
        siege_stores_days: 22,
        blockaded_by: None,
        last_battle: None,
        known_towns: BTreeSet::new(),
        intel: BTreeMap::new(),
        trade_partners: BTreeSet::new(),
        charted_colony_sites: Vec::new(),
        charted_inland_sites: Vec::new(),
        explored_sea_sectors: BTreeSet::new(),
        cultural_isolation_years: 0,
        foreign_rule_years: 0,
        first_field_sown: year > 5,
        first_hut_built: year > 10,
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
        colonial_charter_vassal: false,
        food_price_bp: 100,
        dynamic_wage_bp: 100,
        buildings_rev: 0,
        senate_last_vote: None,
    };
    world.towns.push(town);

    world.titles.push(Title {
        id: new_barony_id,
        tier: TitleTier::Barony,
        name: format!("Barony of {}", new_name),
        color_idx: parent_color,
        holder: Some(leader_id),
        de_facto_liege: liege_opt,
        de_jure_liege: None,
        town_id: Some(new_tid),
        capital_town: Some(new_tid),
        government: if founding_origin == FoundingOrigin::MonasticShrine && liege_opt.is_none() {
            GovernmentForm::Theocracy
        } else {
            parent_gov
        },
        succession_law: SuccessionLaw::Primogeniture,
        crown_authority: AuthorityLevel::Low,
        tax_law: ObligationLevel::Normal,
        levy_law: ObligationLevel::Normal,
        religious_policy_zealous: false,
        vassal_contract: contract_opt,
        de_jure_drift: None,
        tenure_years_under_liege: 0,
        crushed_rebellion_until_year: None,
        fealty_sworn_year: liege_opt.map(|_| year),
        golden_age_years: 0,
        de_jure_cemented: false,
        legitimacy: 70,
        administrative_decadence: 0,
        regent: None,
        council: CouncilSeats::default(),
        war_directive: WarDirective::Auto,
        created_year: year,
        dissolved_year: None,
        founder_name: leader_name,
        peak_towns: 1,
        peak_tier: TitleTier::Barony,
        fall_cause: None,
    });

    // Stamp 10-year fealty lock if settled as a vassal under top_realm!
    if let Some(liege_id) = liege_opt {
        world
            .town_locks
            .stamp_fealty_lock(new_tid, liege_id, year, TOWN_FEALTY_LOCK_YEARS);
    }

    // Conserved founding grant from parent town treasury -> new colony treasury
    crate::economy::transfer_town_gold(world, parent_id, new_tid, 45);

    // Move volunteers from parent town to the new colony cleanly
    for &pid in &volunteers {
        if let Some(pt) = world.town_mut(parent_id) {
            pt.residents.retain(|&id| id != pid);
        }
        for prop in &mut world.properties {
            prop.tenants.retain(|&id| id != pid);
            prop.apprentices.retain(|&id| id != pid);
        }
        if let Some(p) = world.person_mut(pid) {
            p.home_town = new_tid;
            p.tile = new_center;
            p.home_property = None;
            p.visited_towns.insert(new_tid);
            p.activity = ActivityMode::InTown {
                task: TownTask::Idle,
            };
        }
        if let Some(nt) = world.town_mut(new_tid) {
            nt.residents.push(pid);
        }
    }

    // Promote colony leader atomically (strips any menial/tenant links)
    crate::people::promote_to_ruler_or_noble(
        world,
        leader_id,
        SocialRole::Ruler {
            primary_title: new_barony_id,
        },
    );

    // Place Campfire + 2 Mud Huts so colony starts viable on Day 1
    let camp_bid = BuildingId(world.buildings.len() as u32);
    world.buildings.push(Building {
        id: camp_bid,
        town_id: new_tid,
        kind: BuildingKind::Campfire,
        tier: 1,
        tile: new_center,
        condition: 100,
        property_id: None,
        crop_kind: CropKind::Wheat,
        crop_growth: 0,
        soil_health: 100,
        abandoned_years: 0,
        great_work: None,
    });
    world.tile_mut(new_center.0, new_center.1).building = Some(camp_bid);
    if let Some(nt) = world.town_mut(new_tid) {
        nt.buildings.push(camp_bid);
        nt.buildings_rev = nt.buildings_rev.wrapping_add(1);
        nt.stage = SettlementStage::from_pop(nt.residents.len());
    }
    // Monastery settlements immediately erect a starter Wayside Shrine beside the hearth!
    if founding_origin == FoundingOrigin::MonasticShrine {
        let shrine_tile = [(1i32, 0), (-1, 0), (0, 1), (0, -1)]
            .into_iter()
            .find_map(|(dx, dy)| {
                let nx = new_center.0 as i32 + dx;
                let ny = new_center.1 as i32 + dy;
                if world.in_bounds(nx, ny) {
                    let p = (nx as u16, ny as u16);
                    if crate::topology::is_passable_on_foot(world, p.0, p.1)
                        && world.tile(p.0, p.1).building.is_none()
                    {
                        return Some(p);
                    }
                }
                None
            });
        if let Some(st) = shrine_tile {
            let s_bid = BuildingId(world.buildings.len() as u32);
            world.buildings.push(Building {
                id: s_bid,
                town_id: new_tid,
                kind: BuildingKind::Temple,
                tier: 1,
                tile: st,
                condition: 100,
                property_id: None,
                crop_kind: CropKind::Wheat,
                crop_growth: 0,
                soil_health: 100,
                abandoned_years: 0,
                great_work: None,
            });
            world.tile_mut(st.0, st.1).building = Some(s_bid);
            if let Some(nt) = world.town_mut(new_tid) {
                nt.buildings.push(s_bid);
                nt.buildings_rev = nt.buildings_rev.wrapping_add(1);
            }
        }
    }

    // Mutual knowledge between mother town and colony
    let parent_holder = world.title(barony_id).and_then(|t| t.holder);
    if let Some(pt) = world.town_mut(parent_id) {
        pt.known_towns.insert(new_tid);
        pt.intel.insert(
            new_tid,
            IntelRecord {
                target_town: new_tid,
                last_updated_year: year,
                last_known_ruler: Some(leader_id),
                last_known_realm: Some(liege_opt.unwrap_or(new_barony_id)),
                last_known_at_war: false,
                last_known_plague: false,
                is_rumor_only: false,
            },
        );
    }
    if let Some(nt) = world.town_mut(new_tid) {
        nt.known_towns.insert(parent_id);
        nt.intel.insert(
            parent_id,
            IntelRecord {
                target_town: parent_id,
                last_updated_year: year,
                last_known_ruler: parent_holder,
                last_known_realm: Some(top_realm),
                last_known_at_war: false,
                last_known_plague: false,
                is_rumor_only: false,
            },
        );
    }

    crate::worldgen::claim_town_territory(world, new_tid, 6);
    crate::topology::invalidate_and_rebuild_incremental(world);
    crate::titles::reconcile_all_titles(world);

    if !has_ocean {
        world.counters.inland_colonies_founded =
            world.counters.inland_colonies_founded.saturating_add(1);
    }

    // Unlock buried ruin salvage (`P-3`): gold, stone, lost techs & artifacts!
    let mut ruin_salvage_note: Option<(String, u32, u32, usize, usize)> = None;
    if let Some(ri) = resettling_ruin_idx {
        if let Some(r) = world.ruins.get_mut(ri) {
            r.resettled = true;
            let old_nm = r.old_town_name.clone();
            let bgold = r.buried_gold;
            let bstone = r.buried_stone as u32;
            let btechs: Vec<TechId> = r.lost_techs.to_vec();
            let barts: Vec<crate::id::ArtifactId> = std::mem::take(&mut r.buried_artifacts);
            r.buried_gold = 0;
            r.buried_stone = 0;
            r.lost_techs.clear();
            let rtile = r.tile;
            world.tile_mut(rtile.0, rtile.1).ruin = None;

            // Conserved gold transfer from ruin.buried_gold -> new town treasury (never double-mint!)
            if let Some(nt) = world.town_mut(new_tid) {
                if bgold > 0 {
                    nt.treasury = nt.treasury.saturating_add(bgold);
                }
                nt.stockpiles[GoodKind::Stone as usize] =
                    nt.stockpiles[GoodKind::Stone as usize].saturating_add(bstone);
                for &tech in &btechs {
                    nt.known_techs.insert(tech);
                    nt.tech_progress.insert(tech, tech.cost());
                }
            }
            let art_cnt = barts.len();
            for aid in barts {
                if let Some(art) = world.artifacts.get_mut(aid.index()) {
                    art.buried_in_ruin = None;
                    art.owner_id = Some(leader_id);
                    art.times_changed_hands = art.times_changed_hands.saturating_add(1);
                }
                if let Some(lp) = world.person_mut(leader_id) {
                    if !lp.artifacts.contains(&aid) {
                        lp.artifacts.push(aid);
                    }
                }
            }
            ruin_salvage_note = Some((old_nm, bgold, bstone, btechs.len(), art_cnt));
        }
    }

    let parent_name = world
        .town(parent_id)
        .map(|t| t.name.clone())
        .unwrap_or_else(|| "a crowded town".to_string());
    if let Some((old_nm, bgold, bstone, tcnt, acnt)) = ruin_salvage_note {
        crate::chronicle::log_chronicle(
            world,
            ChronicleCategory::Founding,
            true,
            format!("Settlers from {} founded {} atop the ruins of {}", parent_name, new_name, old_nm),
            format!(
                "Pioneers rebuilt atop ancient foundations, recovering {}g, {} stone, {} lost lore, and {} relic(s).",
                bgold, bstone, tcnt, acnt
            ),
            Some(new_tid),
            Some(new_center),
            vec![leader_id],
            None,
        );
    } else {
        crate::chronicle::log_chronicle(
            world,
            ChronicleCategory::Founding,
            true,
            format!("Settlers from {} founded {}", parent_name, new_name),
            format!(
                "Pioneers ({}) from {} established {} as {}.",
                volunteers.len(),
                parent_name,
                new_name,
                founding_origin.label()
            ),
            Some(new_tid),
            Some(new_center),
            vec![leader_id],
            None,
        );
    }
}

fn find_overland_colony_site(
    world: &mut SimWorld,
    parent_id: TownId,
    origin: (u16, u16),
    land_id: u16,
    has_faith: bool,
) -> Option<((u16, u16), FoundingOrigin)> {
    let (needs_iron, needs_salt, needs_horses) = world
        .town(parent_id)
        .map(|t| {
            (
                !t.regional_goods.contains(&GoodKind::IronOre),
                !t.regional_goods.contains(&GoodKind::Salt),
                !t.regional_goods.contains(&GoodKind::Horses),
            )
        })
        .unwrap_or((false, false, false));

    let spacing = world.rules.map_size.min_town_spacing() as i32;
    let min_sq = ((spacing + 2) as u32).pow(2);
    let max_reach = (spacing * 2 + 24).min(240);
    let mut best: Option<(i32, (u16, u16), FoundingOrigin)> = None;

    for _ in 0..220 {
        let dx = world.rng.gen_inclusive_i32(-max_reach, max_reach);
        let dy = world.rng.gen_inclusive_i32(-max_reach, max_reach);
        let nx = origin.0 as i32 + dx;
        let ny = origin.1 as i32 + dy;
        if nx < 6 || ny < 6 || nx >= world.width as i32 - 6 || ny >= world.height as i32 - 6 {
            continue;
        }
        let (ux, uy) = (nx as u16, ny as u16);
        if crate::topology::landmass_at(world, ux, uy) != land_id {
            continue;
        }
        let tile = world.tile(ux, uy);
        if !tile.terrain.is_habitable() || tile.building.is_some() || tile.site.is_some() {
            continue;
        }
        let far_enough = world.towns.iter().filter(|t| t.alive).all(|t| {
            let tdx = t.center.0.abs_diff(ux) as u32;
            let tdy = t.center.1.abs_diff(uy) as u32;
            tdx * tdx + tdy * tdy >= min_sq
        });
        if !far_enough {
            continue;
        }
        let near_ocean = (-5i32..=5).any(|ody| {
            (-5i32..=5).any(|odx| {
                world.in_bounds(nx + odx, ny + ody)
                    && crate::topology::is_ocean_tile(world, (nx + odx) as u16, (ny + ody) as u16)
            })
        });
        let near_river = (-3i32..=3).any(|rdy| {
            (-3i32..=3).any(|rdx| {
                world.in_bounds(nx + rdx, ny + rdy)
                    && world.tile((nx + rdx) as u16, (ny + rdy) as u16).terrain == TerrainKind::River
            })
        });
        let near_pass = (-3i32..=3).any(|pdy| {
            (-3i32..=3).any(|pdx| {
                world.in_bounds(nx + pdx, ny + pdy)
                    && world.tile((nx + pdx) as u16, (ny + pdy) as u16).terrain
                        == TerrainKind::MountainPass
            })
        });
        let supplies_missing = (needs_iron
            && (tile.ore_richness >= 40 || tile.terrain == TerrainKind::Hills))
            || (needs_salt && matches!(tile.terrain, TerrainKind::SaltFlat | TerrainKind::Marsh))
            || (needs_horses && matches!(tile.terrain, TerrainKind::Steppe | TerrainKind::Oasis));

        let mut score = tile.fertility as i32 + tile.ore_richness as i32 / 2;
        if supplies_missing {
            score += 45;
        }
        if !near_ocean {
            score += 12;
        }
        if near_river {
            score += 12;
        }

        let monastic_site = has_faith
            && matches!(
                tile.terrain,
                TerrainKind::Hills | TerrainKind::Forest | TerrainKind::DenseDeepwoods
            )
            && (ux as u32 + uy as u32).is_multiple_of(3);
        let origin_kind = if monastic_site {
            FoundingOrigin::MonasticShrine
        } else if supplies_missing {
            FoundingOrigin::ResourceOutpost
        } else if !near_ocean && near_pass {
            FoundingOrigin::RoyalBorderFortress
        } else if near_river || near_ocean {
            FoundingOrigin::TradeOutpost
        } else if !near_ocean && (ux as u32 ^ uy as u32).is_multiple_of(5) {
            FoundingOrigin::RoyalBorderFortress
        } else {
            FoundingOrigin::OvercrowdedColony
        };

        if best.is_none_or(|(bs, _, _)| score > bs) {
            best = Some((score, (ux, uy), origin_kind));
        }
    }
    best.map(|(_, pos, orig)| (pos, orig))
}
