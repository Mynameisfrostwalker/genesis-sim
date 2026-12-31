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
    let terrain = world.tile(town.center.0, town.center.1).terrain;
    let lat_pct = ((town.center.1 as i32) * 100) / (world.height.max(1) as i32);
    let is_north_or_high = lat_pct <= 35
        || matches!(
            terrain,
            TerrainKind::Tundra | TerrainKind::Taiga | TerrainKind::Hills | TerrainKind::MountainPass
        );
    let is_south_or_arid = lat_pct >= 62
        || matches!(
            terrain,
            TerrainKind::Savanna | TerrainKind::Steppe | TerrainKind::Desert
        );

    let mut mult: i32 = match world.climate.cycle {
        ClimateCycle::Mild => 10_000,
        ClimateCycle::BountifulEra => 12_500,
        ClimateCycle::GreatDrought => {
            if shielded {
                9_400
            } else if is_south_or_arid {
                4_800 // Great Drought scorches south/steppe/savanna hardest!
            } else if matches!(terrain, TerrainKind::FertileFloodplain | TerrainKind::Jungle | TerrainKind::Taiga) {
                7_400
            } else {
                6_200
            }
        }
        ClimateCycle::LittleIceAge => {
            if shielded {
                9_200
            } else if is_north_or_high {
                5_400 // Little Ice Age hits north/highlands hardest!
            } else if lat_pct >= 65 {
                8_200
            } else {
                7_200
            }
        }
    };

    match town.weather {
        WeatherKind::SpringRain => {
            mult += if terrain == TerrainKind::Jungle { 1_500 } else { 1_000 };
        }
        WeatherKind::DroughtHeat => {
            if !shielded {
                mult -= if terrain == TerrainKind::Savanna { 2_200 } else { 1_400 };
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
        let wet_spring = season == Season::Spring
            && (world.town(tid).is_some_and(|t| t.weather == WeatherKind::SpringRain)
                || cycle == ClimateCycle::BountifulEra);
        let flood_chance = if cycle == ClimateCycle::GreatDrought {
            4
        } else if wet_spring {
            24
        } else {
            14
        };
        if matches!(season, Season::Spring | Season::Autumn)
            && near_river
            && world.rng.chance_pct(flood_chance)
        {
            let has_canal_locks = world
                .town(tid)
                .is_some_and(|t| t.known_techs.contains(&TechId::CanalLocksAndDikes));
            let mut severity = world.rng.gen_range_u32(30, 80) as i32;
            if levees > 0 {
                severity -= 35;
            }
            if has_canal_locks {
                severity -= 45; // Canal Locks & Dikes prevent flood devastation!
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
                if sev >= 45 {
                    let tname = world.town(tid).map(|t| t.name.clone()).unwrap_or_default();
                    crate::chronicle::log_chronicle(
                        world,
                        crate::types::ChronicleCategory::Climate,
                        false,
                        format!("River flooding swept through the lowlands of {}", tname),
                        "Why: Seasonal snowmelt and heavy rain overflowed local riverbanks.".to_string(),
                        Some(tid),
                        Some(center),
                        Vec::new(),
                        None,
                    );
                }
                if let Some(t) = world.town_mut(tid) {
                    let grain_loss = (t.stockpiles[GoodKind::Grain as usize] * (sev as u32)) / 260;
                    t.stockpiles[GoodKind::Grain as usize] =
                        t.stockpiles[GoodKind::Grain as usize].saturating_sub(grain_loss);
                    t.unrest = t.unrest.saturating_add(sev / 18).min(100);
                }
                // Wet Spring floods risk damaging un-leveed FertileFloodplain buildings while refreshing soil!
                if season == Season::Spring && levees == 0 {
                    let b_ids: Vec<crate::id::BuildingId> = world
                        .town(tid)
                        .map(|t| t.buildings.clone())
                        .unwrap_or_default();
                    let dmg = (14 + sev / 5).min(30);
                    for bid in b_ids {
                        let Some((b_tile, b_kind)) = world
                            .buildings
                            .get(bid.index())
                            .map(|b| (b.tile, b.kind))
                        else {
                            continue;
                        };
                        let bt = *world.tile(b_tile.0, b_tile.1);
                        if bt.terrain == TerrainKind::FertileFloodplain && !bt.has_levee {
                            if b_kind == BuildingKind::FarmPlot {
                                if let Some(b) = world.buildings.get_mut(bid.index()) {
                                    b.soil_health = b.soil_health.saturating_add(8).min(100);
                                }
                            } else if !matches!(
                                b_kind,
                                BuildingKind::TownHall | BuildingKind::Temple | BuildingKind::Dock
                            ) && world.rng.chance_pct(45)
                            {
                                if let Some(b) = world.buildings.get_mut(bid.index()) {
                                    b.condition = b.condition.saturating_sub(dmg).max(20);
                                }
                            }
                        }
                    }
                }
                // Floods enrich local soil fertility!
                for dy in -2i32..=2 {
                    for dx in -2i32..=2 {
                        let nx = center.0 as i32 + dx;
                        let ny = center.1 as i32 + dy;
                        if world.in_bounds(nx, ny) {
                            let tile = world.tile_mut(nx as u16, ny as u16);
                            if !tile.terrain.is_water() {
                                tile.fertility = tile.fertility.saturating_add(4).min(100);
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
                if sev >= 45 {
                    let tname = world.town(tid).map(|t| t.name.clone()).unwrap_or_default();
                    crate::chronicle::log_chronicle(
                        world,
                        crate::types::ChronicleCategory::Climate,
                        false,
                        format!("A violent coastal gale battered the harbour of {}", tname),
                        "Why: Autumn and winter sea storms pounded exposed piers and shipping.".to_string(),
                        Some(tid),
                        Some(center),
                        Vec::new(),
                        None,
                    );
                }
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

        // 4. Winter Predator Packs (Deepwoods/Forest/Taiga/Tundra frontier towns)
        let wild_frontier = matches!(
            terrain,
            TerrainKind::Forest
                | TerrainKind::DenseDeepwoods
                | TerrainKind::Taiga
                | TerrainKind::Tundra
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

    // Annual Spring grass regrowth on light footpaths (avoids 3x full-grid scans/yr!)
    if season == Season::Spring && world.road_wear.len() == world.tiles.len() {
        let decay = 5u8;
        for (chunk_idx, chunk) in world.road_wear.chunks_mut(64).enumerate() {
            if chunk.iter().all(|&v| v == 0) {
                continue;
            }
            let base = chunk_idx * 64;
            for (off, wv) in chunk.iter_mut().enumerate() {
                if *wv > 0 {
                    let i = base + off;
                    if matches!(world.tiles[i].road, RoadTier::None | RoadTier::Dirt) {
                        *wv = wv.saturating_sub(decay);
                        world.tiles[i].road_traffic =
                            world.tiles[i].road_traffic.saturating_sub(1);
                        if *wv == 0
                            && world.tiles[i].road == RoadTier::Dirt
                            && world.tiles[i].road_traffic == 0
                            && world.tiles[i].bridge == BridgeMaterial::None
                        {
                            world.tiles[i].road = RoadTier::None;
                        }
                    }
                }
            }
        }
    }

    // Seasonal biome-flavored wildlife migration & hunting pressure near dense towns (pop >= 40)
    let dense_towns: Vec<(TownId, (u16, u16))> = world
        .towns
        .iter()
        .filter(|t| t.alive && t.residents.len() >= 40)
        .map(|t| (t.id, t.center))
        .collect();
    let herd_count = world.deer_herds.len();
    for i in 0..herd_count {
        let cur = world.deer_herds[i].tile;
        world.deer_herds[i].prev_tile = cur;
        let cur_terrain = world.tile(cur.0, cur.1).terrain;

        // Check hunting pressure from nearby dense towns (<= 6 tiles)
        let nearby_dense = dense_towns.iter().find(|&&(_, tc)| {
            tc.0.abs_diff(cur.0).max(tc.1.abs_diff(cur.1)) <= 6
        });
        let (dx, dy) = if let Some(&(dtid, tc)) = nearby_dense {
            // Hunting pressure trims herd count, provides wild game food, and drives herd away!
            if world.deer_herds[i].count > 1 {
                world.deer_herds[i].count = world.deer_herds[i].count.saturating_sub(1);
                if let Some(dt) = world.town_mut(dtid) {
                    dt.stockpiles[GoodKind::Grain as usize] =
                        dt.stockpiles[GoodKind::Grain as usize].saturating_add(2);
                }
            }
            let away_x = (cur.0 as i32 - tc.0 as i32).signum() * 2;
            let away_y = (cur.1 as i32 - tc.1 as i32).signum() * 2;
            (
                away_x + world.rng.gen_inclusive_i32(-1, 1),
                away_y + world.rng.gen_inclusive_i32(-1, 1),
            )
        } else {
            // Quiet wildlands recover herd size in Spring/Summer
            let far_from_dense = dense_towns.iter().all(|&(_, tc)| {
                tc.0.abs_diff(cur.0).max(tc.1.abs_diff(cur.1)) > 10
            });
            if far_from_dense && matches!(season, Season::Spring | Season::Summer) {
                world.deer_herds[i].count = world.deer_herds[i].count.saturating_add(1).min(8);
            }
            // Seasonal biome-flavored migration (boreal/tundra herds drift south in Autumn/Winter, north in Spring/Summer)
            let lat_bias_y = match (season, cur_terrain) {
                (Season::Autumn | Season::Winter, TerrainKind::Tundra | TerrainKind::Taiga) => {
                    world.rng.gen_inclusive_i32(0, 2)
                }
                (Season::Spring | Season::Summer, TerrainKind::Plains | TerrainKind::Savanna | TerrainKind::Forest) => {
                    world.rng.gen_inclusive_i32(-2, 0)
                }
                _ => world.rng.gen_inclusive_i32(-2, 2),
            };
            (world.rng.gen_inclusive_i32(-2, 2), lat_bias_y)
        };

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

/// Annual multi-year `ClimateCycle` oscillation (5-10 year eras) & systemic Global Crises.
pub fn step_year_climate(world: &mut SimWorld) {
    // Evaluate systemic global crises (replaces blind `year % 15` dice rolls!)
    maybe_trigger_systemic_crisis(world);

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

/// Systemic Global Crises (replaces blind `year % 15` dice rolls):
/// 1. Crowded unsanitary trade hub -> Great Pestilence
/// 2. High `clerical_decadence` dominant faith -> Great Schism (targeting that faith's towns!)
/// 3. Era IV+ high-tax / high-autonomy towns with `Broadsheets`/`GuildCharters` -> Charter Wave
pub fn maybe_trigger_systemic_crisis(world: &mut SimWorld) {
    let year = world.clock.year;
    if year < 50 {
        return;
    }
    let recent_crisis = world.chronicle.iter().rev().take(120).any(|e| {
        e.major
            && year < e.year.saturating_add(45)
            && e.headline.starts_with("Global Crisis:")
    });
    if recent_crisis {
        return;
    }

    // 1. Systemic Great Pestilence: crowded unsanitary trade hub without PublicHospitals
    if world.plagues.iter().all(|p| !p.active) {
        let hub = world
            .towns
            .iter()
            .filter(|t| {
                if !t.alive || t.plague_id.is_some() || t.residents.len() < 28 {
                    return false;
                }
                let trade_hub = t.trade_trips_this_year.max(t.trade_trips_last_year) >= 3
                    || t.has_ocean_access;
                let has_hospitals = t.known_techs.contains(&TechId::PublicHospitals);
                let has_apoth = t.buildings.iter().any(|bid| {
                    world
                        .buildings
                        .get(bid.index())
                        .is_some_and(|b| b.kind == BuildingKind::Apothecary)
                });
                let unsanitary = t.granary_food < (t.residents.len() as u32) * 3
                    || !has_apoth
                    || (world.tile(t.center.0, t.center.1).terrain == TerrainKind::Jungle
                        && !t.known_techs.contains(&TechId::Herbalism));
                trade_hub && !has_hospitals && unsanitary
            })
            .max_by_key(|t| t.residents.len() + (t.trade_trips_last_year as usize) * 2)
            .map(|t| t.id);

        if let Some(epicenter) = hub {
            if world.rng.chance_pct(22) {
                let pid = crate::plague::spawn_plague_at_town(
                    world,
                    epicenter,
                    Some(format!("The Great Pestilence of Year {}", year)),
                    28,
                    "Crowded wharves and unsanitary markets at a bustling trade hub ignited a virulent epidemic.",
                );
                let origin_cid = pid.and_then(|id| {
                    world
                        .plagues
                        .get(id.index())
                        .and_then(|w| w.origin_chronicle_id)
                });
                crate::chronicle::log_chronicle(
                    world,
                    ChronicleCategory::Climate,
                    true,
                    format!("Global Crisis: The Great Pestilence of Year {}", year),
                    "Crowded, unsanitary trade hubs carried a generation-defining epidemic along merchant lanes."
                        .to_string(),
                    Some(epicenter),
                    world.town(epicenter).map(|t| t.center),
                    Vec::new(),
                    origin_cid,
                );
                return;
            }
        }
    }

    // 2. Systemic Great Schism: dominant faith (>= 2 living towns) with high `clerical_decadence`
    let mut decadent_faith: Option<(crate::id::FaithId, String, Vec<TownId>)> = None;
    for faith in &world.faiths {
        if faith.clerical_decadence < 50 && !(faith.clerical_decadence >= 42 && faith.fervor <= 55) {
            continue;
        }
        let faith_towns: Vec<TownId> = world
            .towns
            .iter()
            .filter(|t| t.alive && t.faith_id == Some(faith.id))
            .map(|t| t.id)
            .collect();
        if faith_towns.len() >= 2 {
            decadent_faith = Some((faith.id, faith.name.clone(), faith_towns));
            break;
        }
    }
    if let Some((fid, fname, faith_towns)) = decadent_faith {
        if world.rng.chance_pct(28) {
            if let Some(f) = world.faiths.get_mut(fid.index()) {
                f.fervor = f.fervor.saturating_sub(18).max(18);
                f.clerical_decadence = f.clerical_decadence.saturating_sub(15);
            }
            for &tid in &faith_towns {
                if let Some(t) = world.town_mut(tid) {
                    t.unrest = t.unrest.saturating_add(16).min(100);
                }
            }
            crate::chronicle::log_chronicle(
                world,
                ChronicleCategory::Faith,
                true,
                format!("Global Crisis: The Great Schism of Year {}", year),
                format!(
                    "Mounting clerical decadence within {} fractured temples and sparked reformist upheaval across its towns.",
                    fname
                ),
                faith_towns.first().copied(),
                None,
                Vec::new(),
                None,
            );
            return;
        }
    }

    // 3. Systemic Charter Wave: Era IV+ high-tax / high-autonomy towns with Broadsheets or GuildCharters
    if world.highest_era() >= Era::Era4 {
        let restless_charter_towns: Vec<TownId> = world
            .towns
            .iter()
            .filter(|t| {
                if !t.alive || t.residents.len() < 12 {
                    return false;
                }
                let has_press_or_guild = t.known_techs.contains(&TechId::Broadsheets)
                    || t.known_techs.contains(&TechId::GuildCharters);
                if !has_press_or_guild {
                    return false;
                }
                let top_realm = crate::titles::top_liege(world, t.barony_title);
                let high_tax = world
                    .title(top_realm)
                    .is_some_and(|ti| ti.tax_law == ObligationLevel::High);
                high_tax || t.colonial_autonomy_desire >= 40
            })
            .map(|t| t.id)
            .collect();
        if restless_charter_towns.len() >= 2 && world.rng.chance_pct(26) {
            for &tid in &restless_charter_towns {
                if let Some(t) = world.town_mut(tid) {
                    t.unrest = t.unrest.saturating_add(16).min(100);
                    t.colonial_autonomy_desire =
                        t.colonial_autonomy_desire.saturating_add(18).min(100);
                }
            }
            crate::chronicle::log_chronicle(
                world,
                ChronicleCategory::Politics,
                true,
                format!("Global Crisis: The Charter Wave of Year {}", year),
                "Broadsheets and guild charters galvanized heavily taxed and restless towns into demanding constitutional rights."
                    .to_string(),
                restless_charter_towns.first().copied(),
                None,
                Vec::new(),
                None,
            );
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

/// Deterministic lightweight hash for continuous ambient wildlife & atmospheric particles
/// (NEVER reads or mutates `world.rng`, preserving bit-exact `1x` vs `100x` determinism).
#[inline]
fn amb_rand(seed: u32) -> f32 {
    ((crate::people::vis_hash_u32(seed) & 0x00FF_FFFF) as f32) / (0x0100_0000 as f32)
}

/// Continuously animates roaming Deer herds (bolting from armies!), grazing pasture livestock
/// (sheep/cattle), forest wolves, soaring birds, chimney/campfire smoke puffs, and water ripples
/// at `1x–5x`. Purely visual (`#[serde(skip)]`) — zero `SimRng` perturbation!
pub fn step_wildlife_visual(world: &mut SimWorld, dt_secs: f32, speed_mult: f32) {
    let dt = (dt_secs * speed_mult.clamp(0.5, 4.0)).clamp(0.0, 0.25);
    world.ambient_life.time_secs += dt;
    let t = world.ambient_life.time_secs;
    let w_max = world.width.saturating_sub(1) as f32;
    let h_max = world.height.saturating_sub(1) as f32;

    // 1. Lazy one-time initialization of ambient predators & soaring birds
    if !world.ambient_life.initialized && world.width > 12 && world.height > 12 {
        world.ambient_life.initialized = true;
        // Spawn soaring birds across plains, coasts, and waters
        let bird_count = ((world.width as usize * world.height as usize) / 1400).clamp(12, 28);
        for i in 0..bird_count {
            let s = (i as u32).wrapping_mul(7919) ^ (world.seed as u32);
            let bx = 6.0 + amb_rand(s) * (w_max - 12.0).max(4.0);
            let by = 6.0 + amb_rand(s ^ 0x55AA) * (h_max - 12.0).max(4.0);
            let ang = amb_rand(s ^ 0x9911) * std::f32::consts::TAU;
            let spd = 1.15 + amb_rand(s ^ 0x3377) * 0.9;
            world.ambient_life.birds.push(SoaringBird {
                x: bx,
                y: by,
                vx: ang.cos() * spd,
                vy: ang.sin() * spd,
                flap_phase: amb_rand(s ^ 0x1234) * std::f32::consts::TAU,
            });
        }
        // Spawn prowling wolf packs in Deepwoods / Forest / Tundra
        let target_wolves = ((world.width as usize) / 16).clamp(8, 16);
        let mut tries = 0u32;
        while world.ambient_life.predators.len() < target_wolves && tries < 240 {
            tries += 1;
            let s = tries.wrapping_mul(4099) ^ (world.seed as u32);
            let x = (4.0 + amb_rand(s) * (w_max - 8.0).max(1.0)) as u16;
            let y = (4.0 + amb_rand(s ^ 0x7711) * (h_max - 8.0).max(1.0)) as u16;
            let tk = world.tile(x, y).terrain;
            if matches!(tk, TerrainKind::DenseDeepwoods | TerrainKind::Forest | TerrainKind::Tundra)
                && world.tile(x, y).building.is_none()
            {
                let fx = x as f32 + 0.5;
                let fy = y as f32 + 0.5;
                world.ambient_life.predators.push(WildPredator {
                    x: fx,
                    y: fy,
                    target_x: fx,
                    target_y: fy,
                    pause_secs: amb_rand(s ^ 0x2299) * 2.5,
                    home_x: x,
                    home_y: y,
                    facing_left: false,
                });
            }
        }
    }

    // 2. Keep pasture livestock synced with actual built Pasture tiles (2-3 sheep/cattle each)
    let pasture_count = world
        .buildings
        .iter()
        .filter(|b| b.kind == BuildingKind::Pasture && b.abandoned_years == 0)
        .count();
    if pasture_count != world.ambient_life.last_pasture_count {
        world.ambient_life.last_pasture_count = pasture_count;
        world.ambient_life.livestock.clear();
        for b in &world.buildings {
            if b.kind != BuildingKind::Pasture || b.abandoned_years > 0 {
                continue;
            }
            let animals = 2 + ((b.id.0 as usize) % 2);
            for k in 0..animals {
                let s = b.id.0.wrapping_mul(977) ^ (k as u32 * 313);
                let ox = (amb_rand(s) - 0.5) * 0.58;
                let oy = (amb_rand(s ^ 0xABCD) - 0.5) * 0.58;
                let hx = b.tile.0 as f32 + 0.5;
                let hy = b.tile.1 as f32 + 0.5;
                world.ambient_life.livestock.push(PastureAnimal {
                    building_id: b.id,
                    x: hx + ox,
                    y: hy + oy,
                    home_x: hx,
                    home_y: hy,
                    target_x: hx + ox,
                    target_y: hy + oy,
                    pause_secs: amb_rand(s ^ 0x5151) * 2.2,
                    is_cow: (b.id.0 + k as u32).is_multiple_of(3),
                    facing_left: k % 2 == 1,
                });
            }
        }
    }

    // 3. Continuously steer Deer Herds across meadows/woods (fleeing approaching armies!)
    let active_armies: Vec<(f32, f32)> = world
        .armies
        .iter()
        .filter(|a| a.active && a.embarked_ship.is_none())
        .map(|a| (a.tile.0 as f32 + 0.5, a.tile.1 as f32 + 0.5))
        .collect();
    let herd_len = world.deer_herds.len();
    for i in 0..herd_len {
        let auth = world.deer_herds[i].tile;
        if !world.deer_herds[i].vis.initialized {
            let fx = auth.0 as f32 + 0.5;
            let fy = auth.1 as f32 + 0.5;
            world.deer_herds[i].vis.x = fx;
            world.deer_herds[i].vis.y = fy;
            world.deer_herds[i].vis.target_x = fx;
            world.deer_herds[i].vis.target_y = fy;
            world.deer_herds[i].vis.pause_secs = amb_rand(i as u32 * 613) * 1.8;
            world.deer_herds[i].vis.initialized = true;
        }
        // Check if an army is within 5 tiles — bolt away!
        let cx = world.deer_herds[i].vis.x;
        let cy = world.deer_herds[i].vis.y;
        let mut flee_vec = (0.0f32, 0.0f32);
        let mut fleeing = false;
        for &(ax, ay) in &active_armies {
            let dx = cx - ax;
            let dy = cy - ay;
            let d2 = dx * dx + dy * dy;
            if d2 > 0.01 && d2 < 25.0 {
                let d = d2.sqrt();
                flee_vec.0 += dx / d;
                flee_vec.1 += dy / d;
                fleeing = true;
            }
        }
        world.deer_herds[i].vis.fleeing = fleeing;
        if fleeing {
            let spd = 1.65 * dt;
            let flen = (flee_vec.0 * flee_vec.0 + flee_vec.1 * flee_vec.1).sqrt().max(0.01);
            let nx = (cx + (flee_vec.0 / flen) * spd).clamp(1.0, w_max - 1.0);
            let ny = (cy + (flee_vec.1 / flen) * spd).clamp(1.0, h_max - 1.0);
            let ntx = nx.floor() as u16;
            let nty = ny.floor() as u16;
            if crate::topology::is_passable_on_foot(world, ntx, nty)
                && world.tile(ntx, nty).building.is_none()
            {
                world.deer_herds[i].vis.x = nx;
                world.deer_herds[i].vis.y = ny;
                world.deer_herds[i].vis.bob_phase += dt * 9.0;
            }
            continue;
        }

        if world.deer_herds[i].vis.pause_secs > 0.0 {
            world.deer_herds[i].vis.pause_secs = (world.deer_herds[i].vis.pause_secs - dt).max(0.0);
            continue;
        }
        let tx = world.deer_herds[i].vis.target_x;
        let ty = world.deer_herds[i].vis.target_y;
        let vx = tx - cx;
        let vy = ty - cy;
        let dist = (vx * vx + vy * vy).sqrt();
        if dist < 0.12 {
            // Pick a nearby grazing tile anchored within ~5 tiles of authoritative `herd.tile`
            let s = (i as u32).wrapping_mul(1777) ^ ((t * 10.0) as u32);
            let ang = amb_rand(s) * std::f32::consts::TAU;
            let r = 0.8 + amb_rand(s ^ 0xBEEF) * 3.4;
            let ax0 = auth.0 as f32 + 0.5;
            let ay0 = auth.1 as f32 + 0.5;
            let gx = (ax0 + ang.cos() * r).clamp(1.0, w_max - 1.0);
            let gy = (ay0 + ang.sin() * r).clamp(1.0, h_max - 1.0);
            let gtx = gx.floor() as u16;
            let gty = gy.floor() as u16;
            if crate::topology::is_passable_on_foot(world, gtx, gty)
                && world.tile(gtx, gty).building.is_none()
                && world.tile(gtx, gty).wall == WallKind::None
            {
                world.deer_herds[i].vis.target_x = gx;
                world.deer_herds[i].vis.target_y = gy;
            } else {
                world.deer_herds[i].vis.pause_secs = 1.4;
            }
        } else {
            let step = (0.48 * dt).min(dist);
            let nx = cx + (vx / dist) * step;
            let ny = cy + (vy / dist) * step;
            let ntx = nx.floor().clamp(0.0, w_max) as u16;
            let nty = ny.floor().clamp(0.0, h_max) as u16;
            if crate::topology::is_passable_on_foot(world, ntx, nty)
                && world.tile(ntx, nty).building.is_none()
            {
                world.deer_herds[i].vis.x = nx;
                world.deer_herds[i].vis.y = ny;
                world.deer_herds[i].vis.bob_phase += dt * 4.5;
            } else {
                world.deer_herds[i].vis.target_x = cx;
                world.deer_herds[i].vis.target_y = cy;
                world.deer_herds[i].vis.pause_secs = 1.5;
            }
        }
    }

    // 4. Pasture livestock wandering gently inside each pasture fence
    for (idx, animal) in world.ambient_life.livestock.iter_mut().enumerate() {
        if animal.pause_secs > 0.0 {
            animal.pause_secs = (animal.pause_secs - dt).max(0.0);
            continue;
        }
        let vx = animal.target_x - animal.x;
        let vy = animal.target_y - animal.y;
        let d = (vx * vx + vy * vy).sqrt();
        if d < 0.04 {
            let s = (idx as u32).wrapping_mul(2053) ^ ((t * 7.0) as u32);
            animal.target_x = animal.home_x + (amb_rand(s) - 0.5) * 0.62;
            animal.target_y = animal.home_y + (amb_rand(s ^ 0x3F3F) - 0.5) * 0.62;
            animal.pause_secs = 1.2 + amb_rand(s ^ 0x9922) * 2.8;
        } else {
            let step = (0.16 * dt).min(d);
            animal.x += (vx / d) * step;
            animal.y += (vy / d) * step;
            animal.facing_left = vx < -0.005;
        }
    }

    // 5. Forest wolves prowling near their woodland home
    let pred_len = world.ambient_life.predators.len();
    for i in 0..pred_len {
        if world.ambient_life.predators[i].pause_secs > 0.0 {
            world.ambient_life.predators[i].pause_secs =
                (world.ambient_life.predators[i].pause_secs - dt).max(0.0);
            continue;
        }
        let px = world.ambient_life.predators[i].x;
        let py = world.ambient_life.predators[i].y;
        let tx = world.ambient_life.predators[i].target_x;
        let ty = world.ambient_life.predators[i].target_y;
        let vx = tx - px;
        let vy = ty - py;
        let d = (vx * vx + vy * vy).sqrt();
        if d < 0.12 {
            let hx = world.ambient_life.predators[i].home_x as f32 + 0.5;
            let hy = world.ambient_life.predators[i].home_y as f32 + 0.5;
            let s = (i as u32).wrapping_mul(3571) ^ ((t * 5.0) as u32);
            let gx = (hx + (amb_rand(s) - 0.5) * 8.0).clamp(1.0, w_max - 1.0);
            let gy = (hy + (amb_rand(s ^ 0xFACE) - 0.5) * 8.0).clamp(1.0, h_max - 1.0);
            let gtx = gx.floor() as u16;
            let gty = gy.floor() as u16;
            if crate::topology::is_passable_on_foot(world, gtx, gty)
                && world.tile(gtx, gty).building.is_none()
            {
                world.ambient_life.predators[i].target_x = gx;
                world.ambient_life.predators[i].target_y = gy;
            }
            world.ambient_life.predators[i].pause_secs = 1.0 + amb_rand(s ^ 0x4444) * 2.4;
        } else {
            let step = (0.58 * dt).min(d);
            let nx = px + (vx / d) * step;
            let ny = py + (vy / d) * step;
            let ntx = nx.floor().clamp(0.0, w_max) as u16;
            let nty = ny.floor().clamp(0.0, h_max) as u16;
            if crate::topology::is_passable_on_foot(world, ntx, nty) {
                world.ambient_life.predators[i].x = nx;
                world.ambient_life.predators[i].y = ny;
                world.ambient_life.predators[i].facing_left = vx < -0.01;
            } else {
                world.ambient_life.predators[i].pause_secs = 1.2;
            }
        }
    }

    // 6. Soaring birds drifting peacefully over the map
    for b in &mut world.ambient_life.birds {
        b.x += b.vx * dt;
        b.y += b.vy * dt;
        b.flap_phase += dt * 4.8;
        if b.x < 1.0 {
            b.x = w_max - 1.5;
        } else if b.x > w_max - 1.0 {
            b.x = 1.5;
        }
        if b.y < 1.0 {
            b.y = h_max - 1.5;
        } else if b.y > h_max - 1.0 {
            b.y = 1.5;
        }
    }

    // 7. Rising smoke wisps from Campfires, Kilns, Smithies & warm Dwellings at Dusk/Night
    world.ambient_life.smoke_spawn_accum += dt;
    if world.ambient_life.smoke_spawn_accum >= 0.42 && world.ambient_life.smoke_puffs.len() < 90 {
        world.ambient_life.smoke_spawn_accum = 0.0;
        let nightish = matches!(world.clock.phase, DayPhase::Dusk | DayPhase::Night);
        let tick_seed = (t * 100.0) as u32;
        for (bi, b) in world.buildings.iter().enumerate() {
            if b.abandoned_years > 0 {
                continue;
            }
            let emit = matches!(b.kind, BuildingKind::Campfire | BuildingKind::Kiln | BuildingKind::Smithy)
                || (nightish && b.kind == BuildingKind::Dwelling && (bi as u32 + tick_seed).is_multiple_of(5));
            if emit && amb_rand(tick_seed.wrapping_add(bi as u32 * 97)) > 0.58 {
                world.ambient_life.smoke_puffs.push(SmokePuff {
                    x: b.tile.0 as f32 + 0.5 + (amb_rand(tick_seed ^ bi as u32) - 0.5) * 0.25,
                    y: b.tile.1 as f32 + 0.22,
                    age: 0.0,
                    max_age: 2.2 + amb_rand(tick_seed ^ (bi as u32 * 13)) * 1.4,
                    drift_x: 0.12 + amb_rand(bi as u32 * 71) * 0.18,
                    warm: b.kind == BuildingKind::Campfire,
                });
                if world.ambient_life.smoke_puffs.len() >= 90 {
                    break;
                }
            }
        }
    }
    for sp in &mut world.ambient_life.smoke_puffs {
        sp.age += dt;
        sp.x += sp.drift_x * dt;
        sp.y -= 0.42 * dt;
    }
    world.ambient_life.smoke_puffs.retain(|sp| sp.age < sp.max_age);

    // 8. Shimmering river / lake / shallow water ripples
    world.ambient_life.ripple_spawn_accum += dt;
    if world.ambient_life.ripple_spawn_accum >= 0.35 && world.ambient_life.water_ripples.len() < 42 {
        world.ambient_life.ripple_spawn_accum = 0.0;
        let s0 = (t * 60.0) as u32;
        for attempt in 0..8u32 {
            let s = s0
                .wrapping_mul(1664525)
                .wrapping_add(attempt.wrapping_mul(1013904223));
            let rx = (1.0 + amb_rand(s) * (w_max - 2.0).max(1.0)) as u16;
            let ry = (1.0 + amb_rand(s ^ 0x5A5A) * (h_max - 2.0).max(1.0)) as u16;
            let tk = world.tile(rx, ry).terrain;
            if matches!(tk, TerrainKind::River | TerrainKind::Lake | TerrainKind::ShallowWater) {
                world.ambient_life.water_ripples.push(WaterRipple {
                    x: rx as f32 + 0.25 + amb_rand(s ^ 0x1111) * 0.5,
                    y: ry as f32 + 0.25 + amb_rand(s ^ 0x2222) * 0.5,
                    age: 0.0,
                    max_age: 1.6 + amb_rand(s ^ 0x3333) * 0.8,
                });
                break;
            }
        }
    }
    for rp in &mut world.ambient_life.water_ripples {
        rp.age += dt;
    }
    world.ambient_life.water_ripples.retain(|rp| rp.age < rp.max_age);
}
