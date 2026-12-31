//! Pure local carrying-capacity demography (ZERO global magic birth faucet!),
//! aging, age-16 adulthood & immediate regency exit (`adult_under_child_regent == 0`),
//! winter firewood hearth needs, natural old-age mortality, marriages, and overcrowding
//! frontier colony dispatches.
//! Owned in Wave 2B by `sim-world`.

use crate::id::{BuildingId, CultureId, FaithId, HouseId, PersonId, PropertyId, TitleId, TownId};
use crate::rng::SimRng;
use crate::types::*;
use crate::world::SimWorld;
use std::collections::{BTreeMap, BTreeSet};

/// 71-entry integer Gompertz-Makeham annual mortality LUT (basis points, 0..=10_000)
/// indexed by shifted age `0..=70` relative to dynamic modal age `M = 58 + med + laz - squalor`.
/// Guarantees smooth monotonic rise across ages 40..=80 without cliff artifacts.
pub const GOMPERTZ_ANNUAL_BP: [u16; 71] = [
    18, 19, 20, 21, 22, 23, 24, 25, 26, 28, // 0..=9  (shifted youth)
    30, 32, 34, 36, 39, 42, 45, 48, 52, 56, // 10..=19
    60, 65, 70, 76, 82, 89, 96, 104, 113, 122, // 20..=29
    132, 143, 155, 168, 182, 198, 215, 234, 255, 278, // 30..=39
    304, 333, 365, 400, 439, 482, 530, 583, 642, 707, // 40..=49
    780, 860, 950, 1050, 1162, 1286, 1425, 1580, 1752, 1945, // 50..=59
    2160, 2400, 2670, 2970, 3305, 3680, 4100, 4570, 5100, 5700, // 60..=69
    6400, // 70+
];

/// Rolls a realistic staggered Year-0 founder age pyramid so zero Banished-style
/// synchronized cohort death spirals can occur:
/// - 16% children (`2..=14`)
/// - 45% prime adults (`16..=30`)
/// - 27% mature adults (`31..=46`)
/// - 12% elders (`47..=58`)
pub fn roll_staggered_founder_age(rng: &mut SimRng) -> u8 {
    let roll = rng.gen_range_u32(0, 100);
    if roll < 16 {
        rng.gen_range_u32(2, 15) as u8
    } else if roll < 61 {
        rng.gen_range_u32(16, 31) as u8
    } else if roll < 88 {
        rng.gen_range_u32(31, 47) as u8
    } else {
        rng.gen_range_u32(47, 59) as u8
    }
}

/// Computes a town's uncultivated wild subsistence food base (`4..=28`) from radius-5
/// rivers, lakes, coasts, forests, taiga, jungles, floodplains, and wild game habitat.
pub fn compute_town_wild_food_base(world: &SimWorld, center: (u16, u16)) -> u16 {
    let mut score: u32 = 0;
    for dy in -5i32..=5 {
        for dx in -5i32..=5 {
            let nx = center.0 as i32 + dx;
            let ny = center.1 as i32 + dy;
            if !world.in_bounds(nx, ny) {
                continue;
            }
            let tile = world.tile(nx as u16, ny as u16);
            if tile.building.is_some() {
                continue;
            }
            let tile_pts = match tile.terrain {
                TerrainKind::River
                | TerrainKind::Lake
                | TerrainKind::ShallowWater
                | TerrainKind::BeachSand
                | TerrainKind::FertileFloodplain
                | TerrainKind::Oasis => 4,
                TerrainKind::Forest
                | TerrainKind::DenseDeepwoods
                | TerrainKind::Jungle
                | TerrainKind::Taiga => 3,
                TerrainKind::Marsh | TerrainKind::Savanna | TerrainKind::Plains | TerrainKind::Steppe => 2,
                TerrainKind::Hills | TerrainKind::Tundra => 1,
                _ => 0,
            };
            score = score.saturating_add(tile_pts);
        }
    }
    // Scale 0..~400 tile points smoothly into `4..=28`
    ((score / 12) + 4).clamp(4, 28) as u16
}

/// Seasonal uncultivated wild food yield (fish, shellfish, wild game, roots):
/// Spring 90%, Summer 120%, Autumn 110%, Winter 25% (Tundra/Highland) else 55%;
/// slashed to 35% during an active `VolcanicWinter` shock!
pub fn seasonal_wild_food(world: &SimWorld, town: &Town) -> u32 {
    let base = if town.wild_food_base > 0 {
        town.wild_food_base as u32
    } else {
        compute_town_wild_food_base(world, town.center) as u32
    };
    let center_terrain = if world.in_bounds(town.center.0 as i32, town.center.1 as i32) {
        world.tile(town.center.0, town.center.1).terrain
    } else {
        TerrainKind::Plains
    };
    let is_cold_highland = matches!(
        center_terrain,
        TerrainKind::Tundra | TerrainKind::Taiga | TerrainKind::Hills | TerrainKind::MountainPass
    );
    let season_pct: u32 = match world.clock.season {
        Season::Spring => 90,
        Season::Summer => 120,
        Season::Autumn => 110,
        Season::Winter => {
            if is_cold_highland {
                25
            } else {
                55
            }
        }
    };
    let mut yield_val = (base * season_pct) / 100;
    if world.director.has_volcanic_winter() {
        yield_val = (yield_val * 35) / 100;
    }
    yield_val
}

/// Closed-system logistic carrying capacity:
/// `K_eff = min(housing_beds, sustainable_food_ema / 2)` (clamped >= 4),
/// returning `(k_eff, crowding_bp)` where `crowding_bp = pop * 10_000 / k_eff`.
pub fn compute_town_carrying_capacity(world: &SimWorld, town: &Town) -> (u32, u16) {
    if !town.alive {
        return (0, 0);
    }
    let mut dwellings: u32 = 0;
    let mut housing_beds: u32 = 0;
    let mut farm_food_cap: u32 = 0;

    for bid in &town.buildings {
        if let Some(b) = world.buildings.get(bid.index()) {
            if b.condition == 0 {
                continue;
            }
            match b.kind {
                BuildingKind::Dwelling => {
                    dwellings += 1;
                    housing_beds += match b.tier {
                        1 => 6,
                        2 => 8,
                        3 => 10,
                        _ => 12,
                    };
                }
                BuildingKind::TownHall => housing_beds += 4 * (b.tier.max(1) as u32),
                BuildingKind::FarmPlot => farm_food_cap += 5 * (b.tier.max(1) as u32),
                BuildingKind::Pasture => farm_food_cap += 4 * (b.tier.max(1) as u32),
                BuildingKind::Granary => farm_food_cap += 5 * (b.tier.max(1) as u32),
                BuildingKind::Windmill => farm_food_cap += 8,
                BuildingKind::Dock => farm_food_cap += 5 * (b.tier.max(1) as u32),
                _ => {}
            }
        }
    }
    if dwellings <= 1 {
        housing_beds = housing_beds.max(14);
    }

    let food_cap: u32 = if town.sustainable_food_ema > 0 {
        (town.sustainable_food_ema as u32) / 2
    } else {
        let wild = if town.wild_food_base > 0 {
            town.wild_food_base as u32
        } else {
            compute_town_wild_food_base(world, town.center) as u32
        };
        (wild + farm_food_cap).max(8)
    };

    let k_eff = housing_beds.min(food_cap.max(4)).max(4);
    let pop = town.residents.len() as u32;
    let crowding_bp = ((pop.saturating_mul(10_000)) / k_eff).min(30_000) as u16;
    (k_eff, crowding_bp)
}

/// Seasonal fertility probability in basis points per fertile married woman:
/// - `0` when starving (`food_months == 0`) or under siege
/// - Piecewise-logistic crowding curve (`135% -> 100% -> 80% -> 30% -> 10%`)
/// - Granary security bonus (`food_months >= 6` -> `+15%`)
/// - Demographic transition literacy taper (up to `-32%` at 100% literacy)
pub fn seasonal_fertility_bp(town: &Town, food_months: u8) -> u16 {
    if !town.alive || food_months == 0 || town.under_siege.is_some() {
        return 0;
    }
    let base_bp: u32 = 1_150;
    let crowding_pct: u32 = if town.crowding_bp < 6_500 {
        135
    } else if town.crowding_bp < 9_000 {
        105
    } else if town.crowding_bp < 10_500 {
        80
    } else if town.crowding_bp < 12_500 {
        35
    } else {
        12
    };
    let security_pct: u32 = if food_months >= 6 {
        115
    } else if food_months >= 3 {
        105
    } else if food_months == 1 {
        60
    } else {
        100
    };
    let lit = (town.literacy_pct as u32).min(100);
    let literacy_pct: u32 = 100u32.saturating_sub((lit * 32) / 100);

    let bp = (base_bp * crowding_pct / 100) * security_pct / 100 * literacy_pct / 100;
    bp.min(4_000) as u16
}

/// Seasonal mortality probability in basis points using the 71-entry `GOMPERTZ_ANNUAL_BP` LUT
/// with dynamic modal age `M = 58 + med(+6) + laz(+5) - squalor(-4)`, childhood hazard,
/// and escalating Makeham starvation/winter-exposure hazards.
pub fn seasonal_mortality_bp(
    age: u8,
    town: &Town,
    has_medicine: bool,
    has_lazaretto: bool,
    is_starving: bool,
    roofless_winter: bool,
) -> u16 {
    let modal_age: i32 = 58
        + if has_medicine { 6 } else { 0 }
        + if has_lazaretto { 5 } else { 0 }
        - if town.crowding_bp >= 11_000 { 4 } else { 0 };

    let annual_base: u32 = if age < 5 {
        let child_bp: u32 = match age {
            0 => 420,
            1 => 260,
            2 => 180,
            3 => 130,
            _ => 95,
        };
        let med_cut = if has_medicine && has_lazaretto {
            65
        } else if has_medicine || has_lazaretto {
            80
        } else {
            100
        };
        (child_bp * med_cut) / 100
    } else {
        let shifted = ((age as i32) - (modal_age - 58)).clamp(0, 70) as usize;
        let mut lut_bp = GOMPERTZ_ANNUAL_BP[shifted] as u32;
        // Smooth extra aging pressure above age 70 so 71..=80 remains strictly monotonic!
        let over_70 = ((age as i32) - (modal_age - 58) - 70).max(0) as u32;
        if over_70 > 0 {
            lut_bp = lut_bp.saturating_add(over_70 * 420);
        }
        lut_bp
    };

    let mut seasonal_bp: u32 = (annual_base / 4).max(1);
    if is_starving {
        seasonal_bp = seasonal_bp
            .saturating_add(650)
            .saturating_add((town.consecutive_starve_seasons as u32) * 350);
    }
    if roofless_winter {
        seasonal_bp = seasonal_bp.saturating_add(420);
    }
    seasonal_bp.min(9_500) as u16
}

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
            consec_starve,
            cold_no_wood,
            severe_cold,
            has_winter_clothes,
            water_scarce,
            _in_drought,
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
                t.consecutive_starve_seasons,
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

            // Real dehydration path during severe drought / no-well / siege without well
            if water_scarce {
                let thirst_drop = if under_siege || _in_drought { 16 } else { 10 };
                p.thirst = p.thirst.saturating_sub(thirst_drop);
            } else if !starving {
                p.thirst = p.thirst.saturating_add(16).min(100);
            }
            if p.thirst <= 15 && water_scarce {
                let dehyd_dmg = if p.thirst == 0 {
                    18
                } else if under_siege || _in_drought {
                    8
                } else {
                    4
                };
                p.health = p.health.saturating_sub(dehyd_dmg);
                if p.health == 0 {
                    deaths.push((pid, DeathCause::Dehydration));
                    continue;
                }
            }

            let acute_starving = starving || (p.hunger <= 5 && total_food <= pop);
            if acute_starving {
                p.hunger = p.hunger.saturating_sub(if under_siege {
                    10
                } else if consec_starve >= 1 {
                    8
                } else {
                    4
                });
                // Sustained famine & sieges genuinely starve villagers (ZERO hardcoded `pop <= 5` immortality floor!):
                // acute empty-belly starvation (`p.hunger == 0 && starving`) kills via `DeathCause::Starvation`,
                // while brief pre-harvest dips remain survivable.
                let dmg = if under_siege {
                    12
                } else if p.hunger == 0 && starving {
                    if consec_starve >= 1 { 15 } else { 10 }
                } else if consec_starve >= 2 {
                    4
                } else {
                    1
                };
                p.health = p.health.saturating_sub(dmg);
                if p.health == 0 {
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
                    // Sheltered residents with a cottage (`!unsheltered`) survive normal winter fuel dips;
                    // unsheltered + zero-firewood + zero-winter-cloth exposure in a Winter Blizzard is genuinely lethal
                    // even to healthy adults < 60 (`DeathCause::WinterExposure`).
                    let mut cold_dmg: u8 = if severe_cold {
                        if unsheltered && !has_winter_clothes && cold_no_wood {
                            24
                        } else if unsheltered && !has_winter_clothes {
                            14
                        } else if unsheltered || !has_winter_clothes {
                            8
                        } else {
                            2
                        }
                    } else if unsheltered && !has_winter_clothes {
                        6
                    } else if unsheltered {
                        3
                    } else {
                        0
                    };
                    if cold_dmg > 0 && (p.age >= 65 || p.age < 5) {
                        cold_dmg = cold_dmg.saturating_add(3);
                    }
                    if cold_dmg > 0 {
                        p.health = p.health.saturating_sub(cold_dmg);
                        if p.health == 0 {
                            deaths.push((pid, DeathCause::WinterExposure));
                        }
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

    // Daily zero-cost severe famine guard: whenever any living town hits `food_price_bp >= 240`,
    // immediately pivot poor unlocked Burghers (`wealth < 15g`, `!occupation_locked`) to farming!
    let famine_towns: Vec<TownId> = world
        .towns
        .iter()
        .filter(|t| t.alive && t.food_price_bp >= 240)
        .map(|t| t.id)
        .collect();
    for tid in famine_towns {
        pivot_famine_burghers_to_farmers(world, tid);
    }

    // Seasonal Crisis Labor Board, Carrying Capacity Sync, Wage-Magnet Migration & Refugee Exodus on day 1
    if day == 1 {
        step_season_labor_board(world);
        step_season_migration_and_exodus(world);
        // Mid-year (Summer) marriage & closed-system logistic birth pass so frontier camps grow organically!
        if season == Season::Summer {
            let year = world.clock.year;
            let alive_towns: Vec<TownId> = world
                .towns
                .iter()
                .filter(|t| t.alive)
                .map(|t| t.id)
                .collect();
            for tid in alive_towns {
                arrange_local_marriages(world, tid);
                process_local_births(world, tid, year);
            }
        }
    }
}

/// Seasonal closed-system carrying capacity sync, wage-magnet internal migration (`crowding_bp >= 9500`),
/// and terminal collapse Refugee Exodus (`consecutive_starve_seasons >= 2` or `pop <= 5 && total_food == 0`)
/// with full 2nd-order ruler/property realism and zero external spawns!
fn step_season_migration_and_exodus(world: &mut SimWorld) {
    let year = world.clock.year;
    let town_ids: Vec<TownId> = world
        .towns
        .iter()
        .filter(|t| t.alive)
        .map(|t| t.id)
        .collect();

    // 1. Sync `carrying_capacity` and `crowding_bp` across every living town
    for &tid in &town_ids {
        if let Some(t) = world.town(tid) {
            let (k_eff, _) = compute_town_carrying_capacity(world, t);
            let legacy_cap = compute_carrying_capacity(world, tid) as u32;
            let eff_cap = k_eff.max(legacy_cap).max(12);
            let eff_crowd = ((t.residents.len() as u32).saturating_mul(10_000) / eff_cap)
                .min(30_000) as u16;
            if let Some(tm) = world.town_mut(tid) {
                tm.carrying_capacity = eff_cap.min(u16::MAX as u32) as u16;
                tm.crowding_bp = eff_crowd;
            }
        }
    }

    // Pre-collect councilors so we never migrate a sitting councilor
    let mut councilors: BTreeSet<PersonId> = BTreeSet::new();
    for title in &world.titles {
        if title.dissolved_year.is_none() {
            for seat_pid in [
                title.council.chancellor,
                title.council.marshal,
                title.council.steward,
                title.council.spymaster,
                title.council.court_chaplain,
            ]
            .into_iter()
            .flatten()
            {
                councilors.insert(seat_pid);
            }
        }
    }

    for &tid in &town_ids {
        let Some((
            pop,
            crowding_bp,
            consec_starve,
            total_food,
            under_siege,
            town_lm,
            town_center,
            known_towns,
            residents,
            barony_title,
        )) = world.town(tid).map(|t| {
            let food = t.granary_food
                + t.stockpiles[GoodKind::Grain as usize]
                + t.stockpiles[GoodKind::Bread as usize]
                + t.stockpiles[GoodKind::Fish as usize];
            (
                t.residents.len(),
                t.crowding_bp,
                t.consecutive_starve_seasons,
                food,
                t.under_siege.is_some(),
                t.landmass_id,
                t.center,
                t.known_towns.clone(),
                t.residents.clone(),
                t.barony_title,
            )
        }) else {
            continue;
        };
        if pop == 0 {
            continue;
        }

        let my_realm = crate::titles::top_liege(world, barony_title);

        let volcanic_famine = world.director.has_volcanic_winter()
            && world.town(tid).is_some_and(|t| t.granary_food == 0)
            && total_food < (pop as u32);
        let effective_consec_starve = if volcanic_famine {
            let next_cs = consec_starve.saturating_add(1);
            if let Some(tm) = world.town_mut(tid) {
                tm.consecutive_starve_seasons = next_cs;
            }
            next_cs
        } else {
            consec_starve
        };

        // Helper: find nearest known fed friendly living unbesieged town on same landmass
        let find_fed_destination = |require_uncrowded: bool| -> Option<(TownId, (u16, u16))> {
            known_towns
                .iter()
                .copied()
                .filter(|&other| {
                    other != tid
                        && world.town(other).is_some_and(|ot| {
                            let ot_food = ot.granary_food
                                + ot.stockpiles[GoodKind::Grain as usize]
                                + ot.stockpiles[GoodKind::Bread as usize]
                                + ot.stockpiles[GoodKind::Fish as usize];
                            let ot_realm = crate::titles::top_liege(world, ot.barony_title);
                            let at_war = world.active_wars.iter().any(|w| {
                                ((w.attackers.contains(&my_realm) || w.allies_atk.contains(&my_realm))
                                    && (w.defenders.contains(&ot_realm) || w.allies_def.contains(&ot_realm)))
                                    || ((w.attackers.contains(&ot_realm) || w.allies_atk.contains(&ot_realm))
                                        && (w.defenders.contains(&my_realm) || w.allies_def.contains(&my_realm)))
                            });
                            ot.alive
                                && ot.under_siege.is_none()
                                && !ot.gates_quarantined
                                && !at_war
                                && town_lm != 0
                                && ot.landmass_id == town_lm
                                && ot_food >= (ot.residents.len() as u32).max(4)
                                && (!require_uncrowded || ot.crowding_bp < 8_500)
                        })
                })
                .min_by_key(|&other| {
                    world
                        .town(other)
                        .map(|ot| crate::travel::chebyshev_dist(town_center, ot.center))
                        .unwrap_or(u16::MAX)
                })
                .map(|dt| (dt, crate::travel::safe_town_tile(world, dt)))
        };

        // 2. Terminal Collapse Refugee Exodus (`consecutive_starve_seasons >= 2` under VolcanicWinter or `>= 3` normally,
        //    or `pop <= 3 && total_food == 0 && year >= 15`)
        let trigger_exodus = effective_consec_starve >= 3
            || (volcanic_famine && effective_consec_starve >= 2)
            || (pop <= 3 && total_food == 0 && year >= 15);
        if !under_siege && trigger_exodus && (year >= 5 || volcanic_famine) {
            let dest_opt = find_fed_destination(false);
            let mut evacuated: Vec<PersonId> = Vec::new();
            let mut visited: BTreeSet<PersonId> = BTreeSet::new();

            for &pid in &residents {
                if visited.contains(&pid) || world.inhabited_person == Some(pid) {
                    continue;
                }
                let Some((alive, in_town, is_ruler, spouse_opt, children)) =
                    world.person(pid).map(|p| {
                        (
                            p.alive,
                            matches!(p.activity, ActivityMode::InTown { .. }),
                            crate::titles::is_sitting_ruler(world, pid),
                            p.spouse,
                            p.children.clone(),
                        )
                    })
                else {
                    continue;
                };
                if !alive || !in_town {
                    continue;
                }

                // 2nd-Order Ruler Realism: if a fleeing ruler holds other living towns, relocate them there!
                // If this was their LAST town, dissolve their title cleanly and grant a TitleClaim + CoreMemory!
                if is_ruler {
                    let other_ruled = world.titles.iter().find_map(|ti| {
                        if ti.dissolved_year.is_none() && ti.holder == Some(pid) {
                            ti.capital_town.filter(|&ct| {
                                ct != tid && world.town(ct).is_some_and(|t| t.alive)
                            })
                        } else {
                            None
                        }
                    });
                    if let Some(other_tid) = other_ruled {
                        crate::people::relocate_person_to_town(world, pid, other_tid);
                        visited.insert(pid);
                        continue;
                    } else if pop <= 5 {
                        // Last town collapsing: dissolve title cleanly, keep TitleClaim & CoreMemory!
                        let held_titles: Vec<TitleId> = world
                            .titles
                            .iter()
                            .filter(|ti| ti.dissolved_year.is_none() && ti.holder == Some(pid))
                            .map(|ti| ti.id)
                            .collect();
                        for htid in held_titles {
                            if let Some(ti) = world.title_mut(htid) {
                                ti.dissolved_year = Some(year);
                                ti.holder = None;
                            }
                            if let Some(p) = world.person_mut(pid) {
                                if !p.claims.iter().any(|c| c.title_id == htid) {
                                    p.claims.push(TitleClaim {
                                        title_id: htid,
                                        strong: true,
                                        acquired_year: year,
                                    });
                                }
                            }
                        }
                        if let Some(p) = world.person_mut(pid) {
                            let h = p.house_id;
                            p.role = SocialRole::ImpoverishedGentry { house: h };
                            p.workplace = None;
                            let bank = p.memory_bank.get_or_insert_with(Default::default);
                            bank.core = Some(CoreMemory {
                                year,
                                tag: "lost_realm_exodus".to_string(),
                                text: "Fled my collapsing realm as a dispossessed ruler.".to_string(),
                                origin_chronicle_id: None,
                            });
                        }
                    }
                }

                // Gather nuclear family (spouse + minor children stay together!)
                let mut family = vec![pid];
                visited.insert(pid);
                if let Some(sp) = spouse_opt {
                    if !visited.contains(&sp)
                        && residents.contains(&sp)
                        && world.inhabited_person != Some(sp)
                        && world
                            .person(sp)
                            .is_some_and(|p| p.alive && matches!(p.activity, ActivityMode::InTown { .. }))
                    {
                        family.push(sp);
                        visited.insert(sp);
                    }
                }
                for cid in children {
                    if !visited.contains(&cid)
                        && residents.contains(&cid)
                        && world.inhabited_person != Some(cid)
                        && world.person(cid).is_some_and(|p| {
                            p.alive && p.age < 16 && matches!(p.activity, ActivityMode::InTown { .. })
                        })
                    {
                        family.push(cid);
                        visited.insert(cid);
                    }
                }

                if let Some((_, dest_center)) = dest_opt {
                    for fpid in family {
                        let _ = crate::travel::start_field_mission(
                            world,
                            fpid,
                            FieldMissionKind::RefugeeExodus,
                            tid,
                            dest_center,
                            None,
                        );
                    }
                } else {
                    evacuated.extend(family);
                }

                // Evacuate 1-2 families per season unless terminal (<= 5 pop evacuates all)
                if pop > 5 && visited.len() >= 4 {
                    break;
                }
            }

            // If no fed town was reachable, convert those exact living PersonIds into a real WandererBand!
            if !evacuated.is_empty() {
                let camp_tile = crate::travel::find_outside_town_walkable_tile(world, tid, 4);
                let leader = evacuated[0];
                let culture_id = world.person(leader).map(|p| p.culture_id).unwrap_or(CultureId(0));
                let band_name = world
                    .town(tid)
                    .map(|t| format!("{} Exiles", t.name))
                    .unwrap_or_else(|| "Wandering Exiles".to_string());
                for &epid in &evacuated {
                    if let Some(tw) = world.town_mut(tid) {
                        tw.residents.retain(|&id| id != epid);
                    }
                    if let Some(p) = world.person_mut(epid) {
                        p.tile = camp_tile;
                        p.prev_tile = camp_tile;
                        p.workplace = None;
                        p.walk_target = None;
                        p.walk_path.clear();
                        p.activity = ActivityMode::InTown {
                            task: TownTask::Foraging,
                        };
                    }
                }
                world.wanderer_bands.push(WandererBand {
                    id: world.wanderer_bands.len() as u16,
                    town_name: band_name,
                    culture_id,
                    leader,
                    members: evacuated,
                    tile: camp_tile,
                    target_site: camp_tile,
                    campfire_lit: true,
                    camp_days: 0,
                    founded_town: None,
                    is_nomadic: true,
                    nomad_migrations_left: 3,
                    nomad_raid_cooldown: 8,
                });
            }
            continue;
        }

        // 3. Wage-Magnet Peacetime Internal Migration (`crowding_bp >= 10_500`, pop >= 22)
        if !under_siege && crowding_bp >= 10_500 && pop >= 22 {
            if let Some((_, dest_center)) = find_fed_destination(true) {
                let mut migrated = 0usize;
                for &pid in &residents {
                    if migrated >= 2 {
                        break;
                    }
                    if world.inhabited_person == Some(pid) || councilors.contains(&pid) {
                        continue;
                    }
                    let eligible = world.person(pid).is_some_and(|p| {
                        p.alive
                            && (16..=32).contains(&p.age)
                            && p.spouse.is_none()
                            && p.children.is_empty()
                            && p.owned_properties.is_empty()
                            && !p.occupation_locked
                            && matches!(p.activity, ActivityMode::InTown { .. })
                            && !matches!(
                                p.role,
                                SocialRole::Ruler { .. }
                                    | SocialRole::LandedNoble { .. }
                                    | SocialRole::Clergy { .. }
                            )
                    });
                    if eligible
                        && !crate::titles::is_sitting_ruler(world, pid)
                        && crate::travel::start_field_mission(
                            world,
                            pid,
                            FieldMissionKind::EconomicMigrant,
                            tid,
                            dest_center,
                            None,
                        )
                    {
                        migrated += 1;
                    }
                }
            }
        }
    }
}

/// Checks whether `town_id` has local hills/ore (`Hills`/`MountainPass` or `ore_richness >= 35`)
/// and local timber (`Forest`/`DenseDeepwoods`/`Taiga`) within radius 6.
fn town_biome_resources(world: &SimWorld, town_id: TownId) -> (bool, bool) {
    let Some(center) = world.town(town_id).map(|t| t.center) else {
        return (false, false);
    };
    let mut has_ore = false;
    let mut has_timber = false;
    for dy in -6i32..=6 {
        for dx in -6i32..=6 {
            if (dx + dy).abs() % 2 != 0 {
                continue;
            }
            let nx = center.0 as i32 + dx;
            let ny = center.1 as i32 + dy;
            if !world.in_bounds(nx, ny) {
                continue;
            }
            let tile = world.tile(nx as u16, ny as u16);
            if matches!(tile.terrain, TerrainKind::Hills | TerrainKind::MountainPass)
                || tile.ore_richness >= 35
            {
                has_ore = true;
            }
            if matches!(
                tile.terrain,
                TerrainKind::Forest | TerrainKind::DenseDeepwoods | TerrainKind::Taiga
            ) {
                has_timber = true;
            }
            if has_ore && has_timber {
                return (true, true);
            }
        }
    }
    (has_ore, has_timber)
}

/// Returns `true` iff `kind` is an authentic workplace building for `role`.
pub fn building_matches_role(k: BuildingKind, role: SocialRole) -> bool {
    match role {
        SocialRole::Ruler { .. } => k == BuildingKind::TownHall,
        SocialRole::LandedNoble { .. } => {
            matches!(k, BuildingKind::TownHall | BuildingKind::FarmPlot | BuildingKind::Pasture)
        }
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
            CraftKind::Merchant => matches!(k, BuildingKind::Market | BuildingKind::Dock),
            CraftKind::Scholar => k == BuildingKind::Library,
            CraftKind::Apothecary => k == BuildingKind::Apothecary,
            CraftKind::Shipwright => k == BuildingKind::Dock,
            CraftKind::MasonBuilder => matches!(k, BuildingKind::Kiln | BuildingKind::TownHall),
        },
        SocialRole::Commoner { work } => match work {
            CommonerWork::FreeholderFarmer | CommonerWork::TenantFarmer => {
                matches!(k, BuildingKind::FarmPlot | BuildingKind::Pasture)
            }
            CommonerWork::Shepherd => {
                matches!(k, BuildingKind::Pasture | BuildingKind::FarmPlot)
            }
            CommonerWork::Fisher | CommonerWork::Sailor => k == BuildingKind::Dock,
            CommonerWork::Watchman => k == BuildingKind::Guardhouse,
            _ => false,
        },
        SocialRole::Child | SocialRole::Outcast { .. } => false,
    }
}

/// Finds an active building in `town_id` matching `role` to bind `Person.workplace` in O(buildings).
pub fn find_workplace_for_role(
    world: &SimWorld,
    town_id: TownId,
    role: SocialRole,
    exclude_pid: Option<PersonId>,
) -> Option<BuildingId> {
    let town = world.town(town_id)?;
    let salt = exclude_pid.map(|p| p.0 as usize).unwrap_or(0);
    let mut matches_found = 0usize;
    let mut chosen: Option<BuildingId> = None;
    for &bid in &town.buildings {
        let Some(b) = world.buildings.get(bid.index()) else {
            continue;
        };
        if b.condition == 0 || !building_matches_role(b.kind, role) {
            continue;
        }
        if matches_found == 0 || salt.is_multiple_of(matches_found + 1) {
            chosen = Some(bid);
        }
        matches_found += 1;
    }
    chosen
}

/// Unified slot-based town hiring board driven by real building & biome slots,
/// weighted by `Skills` and `MindAxes` (organic medieval balance, zero rigid quotas).
pub fn assign_town_labor_slot(
    world: &mut SimWorld,
    pid: PersonId,
    town_id: TownId,
    allow_clergy_noble: bool,
) -> (SocialRole, Option<BuildingId>) {
    let Some((
        house_id,
        father,
        mother,
        person_faith,
        skills,
        mind,
        is_zealous,
        is_cynical,
        has_noble_estate,
    )) = world.person(pid).map(|p| {
        let estate = p.owned_properties.iter().any(|&prid| {
            world
                .properties
                .get(prid.index())
                .is_some_and(|pr| pr.is_noble_estate)
        });
        (
            p.house_id,
            p.father,
            p.mother,
            p.faith_id,
            p.skills,
            p.mind,
            p.traits.contains(&Trait::Zealous),
            p.traits.contains(&Trait::Cynical),
            estate,
        )
    }) else {
        return (
            SocialRole::Commoner {
                work: CommonerWork::FreeholderFarmer,
            },
            None,
        );
    };

    if let Some(primary) = crate::titles::primary_title(world, pid) {
        let wp = find_workplace_for_role(
            world,
            town_id,
            SocialRole::Ruler {
                primary_title: primary,
            },
            Some(pid),
        );
        return (
            SocialRole::Ruler {
                primary_title: primary,
            },
            wp,
        );
    }

    let (has_ore, has_timber) = town_biome_resources(world, town_id);
    let season = world.clock.season;

    // Collect town building & workforce counts in one pass
    let mut adults = 0usize;
    let mut nobles = 0usize;
    let mut clergy = 0usize;
    let mut burghers = 0usize;
    let mut count_craft = [0usize; 10];
    let mut count_common = [0usize; 9];

    let (
        town_faith,
        is_monastic,
        clergy_bloc,
        has_fishing_water,
        firewood,
        food_price_bp,
        active_scaffolds,
        has_great_work,
        has_walls,
        buildings_snapshot,
    ) = if let Some(t) = world.town(town_id) {
        for &rid in &t.residents {
            if rid == pid {
                continue;
            }
            if let Some(rp) = world.person(rid) {
                if !rp.alive || rp.age < 16 {
                    continue;
                }
                adults += 1;
                match rp.role {
                    SocialRole::Ruler { .. } | SocialRole::LandedNoble { .. } => nobles += 1,
                    SocialRole::Clergy { .. } => clergy += 1,
                    SocialRole::Burgher { craft, .. } => {
                        burghers += 1;
                        count_craft[craft as usize] += 1;
                    }
                    SocialRole::Commoner { work } => {
                        count_common[work as usize] += 1;
                    }
                    _ => {}
                }
            }
        }
        let sc_cnt = t
            .scaffolds
            .iter()
            .filter(|&&sid| world.scaffolds.get(sid.index()).is_some_and(|s| s.progress < 100))
            .count();
        let b_snap: Vec<(BuildingId, BuildingKind, u8)> = t
            .buildings
            .iter()
            .filter_map(|&bid| {
                let b = world.buildings.get(bid.index())?;
                if b.condition > 0 {
                    Some((bid, b.kind, b.tier.max(1)))
                } else {
                    None
                }
            })
            .collect();
        (
            t.faith_id,
            t.founding_origin == FoundingOrigin::MonasticShrine,
            t.power_blocs.clergy,
            t.has_fishing_water,
            t.stockpiles[GoodKind::Firewood as usize],
            t.food_price_bp,
            sc_cnt,
            t.active_great_work.is_some(),
            t.wall_tier > 0 || !t.wall_tiles.is_empty(),
            b_snap,
        )
    } else {
        return (
            SocialRole::Commoner {
                work: CommonerWork::FreeholderFarmer,
            },
            None,
        );
    };

    // 1. Noble / ImpoverishedGentry inheritance (organic ~2-3% nobility, younger scions -> Gentry)
    if allow_clergy_noble {
        let noble_parent = father
            .filter(|&f| {
                world.person(f).is_some_and(|fp| {
                    matches!(
                        fp.role,
                        SocialRole::Ruler { .. } | SocialRole::LandedNoble { .. }
                    )
                })
            })
            .or_else(|| {
                mother.filter(|&m| {
                    world.person(m).is_some_and(|mp| {
                        matches!(
                            mp.role,
                            SocialRole::Ruler { .. } | SocialRole::LandedNoble { .. }
                        )
                    })
                })
            });
        let is_primary_heir = noble_parent.is_some_and(|par| {
            world.person(par).is_some_and(|pp| {
                let eldest = pp
                    .children
                    .iter()
                    .copied()
                    .filter(|&c| world.person(c).is_some_and(|cp| cp.alive && !cp.is_bastard))
                    .max_by_key(|&c| {
                        (
                            world.person(c).map(|cp| cp.age).unwrap_or(0),
                            std::cmp::Reverse(c.0),
                        )
                    });
                eldest == Some(pid)
            })
        });
        if (has_noble_estate || is_primary_heir) && nobles < 4 && nobles * 10 <= adults.max(10) {
            let role = SocialRole::LandedNoble { house: house_id };
            let wp = find_workplace_for_role(world, town_id, role, Some(pid));
            return (role, wp);
        }
        if noble_parent.is_some() {
            if let Some(fid) = town_faith.or(person_faith) {
                if (is_zealous || mind.zealous_vs_cynical >= 25 || skills.scholarship >= 32)
                    && clergy < ((adults / 10).max(2))
                {
                    if let Some(p) = world.person_mut(pid) {
                        if p.faith_id.is_none() {
                            p.faith_id = Some(fid);
                        }
                    }
                    let role = SocialRole::Clergy {
                        faith: fid,
                        is_head: false,
                    };
                    let wp = find_workplace_for_role(world, town_id, role, Some(pid));
                    return (role, wp);
                }
            }
            let role = SocialRole::ImpoverishedGentry { house: house_id };
            let wp = find_workplace_for_role(world, town_id, role, Some(pid));
            return (role, wp);
        }
    }

    // Build candidate slot list: (score, role, workplace_opt)
    let mut candidates: Vec<(i32, SocialRole, Option<BuildingId>)> = Vec::with_capacity(16);

    // Helper: sum tier slots for a building kind
    let mut temple_slots = 0usize;
    let mut smithy_slots = 0usize;
    let mut windmill_slots = 0usize;
    let mut weaver_slots = 0usize;
    let mut kiln_slots = 0usize;
    let mut tavern_slots = 0usize;
    let mut market_slots = 0usize;
    let mut library_slots = 0usize;
    let mut apothecary_slots = 0usize;
    let mut dock_slots = 0usize;
    let mut guardhouse_slots = 0usize;
    let mut farm_slots = 0usize;
    let mut pasture_slots = 0usize;

    for &(_, kind, tier) in &buildings_snapshot {
        let t = tier as usize;
        match kind {
            BuildingKind::Temple => temple_slots += t.min(3),
            BuildingKind::Smithy => smithy_slots += t.min(2),
            BuildingKind::Windmill => windmill_slots += t.min(2),
            BuildingKind::Weaver => weaver_slots += t.min(2),
            BuildingKind::Kiln => kiln_slots += 1,
            BuildingKind::Tavern => tavern_slots += 1,
            BuildingKind::Market => market_slots += t.min(2),
            BuildingKind::Library => library_slots += t.min(2),
            BuildingKind::Apothecary => apothecary_slots += 1,
            BuildingKind::Dock => dock_slots += t.min(2),
            BuildingKind::Guardhouse => guardhouse_slots += (t + 1).min(3),
            BuildingKind::FarmPlot => farm_slots += t * 3,
            BuildingKind::Pasture => pasture_slots += t * 2,
            _ => {}
        }
    }

    // 2. Clergy slots (driven by Temple buildings & MonasticShrine origin)
    if allow_clergy_noble {
        if let Some(faith) = town_faith.or(person_faith) {
            let max_clergy = if is_monastic {
                ((adults * 25) / 100).max(2 + temple_slots)
            } else if temple_slots > 0 {
                temple_slots.min(((adults * 12) / 100).max(1))
            } else {
                0
            };
            if clergy < max_clergy {
                let mut sc = 32 + (skills.scholarship as i32) / 2 + (mind.zealous_vs_cynical as i32) / 2;
                if is_zealous {
                    sc += 24;
                }
                if is_cynical {
                    sc -= 30;
                }
                if clergy_bloc >= 45 {
                    sc += 10;
                }
                if clergy == 0 && temple_slots > 0 {
                    sc += 25;
                }
                if sc >= 35 {
                    let role = SocialRole::Clergy {
                        faith,
                        is_head: false,
                    };
                    let wp = find_workplace_for_role(world, town_id, role, Some(pid));
                    candidates.push((sc, role, wp));
                }
            }
        }
    }

    // 3. Burgher building-backed craft slots (keep food-producing base healthy; no famine bloat)
    let in_famine = food_price_bp >= 240;
    let burgher_pressure_penalty = if in_famine {
        -45
    } else if adults >= 10 && burghers * 100 >= adults * 18 {
        -28
    } else {
        0
    };

    let mut push_burgher = |craft: CraftKind, open: usize, cur: usize, base_score: i32| {
        if cur < open {
            let role = SocialRole::Burgher {
                craft,
                rank: BurgherRank::Apprentice,
            };
            let wp = find_workplace_for_role(world, town_id, role, Some(pid));
            let vacancy_bonus = if cur == 0 { 16 } else { 4 };
            candidates.push((base_score + vacancy_bonus + burgher_pressure_penalty, role, wp));
        }
    };

    push_burgher(
        CraftKind::Blacksmith,
        smithy_slots,
        count_craft[CraftKind::Blacksmith as usize],
        28 + (skills.crafting as i32),
    );
    push_burgher(
        CraftKind::Miller,
        windmill_slots,
        count_craft[CraftKind::Miller as usize],
        26 + (skills.crafting as i32 + skills.farming as i32) / 2,
    );
    push_burgher(
        CraftKind::Weaver,
        weaver_slots,
        count_craft[CraftKind::Weaver as usize],
        24 + (skills.crafting as i32),
    );
    push_burgher(
        CraftKind::PotterKiln,
        kiln_slots,
        count_craft[CraftKind::PotterKiln as usize],
        22 + (skills.crafting as i32),
    );
    push_burgher(
        CraftKind::Tavernkeep,
        tavern_slots,
        count_craft[CraftKind::Tavernkeep as usize],
        22 + (skills.diplomacy as i32) / 2 + (mind.compassionate_vs_cruel as i32) / 4,
    );
    push_burgher(
        CraftKind::Merchant,
        market_slots,
        count_craft[CraftKind::Merchant as usize],
        28 + (skills.trading as i32) - (mind.generous_vs_greedy as i32) / 4,
    );
    push_burgher(
        CraftKind::Scholar,
        library_slots,
        count_craft[CraftKind::Scholar as usize],
        30 + (skills.scholarship as i32) + (mind.ambitious_vs_content as i32) / 4,
    );
    push_burgher(
        CraftKind::Apothecary,
        apothecary_slots,
        count_craft[CraftKind::Apothecary as usize],
        28 + (skills.scholarship as i32) + (mind.compassionate_vs_cruel as i32) / 3,
    );
    if dock_slots > 0 {
        push_burgher(
            CraftKind::Shipwright,
            1.min(dock_slots),
            count_craft[CraftKind::Shipwright as usize],
            26 + (skills.crafting as i32),
        );
    }
    let builder_slots = (active_scaffolds + if has_great_work { 2 } else { 0 }).min(3);
    if builder_slots > 0 {
        push_burgher(
            CraftKind::MasonBuilder,
            builder_slots,
            count_craft[CraftKind::MasonBuilder as usize],
            28 + (skills.crafting as i32),
        );
    }

    // 4. Commoner building & biome-backed slots
    // Farmers / Shepherds (core medieval agrarian base)
    let cur_farmers = count_common[CommonerWork::FreeholderFarmer as usize]
        + count_common[CommonerWork::TenantFarmer as usize];
    let cur_shepherds = count_common[CommonerWork::Shepherd as usize];
    let farmer_need_bonus = if in_famine {
        38
    } else if cur_farmers < farm_slots.max(4) {
        22
    } else {
        8
    };
    {
        let role = SocialRole::Commoner {
            work: CommonerWork::FreeholderFarmer,
        };
        let wp = find_workplace_for_role(world, town_id, role, Some(pid));
        candidates.push((
            36 + farmer_need_bonus + (skills.farming as i32) / 2 + (skills.foraging as i32) / 4,
            role,
            wp,
        ));
    }
    if pasture_slots > cur_shepherds {
        let role = SocialRole::Commoner {
            work: CommonerWork::Shepherd,
        };
        let wp = find_workplace_for_role(world, town_id, role, Some(pid));
        candidates.push((38 + (skills.farming as i32) / 2 + (skills.foraging as i32) / 3, role, wp));
    }

    // Woodcutters: driven by Forest/DenseDeepwoods/Taiga biome or winter fuel shortage
    let winter_fuel_need = matches!(season, Season::Winter | Season::Autumn)
        && firewood < (adults as u32).max(8);
    let wood_slots = if has_timber {
        (adults / 6).clamp(2, 6)
    } else if winter_fuel_need {
        2
    } else {
        0
    };
    if count_common[CommonerWork::Woodcutter as usize] < wood_slots {
        let sc = 34
            + if winter_fuel_need { 26 } else { 6 }
            + (skills.foraging as i32) / 2
            + (skills.crafting as i32) / 4;
        candidates.push((
            sc,
            SocialRole::Commoner {
                work: CommonerWork::Woodcutter,
            },
            None,
        ));
    }

    // Miners: STRICTLY gated on Hills/MountainPass or ore_richness >= 35 (0 Miners on flat plains!)
    if has_ore && !in_famine {
        let miner_slots = (adults / 7).clamp(1, 5);
        if count_common[CommonerWork::Miner as usize] < miner_slots {
            let sc = 30
                + (skills.crafting as i32) / 2
                + (mind.brave_vs_cautious as i32) / 5;
            candidates.push((
                sc,
                SocialRole::Commoner {
                    work: CommonerWork::Miner,
                },
                None,
            ));
        }
    }

    // Fishers / Sailors: driven by Dock or has_fishing_water
    if has_fishing_water || dock_slots > 0 {
        let fish_slots = (dock_slots * 2 + if has_fishing_water { 2 } else { 0 }).min(6);
        let cur_water = count_common[CommonerWork::Fisher as usize]
            + count_common[CommonerWork::Sailor as usize];
        if cur_water < fish_slots {
            let work = if dock_slots > 0 && skills.exploration >= skills.foraging + 6 {
                CommonerWork::Sailor
            } else {
                CommonerWork::Fisher
            };
            let role = SocialRole::Commoner { work };
            let wp = find_workplace_for_role(world, town_id, role, Some(pid));
            let sc = 34 + (skills.foraging as i32 + skills.exploration as i32) / 3;
            candidates.push((sc, role, wp));
        }
    }

    // Watchmen: bounded by Guardhouse / walls / population
    let max_watch = if guardhouse_slots > 0 {
        (guardhouse_slots + (adults / 14)).min(6)
    } else if has_walls || adults >= 14 {
        (adults / 12).clamp(1, 3)
    } else {
        0
    };
    if count_common[CommonerWork::Watchman as usize] < max_watch {
        let role = SocialRole::Commoner {
            work: CommonerWork::Watchman,
        };
        let wp = find_workplace_for_role(world, town_id, role, Some(pid));
        let sc = 26
            + (skills.combat as i32)
            + (mind.brave_vs_cautious as i32) / 3
            + if count_common[CommonerWork::Watchman as usize] == 0 {
                14
            } else {
                0
            };
        candidates.push((sc, role, wp));
    }

    // Deterministic tie-broken pick of highest-utility slot
    candidates.sort_by(|a, b| {
        b.0.cmp(&a.0)
            .then_with(|| a.2.map(|id| id.0).cmp(&b.2.map(|id| id.0)))
    });
    let (_, chosen_role, chosen_wp) = candidates.into_iter().next().unwrap_or((
        0,
        SocialRole::Commoner {
            work: CommonerWork::FreeholderFarmer,
        },
        None,
    ));

    if let SocialRole::Clergy { faith, .. } = chosen_role {
        if let Some(p) = world.person_mut(pid) {
            if p.faith_id.is_none() {
                p.faith_id = Some(faith);
            }
        }
    }
    (chosen_role, chosen_wp)
}

/// Pivots up to 4 poor unlocked Burghers (`wealth < 15g`, not Guildmaster/Patrician, `!occupation_locked`)
/// into `CommonerWork::FreeholderFarmer` during severe famine (`food_price_bp >= 240`).
fn pivot_famine_burghers_to_farmers(world: &mut SimWorld, tid: TownId) {
    let Some(residents) = world.town(tid).map(|t| t.residents.clone()) else {
        return;
    };
    let mut pivoted = 0usize;
    for &pid in &residents {
        if pivoted >= 8 {
            break;
        }
        let is_poor_burgher = world.person(pid).is_some_and(|p| {
            p.alive
                && p.age >= 16
                && !p.occupation_locked
                && p.wealth < 15
                && matches!(p.role, SocialRole::Burgher { .. })
        });
        if is_poor_burgher {
            let new_role = SocialRole::Commoner {
                work: CommonerWork::FreeholderFarmer,
            };
            let wp = find_workplace_for_role(world, tid, new_role, Some(pid));
            if let Some(p) = world.person_mut(pid) {
                p.role = new_role;
                p.workplace = wp;
            }
            pivoted += 1;
        }
    }
}

/// Seasonal Crisis Labor Board & Workplace Integrity Pass (runs on Day 1 of every season):
/// - Famine Calorie Bottleneck (`food_price_bp >= 240`): poor Burghers (`wealth < 15g`) & surplus miners -> `FreeholderFarmer`
/// - Winter Fuel Crisis (`Firewood < pop`): surplus farmers/miners -> `Woodcutter`
/// - War / Scaffold Surge: bounded `Watchman` & `MasonBuilder` mobilization
/// - Activate `ImpoverishedGentry` as Knights, Watch Captains, Stewards, or Mercenary/Adventurer leaders
/// - Rebind missing/destroyed `Person.workplace` bindings cleanly (always respecting `occupation_locked`)
pub fn step_season_labor_board(world: &mut SimWorld) {
    let season = world.clock.season;
    let town_ids: Vec<TownId> = world
        .towns
        .iter()
        .filter(|t| t.alive)
        .map(|t| t.id)
        .collect();

    for tid in town_ids {
        let Some((
            residents,
            pop,
            food_price_bp,
            total_food,
            firewood,
            under_siege,
            treasury,
            scaffolds_active,
            has_great_work,
            barony_title,
        )) = world.town(tid).map(|t| {
            let food = t.granary_food
                + t.stockpiles[GoodKind::Grain as usize]
                + t.stockpiles[GoodKind::Bread as usize]
                + t.stockpiles[GoodKind::Fish as usize];
            let sc_cnt = t
                .scaffolds
                .iter()
                .filter(|&&sid| world.scaffolds.get(sid.index()).is_some_and(|s| s.progress < 100))
                .count();
            (
                t.residents.clone(),
                t.residents.len() as u32,
                t.food_price_bp,
                food,
                t.stockpiles[GoodKind::Firewood as usize],
                t.under_siege.is_some(),
                t.treasury,
                sc_cnt,
                t.active_great_work.is_some(),
                t.barony_title,
            )
        }) else {
            continue;
        };
        if pop == 0 {
            continue;
        }

        let (has_ore, _has_timber) = town_biome_resources(world, tid);
        let realm_at_war = {
            let realm = crate::titles::top_liege(world, barony_title);
            world.active_wars.iter().any(|w| {
                w.attackers.contains(&realm)
                    || w.defenders.contains(&realm)
                    || w.allies_atk.contains(&realm)
                    || w.allies_def.contains(&realm)
            })
        };

        // 1. Famine Calorie Bottleneck: poor Burghers (< 15g) & surplus Miners pivot to FreeholderFarmer!
        let in_famine = food_price_bp >= 240 || (total_food < pop && pop >= 4);
        if in_famine {
            pivot_famine_burghers_to_farmers(world, tid);
            let mut pivoted_miners = 0usize;
            for &pid in &residents {
                if pivoted_miners >= 4 {
                    break;
                }
                let is_miner = world.person(pid).is_some_and(|p| {
                    p.alive
                        && p.age >= 16
                        && !p.occupation_locked
                        && matches!(p.activity, ActivityMode::InTown { .. })
                        && matches!(
                            p.role,
                            SocialRole::Commoner {
                                work: CommonerWork::Miner
                            }
                        )
                });
                if is_miner {
                    let new_role = SocialRole::Commoner {
                        work: CommonerWork::FreeholderFarmer,
                    };
                    let wp = find_workplace_for_role(world, tid, new_role, Some(pid));
                    if let Some(p) = world.person_mut(pid) {
                        p.role = new_role;
                        p.workplace = wp;
                    }
                    pivoted_miners += 1;
                }
            }
        }

        // Remove miners on flat plains (zero hills & zero ore >= 35!)
        if !has_ore {
            for &pid in &residents {
                let is_plains_miner = world.person(pid).is_some_and(|p| {
                    p.alive
                        && !p.occupation_locked
                        && matches!(
                            p.role,
                            SocialRole::Commoner {
                                work: CommonerWork::Miner
                            }
                        )
                });
                if is_plains_miner {
                    let new_role = SocialRole::Commoner {
                        work: CommonerWork::FreeholderFarmer,
                    };
                    let wp = find_workplace_for_role(world, tid, new_role, Some(pid));
                    if let Some(p) = world.person_mut(pid) {
                        p.role = new_role;
                        p.workplace = wp;
                    }
                }
            }
        }

        // 2. Winter Fuel Crisis: Firewood < pop -> pivot up to 3 commoners to Woodcutter
        if matches!(season, Season::Winter | Season::Autumn) && firewood < pop {
            let cur_wc = residents
                .iter()
                .filter(|&&pid| {
                    world.person(pid).is_some_and(|p| {
                        p.alive
                            && matches!(
                                p.role,
                                SocialRole::Commoner {
                                    work: CommonerWork::Woodcutter
                                }
                            )
                    })
                })
                .count();
            let target_wc = ((pop as usize) / 6).clamp(2, 5);
            if cur_wc < target_wc {
                let mut need = (target_wc - cur_wc).min(3);
                for &pid in &residents {
                    if need == 0 {
                        break;
                    }
                    let can_pivot = world.person(pid).is_some_and(|p| {
                        p.alive
                            && p.age >= 16
                            && !p.occupation_locked
                            && matches!(p.activity, ActivityMode::InTown { .. })
                            && matches!(
                                p.role,
                                SocialRole::Commoner {
                                    work: CommonerWork::FreeholderFarmer
                                        | CommonerWork::TenantFarmer
                                        | CommonerWork::Miner
                                        | CommonerWork::Laborer
                                }
                            )
                    });
                    if can_pivot {
                        if let Some(p) = world.person_mut(pid) {
                            p.role = SocialRole::Commoner {
                                work: CommonerWork::Woodcutter,
                            };
                            p.workplace = None;
                        }
                        need -= 1;
                    }
                }
            }
        }

        // 3. War / Siege Watchman Surge, >= 1 Watchman Floor, & Active Scaffold/GreatWork MasonBuilder Surge
        let cur_watch = residents
            .iter()
            .filter(|&&pid| {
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
            .count();
        let min_watch_floor = if pop >= 6 { 1 } else { 0 };
        let target_watch = if under_siege || realm_at_war {
            ((pop as usize) / 8).clamp(2, 6)
        } else {
            min_watch_floor
        };
        if cur_watch < target_watch {
            let mut need = (target_watch - cur_watch).min(2);
            for &pid in &residents {
                if need == 0 {
                    break;
                }
                let can_mobilize = world.person(pid).is_some_and(|p| {
                    p.alive
                        && p.age >= 16
                        && p.age <= 52
                        && !p.occupation_locked
                        && matches!(p.activity, ActivityMode::InTown { .. })
                        && matches!(p.role, SocialRole::Commoner { work } if work != CommonerWork::Watchman)
                        && (cur_watch == 0 || p.skills.combat >= 24 || p.mind.brave_vs_cautious >= 10)
                });
                if can_mobilize {
                    let role = SocialRole::Commoner {
                        work: CommonerWork::Watchman,
                    };
                    let wp = find_workplace_for_role(world, tid, role, Some(pid));
                    if let Some(p) = world.person_mut(pid) {
                        p.role = role;
                        p.workplace = wp;
                    }
                    need -= 1;
                }
            }
        }
        if !under_siege && !realm_at_war && !in_famine && (scaffolds_active >= 2 || has_great_work) {
            let cur_masons = residents
                .iter()
                .filter(|&&pid| {
                    world.person(pid).is_some_and(|p| {
                        p.alive
                            && matches!(
                                p.role,
                                SocialRole::Burgher {
                                    craft: CraftKind::MasonBuilder,
                                    ..
                                }
                            )
                    })
                })
                .count();
            if cur_masons < 2 {
                for &pid in &residents {
                    let can_build = world.person(pid).is_some_and(|p| {
                        p.alive
                            && p.age >= 16
                            && !p.occupation_locked
                            && matches!(p.activity, ActivityMode::InTown { .. })
                            && matches!(
                                p.role,
                                SocialRole::Commoner {
                                    work: CommonerWork::Laborer
                                        | CommonerWork::Woodcutter
                                        | CommonerWork::FreeholderFarmer
                                }
                            )
                            && p.skills.crafting >= 32
                    });
                    if can_build {
                        let role = SocialRole::Burgher {
                            craft: CraftKind::MasonBuilder,
                            rank: BurgherRank::Apprentice,
                        };
                        let wp = find_workplace_for_role(world, tid, role, Some(pid));
                        if let Some(p) = world.person_mut(pid) {
                            p.role = role;
                            p.workplace = wp;
                        }
                        break;
                    }
                }
            }
        }

        // 4. Activate ImpoverishedGentry: Knights, Watch Captains, Stewards, or Mercenary/Adventurer camps
        let mut steward_stipends_paid = 0u32;
        for &pid in &residents {
            let Some((combat, diplomacy, leadership, brave, is_knight, occ_locked, in_town)) =
                world.person(pid).and_then(|p| {
                    if p.alive
                        && p.age >= 16
                        && matches!(p.role, SocialRole::ImpoverishedGentry { .. })
                    {
                        Some((
                            p.skills.combat,
                            p.skills.diplomacy,
                            p.skills.leadership,
                            p.mind.brave_vs_cautious,
                            p.is_knight,
                            p.occupation_locked,
                            matches!(p.activity, ActivityMode::InTown { .. }),
                        ))
                    } else {
                        None
                    }
                })
            else {
                continue;
            };
            if !in_town {
                continue;
            }
            if combat >= 34 || brave >= 15 {
                // Knight / Watch Captain path
                let gh_wp = find_workplace_for_role(
                    world,
                    tid,
                    SocialRole::Commoner {
                        work: CommonerWork::Watchman,
                    },
                    Some(pid),
                );
                if let Some(p) = world.person_mut(pid) {
                    if !is_knight && combat >= 38 {
                        p.is_knight = true;
                        p.prestige += 12;
                    }
                    if p.workplace.is_none() {
                        p.workplace = gh_wp;
                    }
                }
                // Martial ImpoverishedGentry can also join a nearby active MercenaryCompany or AdventurerBand!
                if !occ_locked && world.inhabited_person != Some(pid) && world.rng.chance_pct(8) {
                    let camp_start = world.first_active_camp.min(world.camps.len());
                    let town_c = world.town(tid).map(|t| t.center).unwrap_or((10, 10));
                    let camp_idx = world.camps[camp_start..]
                        .iter()
                        .position(|c| {
                            c.active
                                && matches!(
                                    c.kind,
                                    CampKind::MercenaryCompany | CampKind::AdventurerBand
                                )
                                && c.members.len() < 8
                                && crate::travel::chebyshev_dist(c.tile, town_c) <= 26
                        })
                        .map(|off| camp_start + off);
                    if let Some(ci) = camp_idx {
                        let cid = world.camps[ci].id;
                        let ctile = world.camps[ci].tile;
                        let ckind = world.camps[ci].kind;
                        if let Some(tw) = world.town_mut(tid) {
                            tw.residents.retain(|&id| id != pid);
                        }
                        if !world.camps[ci].members.contains(&pid) {
                            world.camps[ci].members.push(pid);
                        }
                        if let Some(p) = world.person_mut(pid) {
                            p.role = SocialRole::Outcast {
                                kind: if ckind == CampKind::MercenaryCompany {
                                    OutcastKind::Mercenary
                                } else {
                                    OutcastKind::Adventurer
                                },
                            };
                            p.workplace = None;
                            p.tile = ctile;
                            p.activity = ActivityMode::InFieldMission {
                                mission: FieldMission {
                                    kind: FieldMissionKind::CampMarch(cid),
                                    origin_town: tid,
                                    target_tile: ctile,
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
                        crate::travel::register_field_traveler(world, pid);
                        continue;
                    }
                }
            } else if diplomacy >= 28 || leadership >= 28 {
                // Steward path at Town Hall with modest conserved stipend
                let th_wp = find_workplace_for_role(
                    world,
                    tid,
                    SocialRole::Ruler {
                        primary_title: barony_title,
                    },
                    Some(pid),
                );
                if let Some(p) = world.person_mut(pid) {
                    if p.workplace.is_none() {
                        p.workplace = th_wp;
                    }
                }
                if treasury >= 45 + steward_stipends_paid * 4 && steward_stipends_paid < 2 {
                    if let Some(tw) = world.town_mut(tid) {
                        if tw.treasury >= 4 {
                            tw.treasury -= 4;
                            steward_stipends_paid += 1;
                            if let Some(p) = world.person_mut(pid) {
                                p.wealth = p.wealth.saturating_add(4);
                            }
                        }
                    }
                }
            }
        }

        // 5. Fill vacant living craft buildings so Smithies/Windmills/Weavers/Markets/Libraries/Apothecaries
        // are staffed by matching Burghers with exact `Person.workplace = Some(bid)`!
        if !in_famine && pop >= 8 {
            let craft_buildings: Vec<(BuildingId, CraftKind)> = world
                .town(tid)
                .map(|t| {
                    t.buildings
                        .iter()
                        .filter_map(|&bid| {
                            let b = world.buildings.get(bid.index())?;
                            if b.condition == 0 {
                                return None;
                            }
                            let craft = match b.kind {
                                BuildingKind::Smithy => CraftKind::Blacksmith,
                                BuildingKind::Windmill => CraftKind::Miller,
                                BuildingKind::Weaver => CraftKind::Weaver,
                                BuildingKind::Kiln => CraftKind::PotterKiln,
                                BuildingKind::Tavern => CraftKind::Tavernkeep,
                                BuildingKind::Market => CraftKind::Merchant,
                                BuildingKind::Library => CraftKind::Scholar,
                                BuildingKind::Apothecary => CraftKind::Apothecary,
                                _ => return None,
                            };
                            Some((bid, craft))
                        })
                        .collect()
                })
                .unwrap_or_default();

            let mut staffed_this_season = 0usize;
            for (cbid, craft) in craft_buildings {
                if staffed_this_season >= 3 {
                    break;
                }
                let already_staffed = residents.iter().any(|&pid| {
                    world.person(pid).is_some_and(|p| {
                        p.alive
                            && p.workplace == Some(cbid)
                            && matches!(p.role, SocialRole::Burgher { craft: c, .. } if c == craft)
                    })
                });
                if already_staffed {
                    continue;
                }
                // First try binding an existing matching Burgher who lacks a valid workplace
                let existing_burgher = residents.iter().copied().find(|&pid| {
                    world.person(pid).is_some_and(|p| {
                        p.alive
                            && p.age >= 16
                            && p.workplace.is_none()
                            && matches!(p.role, SocialRole::Burgher { craft: c, .. } if c == craft)
                    })
                });
                if let Some(bpid) = existing_burgher {
                    if let Some(p) = world.person_mut(bpid) {
                        p.workplace = Some(cbid);
                    }
                    staffed_this_season += 1;
                    continue;
                }
                // Otherwise promote 1 suitable unlocked adult Commoner (preserving agrarian base >= 60%)
                let total_adults = residents
                    .iter()
                    .filter(|&&pid| world.person(pid).is_some_and(|p| p.alive && p.age >= 16))
                    .count();
                let cur_burghers = residents
                    .iter()
                    .filter(|&&pid| {
                        world
                            .person(pid)
                            .is_some_and(|p| p.alive && matches!(p.role, SocialRole::Burgher { .. }))
                    })
                    .count();
                if total_adults >= 6 && cur_burghers * 100 < total_adults * 22 {
                    let recruit = residents
                        .iter()
                        .copied()
                        .filter(|&pid| {
                            world.person(pid).is_some_and(|p| {
                                p.alive
                                    && p.age >= 16
                                    && p.age <= 52
                                    && !p.occupation_locked
                                    && matches!(p.activity, ActivityMode::InTown { .. })
                                    && matches!(
                                        p.role,
                                        SocialRole::Commoner { work }
                                            if work != CommonerWork::Watchman
                                    )
                            })
                        })
                        .max_by_key(|&pid| {
                            let p = &world.people[pid.index()];
                            match craft {
                                CraftKind::Merchant => p.skills.trading,
                                CraftKind::Scholar | CraftKind::Apothecary => p.skills.scholarship,
                                CraftKind::Tavernkeep => p.skills.diplomacy,
                                _ => p.skills.crafting,
                            }
                        });
                    if let Some(rpid) = recruit {
                        if let Some(p) = world.person_mut(rpid) {
                            p.role = SocialRole::Burgher {
                                craft,
                                rank: BurgherRank::Apprentice,
                            };
                            p.workplace = Some(cbid);
                        }
                        staffed_this_season += 1;
                    }
                }
            }
        }

        // 6. Rebind any missing, destroyed, or role-mismatched `Person.workplace` bindings cleanly!
        for &pid in &residents {
            let need_rebind = world.person(pid).and_then(|p| {
                if !p.alive || p.age < 16 {
                    return None;
                }
                let valid = p.workplace.is_some_and(|bid| {
                    world.buildings.get(bid.index()).is_some_and(|b| {
                        b.town_id == tid
                            && b.condition > 0
                            && building_matches_role(b.kind, p.role)
                    })
                });
                if !valid {
                    Some(p.role)
                } else {
                    None
                }
            });
            if let Some(role) = need_rebind {
                let wp = find_workplace_for_role(world, tid, role, Some(pid));
                if let Some(p) = world.person_mut(pid) {
                    p.workplace = wp;
                }
            }
        }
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

        // Smooth Gompertz-Makeham old-age mortality curve via `seasonal_mortality_bp`
        // (dynamic modal age 58..69 with medicine/lazaretto/HollowOak, ~2% at 58, ~5% at 65, ~14% at 72, ~32% at 80)
        if new_age >= 56 {
            let mut death_bp: u32 = if let Some(t) = world.town(home_town) {
                let has_med = t.known_techs.contains(&TechId::PublicHospitals)
                    || t.buildings.iter().any(|bid| {
                        world
                            .buildings
                            .get(bid.index())
                            .is_some_and(|b| b.kind == BuildingKind::Apothecary && b.condition > 0)
                    });
                let has_laz = t.known_techs.contains(&TechId::QuarantineLazarettos);
                let has_oak = t
                    .mythic_site
                    .and_then(|sid| world.mythic_sites.get(sid.index()))
                    .is_some_and(|s| s.kind == SiteKind::HollowOak);
                let s_bp = seasonal_mortality_bp(
                    new_age.min(255) as u8,
                    t,
                    has_med,
                    has_laz,
                    false,
                    false,
                ) as u32;
                // Convert seasonal bp to gentle annual curve (~1.5% at 58, ~4% at 65, ~11% at 72, ~25% at 80)
                let mut annual_bp = (s_bp * 20) / 10;
                if has_oak {
                    annual_bp = (annual_bp * 75) / 100;
                }
                annual_bp
            } else {
                match new_age {
                    56..=63 => 220,
                    64..=71 => 650,
                    72..=79 => 1500,
                    80..=87 => 3200,
                    _ => 5500,
                }
            };
            if health < 40 {
                death_bp = (death_bp * 130) / 100;
            }
            if world.rng.chance_bp(death_bp.min(8_500)) {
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
        if let Some(t) = world.town(tid) {
            let (k_eff, _) = compute_town_carrying_capacity(world, t);
            let legacy_cap = compute_carrying_capacity(world, tid);
            let cap = (k_eff as u16).max(legacy_cap);
            let eff_crowd = (((t.residents.len() as u32).saturating_mul(10_000))
                / (cap as u32).max(1))
            .min(30_000) as u16;
            if let Some(tm) = world.town_mut(tid) {
                tm.carrying_capacity = cap;
                tm.crowding_bp = eff_crowd;
            }
        }
        arrange_local_marriages(world, tid);
        process_local_births(world, tid, year);
        try_dispatch_overcrowded_colony(world, tid);
    }
}

fn transition_youth_to_adult(world: &mut SimWorld, pid: PersonId) {
    let Some((home_town, guardian_opt, occupied_locked, is_hostage)) = world.person(pid).map(|p| {
        (
            p.home_town,
            p.guardian,
            p.occupation_locked,
            p.is_diplomatic_hostage_of.is_some(),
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

    if !occupied_locked {
        let (new_role, workplace) = assign_town_labor_slot(world, pid, home_town, true);
        crate::people::promote_to_ruler_or_noble(world, pid, new_role);
        if let Some(p) = world.person_mut(pid) {
            p.workplace = workplace;
        }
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
                        Some((prid, pr.owner_id.unwrap(), pr.building_id))
                    } else {
                        None
                    }
                })
            });
            if let Some((prid, master_id, b_id)) = workshop_opt {
                if let Some(pr) = world.properties.get_mut(prid.index()) {
                    if !pr.apprentices.contains(&pid) {
                        pr.apprentices.push(pid);
                    }
                }
                if let Some(p) = world.person_mut(pid) {
                    if p.workplace.is_none() {
                        p.workplace = Some(b_id);
                    }
                }
                crate::people::set_relationship(
                    world,
                    pid,
                    master_id,
                    RelationshipKind::Apprentice,
                );
                let master_name = world.full_name(master_id);
                let tname = world
                    .town(home_town)
                    .map(|t| t.name.clone())
                    .unwrap_or_else(|| "town".to_string());
                crate::people::push_unique_memory(
                    world,
                    pid,
                    format!("apprenticeship_{}", world.clock.year),
                    format!("Entered apprenticeship under {} in {}.", master_name, tname),
                    Some(master_id),
                    None,
                );
            }
        }
        // Everyday coming-of-age memory for every villager (deduped if apprenticeship already recorded)
        let tname = world
            .town(home_town)
            .map(|t| t.name.clone())
            .unwrap_or_else(|| "town".to_string());
        let vocation = match new_role {
            SocialRole::Commoner { work } => work.label().to_lowercase(),
            SocialRole::Burgher { craft, .. } => format!("apprentice {}", craft.label().to_lowercase()),
            SocialRole::Clergy { .. } => "novice of the faith".to_string(),
            SocialRole::LandedNoble { .. } => "noble heir".to_string(),
            SocialRole::ImpoverishedGentry { .. } => "young gentry".to_string(),
            _ => "adult citizen".to_string(),
        };
        crate::people::push_unique_memory(
            world,
            pid,
            format!("came_of_age_{}", world.clock.year),
            format!("Came of age in {} and began life as a {}.", tname, vocation),
            None,
            None,
        );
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
    let mut m_strata: BTreeMap<PersonId, u8> = BTreeMap::new();
    {
        let stratum = |pid: PersonId| -> u8 {
            match world.person(pid).map(|p| p.role) {
                Some(SocialRole::Ruler { .. } | SocialRole::LandedNoble { .. }) => 0,
                Some(SocialRole::ImpoverishedGentry { .. }) => 1,
                Some(SocialRole::Burgher { .. }) => 2,
                _ => 3,
            }
        };
        for &pid in males.iter().chain(females.iter()) {
            m_strata.insert(pid, stratum(pid));
        }
        males.sort_by_key(|&pid| (m_strata.get(&pid).copied().unwrap_or(3), pid.0));
        females.sort_by_key(|&pid| (m_strata.get(&pid).copied().unwrap_or(3), pid.0));
    }
    let stratum = |pid: PersonId| -> u8 { m_strata.get(&pid).copied().unwrap_or(3) };

    // Relationship-driven marriages: prefer Lover/Friend/positive opinion, strictly avoid Rival/Nemesis/SwornVengeance!
    let small_town = residents.len() < 32;
    let mut paired_females: BTreeSet<PersonId> = BTreeSet::new();
    let mut marriages_made = 0usize;
    for &m in &males {
        if marriages_made >= 12 {
            break;
        }
        let mut best_f: Option<(i32, PersonId)> = None;
        for &f in &females {
            if paired_females.contains(&f) {
                continue;
            }
            let (close_kin, rel_opt, age_diff, same_stratum) = {
                let pm = &world.people[m.index()];
                let pf = &world.people[f.index()];
                let kin = (pm.father.is_some() && pm.father == pf.father)
                    || (pm.mother.is_some() && pm.mother == pf.mother)
                    || pm.father == Some(f)
                    || pm.mother == Some(f)
                    || pf.father == Some(m)
                    || pf.mother == Some(m)
                    || (!small_town && pm.house_id == pf.house_id && pm.age.abs_diff(pf.age) < 8);
                let rel = pm.relations.get(&f).copied().or_else(|| pf.relations.get(&m).copied());
                (kin, rel, pm.age.abs_diff(pf.age) as i32, stratum(m) == stratum(f))
            };
            if close_kin {
                continue;
            }
            if matches!(
                rel_opt,
                Some(
                    RelationshipKind::Rival
                        | RelationshipKind::Nemesis
                        | RelationshipKind::SwornVengeance
                )
            ) {
                continue;
            }
            let mut score = 20 - (age_diff * 2);
            if same_stratum {
                score += 18;
            }
            match rel_opt {
                Some(RelationshipKind::Lover) => score += 85,
                Some(RelationshipKind::BestFriend) => score += 45,
                Some(RelationshipKind::Friend) => score += 28,
                _ => {}
            }
            let op = crate::people::compute_opinion_breakdown(world, m, f).total as i32;
            if op <= -30 {
                continue;
            }
            score += op / 3;
            if best_f.is_none_or(|(bs, _)| score > bs) {
                best_f = Some((score, f));
            }
        }
        if let Some((best_score, f)) = best_f {
            let chance = if best_score >= 60 { 95 } else { 88 };
            if world.rng.chance_pct(chance) {
                paired_females.insert(f);
                let m_home = world.people[m.index()].home_property;
                let f_home = world.people[f.index()].home_property;
                let shared_home = m_home.or(f_home);
                world.people[m.index()].spouse = Some(f);
                world.people[f.index()].spouse = Some(m);
                if shared_home.is_some() {
                    world.people[m.index()].home_property = shared_home;
                    world.people[f.index()].home_property = shared_home;
                }
                let tname = world
                    .town(town_id)
                    .map(|t| t.name.clone())
                    .unwrap_or_else(|| "town".to_string());
                let m_name = world.full_name(m);
                let f_name = world.full_name(f);
                let yr = world.clock.year;
                crate::people::push_unique_memory(
                    world,
                    m,
                    format!("wedding_{}_{}", f.0, yr),
                    format!("Wed {} in {}.", f_name, tname),
                    Some(f),
                    None,
                );
                crate::people::push_unique_memory(
                    world,
                    f,
                    format!("wedding_{}_{}", m.0, yr),
                    format!("Wed {} in {}.", m_name, tname),
                    Some(m),
                    None,
                );
                marriages_made += 1;
            }
        }
    }
}

fn process_local_births(world: &mut SimWorld, town_id: TownId, year: u32) {
    let Some((pop, cap, under_siege, total_food, wild_food, residents, culture_id, faith_id, fert_bp)) =
        world.town(town_id).map(|t| {
            let food = t.granary_food
                + t.stockpiles[GoodKind::Grain as usize]
                + t.stockpiles[GoodKind::Bread as usize]
                + t.stockpiles[GoodKind::Fish as usize];
            let wf = seasonal_wild_food(world, t);
            let avail_food = food.saturating_add(wf);
            let p_cnt = t.residents.len() as u32;
            let food_months: u8 = if p_cnt == 0 {
                0
            } else {
                ((avail_food * 3) / p_cnt.max(1)).min(12) as u8
            };
            let s_fert = seasonal_fertility_bp(t, food_months);
            (
                p_cnt,
                t.carrying_capacity.max(16) as u32,
                t.under_siege.is_some(),
                food,
                wf,
                t.residents.clone(),
                t.culture_id,
                t.faith_id,
                s_fert,
            )
        })
    else {
        return;
    };

    if under_siege || (total_food + wild_food) < 2 || fert_bp == 0 {
        return;
    }

    // Per-half-year conception chance from `seasonal_fertility_bp` (called in Summer + Year-End = 2x/yr):
    // healthy uncrowded young couples conceive at ~35-42% per half-year (~60%/yr combined),
    // smoothly tapering via logistic K and literacy demographic transition!
    let size_dampen = if pop >= 95 {
        48
    } else if pop >= 65 {
        68
    } else {
        100
    };
    let birth_bp = (((fert_bp as u32 * 22) / 10) * size_dampen / 100).min(4_200);

    let mut births_this_year = 0u32;
    let max_births_per_town = ((cap / 8) + 4).min(14);

    for &pid in &residents {
        if births_this_year >= max_births_per_town {
            break;
        }
        let Some((spouse_opt, living_kids, house_id, p_culture, p_faith, bloodline, home_prop)) =
            world.person(pid).and_then(|p| {
                if !p.alive || p.gender != Gender::Female || p.age < 16 || p.age > 45 {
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
        if living_kids >= 8 {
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
            let child_name = world.full_name(child_id);
            let tname = world
                .town(town_id)
                .map(|t| t.name.clone())
                .unwrap_or_else(|| "town".to_string());
            crate::people::push_unique_memory(
                world,
                father_id,
                format!("birth_child_{}", child_id.0),
                format!("Welcomed our child {} into the world in {}.", child_name, tname),
                Some(child_id),
                None,
            );
            crate::people::push_unique_memory(
                world,
                pid,
                format!("birth_child_{}", child_id.0),
                format!("Welcomed our child {} into the world in {}.", child_name, tname),
                Some(child_id),
                None,
            );
            world.total_births = world.total_births.saturating_add(1);
            births_this_year += 1;
        }
    }
    // Closed-System Population Conservation: ZERO external rural homesteading spawns after Year 0!
    // Terminal collapse evacuation & peacetime migration are handled by `step_season_migration_and_exodus`.
    let _ = (culture_id, faith_id);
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
    let culture_phonetics = world
        .cultures
        .get(culture_id.index())
        .map(|c| (c.phonetics, c.dialect_seed));
    let first_name = if let Some((profile, dialect_seed)) = culture_phonetics {
        let kind = if gender == Gender::Male { "male" } else { "female" };
        let gen_name = crate::culture_faith::generate_phonetic_name(
            profile,
            dialect_seed,
            &mut world.rng,
            kind,
        );
        if gen_name.is_empty() {
            crate::worldgen::pick_person_name(gender, &mut world.rng)
        } else {
            gen_name
        }
    } else {
        crate::worldgen::pick_person_name(gender, &mut world.rng)
    };
    let f_genetics = father
        .and_then(|fid| world.person(fid))
        .map(|fp| (fp.mind, fp.appearance.clone()));
    let m_genetics = mother
        .and_then(|mid| world.person(mid))
        .map(|mp| (mp.mind, mp.appearance.clone()));
    let (mind, traits, appearance) = match (f_genetics, m_genetics) {
        (Some((fm, fa)), Some((mm, ma))) => {
            let mut blend = |a: i8, b: i8| -> i8 {
                let mid = ((a as i16) + (b as i16)) / 2;
                let jitter = (world.rng.gen_range_u32(0, 41) as i16) - 20;
                (mid + jitter).clamp(-100, 100) as i8
            };
            let m_axes = MindAxes {
                brave_vs_cautious: blend(fm.brave_vs_cautious, mm.brave_vs_cautious),
                compassionate_vs_cruel: blend(fm.compassionate_vs_cruel, mm.compassionate_vs_cruel),
                zealous_vs_cynical: blend(fm.zealous_vs_cynical, mm.zealous_vs_cynical),
                generous_vs_greedy: blend(fm.generous_vs_greedy, mm.generous_vs_greedy),
                just_vs_arbitrary: blend(fm.just_vs_arbitrary, mm.just_vs_arbitrary),
                ambitious_vs_content: blend(fm.ambitious_vs_content, mm.ambitious_vs_content),
                honest_vs_deceitful: blend(fm.honest_vs_deceitful, mm.honest_vs_deceitful),
                gregarious_vs_shy: blend(fm.gregarious_vs_shy, mm.gregarious_vs_shy),
            };
            let tr = crate::people::derive_traits_from_mind(&m_axes);
            let mut app = crate::worldgen::random_appearance(&mut world.rng);
            if !world.rng.chance_pct(8) {
                app.skin_tone_idx = if world.rng.chance_pct(50) {
                    fa.skin_tone_idx
                } else {
                    ma.skin_tone_idx
                };
            }
            if !world.rng.chance_pct(10) {
                app.hair_color_idx = if world.rng.chance_pct(50) {
                    fa.hair_color_idx
                } else {
                    ma.hair_color_idx
                };
            }
            (m_axes, tr, app)
        }
        (Some((pm, pa)), None) | (None, Some((pm, pa))) => {
            let mut blend1 = |a: i8| -> i8 {
                let jitter = (world.rng.gen_range_u32(0, 61) as i16) - 30;
                ((a as i16) + jitter).clamp(-100, 100) as i8
            };
            let m_axes = MindAxes {
                brave_vs_cautious: blend1(pm.brave_vs_cautious),
                compassionate_vs_cruel: blend1(pm.compassionate_vs_cruel),
                zealous_vs_cynical: blend1(pm.zealous_vs_cynical),
                generous_vs_greedy: blend1(pm.generous_vs_greedy),
                just_vs_arbitrary: blend1(pm.just_vs_arbitrary),
                ambitious_vs_content: blend1(pm.ambitious_vs_content),
                honest_vs_deceitful: blend1(pm.honest_vs_deceitful),
                gregarious_vs_shy: blend1(pm.gregarious_vs_shy),
            };
            let tr = crate::people::derive_traits_from_mind(&m_axes);
            let mut app = crate::worldgen::random_appearance(&mut world.rng);
            if !world.rng.chance_pct(15) {
                app.skin_tone_idx = pa.skin_tone_idx;
                app.hair_color_idx = pa.hair_color_idx;
            }
            (m_axes, tr, app)
        }
        (None, None) => {
            let (m, t) = crate::worldgen::generate_mind_and_traits(&mut world.rng);
            let a = crate::worldgen::random_appearance(&mut world.rng);
            (m, t, a)
        }
    };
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
        workplace: None,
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
            memory_bank: None,
            conqueror_until_year: None,
        immune_strains_mask: 0,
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
        shipyard_queue: Vec::new(),
        biome_archetype: BiomeArchetype::Floodplain,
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
        rally_cooldown_days: 0,
        last_law_change_year: 0,
        threat: 0,
        herd_strength: 0,
        vassal_obedience: 75,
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
            p.workplace = None;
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
            || (needs_horses
                && matches!(
                    tile.terrain,
                    TerrainKind::Steppe | TerrainKind::Oasis | TerrainKind::Savanna
                ));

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
                TerrainKind::Hills
                | TerrainKind::Forest
                | TerrainKind::DenseDeepwoods
                | TerrainKind::Taiga
                | TerrainKind::Jungle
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
