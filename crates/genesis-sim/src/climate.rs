//! Multi-year climate cycles, strictly season-locked weather, and biome hazards.
//! Owned in Wave 2B by `sim-world`.
//!
//! Guarantees ZERO weather/season mismatches (`WeatherKind::is_valid_for_season` ALWAYS holds).

use crate::id::TownId;
use crate::rng::SimRng;
use crate::types::*;
use crate::world::SimWorld;

/// Picks a deterministic weather condition strictly locked to `season`.
pub fn weather_for_season(cycle: ClimateCycle, season: Season, rng: &mut SimRng) -> WeatherKind {
    let roll = rng.gen_range_u32(0, 100);
    let w = match season {
        Season::Spring => match cycle {
            ClimateCycle::BountifulEra => {
                if roll < 58 {
                    WeatherKind::SpringRain
                } else {
                    WeatherKind::Clear
                }
            }
            ClimateCycle::GreatDrought => {
                if roll < 18 {
                    WeatherKind::SpringRain
                } else {
                    WeatherKind::Clear
                }
            }
            ClimateCycle::Mild | ClimateCycle::LittleIceAge => {
                if roll < 44 {
                    WeatherKind::SpringRain
                } else {
                    WeatherKind::Clear
                }
            }
        },
        Season::Summer => match cycle {
            ClimateCycle::GreatDrought => {
                if roll < 68 {
                    WeatherKind::DroughtHeat
                } else if roll < 82 {
                    WeatherKind::Clear
                } else {
                    WeatherKind::SummerStorm
                }
            }
            ClimateCycle::BountifulEra => {
                if roll < 22 {
                    WeatherKind::SummerStorm
                } else {
                    WeatherKind::Clear
                }
            }
            ClimateCycle::Mild | ClimateCycle::LittleIceAge => {
                if roll < 26 {
                    WeatherKind::SummerStorm
                } else if roll < 36 {
                    WeatherKind::DroughtHeat
                } else {
                    WeatherKind::Clear
                }
            }
        },
        Season::Autumn => match cycle {
            ClimateCycle::GreatDrought => {
                if roll < 45 {
                    WeatherKind::DroughtHeat
                } else if roll < 68 {
                    WeatherKind::AutumnGale
                } else {
                    WeatherKind::Clear
                }
            }
            _ => {
                if roll < 44 {
                    WeatherKind::AutumnGale
                } else {
                    WeatherKind::Clear
                }
            }
        },
        Season::Winter => match cycle {
            ClimateCycle::LittleIceAge => {
                if roll < 52 {
                    WeatherKind::Blizzard
                } else if roll < 88 {
                    WeatherKind::WinterSnow
                } else {
                    WeatherKind::Clear
                }
            }
            ClimateCycle::BountifulEra => {
                if roll < 12 {
                    WeatherKind::Blizzard
                } else if roll < 55 {
                    WeatherKind::WinterSnow
                } else {
                    WeatherKind::Clear
                }
            }
            ClimateCycle::Mild | ClimateCycle::GreatDrought => {
                if roll < 26 {
                    WeatherKind::Blizzard
                } else if roll < 76 {
                    WeatherKind::WinterSnow
                } else {
                    WeatherKind::Clear
                }
            }
        },
    };
    debug_assert!(w.is_valid_for_season(season));
    w
}

/// Returns a town's seasonal harvest multiplier in basis points (`10_000 = 1.00x`),
/// accounting for `ClimateCycle`, local `WeatherKind`, and Mythic climate shields
/// (`SiteKind::GlassSpire` & `ArtifactKind::HeartOfTheHearthStone`).
pub fn seasonal_harvest_multiplier_bp(world: &SimWorld, town_id: TownId) -> u32 {
    if world.clock.season == Season::Winter {
        return 0;
    }
    let Some(town) = world.town(town_id) else {
        return 10_000;
    };
    let shielded = town_has_climate_shield(world, town_id);

    let mut mult: i32 = match world.climate.cycle {
        ClimateCycle::Mild => 10_000,
        ClimateCycle::BountifulEra => 12_500,
        ClimateCycle::GreatDrought => {
            if shielded {
                9_400
            } else {
                6_200
            }
        }
        ClimateCycle::LittleIceAge => {
            if shielded {
                9_200
            } else {
                7_200
            }
        }
    };

    match town.weather {
        WeatherKind::SpringRain => mult += 1_000,
        WeatherKind::DroughtHeat => {
            if !shielded {
                mult -= 1_400;
            }
        }
        WeatherKind::SummerStorm | WeatherKind::AutumnGale => mult -= 500,
        _ => {}
    }

    // Hollow Oak & Bough of the World-Tree boost local fertility/crops (+20%)
    if town
        .mythic_site
        .and_then(|sid| world.mythic_sites.get(sid.index()))
        .is_some_and(|s| s.kind == SiteKind::HollowOak)
    {
        mult += 2_000;
    }
    if town_holds_artifact(world, town_id, ArtifactKind::BoughOfTheWorldTree) {
        mult += 2_000;
    }

    mult.clamp(3_500, 16_000) as u32
}

pub fn town_has_climate_shield(world: &SimWorld, town_id: TownId) -> bool {
    let has_spire = world
        .town(town_id)
        .and_then(|t| t.mythic_site)
        .and_then(|sid| world.mythic_sites.get(sid.index()))
        .is_some_and(|s| s.kind == SiteKind::GlassSpire);
    has_spire || town_holds_artifact(world, town_id, ArtifactKind::HeartOfTheHearthStone)
}

pub fn town_holds_artifact(world: &SimWorld, town_id: TownId, kind: ArtifactKind) -> bool {
    let Some(town) = world.town(town_id) else {
        return false;
    };
    world.artifacts.iter().any(|a| {
        a.kind == kind
            && a.owner_id.is_some_and(|owner| {
                town.residents.contains(&owner)
                    || world
                        .title(town.barony_title)
                        .is_some_and(|t| t.holder == Some(owner))
            })
    })
}

/// Seasonal climate tick: refreshes strictly season-locked weather globally and per town,
/// resolves biome hazards (floods, coastal storms, mountain avalanches, winter predators),
/// and drifts deer herds gently across walkable tiles.
pub fn step_season_climate(world: &mut SimWorld) {
    let season = world.clock.season;
    let cycle = world.climate.cycle;

    let global_w = weather_for_season(cycle, season, &mut world.rng);
    world.climate.global_weather = global_w;
    world.climate.active_hazards.clear();

    // Update every town's weather (always strictly valid for current season!)
    let town_ids: Vec<TownId> = world.towns.iter().map(|t| t.id).collect();
    for tid in &town_ids {
        let local_w = if world.rng.chance_pct(65) {
            global_w
        } else {
            weather_for_season(cycle, season, &mut world.rng)
        };
        if let Some(t) = world.town_mut(*tid) {
            t.weather = local_w;
        }
    }

    // Roll biome-matched seasonal hazards
    for tid in town_ids {
        let Some((alive, center, has_ocean, levees, canals, wall_tier, has_cartography, has_beacon, has_drain_marsh)) =
            world.town(tid).map(|t| {
                let has_beacon = t
                    .mythic_site
                    .and_then(|sid| world.mythic_sites.get(sid.index()))
                    .is_some_and(|s| s.kind == SiteKind::EternalBeacon);
                (
                    t.alive,
                    t.center,
                    t.has_ocean_access,
                    t.levees_count,
                    t.canals_count,
                    t.wall_tier,
                    t.known_techs.contains(&TechId::Cartography),
                    has_beacon,
                    t.completed_great_works.contains(&GreatWorkKind::DrainMarsh),
                )
            })
        else {
            continue;
        };
        if !alive {
            continue;
        }
        let region_id = world.tile(center.0, center.1).region_id;
        let terrain = world.tile(center.0, center.1).terrain;

        // 1. River Floods (Spring/Autumn on floodplains/marsh or riverbanks)
        let near_river = matches!(terrain, TerrainKind::FertileFloodplain | TerrainKind::Marsh)
            || has_nearby_terrain(world, center, TerrainKind::River, 3);
        if matches!(season, Season::Spring | Season::Autumn)
            && near_river
            && world.rng.chance_pct(if cycle == ClimateCycle::GreatDrought { 4 } else { 14 })
        {
            let mut severity = world.rng.gen_range_u32(30, 80) as i32;
            if levees > 0 {
                severity -= 35;
            }
            if canals > 0 {
                severity -= 15;
            }
            if has_drain_marsh {
                severity -= 20;
            }
            if severity > 15 {
                let sev = severity.clamp(15, 95) as u8;
                world.climate.active_hazards.push(SeasonHazard {
                    kind: HazardKind::RiverFlood,
                    region_id,
                    town_id: Some(tid),
                    severity: sev,
                    days_remaining: DAYS_PER_SEASON,
                });
                if let Some(t) = world.town_mut(tid) {
                    let grain_loss = (t.stockpiles[GoodKind::Grain as usize] * (sev as u32)) / 260;
                    t.stockpiles[GoodKind::Grain as usize] =
                        t.stockpiles[GoodKind::Grain as usize].saturating_sub(grain_loss);
                    t.unrest = t.unrest.saturating_add(sev / 18).min(100);
                }
                // Floods enrich local soil fertility!
                for dy in -2i32..=2 {
                    for dx in -2i32..=2 {
                        let nx = center.0 as i32 + dx;
                        let ny = center.1 as i32 + dy;
                        if world.in_bounds(nx, ny) {
                            let tile = world.tile_mut(nx as u16, ny as u16);
                            if !tile.terrain.is_water() {
                                tile.fertility = tile.fertility.saturating_add(3).min(100);
                            }
                        }
                    }
                }
            }
        }

        // 2. Coastal Storms (Autumn/Winter on coastal ocean towns)
        if matches!(season, Season::Autumn | Season::Winter)
            && has_ocean
            && world.rng.chance_pct(16)
        {
            let mut severity = world.rng.gen_range_u32(30, 85) as i32;
            if has_beacon {
                severity -= 50; // Eternal Beacon shields friendly coastal waters!
            }
            if has_cartography {
                severity -= 22;
            }
            if severity > 18 {
                let sev = severity.clamp(18, 95) as u8;
                world.climate.active_hazards.push(SeasonHazard {
                    kind: HazardKind::CoastalStorm,
                    region_id,
                    town_id: Some(tid),
                    severity: sev,
                    days_remaining: DAYS_PER_SEASON,
                });
                // Lightly damage unshielded ships owned by this town at sea
                let dmg = (sev / 6).max(4);
                for ship in &mut world.ships {
                    if ship.active && ship.owner_town == Some(tid) {
                        ship.hull = ship.hull.saturating_sub(dmg).max(12);
                    }
                }
                if let Some(t) = world.town_mut(tid) {
                    let fish_loss = (t.stockpiles[GoodKind::Fish as usize] * 25) / 100;
                    t.stockpiles[GoodKind::Fish as usize] =
                        t.stockpiles[GoodKind::Fish as usize].saturating_sub(fish_loss);
                }
            }
        }

        // 3. Winter Mountain Pass Avalanches
        let near_mountain = matches!(terrain, TerrainKind::Hills | TerrainKind::MountainPass)
            || has_nearby_terrain(world, center, TerrainKind::MountainPass, 6)
            || has_nearby_terrain(world, center, TerrainKind::Mountain, 4);
        if season == Season::Winter && near_mountain && world.rng.chance_pct(18) {
            let sev = world.rng.gen_range_u32(25, 75) as u8;
            world.climate.active_hazards.push(SeasonHazard {
                kind: HazardKind::MountainAvalanche,
                region_id,
                town_id: Some(tid),
                severity: sev,
                days_remaining: DAYS_PER_SEASON,
            });
            if let Some(t) = world.town_mut(tid) {
                t.unrest = t.unrest.saturating_add(sev / 22).min(100);
            }
        }

        // 4. Winter Predator Packs (Deepwoods/Forest/Tundra frontier towns)
        let wild_frontier = matches!(
            terrain,
            TerrainKind::Forest | TerrainKind::DenseDeepwoods | TerrainKind::Tundra
        );
        if season == Season::Winter && wild_frontier && wall_tier == 0 && world.rng.chance_pct(18) {
            let sev = world.rng.gen_range_u32(20, 60) as u8;
            world.climate.active_hazards.push(SeasonHazard {
                kind: HazardKind::WinterPredators,
                region_id,
                town_id: Some(tid),
                severity: sev,
                days_remaining: DAYS_PER_SEASON,
            });
            if let Some(t) = world.town_mut(tid) {
                t.livestock_head = t.livestock_head.saturating_sub(2);
                t.unrest = t.unrest.saturating_add(3).min(100);
            }
        }
    }

    // Seasonal grass regrowth on light footpaths (high-traffic/cobble/paved roads endure!)
    if season != Season::Winter && world.road_wear.len() == world.tiles.len() {
        let decay = if season == Season::Spring { 4u8 } else { 2u8 };
        for i in 0..world.road_wear.len() {
            if matches!(world.tiles[i].road, RoadTier::None | RoadTier::Dirt)
                && world.road_wear[i] > 0
            {
                world.road_wear[i] = world.road_wear[i].saturating_sub(decay);
                world.tiles[i].road_traffic = world.tiles[i].road_traffic.saturating_sub(1);
                if world.road_wear[i] == 0
                    && world.tiles[i].road == RoadTier::Dirt
                    && world.tiles[i].road_traffic == 0
                    && world.tiles[i].bridge == BridgeMaterial::None
                {
                    world.tiles[i].road = RoadTier::None;
                }
            }
        }
    }

    // Gently roam deer herds across nearby walkable tiles (never onto water!)
    let herd_count = world.deer_herds.len();
    for i in 0..herd_count {
        let cur = world.deer_herds[i].tile;
        world.deer_herds[i].prev_tile = cur;
        let dx = world.rng.gen_inclusive_i32(-2, 2);
        let dy = world.rng.gen_inclusive_i32(-2, 2);
        let nx = cur.0 as i32 + dx;
        let ny = cur.1 as i32 + dy;
        if world.in_bounds(nx, ny)
            && crate::topology::is_passable_on_foot(world, nx as u16, ny as u16)
            && world.tile(nx as u16, ny as u16).building.is_none()
        {
            world.deer_herds[i].tile = (nx as u16, ny as u16);
        }
    }
}

/// Annual multi-year `ClimateCycle` oscillation (5-10 year eras).
pub fn step_year_climate(world: &mut SimWorld) {
    if world.climate.cycle_years_remaining > 1 {
        world.climate.cycle_years_remaining -= 1;
        return;
    }

    let prev = world.climate.cycle;
    let roll = world.rng.gen_range_u32(0, 100);
    let next = match prev {
        ClimateCycle::Mild => {
            if roll < 36 {
                ClimateCycle::BountifulEra
            } else if roll < 62 {
                ClimateCycle::GreatDrought
            } else if roll < 86 {
                ClimateCycle::LittleIceAge
            } else {
                ClimateCycle::Mild
            }
        }
        ClimateCycle::BountifulEra | ClimateCycle::GreatDrought | ClimateCycle::LittleIceAge => {
            if roll < 72 {
                ClimateCycle::Mild
            } else if roll < 84 {
                ClimateCycle::BountifulEra
            } else if roll < 92 {
                ClimateCycle::GreatDrought
            } else {
                ClimateCycle::LittleIceAge
            }
        }
    };

    world.climate.cycle = next;
    world.climate.cycle_years_remaining = world.rng.gen_range_u32(5, 11) as u16; // 5..=10 yrs

    if next != prev && next != ClimateCycle::Mild {
        let (headline, why) = match next {
            ClimateCycle::BountifulEra => (
                "A Bountiful Era of warm rains begins".to_string(),
                "Mild winters and gentle rains promise overflowing granaries for years to come."
                    .to_string(),
            ),
            ClimateCycle::GreatDrought => (
                "A Great Drought parches the realms".to_string(),
                "Scorching skies wither harvests and test every town's cisterns and granaries."
                    .to_string(),
            ),
            ClimateCycle::LittleIceAge => (
                "A Little Ice Age descends upon the world".to_string(),
                "Bitter frosts shorten growing seasons and make winter firewood precious."
                    .to_string(),
            ),
            ClimateCycle::Mild => return,
        };
        crate::chronicle::log_chronicle(
            world,
            ChronicleCategory::Climate,
            true,
            headline,
            why,
            None,
            None,
            Vec::new(),
            None,
        );
    }

    // Re-sync weather to current season after cycle shift (always valid for Spring!).
    let season = world.clock.season;
    let w = weather_for_season(world.climate.cycle, season, &mut world.rng);
    world.climate.global_weather = w;
    for town in &mut world.towns {
        if town.alive && !town.weather.is_valid_for_season(season) {
            town.weather = w;
        }
    }
}

fn has_nearby_terrain(world: &SimWorld, center: (u16, u16), kind: TerrainKind, radius: i32) -> bool {
    for dy in -radius..=radius {
        for dx in -radius..=radius {
            let nx = center.0 as i32 + dx;
            let ny = center.1 as i32 + dy;
            if world.in_bounds(nx, ny) && world.tile(nx as u16, ny as u16).terrain == kind {
                return true;
            }
        }
    }
    false
}
