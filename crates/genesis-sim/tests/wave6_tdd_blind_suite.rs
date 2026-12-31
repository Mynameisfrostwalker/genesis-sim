//! Blind TDD Integration Test Suite for Wave 6 of `genesis-sim`.
//!
//! Covers all 8 Wave 6 pillars:
//! 1. 5-Stage Worldgen, 4 New Biomes (`Jungle`, `Savanna`, `Taiga`, `SnowPeak`) & Natural Mountain Passes
//! 2. Demand-Driven Occupations, Utility AI, Population Balance & Ruler Residency
//! 3. Household Market Basket, Private Earnings, Active Guilds & Dynamic Property Valuations
//! 4. Realistic Multi-Town War Score, Grounded Warfare & Physical Navies
//! 5. Unified Politics, `PeasantCommune`, Multi-Member Factions & 5-Seat Councils
//! 6. Culture Traditions/Axes (`ethos`, `dialect_seed`), Faith Institutions & Divergent Tech
//! 7. Intel-Driven Diplomacy, Pending Envoys, Active Multi-Agent Schemes, Smart Exiles & Scarce Mysticism
//! 8. Living Geography, Authentic Ruins & 73/73 Forbidden Invariants

use genesis_sim::diagnostics::{
    compute_world_gold_totals, format_diagnostics_report, run_diagnostics,
};
use genesis_sim::*;
use std::collections::{BTreeMap, BTreeSet};

fn standard_settled_rules() -> WorldRules {
    WorldRules {
        map_size: WorldSize::Standard,
        wanderer_start: false,
        ..Default::default()
    }
}

fn assert_zero_forbidden(world: &SimWorld, ctx: &str) {
    let diag = run_diagnostics(world);
    assert_eq!(
        diag.total_forbidden_violations(),
        0,
        "Forbidden violations during {}:\n{}",
        ctx,
        format_diagnostics_report(&diag)
    );
}

/// Returns independent realms whose ruler is alive, adult, and not imprisoned.
fn independent_free_realms(world: &SimWorld) -> Vec<TitleId> {
    world
        .titles
        .iter()
        .filter(|t| {
            t.dissolved_year.is_none()
                && t.de_facto_liege.is_none()
                && !titles::realm_towns(world, t.id).is_empty()
                && t.holder.is_some_and(|hid| {
                    world.person(hid).is_some_and(|p| {
                        p.alive
                            && p.age >= 16
                            && !matches!(p.activity, ActivityMode::Imprisoned { .. })
                    })
                })
        })
        .map(|t| t.id)
        .collect()
}

/// Ensures two realms mutually know each other's capitals and have no active truce.
fn prepare_war_pair(world: &mut SimWorld, realm_a: TitleId, realm_b: TitleId) -> Option<TownId> {
    let cap_a = world
        .title(realm_a)
        .and_then(|t| t.capital_town.or(t.town_id))?;
    let cap_b = world
        .title(realm_b)
        .and_then(|t| t.capital_town.or(t.town_id))?;
    if let Some(ta) = world.town_mut(cap_a) {
        ta.known_towns.insert(cap_b);
    }
    if let Some(tb) = world.town_mut(cap_b) {
        tb.known_towns.insert(cap_a);
    }
    world.truces.retain(|tr| {
        !((tr.realm_a == realm_a && tr.realm_b == realm_b)
            || (tr.realm_a == realm_b && tr.realm_b == realm_a))
    });
    world.pacts.retain(|p| {
        !((p.realm_a == realm_a && p.realm_b == realm_b)
            || (p.realm_a == realm_b && p.realm_b == realm_a))
    });
    Some(cap_b)
}

// ============================================================================
// PILLAR 1: 5-Stage Worldgen, 4 New Biomes & Natural Mountain Passes
// ============================================================================

#[test]
fn w6_all_18_land_biomes_emerge_across_continental_presets() {
    let continental_presets = [
        (60101, WorldPreset::OldWorldAndNewWorld),
        (60102, WorldPreset::TwinContinentsStrait),
        (60103, WorldPreset::MountainSpinePangaea),
        (60104, WorldPreset::ThreeCrowns),
        (60105, WorldPreset::Classic),
        (60106, WorldPreset::GreatSteppeOasis),
    ];

    let mut seen_all: BTreeSet<TerrainKind> = BTreeSet::new();
    let mut seen_general_continental: BTreeSet<TerrainKind> = BTreeSet::new();

    for (seed, preset) in continental_presets {
        let world = SimWorld::new_with_rules(seed, preset, standard_settled_rules());
        for tile in &world.tiles {
            if !tile.terrain.is_water() {
                seen_all.insert(tile.terrain);
                if preset != WorldPreset::GreatSteppeOasis {
                    seen_general_continental.insert(tile.terrain);
                }
            }
        }
    }

    let expected_18 = [
        TerrainKind::BeachSand,
        TerrainKind::Plains,
        TerrainKind::FertileFloodplain,
        TerrainKind::Forest,
        TerrainKind::DenseDeepwoods,
        TerrainKind::Hills,
        TerrainKind::Mountain,
        TerrainKind::MountainPass,
        TerrainKind::Marsh,
        TerrainKind::Steppe,
        TerrainKind::Desert,
        TerrainKind::Oasis,
        TerrainKind::Tundra,
        TerrainKind::SaltFlat,
        TerrainKind::Jungle,
        TerrainKind::Savanna,
        TerrainKind::Taiga,
        TerrainKind::SnowPeak,
    ];

    for biome in expected_18 {
        assert!(
            seen_all.contains(&biome),
            "Expected land biome {:?} to emerge across continental presets; seen={:?}",
            biome,
            seen_all
        );
    }

    // The 4 new Wave 6 biomes must emerge on general continental presets, not only niche ones.
    for new_biome in [
        TerrainKind::Jungle,
        TerrainKind::Savanna,
        TerrainKind::Taiga,
        TerrainKind::SnowPeak,
    ] {
        assert!(
            seen_general_continental.contains(&new_biome),
            "New Wave 6 biome {:?} must emerge on general continental presets",
            new_biome
        );
    }
}

#[test]
fn w6_mountain_passes_natural_snowpeak_impassable_and_no_ruler_notches() {
    let world = SimWorld::new_with_rules(
        60111,
        WorldPreset::MountainSpinePangaea,
        standard_settled_rules(),
    );

    let mut snow_peaks = 0usize;
    let mut mountain_passes = 0usize;
    let mut isolated_pass_freckles = 0usize;

    for y in 0..world.height {
        for x in 0..world.width {
            let t = world.tile(x, y).terrain;
            if t == TerrainKind::SnowPeak {
                snow_peaks += 1;
                assert!(
                    t.is_mountain(),
                    "SnowPeak must satisfy TerrainKind::is_mountain()"
                );
                assert!(
                    !t.is_walkable_land(),
                    "SnowPeak must be impassable (!is_walkable_land())"
                );
            }
            if t == TerrainKind::MountainPass {
                mountain_passes += 1;
                let mut has_highland_neighbor = false;
                for dy in -1i32..=1 {
                    for dx in -1i32..=1 {
                        if dx == 0 && dy == 0 {
                            continue;
                        }
                        let nx = x as i32 + dx;
                        let ny = y as i32 + dy;
                        if world.in_bounds(nx, ny) {
                            let nt = world.tile(nx as u16, ny as u16).terrain;
                            if matches!(
                                nt,
                                TerrainKind::Mountain
                                    | TerrainKind::SnowPeak
                                    | TerrainKind::Hills
                                    | TerrainKind::MountainPass
                            ) {
                                has_highland_neighbor = true;
                            }
                        }
                    }
                }
                if !has_highland_neighbor {
                    isolated_pass_freckles += 1;
                }
            }
        }
    }

    assert!(
        snow_peaks > 0,
        "MountainSpinePangaea should contain SnowPeak alpine ridges"
    );
    assert!(
        mountain_passes > 0,
        "MountainSpinePangaea should contain natural MountainPass corridors"
    );
    assert_eq!(
        isolated_pass_freckles, 0,
        "Found {} isolated 1-tile MountainPass freckles surrounded entirely by non-highland plains",
        isolated_pass_freckles
    );

    // Check for artificial horizontal ruler notches: >= 5 consecutive columns of MountainPass
    // on the exact same row y flanked directly above and below by Mountain/SnowPeak.
    let mut ruler_notch_rows = 0usize;
    for y in 1..world.height.saturating_sub(1) {
        let mut run = 0usize;
        for x in 0..world.width {
            let cur = world.tile(x, y).terrain;
            let up = world.tile(x, y - 1).terrain;
            let dn = world.tile(x, y + 1).terrain;
            if cur == TerrainKind::MountainPass && up.is_mountain() && dn.is_mountain() {
                run += 1;
                if run >= 5 {
                    ruler_notch_rows += 1;
                    break;
                }
            } else {
                run = 0;
            }
        }
    }
    assert_eq!(
        ruler_notch_rows, 0,
        "Found {} synthetic horizontal ruler-notch MountainPass cuts on MountainSpinePangaea",
        ruler_notch_rows
    );
}

#[test]
fn w6_floodplains_hug_riverbanks_and_coasts_are_continuous() {
    for (seed, preset) in [
        (60121, WorldPreset::GreatRiverlandsDelta),
        (60122, WorldPreset::OldWorldAndNewWorld),
    ] {
        let world = SimWorld::new_with_rules(seed, preset, standard_settled_rules());

        let mut floodplain_total = 0usize;
        let mut floodplain_hugging_river = 0usize;
        let mut beach_total = 0usize;
        let mut beach_with_beach_neighbor = 0usize;

        for y in 0..world.height {
            for x in 0..world.width {
                let t = world.tile(x, y).terrain;
                if t == TerrainKind::FertileFloodplain {
                    floodplain_total += 1;
                    let mut touches_river = false;
                    for dy in -1i32..=1 {
                        for dx in -1i32..=1 {
                            if dx == 0 && dy == 0 {
                                continue;
                            }
                            let nx = x as i32 + dx;
                            let ny = y as i32 + dy;
                            if world.in_bounds(nx, ny)
                                && world.tile(nx as u16, ny as u16).terrain == TerrainKind::River
                            {
                                touches_river = true;
                            }
                        }
                    }
                    if touches_river {
                        floodplain_hugging_river += 1;
                    }
                } else if t == TerrainKind::BeachSand {
                    beach_total += 1;
                    let mut has_beach_adj = false;
                    for dy in -1i32..=1 {
                        for dx in -1i32..=1 {
                            if dx == 0 && dy == 0 {
                                continue;
                            }
                            let nx = x as i32 + dx;
                            let ny = y as i32 + dy;
                            if world.in_bounds(nx, ny)
                                && world.tile(nx as u16, ny as u16).terrain
                                    == TerrainKind::BeachSand
                            {
                                has_beach_adj = true;
                            }
                        }
                    }
                    if has_beach_adj {
                        beach_with_beach_neighbor += 1;
                    }
                }
            }
        }

        assert!(
            floodplain_total > 0,
            "{:?} should have FertileFloodplain tiles",
            preset
        );
        let river_hug_pct = (floodplain_hugging_river * 100) / floodplain_total;
        assert!(
            river_hug_pct >= 85,
            "FertileFloodplain on {:?} should hug riverbanks (dist=1), got {}/{} ({}%)",
            preset,
            floodplain_hugging_river,
            floodplain_total,
            river_hug_pct
        );

        assert!(beach_total > 0, "{:?} should have BeachSand coasts", preset);
        let beach_cont_pct = (beach_with_beach_neighbor * 100) / beach_total;
        assert!(
            beach_cont_pct >= 65,
            "BeachSand on {:?} should form continuous coasts rather than salt-and-pepper noise, got {}/{} ({}%)",
            preset,
            beach_with_beach_neighbor,
            beach_total,
            beach_cont_pct
        );
    }
}

#[test]
fn w6_biome_regions_respect_geography_and_avoid_ocean_grid_slicing() {
    for (seed, preset) in [
        (60131, WorldPreset::OldWorldAndNewWorld),
        (60132, WorldPreset::TwinContinentsStrait),
    ] {
        let world = SimWorld::new_with_rules(seed, preset, standard_settled_rules());
        assert!(
            !world.regions.is_empty(),
            "World {:?} must populate BiomeRegions",
            preset
        );

        let non_strait_regions: Vec<&BiomeRegion> = world
            .regions
            .iter()
            .filter(|r| r.kind != BiomeRegionKind::Strait)
            .collect();
        assert!(
            !non_strait_regions.is_empty(),
            "World {:?} should have land biome regions",
            preset
        );

        let mut on_deep_ocean = 0usize;
        let mut xs: BTreeSet<u16> = BTreeSet::new();
        let mut ys: BTreeSet<u16> = BTreeSet::new();
        for reg in &non_strait_regions {
            let (rx, ry) = reg.center;
            xs.insert(rx);
            ys.insert(ry);
            if world.tile(rx, ry).terrain == TerrainKind::DeepOcean {
                on_deep_ocean += 1;
            }
        }

        assert_eq!(
            on_deep_ocean, 0,
            "Non-Strait BiomeRegions on {:?} must not place centers in DeepOcean ({} found)",
            preset, on_deep_ocean
        );
        // A naive 4x3 fixed grid has exactly 4 unique X coords and 3 unique Y coords across 12 regions.
        let is_naive_4x3_grid =
            world.regions.len() == 12 && xs.len() <= 4 && ys.len() <= 3;
        assert!(
            !is_naive_4x3_grid,
            "BiomeRegions on {:?} must follow terrain/geography rather than a fixed 4x3 grid",
            preset
        );
    }
}

#[test]
fn w6_power_weighted_voronoi_territory_scales_with_town_development() {
    let mut world =
        SimWorld::new_with_rules(60141, WorldPreset::Classic, standard_settled_rules());
    let living: Vec<TownId> = world
        .towns
        .iter()
        .filter(|t| t.alive)
        .map(|t| t.id)
        .collect();
    assert!(living.len() >= 2, "Need at least 2 living towns");

    // Pick a town that shares a landmass with another living town so Voronoi borders compete.
    let target_town = living
        .iter()
        .copied()
        .find(|&tid| {
            let c = world.town(tid).unwrap().center;
            let lm = topology::landmass_at(&world, c.0, c.1);
            living.iter().any(|&other| {
                other != tid && {
                    let oc = world.town(other).unwrap().center;
                    topology::landmass_at(&world, oc.0, oc.1) == lm
                }
            })
        })
        .expect("Classic should have at least 2 towns on the same landmass");

    // Start target_town as a tiny unfortified hamlet and measure its Voronoi claim.
    if let Some(t) = world.town_mut(target_town) {
        t.wall_tier = 0;
        t.treasury = 10;
    }
    topology::recompute_territory_owner(&mut world);
    let owned_as_hamlet = world
        .tiles
        .iter()
        .filter(|tile| tile.owner_town == Some(target_town))
        .count();

    // Upgrade target_town into a developed walled city and recompute Voronoi borders.
    if let Some(t) = world.town_mut(target_town) {
        t.wall_tier = 2;
        t.treasury = 1200;
        t.known_techs.insert(TechId::Masonry);
        t.known_techs.insert(TechId::Mathematics);
        t.known_techs.insert(TechId::Coinage);
    }
    let center = world.town(target_town).unwrap().center;
    for kind in [
        BuildingKind::TownHall,
        BuildingKind::Market,
        BuildingKind::Temple,
        BuildingKind::Smithy,
        BuildingKind::Guardhouse,
    ] {
        if let Some(existing) = world
            .buildings
            .iter_mut()
            .find(|b| b.town_id == target_town && b.kind == kind)
        {
            existing.tier = 3;
            existing.condition = 100;
        } else {
            let next_id = BuildingId(world.buildings.len() as u32);
            world.buildings.push(Building {
                id: next_id,
                town_id: target_town,
                kind,
                tier: 3,
                tile: center,
                condition: 100,
                property_id: None,
                crop_growth: 0,
                crop_kind: CropKind::default(),
                soil_health: 100,
                abandoned_years: 0,
                great_work: None,
            });
        }
    }
    topology::recompute_territory_owner(&mut world);
    let owned_as_city = world
        .tiles
        .iter()
        .filter(|tile| tile.owner_town == Some(target_town))
        .count();

    assert!(
        owned_as_city > owned_as_hamlet,
        "Power-weighted Voronoi territory should grow when a hamlet becomes a developed walled city (hamlet={}, city={})",
        owned_as_hamlet,
        owned_as_city
    );
}

// ============================================================================
// PILLAR 2: Demand-Driven Occupations, Utility AI, Pop Balance & Ruler Residency
// ============================================================================

#[test]
fn w6_demand_driven_occupations_no_plains_miners_and_organic_class_balance() {
    let mut world =
        SimWorld::new_with_rules(60201, WorldPreset::ThreeCrowns, standard_settled_rules());
    world.step_years(15);

    // Strip ore_richness around one living town to simulate pure flat plains with zero ore.
    let flat_town_id = world
        .towns
        .iter()
        .find(|t| t.alive && t.residents.len() >= 15)
        .map(|t| t.id)
        .expect("Need a living town with >= 15 residents");
    let fc = world.town(flat_town_id).unwrap().center;
    for dy in -8i32..=8 {
        for dx in -8i32..=8 {
            let nx = fc.0 as i32 + dx;
            let ny = fc.1 as i32 + dy;
            if world.in_bounds(nx, ny) {
                let tile = world.tile_mut(nx as u16, ny as u16);
                tile.ore_richness = 0;
                if matches!(tile.terrain, TerrainKind::Hills | TerrainKind::Mountain) {
                    tile.terrain = TerrainKind::Plains;
                }
            }
        }
    }
    // Clear any pre-existing miners in that town, then step 2 years so occupation assignment runs.
    let resident_ids = world.town(flat_town_id).unwrap().residents.clone();
    for pid in resident_ids {
        if let Some(p) = world.person_mut(pid) {
            if matches!(
                p.role,
                SocialRole::Commoner {
                    work: CommonerWork::Miner
                }
            ) {
                p.role = SocialRole::Commoner {
                    work: CommonerWork::FreeholderFarmer,
                };
            }
        }
    }
    world.step_years(2);

    let miners_in_flat_town = world
        .town(flat_town_id)
        .unwrap()
        .residents
        .iter()
        .filter(|&&pid| {
            world.person(pid).is_some_and(|p| {
                p.alive
                    && matches!(
                        p.role,
                        SocialRole::Commoner {
                            work: CommonerWork::Miner
                        }
                    )
            })
        })
        .count();
    assert_eq!(
        miners_in_flat_town, 0,
        "Flat-plains town with zero ore_richness must NOT spawn Miners (found {})",
        miners_in_flat_town
    );

    // Check organic medieval class balance across all living adults.
    let mut adults = 0usize;
    let mut commoners = 0usize;
    let mut burghers = 0usize;
    let mut nobles_and_rulers = 0usize;
    let mut clergy = 0usize;

    for p in world.people.iter().filter(|p| p.alive && p.age >= 16) {
        adults += 1;
        match p.role {
            SocialRole::Commoner { .. } => commoners += 1,
            SocialRole::Burgher { .. } => burghers += 1,
            SocialRole::LandedNoble { .. } | SocialRole::Ruler { .. } => nobles_and_rulers += 1,
            SocialRole::Clergy { .. } => clergy += 1,
            _ => {}
        }
    }

    assert!(adults >= 40, "Expected >= 40 living adults, got {}", adults);
    assert!(
        commoners > burghers,
        "Commoners ({}) must outnumber Burghers ({}) in an organic medieval world",
        commoners,
        burghers
    );
    let commoner_pct = (commoners * 100) / adults;
    assert!(
        commoner_pct >= 50,
        "Commoners should form the dominant majority (>= 50% of adults), got {}% ({}/{})",
        commoner_pct,
        commoners,
        adults
    );
    let noble_pct = (nobles_and_rulers * 100) / adults;
    assert!(
        noble_pct <= 25,
        "Nobles/Rulers should remain a small minority (<= 25%), got {}% ({}/{})",
        noble_pct,
        nobles_and_rulers,
        adults
    );

    // Every mature town keeps essential food/wood workers staffed and Watchmen bounded.
    for town in world.towns.iter().filter(|t| t.alive && t.residents.len() >= 15) {
        let mut essential = 0usize;
        let mut watchmen = 0usize;
        let mut town_commoners = 0usize;
        for &pid in &town.residents {
            if let Some(p) = world.person(pid) {
                if !p.alive {
                    continue;
                }
                if let SocialRole::Commoner { work } = p.role {
                    town_commoners += 1;
                    match work {
                        CommonerWork::FreeholderFarmer
                        | CommonerWork::TenantFarmer
                        | CommonerWork::Fisher
                        | CommonerWork::Woodcutter => essential += 1,
                        CommonerWork::Watchman => watchmen += 1,
                        _ => {}
                    }
                }
            }
        }
        assert!(
            essential > 0,
            "Town {} must staff essential Farmers/Fishers/Woodcutters",
            town.name
        );
        if town_commoners >= 8 {
            assert!(
                watchmen * 4 <= town_commoners + 2,
                "Town {} has excessive Watchmen ({}/{})",
                town.name,
                watchmen,
                town_commoners
            );
        }
    }

    let has_temple_town = world.towns.iter().any(|t| {
        t.alive
            && t.faith_id.is_some()
            && world
                .buildings
                .iter()
                .any(|b| b.town_id == t.id && b.kind == BuildingKind::Temple)
    });
    if has_temple_town {
        assert!(clergy > 0, "Expected living Clergy in towns with Temples/faith");
    }
}

#[test]
fn w6_person_workplace_matches_living_craft_buildings() {
    let mut world =
        SimWorld::new_with_rules(60211, WorldPreset::ThreeCrowns, standard_settled_rules());
    world.step_years(18);

    let mut assigned_workplaces = 0usize;
    let mut matched_craft_workplaces = 0usize;

    for p in world.people.iter().filter(|p| p.alive) {
        if let Some(bid) = p.workplace {
            assigned_workplaces += 1;
            let bldg = world
                .buildings
                .iter()
                .find(|b| b.id == bid)
                .unwrap_or_else(|| {
                    panic!(
                        "Person {:?} has dangling workplace {:?}",
                        p.id, bid
                    )
                });
            assert_eq!(
                bldg.town_id, p.home_town,
                "Person {:?} workplace {:?} belongs to town {:?}, not home_town {:?}",
                p.id, bid, bldg.town_id, p.home_town
            );

            if let SocialRole::Burgher { craft, .. } = p.role {
                let expected_kind = match craft {
                    CraftKind::Miller => Some(BuildingKind::Windmill),
                    CraftKind::Blacksmith => Some(BuildingKind::Smithy),
                    CraftKind::Weaver => Some(BuildingKind::Weaver),
                    CraftKind::PotterKiln => Some(BuildingKind::Kiln),
                    CraftKind::Tavernkeep => Some(BuildingKind::Tavern),
                    CraftKind::Apothecary => Some(BuildingKind::Apothecary),
                    CraftKind::Scholar => Some(BuildingKind::Library),
                    _ => None,
                };
                if let Some(ek) = expected_kind {
                    assert_eq!(
                        bldg.kind, ek,
                        "Burgher {:?} ({:?}) workplace {:?} should be {:?}, got {:?}",
                        p.id, craft, bid, ek, bldg.kind
                    );
                    matched_craft_workplaces += 1;
                }
            }
        }
    }

    assert!(
        assigned_workplaces > 0,
        "Expected living villagers/artisans to have Person.workplace assigned after 18 years"
    );
    assert!(
        matched_craft_workplaces > 0 || assigned_workplaces >= 5,
        "Expected real workplace assignments tied to town buildings (assigned={}, matched_craft={})",
        assigned_workplaces,
        matched_craft_workplaces
    );
}

#[test]
fn w6_crisis_labor_reallocation_pivots_poor_burghers_and_respects_lock() {
    let mut world =
        SimWorld::new_with_rules(60221, WorldPreset::ThreeCrowns, standard_settled_rules());
    world.step_years(10);

    // Find a living town with at least 2 Burghers (or promote 2 adult commoners to Burghers).
    let town_id = world
        .towns
        .iter()
        .find(|t| t.alive && t.residents.len() >= 15)
        .map(|t| t.id)
        .expect("Need a living town");

    let mut burghers: Vec<PersonId> = world
        .town(town_id)
        .unwrap()
        .residents
        .iter()
        .copied()
        .filter(|&pid| {
            world.person(pid).is_some_and(|p| {
                p.alive
                    && p.age >= 18
                    && matches!(p.role, SocialRole::Burgher { .. })
            })
        })
        .collect();

    if burghers.len() < 3 {
        let extras: Vec<PersonId> = world
            .town(town_id)
            .unwrap()
            .residents
            .iter()
            .copied()
            .filter(|&pid| {
                world.person(pid).is_some_and(|p| {
                    p.alive
                        && p.age >= 18
                        && matches!(p.role, SocialRole::Commoner { .. })
                })
            })
            .take(3)
            .collect();
        for pid in extras {
            if let Some(p) = world.person_mut(pid) {
                p.role = SocialRole::Burgher {
                    craft: CraftKind::Weaver,
                    rank: BurgherRank::Journeyman,
                };
                burghers.push(pid);
            }
        }
    }
    assert!(burghers.len() >= 2, "Need >= 2 Burghers for crisis reallocation test");

    let locked_burgher = burghers[0];
    let unlocked_burghers: Vec<PersonId> = burghers[1..].to_vec();

    if let Some(p) = world.person_mut(locked_burgher) {
        p.wealth = 5;
        p.occupation_locked = true;
    }
    for &pid in &unlocked_burghers {
        if let Some(p) = world.person_mut(pid) {
            p.wealth = 5;
            p.occupation_locked = false;
        }
    }

    // Sustain severe famine (food_price_bp >= 240, empty food stores) for 2 seasons.
    for _ in 0..8 {
        if let Some(t) = world.town_mut(town_id) {
            t.food_price_bp = 300;
            t.stockpiles[GoodKind::Grain as usize] = 0;
            t.stockpiles[GoodKind::Bread as usize] = 0;
            t.stockpiles[GoodKind::Fish as usize] = 0;
        }
        world.step_days(15);
    }

    if let Some(lp) = world.person(locked_burgher) {
        if lp.alive {
            assert!(
                matches!(lp.role, SocialRole::Burgher { .. }),
                "Burgher with occupation_locked == true must NEVER be reallocated during famine (got {:?})",
                lp.role
            );
        }
    }

    let pivoted_to_farming = unlocked_burghers.iter().any(|&pid| {
        world.person(pid).is_some_and(|p| {
            p.alive
                && matches!(
                    p.role,
                    SocialRole::Commoner {
                        work: CommonerWork::FreeholderFarmer | CommonerWork::TenantFarmer
                    }
                )
        })
    });
    assert!(
        pivoted_to_farming,
        "At least one poor unlocked Burgher (wealth < 15g) must pivot to farming during severe famine (food_price_bp >= 240)"
    );
}

#[test]
fn w6_ruler_living_outside_ruled_realm_zero_over_multi_decade_sim() {
    for (seed, preset) in [
        (60231, WorldPreset::ThreeCrowns),
        (60232, WorldPreset::OldWorldAndNewWorld),
    ] {
        let mut world = SimWorld::new_with_rules(seed, preset, standard_settled_rules());
        for decade in 1..=4 {
            world.step_years(10);
            let diag = run_diagnostics(&world);
            assert_eq!(
                diag.ruler_living_outside_ruled_realm, 0,
                "ruler_living_outside_ruled_realm must be 0 on {:?} at Y{}",
                preset,
                decade * 10
            );
        }
        assert_zero_forbidden(&world, "ruler residency multi-decade sim");
    }
}

// ============================================================================
// PILLAR 3: Household Market Basket, Private Earnings & Active Guilds
// ============================================================================

#[test]
fn w6_seasonal_household_market_conserves_world_gold_zero_drift() {
    let mut world =
        SimWorld::new_with_rules(60301, WorldPreset::Classic, standard_settled_rules());
    world.step_years(2);
    let (circ_y2, expected_y2) = compute_world_gold_totals(&world);
    let drift_y2 = circ_y2 as i64 - expected_y2;
    assert_eq!(drift_y2, 0, "Gold drift must be 0 at Year 2 (got {})", drift_y2);

    let wealth_snapshot_before: BTreeMap<PersonId, u32> = world
        .people
        .iter()
        .filter(|p| {
            p.alive
                && matches!(
                    p.role,
                    SocialRole::Commoner { .. } | SocialRole::Burgher { .. }
                )
        })
        .map(|p| (p.id, p.wealth))
        .collect();

    world.step_years(8);
    let (total_gold_y10, expected_y10) = compute_world_gold_totals(&world);
    let drift_y10 = total_gold_y10 as i64 - expected_y10;
    assert_eq!(
        drift_y10, 0,
        "Seasonal household market basket must conserve world gold with 0g drift (got {})",
        drift_y10
    );
    assert!(total_gold_y10 > 0, "World gold total must remain positive");

    let changed_households = wealth_snapshot_before
        .iter()
        .filter(|&(&pid, &w_before)| {
            world
                .person(pid)
                .is_some_and(|p| p.alive && p.wealth != w_before)
        })
        .count();
    assert!(
        changed_households > 0,
        "Private household wealth of Commoners/Burghers should actively evolve across seasonal markets"
    );
}

#[test]
fn w6_guilds_actively_invest_and_spend_above_120g_treasury() {
    let mut world =
        SimWorld::new_with_rules(60311, WorldPreset::ThreeCrowns, standard_settled_rules());
    world.step_years(25);

    assert!(
        !world.guilds.is_empty(),
        "Expected at least one Guild to exist by Year 25 on ThreeCrowns"
    );

    let guild_id = world
        .guilds
        .iter()
        .find(|g| !g.chapters.is_empty())
        .map(|g| g.id)
        .unwrap_or(world.guilds[0].id);

    // Fund the guild well above the 120g investment threshold.
    let mut injected = 0u32;
    if let Some(g) = world.guilds.iter_mut().find(|g| g.id == guild_id) {
        let target = 360u32;
        if g.treasury < target {
            injected = target - g.treasury;
            g.treasury = target;
        }
    }
    if injected > 0 {
        world.economy_ledger.total_minted_gold = world
            .economy_ledger
            .total_minted_gold
            .saturating_add(injected as u64);
    }

    let start_treasury = world
        .guilds
        .iter()
        .find(|g| g.id == guild_id)
        .unwrap()
        .treasury;
    let mut saw_treasury_drop = false;

    for _ in 0..8 {
        world.step_days(30);
        let cur = world
            .guilds
            .iter()
            .find(|g| g.id == guild_id)
            .map(|g| g.treasury)
            .unwrap_or(0);
        if cur < start_treasury {
            saw_treasury_drop = true;
            break;
        }
    }

    assert!(
        saw_treasury_drop,
        "Guild with treasury {}g (> 120g) should actively invest/spend rather than passively hoarding indefinitely",
        start_treasury
    );
}

#[test]
fn w6_dynamic_property_valuations_and_rents_respond_to_economy() {
    let mut world =
        SimWorld::new_with_rules(60321, WorldPreset::ThreeCrowns, standard_settled_rules());
    world.step_years(20);

    assert!(
        !world.properties.is_empty(),
        "Expected private properties to exist by Year 20"
    );

    let mut non_hardcoded_count = 0usize;
    for prop in &world.properties {
        let tier = world
            .buildings
            .iter()
            .find(|b| b.id == prop.building_id)
            .map(|b| b.tier as u32)
            .unwrap_or(1);
        let legacy_val = 25 * tier;
        let legacy_rent = 2 * tier;
        if prop.estimated_value != legacy_val || prop.rent_per_season != legacy_rent {
            non_hardcoded_count += 1;
        }
    }

    assert!(
        non_hardcoded_count > 0,
        "Property estimated_value / rent_per_season must be dynamic rather than stuck at hardcoded 25*tier / 2*tier"
    );
}

// ============================================================================
// PILLAR 4: Realistic Multi-Town War Score, Grounded Warfare & Physical Navies
// ============================================================================

#[test]
fn w6_occupying_capital_of_multi_town_realm_does_not_hit_100_war_score() {
    let mut world =
        SimWorld::new_with_rules(60401, WorldPreset::ThreeCrowns, standard_settled_rules());
    world.step_years(5);

    let realms = independent_free_realms(&world);
    assert!(realms.len() >= 4, "Need >= 4 independent realms to build test setup");

    let attacker_realm = realms[0];
    let defender_cap_barony = realms[1];
    let defender_realm = titles::promote_realm_to_tier(&mut world, defender_cap_barony, TitleTier::Kingdom)
        .expect("promote_realm_to_tier to Kingdom must succeed");

    // Attach at least 2 additional vassal towns to defender_realm so it has >= 3 living towns.
    for &vassal in realms.iter().skip(2).take(2) {
        let _ = titles::set_liege(&mut world, vassal, Some(defender_realm));
    }
    titles::reconcile_all_titles(&mut world);

    let def_towns = titles::realm_towns(&world, defender_realm);
    assert!(
        def_towns.len() >= 3,
        "Defender realm must have >= 3 living towns (got {})",
        def_towns.len()
    );
    let defender_cap = prepare_war_pair(&mut world, attacker_realm, defender_realm)
        .expect("Defender must have capital town");

    let war_id = war::declare_war(
        &mut world,
        attacker_realm,
        defender_realm,
        WarType::Conquest,
        Some(defender_cap),
        None,
    )
    .expect("declare_war between living non-imprisoned rulers must succeed");

    let outcome = war::apply_occupation_war_score(&mut world, war_id, defender_cap, attacker_realm);
    assert!(
        outcome.is_none(),
        "Occupying only the capital of a multi-town realm must NOT immediately end the war at 100% score"
    );

    let war = world
        .active_wars
        .iter()
        .find(|w| w.id == war_id)
        .expect("War should remain active after single capital occupation");
    let score = war.score_for(attacker_realm);
    assert!(
        score < 100,
        "Occupying only the capital of a {}-town realm must keep war score < 100 (got {})",
        def_towns.len(),
        score
    );
}

#[test]
fn w6_resident_tied_garrison_strength_drops_when_levies_mustered() {
    let mut world =
        SimWorld::new_with_rules(60411, WorldPreset::ThreeCrowns, standard_settled_rules());
    world.step_years(6);

    let realms = independent_free_realms(&world);
    assert!(realms.len() >= 2, "Need >= 2 independent realms");

    // Pick an attacker whose capital has positive garrison_strength and plenty of residents.
    let attacker_realm = realms
        .iter()
        .copied()
        .find(|&rid| {
            world
                .title(rid)
                .and_then(|t| t.capital_town.or(t.town_id))
                .and_then(|tid| world.town(tid))
                .is_some_and(|t| t.alive && t.garrison_strength > 0 && t.residents.len() >= 15)
        })
        .expect("Need an attacker realm with positive garrison_strength");
    let defender_realm = realms
        .iter()
        .copied()
        .find(|&rid| rid != attacker_realm)
        .expect("Need a distinct defender realm");

    let attacker_cap = world
        .title(attacker_realm)
        .and_then(|t| t.capital_town.or(t.town_id))
        .unwrap();
    let defender_cap = prepare_war_pair(&mut world, attacker_realm, defender_realm).unwrap();

    let garrison_before = world.town(attacker_cap).unwrap().garrison_strength;
    assert!(garrison_before > 0);

    let war_id = war::declare_war(
        &mut world,
        attacker_realm,
        defender_realm,
        WarType::Conquest,
        Some(defender_cap),
        None,
    )
    .expect("declare_war must succeed");

    let army_id = war::muster_realm_army(&mut world, attacker_realm, war_id, Some(defender_cap))
        .expect("muster_realm_army should raise a field army");
    let army = world
        .armies
        .iter()
        .find(|a| a.id == army_id)
        .expect("Mustered army must exist");
    assert!(
        !army.soldiers.is_empty(),
        "Mustered army must contain real living soldiers"
    );

    let garrison_after = world.town(attacker_cap).unwrap().garrison_strength;
    assert!(
        garrison_after < garrison_before,
        "Resident-tied garrison_strength must drop when levies are mustered away (before={}, after={})",
        garrison_before,
        garrison_after
    );
}

#[test]
fn w6_rally_cooldown_enforced_after_army_disband_or_shatter() {
    let mut world =
        SimWorld::new_with_rules(60421, WorldPreset::ThreeCrowns, standard_settled_rules());
    world.step_years(6);

    let realms = independent_free_realms(&world);
    assert!(realms.len() >= 2, "Need >= 2 independent realms");
    let attacker_realm = realms[0];
    let defender_realm = realms[1];
    let defender_cap = prepare_war_pair(&mut world, attacker_realm, defender_realm).unwrap();

    let war_id = war::declare_war(
        &mut world,
        attacker_realm,
        defender_realm,
        WarType::Conquest,
        Some(defender_cap),
        None,
    )
    .expect("declare_war must succeed");

    let army_id = war::muster_realm_army(&mut world, attacker_realm, war_id, Some(defender_cap))
        .expect("Initial muster should succeed");

    // Disband / shatter the army and verify rally_cooldown_days is set and blocks instant re-muster.
    war::disband_army(&mut world, army_id);
    let cd = world.title(attacker_realm).unwrap().rally_cooldown_days;
    assert!(
        cd > 0,
        "Disbanding/shattering an army must set Title.rally_cooldown_days > 0 (got {})",
        cd
    );

    let blocked = war::muster_realm_army(&mut world, attacker_realm, war_id, Some(defender_cap));
    assert!(
        blocked.is_none(),
        "muster_realm_army must be blocked while rally_cooldown_days ({}) > 0",
        cd
    );

    // Step past the cooldown and confirm cooldown ticks down to 0.
    world.step_days(cd as u32 + 2);
    let cd_after = world.title(attacker_realm).unwrap().rally_cooldown_days;
    assert_eq!(
        cd_after, 0,
        "rally_cooldown_days must tick down to 0 after waiting out cooldown (got {})",
        cd_after
    );
}

#[test]
fn w6_physical_ships_have_captains_or_build_timers_and_zero_inland_lake_ships() {
    let mut world = SimWorld::new_with_rules(
        60431,
        WorldPreset::TwinContinentsStrait,
        standard_settled_rules(),
    );

    let mut saw_shipyard_queue = false;
    let mut saw_ocean_ship = false;
    let mut saw_captained_ship = false;

    for _ in 0..35 {
        world.step_years(1);
        for town in world.towns.iter().filter(|t| t.alive) {
            if !town.shipyard_queue.is_empty() {
                saw_shipyard_queue = true;
            }
        }
        for ship in world.ships.iter().filter(|s| s.active) {
            saw_ocean_ship = true;
            assert!(
                topology::is_ocean_tile(&world, ship.tile.0, ship.tile.1),
                "Active ship {:?} at {:?} must be on an ocean tile (zero inland-lake ships!)",
                ship.id,
                ship.tile
            );
            if let Some(cid) = ship.captain_id {
                assert!(
                    world.person(cid).is_some_and(|p| p.alive),
                    "Ship {:?} captain {:?} must be a living person",
                    ship.id,
                    cid
                );
                saw_captained_ship = true;
            }
        }
    }

    assert!(
        saw_ocean_ship || saw_shipyard_queue,
        "Expected maritime shipbuilding or active ocean ships on TwinContinentsStrait by Year 35"
    );
    if saw_ocean_ship {
        assert!(
            saw_captained_ship || saw_shipyard_queue,
            "Physical ships must have real captain_id assignments or shipyard_queue build timers"
        );
    }
}

// ============================================================================
// PILLAR 5: Unified Politics, PeasantCommune, Multi-Member Factions & Councils
// ============================================================================

#[test]
fn w6_peasant_commune_government_form_and_tribune_title() {
    assert_eq!(GovernmentForm::PeasantCommune.label(), "Peasant Commune");
    assert_eq!(
        GovernmentForm::PeasantCommune.ruler_title(TitleTier::Barony, false),
        "Tribune"
    );
    assert_eq!(
        GovernmentForm::PeasantCommune.ruler_title(TitleTier::Kingdom, false),
        "Tribune"
    );
    assert_eq!(
        GovernmentForm::PeasantCommune.ruler_title(TitleTier::Duchy, true),
        "Tribune"
    );

    let mut world =
        SimWorld::new_with_rules(60501, WorldPreset::ThreeCrowns, standard_settled_rules());
    let realms = independent_free_realms(&world);
    assert!(!realms.is_empty());
    let commune_id = realms[0];
    if let Some(t) = world.title_mut(commune_id) {
        t.government = GovernmentForm::PeasantCommune;
    }
    politics::refresh_realm_council(&mut world, commune_id);
    world.step_years(5);

    assert_eq!(
        world.title(commune_id).unwrap().government,
        GovernmentForm::PeasantCommune
    );
    assert_zero_forbidden(&world, "PeasantCommune government form 5yr sim");
}

#[test]
fn w6_multi_member_factions_form_organically_under_empire_stress() {
    let mut world =
        SimWorld::new_with_rules(60511, WorldPreset::ThreeCrowns, standard_settled_rules());
    world.step_years(5);

    let realms = independent_free_realms(&world);
    assert!(
        realms.len() >= 5,
        "Need >= 5 independent realms on Standard ThreeCrowns (got {})",
        realms.len()
    );

    let emp_id = titles::promote_realm_to_tier(&mut world, realms[0], TitleTier::Empire)
        .expect("promote_realm_to_tier to Empire must succeed");
    for &v in realms.iter().skip(1) {
        let _ = titles::set_liege(&mut world, v, Some(emp_id));
    }
    titles::reconcile_all_titles(&mut world);

    // Apply sustained imperial strain and clear temporary fealty locks so vassals may coalesce.
    let mut max_faction_size = 0usize;
    for _ in 0..16 {
        if let Some(emp) = world.title_mut(emp_id) {
            if emp.dissolved_year.is_none() {
                emp.tax_law = ObligationLevel::High;
                emp.levy_law = ObligationLevel::High;
                emp.legitimacy = 15;
                emp.administrative_decadence = 85;
            }
        }
        world.town_locks.town_fealty_lock_until.clear();
        world.town_locks.crushed_rebellion_until.clear();
        world.step_days(90);

        for fac in world.factions.iter().filter(|f| f.active) {
            max_faction_size = max_faction_size.max(fac.member_titles.len());
        }
        if max_faction_size >= 2 {
            break;
        }
    }

    assert!(
        max_faction_size >= 2,
        "Expected at least one multi-member faction (>= 2 members) during empire stress run, max observed={}",
        max_faction_size
    );
}

#[test]
fn w6_set_realm_laws_enforces_five_year_cooldown_and_five_seat_council() {
    let mut world =
        SimWorld::new_with_rules(60521, WorldPreset::ThreeCrowns, standard_settled_rules());
    world.step_years(6);

    let realm_id = independent_free_realms(&world)[0];
    let ruler_id = world.title(realm_id).unwrap().holder.unwrap();
    world.inhabited_person = Some(ruler_id);

    // Verify 5-seat council populates cleanly.
    politics::refresh_realm_council(&mut world, realm_id);
    let council = &world.title(realm_id).unwrap().council;
    let filled_seats = [
        council.marshal,
        council.steward,
        council.spymaster,
        council.court_chaplain,
        council.chancellor,
    ]
    .iter()
    .filter(|s| s.is_some())
    .count();
    assert!(
        filled_seats >= 3,
        "Mature realm 5-seat council should staff councillors (got {}/5)",
        filled_seats
    );

    // First law change must succeed and record last_law_change_year.
    let initial_tax = world.title(realm_id).unwrap().tax_law;
    let next_tax = if initial_tax == ObligationLevel::High {
        ObligationLevel::Low
    } else {
        ObligationLevel::High
    };
    let year_first = world.clock.year;
    let res1 = inhabit::execute_command(
        &mut world,
        PlayerCommand::SetRealmLaws {
            realm_id,
            tax: Some(next_tax),
            levy: None,
            authority: None,
            succession: None,
            zealous_policy: None,
        },
    );
    assert!(res1.ok, "First SetRealmLaws should succeed: {}", res1.message);
    assert_eq!(
        world.title(realm_id).unwrap().last_law_change_year,
        year_first,
        "SetRealmLaws must update Title.last_law_change_year"
    );

    // Immediate second change (and +2 years later) must be rejected by the 5-year cooldown.
    let res2 = inhabit::execute_command(
        &mut world,
        PlayerCommand::SetRealmLaws {
            realm_id,
            tax: Some(initial_tax),
            levy: None,
            authority: None,
            succession: None,
            zealous_policy: None,
        },
    );
    assert!(
        !res2.ok,
        "SetRealmLaws must reject immediate repeat change within 5-year cooldown"
    );

    world.step_years(2);
    // Keep inhabiting current ruler in case of succession; ensure adult ruler so cooldown (not minority) is tested.
    if let Some(cur_holder) = world.title(realm_id).and_then(|t| t.holder) {
        if let Some(p) = world.person_mut(cur_holder) {
            if p.age < 16 {
                p.age = 20;
            }
        }
        world.inhabited_person = Some(cur_holder);
    }
    let res3 = inhabit::execute_command(
        &mut world,
        PlayerCommand::SetRealmLaws {
            realm_id,
            tax: Some(initial_tax),
            levy: None,
            authority: None,
            succession: None,
            zealous_policy: None,
        },
    );
    assert!(
        !res3.ok,
        "SetRealmLaws must still reject change only 2 years after last_law_change_year"
    );

    // After 5+ total years, law change must be allowed again.
    world.step_years(4);
    if let Some(cur_holder) = world.title(realm_id).and_then(|t| t.holder) {
        if let Some(p) = world.person_mut(cur_holder) {
            if p.age < 16 {
                p.age = 20;
            }
        }
        world.inhabited_person = Some(cur_holder);
    }
    let res4 = inhabit::execute_command(
        &mut world,
        PlayerCommand::SetRealmLaws {
            realm_id,
            tax: Some(initial_tax),
            levy: None,
            authority: None,
            succession: None,
            zealous_policy: None,
        },
    );
    assert!(
        res4.ok,
        "SetRealmLaws should succeed once 5-year cooldown has elapsed: {}",
        res4.message
    );
}

// ============================================================================
// PILLAR 6: Culture Traditions/Axes, Faith Institutions & Divergent Tech
// ============================================================================

#[test]
fn w6_cultures_carry_distinct_ethos_and_dialect_seed() {
    let mut world = SimWorld::new_with_rules(
        60601,
        WorldPreset::OldWorldAndNewWorld,
        standard_settled_rules(),
    );

    assert!(
        world.cultures.len() >= 2,
        "OldWorldAndNewWorld should start with >= 2 distinct cultures"
    );

    let mut nonzero_ethos = 0usize;
    let mut distinct_dialects: BTreeSet<u16> = BTreeSet::new();
    let mut distinct_ethos: BTreeSet<[i8; 4]> = BTreeSet::new();

    for c in &world.cultures {
        if c.ethos != [0, 0, 0, 0] {
            nonzero_ethos += 1;
        }
        distinct_ethos.insert(c.ethos);
        distinct_dialects.insert(c.dialect_seed);
    }

    assert!(
        nonzero_ethos > 0,
        "Cultures must carry non-zero ethos axes [martial, mercantile, pious, traditional]"
    );
    assert!(
        distinct_dialects.len() >= 2,
        "Distinct ancestral cultures must have distinct dialect_seed values (got {:?})",
        distinct_dialects
    );

    world.step_years(35);
    let post_dialects: BTreeSet<u16> = world.cultures.iter().map(|c| c.dialect_seed).collect();
    assert!(
        post_dialects.len() >= 2,
        "Cultures across continents must remain distinct over multi-decade sim"
    );
}

#[test]
fn w6_holy_orders_recruit_multiple_knights_and_no_duplicates_per_faith() {
    let mut world =
        SimWorld::new_with_rules(60611, WorldPreset::ThreeCrowns, standard_settled_rules());
    world.step_years(50);

    // No duplicate Holy Orders of the same kind for the same faith.
    let mut seen_faith_kind: BTreeSet<(FaithId, u8)> = BTreeSet::new();
    for order in &world.orders {
        let k = match order.kind {
            OrderKind::MonasticScholars => 0u8,
            OrderKind::HolyKnights => 1u8,
        };
        assert!(
            seen_faith_kind.insert((order.faith_id, k)),
            "Duplicate HolyOrder ({:?}) spawned for faith {:?}",
            order.kind,
            order.faith_id
        );
    }

    if !world.orders.is_empty() {
        // Step a bit further to ensure existing orders have had time to mature and recruit.
        world.step_years(10);
        let max_living_members = world
            .orders
            .iter()
            .map(|o| {
                o.members
                    .iter()
                    .filter(|&&pid| world.person(pid).is_some_and(|p| p.alive))
                    .count()
            })
            .max()
            .unwrap_or(0);
        assert!(
            max_living_members >= 2,
            "Mature Holy Orders must recruit multiple living knights/members (>= 2), max={}",
            max_living_members
        );
    }
}

#[test]
fn w6_divergent_tech_priorities_coastal_vs_inland_realms() {
    let mut world = SimWorld::new_with_rules(
        60621,
        WorldPreset::TwinContinentsStrait,
        standard_settled_rules(),
    );
    world.step_years(30);

    let living: Vec<&Town> = world.towns.iter().filter(|t| t.alive).collect();
    assert!(living.len() >= 4, "Need >= 4 living towns");

    let distinct_tech_sets: BTreeSet<Vec<TechId>> = living
        .iter()
        .map(|t| t.known_techs.iter().copied().collect())
        .collect();
    let distinct_focuses: BTreeSet<Option<TechId>> =
        living.iter().map(|t| t.active_research_focus).collect();

    assert!(
        distinct_tech_sets.len() >= 2 || distinct_focuses.len() >= 2,
        "Towns should pursue divergent tech paths rather than one identical conveyor belt"
    );

    let coastal: Vec<&Town> = living.iter().copied().filter(|t| t.has_ocean_access).collect();
    let inland: Vec<&Town> = living
        .iter()
        .copied()
        .filter(|t| !t.has_ocean_access)
        .collect();

    if !coastal.is_empty() && !inland.is_empty() {
        let maritime_techs = [TechId::Sailing, TechId::Shipbuilding, TechId::Cartography];
        let coastal_maritime_avg = coastal
            .iter()
            .map(|t| {
                maritime_techs
                    .iter()
                    .filter(|tech| t.known_techs.contains(tech))
                    .count()
            })
            .sum::<usize>() as f64
            / coastal.len() as f64;
        let inland_maritime_avg = inland
            .iter()
            .map(|t| {
                maritime_techs
                    .iter()
                    .filter(|tech| t.known_techs.contains(tech))
                    .count()
            })
            .sum::<usize>() as f64
            / inland.len() as f64;

        assert!(
            coastal_maritime_avg >= inland_maritime_avg,
            "Coastal realms (avg {:.2}) should prioritize maritime tech at least as strongly as inland realms (avg {:.2})",
            coastal_maritime_avg,
            inland_maritime_avg
        );
    }
}

// ============================================================================
// PILLAR 7: Intel Diplomacy, Multi-Agent Schemes, Smart Exiles & Scarce Mysticism
// ============================================================================

#[test]
fn w6_active_schemes_recruit_real_agents() {
    let mut world =
        SimWorld::new_with_rules(60701, WorldPreset::ThreeCrowns, standard_settled_rules());

    let mut total_schemes_observed = 0usize;
    let mut max_agents_observed = 0usize;

    for _ in 0..45 {
        world.step_years(1);
        for sc in world.schemes.iter().filter(|s| s.active) {
            total_schemes_observed += 1;
            max_agents_observed = max_agents_observed.max(sc.agents.len());
            for &aid in &sc.agents {
                assert!(
                    world.person(aid).is_some_and(|p| p.alive),
                    "Scheme {:?} agent {:?} must be a living person",
                    sc.id,
                    aid
                );
            }
        }
    }

    assert!(
        total_schemes_observed > 0,
        "Expected active intrigue schemes during 45-year Standard ThreeCrowns run"
    );
    assert!(
        max_agents_observed >= 1,
        "Active schemes must recruit real agents (agents.len() >= 1), not remain 100% 0-agent solo plots"
    );
}

#[test]
fn w6_smart_exiles_seek_friendly_refuge_and_outlaw_bands_stay_outside_towns() {
    let mut world =
        SimWorld::new_with_rules(60711, WorldPreset::ThreeCrowns, standard_settled_rules());
    world.step_years(5);

    let living: Vec<TownId> = world
        .towns
        .iter()
        .filter(|t| t.alive)
        .map(|t| t.id)
        .collect();
    assert!(living.len() >= 2, "Need >= 2 living towns");

    // Pick two towns on the same landmass in different realms and make sure town_a knows town_b.
    let mut pair = None;
    'outer: for &a in &living {
        let ca = world.town(a).unwrap().center;
        let lma = topology::landmass_at(&world, ca.0, ca.1);
        let ra = titles::top_liege(&world, world.town(a).unwrap().barony_title);
        for &b in &living {
            if a == b {
                continue;
            }
            let cb = world.town(b).unwrap().center;
            let rb = titles::top_liege(&world, world.town(b).unwrap().barony_title);
            if topology::landmass_at(&world, cb.0, cb.1) == lma
                && ra != rb
                && !war::are_realms_at_war(&world, ra, rb)
            {
                pair = Some((a, b));
                break 'outer;
            }
        }
    }
    let (town_a, town_b) = pair.expect("Need two peaceful towns on same landmass in distinct realms");
    if let Some(ta) = world.town_mut(town_a) {
        ta.known_towns.insert(town_b);
    }

    let victim = world
        .town(town_a)
        .unwrap()
        .residents
        .iter()
        .copied()
        .find(|&pid| {
            world.person(pid).is_some_and(|p| {
                p.alive
                    && p.age >= 18
                    && !matches!(p.role, SocialRole::Ruler { .. })
            })
        })
        .expect("Need a non-ruler adult resident to banish");

    travel::banish_person(&mut world, victim, town_a);
    let vp = world.person(victim).unwrap();
    assert!(
        !matches!(
            vp.role,
            SocialRole::Outcast {
                kind: OutcastKind::Outlaw
            }
        ),
        "Smart exile with a known friendly/neutral town ({:?}) must seek refuge instead of immediately flipping to Outlaw (role={:?})",
        town_b,
        vp.role
    );

    // Step 15 years and verify zero outlaw_inside_town violations.
    world.step_years(15);
    assert_eq!(
        run_diagnostics(&world).outlaw_inside_town,
        0,
        "Outlaws must never reside inside towns"
    );
}

#[test]
fn w6_mythic_site_enforces_post_delve_cooldown_and_scarce_mysticism() {
    let mut rules = standard_settled_rules();
    rules.mysticism = MysticismMode::Grounded;
    let mut world = SimWorld::new_with_rules(60721, WorldPreset::ThreeCrowns, rules);
    assert!(
        !world.mythic_sites.is_empty(),
        "Grounded mysticism world should place MythicSites"
    );

    world.step_years(50);

    for site in &world.mythic_sites {
        if site.delves_completed > 0 {
            let last_yr = site.last_delved_year.unwrap_or(0);
            assert!(
                site.cooldown_until_year > last_yr,
                "MythicSite {:?} must set post-delve cooldown_until_year ({}) > last_delved_year ({})",
                site.id,
                site.cooldown_until_year,
                last_yr
            );
            assert!(
                site.delves_completed <= 15,
                "MythicSite {:?} must not be farmed endlessly by Year 50 (delves_completed={})",
                site.id,
                site.delves_completed
            );
        }
    }
}

#[test]
fn w6_chronicle_causal_chains_and_seen_ages_no_endless_repeats() {
    let mut world =
        SimWorld::new_with_rules(60731, WorldPreset::ThreeCrowns, standard_settled_rules());
    world.step_years(50);

    let causal_links = world
        .chronicle
        .iter()
        .filter(|e| e.sparked_by.is_some())
        .count();
    assert!(
        causal_links > 0,
        "Expected real causal Chronicle chains (sparked_by.is_some()) wired via origin_chronicle_id over 50 years"
    );

    // Verify seen_ages tracks historical ages without endlessly repeating labels.
    if !world.named_ages.is_empty() {
        assert!(
            !world.seen_ages.is_empty(),
            "SimWorld.seen_ages must record named historical ages"
        );
        let distinct_names: BTreeSet<&str> =
            world.named_ages.iter().map(|a| a.name.as_str()).collect();
        assert_eq!(
            distinct_names.len(),
            world.named_ages.len(),
            "Named historical ages should not repeat previously seen age labels (ages={:?})",
            world
                .named_ages
                .iter()
                .map(|a| a.name.as_str())
                .collect::<Vec<_>>()
        );
    }
}

// ============================================================================
// PILLAR 8: Living Geography, Authentic Ruins & 73/73 Forbidden Invariants
// ============================================================================

#[test]
fn w6_post_y25_devastated_starving_town_decays_into_historical_ruin() {
    let mut world =
        SimWorld::new_with_rules(60801, WorldPreset::ThreeCrowns, standard_settled_rules());
    world.step_years(26);
    assert!(world.clock.year >= 26);

    let doomed_town_id = world
        .towns
        .iter()
        .filter(|t| t.alive)
        .min_by_key(|t| t.residents.len())
        .map(|t| t.id)
        .expect("Need a living town");
    let doomed_name = world.town(doomed_town_id).unwrap().name.clone();
    let ruins_before = world.ruins.len();

    // Sustain severe devastation & starvation on the doomed town after Year 25.
    let mut fell = false;
    for _ in 0..15 {
        if !world.town(doomed_town_id).is_some_and(|t| t.alive) {
            fell = true;
            break;
        }
        if let Some(t) = world.town_mut(doomed_town_id) {
            t.stockpiles[GoodKind::Grain as usize] = 0;
            t.stockpiles[GoodKind::Bread as usize] = 0;
            t.stockpiles[GoodKind::Fish as usize] = 0;
            t.treasury = 0;
            t.unrest = 100;
            t.plague_severity = 90;
            t.food_price_bp = 450;
        }
        let residents = world.town(doomed_town_id).unwrap().residents.clone();
        // Keep only a tiny starving remnant (<= 4 people) with critically low hunger/health.
        for (i, pid) in residents.iter().copied().enumerate() {
            if i >= 4 {
                people::on_person_died(&mut world, pid, DeathCause::Starvation);
            } else if let Some(p) = world.person_mut(pid) {
                p.hunger = 0;
                p.health = p.health.min(15);
            }
        }
        world.step_years(1);
    }

    assert!(
        fell,
        "Post-Y25 devastated/starving town {} must decay into a HistoricalRuin rather than staying immortal forever",
        doomed_name
    );
    assert!(
        world.ruins.len() > ruins_before
            && world.ruins.iter().any(|r| r.old_town_name == doomed_name),
        "Collapsed town {} must leave an authentic HistoricalRuin in world.ruins",
        doomed_name
    );
}

#[test]
fn w6_multi_seed_73_forbidden_invariants_zero() {
    let cases = [
        (60811, WorldPreset::OldWorldAndNewWorld),
        (60812, WorldPreset::TwinContinentsStrait),
        (60813, WorldPreset::MountainSpinePangaea),
    ];

    for (seed, preset) in cases {
        let mut world = SimWorld::new_with_rules(seed, preset, standard_settled_rules());
        world.step_years(35);
        let diag = run_diagnostics(&world);
        assert_eq!(
            diag.ruler_living_outside_ruled_realm, 0,
            "73rd invariant ruler_living_outside_ruled_realm failed on {:?} seed {}",
            preset, seed
        );
        assert_eq!(
            diag.total_forbidden_violations(),
            0,
            "73/73 forbidden invariants failed on {:?} seed {}:\n{}",
            preset,
            seed,
            format_diagnostics_report(&diag)
        );
    }
}

// ============================================================================
// WAVE 6 FULL EXPANSION: 56 Techs, 89 Invariants, Story Engine, Geography,
// Prefix Hygiene, God Tools, Non-State Geopolitics & Cross-Agent Wiring
// ============================================================================

fn small_settled_rules() -> WorldRules {
    WorldRules {
        map_size: WorldSize::Small,
        wanderer_start: false,
        ..Default::default()
    }
}

#[test]
fn w6_56_techs_origin_gates_and_exposure_roundtrip() {
    assert_eq!(
        TechId::ALL.len(),
        56,
        "TechId::ALL must contain exactly 56 technologies"
    );

    let unique: BTreeSet<TechId> = TechId::ALL.iter().copied().collect();
    assert_eq!(unique.len(), 56, "TechId::ALL must contain 56 unique TechIds");

    let expected_new_15: [(TechId, Era, TechOriginGate); 15] = [
        (TechId::TerraceFarming, Era::Era2, TechOriginGate::Highland),
        (
            TechId::StirrupsAndCompositeBows,
            Era::Era2,
            TechOriginGate::Steppe,
        ),
        (TechId::ClinkerLongships, Era::Era2, TechOriginGate::Coastal),
        (TechId::DeepShaftMining, Era::Era3, TechOriginGate::Highland),
        (
            TechId::CanalLocksAndDikes,
            Era::Era4,
            TechOriginGate::Floodplain,
        ),
        (TechId::CharcoalCoppicing, Era::Era1, TechOriginGate::Forest),
        (
            TechId::SaltPreservation,
            Era::Era1,
            TechOriginGate::SaltOrTrade,
        ),
        (
            TechId::DoubleEntryBookkeeping,
            Era::Era3,
            TechOriginGate::SaltOrTrade,
        ),
        (TechId::RoyalPostalRelays, Era::Era4, TechOriginGate::Any),
        (
            TechId::QuarantineLazarettos,
            Era::Era4,
            TechOriginGate::Coastal,
        ),
        (TechId::StarFortresses, Era::Era5, TechOriginGate::Any),
        (TechId::Manufactories, Era::Era6, TechOriginGate::Any),
        (TechId::DiplomaticCiphers, Era::Era5, TechOriginGate::Any),
        (TechId::LettersOfMarque, Era::Era5, TechOriginGate::Coastal),
        (TechId::PublicPamphlets, Era::Era6, TechOriginGate::Any),
    ];

    for (tech, expected_era, expected_gate) in expected_new_15 {
        assert_eq!(
            tech.era(),
            expected_era,
            "Tech {:?} era mismatch",
            tech
        );
        assert_eq!(
            tech.origin_gate(),
            expected_gate,
            "Tech {:?} origin_gate mismatch",
            tech
        );
        assert!(
            !tech.label().trim().is_empty(),
            "Tech {:?} must have a non-empty label",
            tech
        );
        assert!(
            !tech.effect_summary().trim().is_empty(),
            "Tech {:?} must have a non-empty effect_summary",
            tech
        );
        assert!(
            tech.cost() >= 1000,
            "Tech {:?} cost must be >= 1000",
            tech
        );
    }

    // Verify dormant_techs and tech_exposure round-trip cleanly across JSON and binary saves.
    let mut world =
        SimWorld::new_with_rules(60901, WorldPreset::Classic, small_settled_rules());
    let town_id = world
        .towns
        .iter()
        .find(|t| t.alive)
        .map(|t| t.id)
        .expect("Need a living town");
    {
        let town = world.town_mut(town_id).unwrap();
        town.dormant_techs.insert(TechId::TerraceFarming);
        town.dormant_techs.insert(TechId::SaltPreservation);
        town.tech_exposure.insert(TechId::ClinkerLongships, 420);
        town.tech_exposure
            .insert(TechId::DoubleEntryBookkeeping, 875);
    }

    let json = save::to_json_save(&world).expect("JSON save must succeed");
    let reloaded_json = save::from_json_save(&json).expect("JSON reload must succeed");
    let t_json = reloaded_json.town(town_id).unwrap();
    assert!(t_json.dormant_techs.contains(&TechId::TerraceFarming));
    assert!(t_json.dormant_techs.contains(&TechId::SaltPreservation));
    assert_eq!(
        t_json.tech_exposure.get(&TechId::ClinkerLongships),
        Some(&420)
    );
    assert_eq!(
        t_json.tech_exposure.get(&TechId::DoubleEntryBookkeeping),
        Some(&875)
    );

    let bin = save::to_binary_save(&world).expect("Binary save must succeed");
    let reloaded_bin = save::from_binary_save(&bin).expect("Binary reload must succeed");
    let t_bin = reloaded_bin.town(town_id).unwrap();
    assert_eq!(t_bin.dormant_techs, t_json.dormant_techs);
    assert_eq!(t_bin.tech_exposure, t_json.tech_exposure);
}

#[test]
fn w6_89_forbidden_invariants_diagnostics_and_report_coverage() {
    let mut world =
        SimWorld::new_with_rules(60902, WorldPreset::ThreeCrowns, small_settled_rules());
    let clean_diag = run_diagnostics(&world);
    let clean_report = format_diagnostics_report(&clean_diag);
    assert!(
        clean_report.contains("across 92 invariants"),
        "format_diagnostics_report must audit all 92 invariants, got:\n{}",
        clean_report
    );
    assert_eq!(
        clean_diag.total_forbidden_violations(),
        0,
        "Fresh small world must have 0 forbidden violations:\n{}",
        clean_report
    );

    // 1. memory_bank_slot_overflow (> 6 personal memories)
    if let Some(p) = world.people.iter_mut().find(|p| p.alive) {
        let mut bank = NotableMemoryBank::default();
        for i in 0..7u32 {
            bank.personal.push(TimedMemory {
                year: 1 + i,
                group: MemoryGroup::Personal,
                weight: 5,
                tag: format!("mem_{}", i),
                text: format!("Memory {}", i),
            });
        }
        p.memory_bank = Some(bank);
    }

    // 2. biome_cap_or_precept_contradiction (CrusadingZeal + SilentContemplation)
    // Fix Year-1 empty-faith precondition: push a minimal valid Faith fixture if none exists yet.
    if world.faiths.is_empty() {
        world.faiths.push(Faith {
            id: FaithId(0),
            name: "Test Orthodoxy".to_string(),
            color_idx: 0,
            founder_id: None,
            head_of_faith: None,
            holy_site_town: None,
            parent_faith: None,
            is_heresy: false,
            is_syncretic: false,
            doctrines: Vec::new(),
            fervor: 60,
            founded_year: 1,
            clerical_decadence: 0,
            syncretic_with: BTreeSet::new(),
            organization: FaithOrganization::default(),
            formed_year: 1,
            liturgical_language_heritage: None,
            precepts: Vec::new(),
        });
    }
    if let Some(f) = world.faiths.first_mut() {
        f.precepts.push(FaithPrecept::CrusadingZeal);
        f.precepts.push(FaithPrecept::SilentContemplation);
    }

    // 3. ore_reserve_underflow_or_negative_scar (scar > 100)
    world.tile_ecology.push(TileEcology {
        ore_reserve: 0,
        forest_scar: 101,
        soil_scar: 0,
        ash_cover: 0,
    });

    // 4. stu_tracker_count_desync (turning_point_count != seen_bits.count_ones())
    world.stu_tracker.seen_bits = 0b1011;
    world.stu_tracker.turning_point_count = 1;

    // 5. dangling_arc_actor_or_town (active arc pointing to out-of-bounds PersonId)
    let first_town_id = world.towns[0].id;
    world.story_arcs.push(StoryArc {
        id: 1,
        kind: StoryArcKind::BloodFeud,
        stage: ArcStage::Rising,
        title: "Broken Feud".to_string(),
        primary_actor: PersonId(999_999),
        secondary_actor: None,
        town_id: first_town_id,
        target_town: None,
        started_year: 1,
        progress: 25,
        summary: "Dangling test arc".to_string(),
        event_log: Vec::new(),
    });

    // 6. domicile_gold_conservation (inactive domicile retaining treasury > 0)
    let leader_id = world
        .people
        .iter()
        .find(|p| p.alive)
        .map(|p| p.id)
        .unwrap();
    world.domiciles.push(LandlessDomicile {
        id: 1,
        name: "Abandoned Camp".to_string(),
        kind: DomicileKind::AdventurerCamp,
        purpose: CampPurpose::RelicDelving,
        leader_id,
        members: vec![leader_id],
        tile: world.towns[0].center,
        treasury: 50,
        provisions: 0,
        active: false,
        founded_year: 1,
    });

    // 7. trade_post_landlocked_or_ruined (active trade post on ruined/non-alive town)
    let ruined_town_id = TownId(999_999);
    let owner_realm = world.titles[0].id;
    world.trade_posts.push(ForeignTradePost {
        id: 1,
        owner_realm,
        host_town: ruined_town_id,
        built_year: 1,
        active: true,
        seasonal_revenue: 10,
    });

    // 8. timelapse_frame_monotonic (year goes backwards: 20 -> 10)
    world.timelapse_frames.push(TimelapseFrame {
        year: 20,
        total_pop: 100,
        town_owners: Vec::new(),
    });
    world.timelapse_frames.push(TimelapseFrame {
        year: 10,
        total_pop: 90,
        town_owners: Vec::new(),
    });

    // 9. persistent_inland_exclaves (alive inland town isolated > 25 years)
    if let Some(t) = world.towns.iter_mut().find(|t| t.alive) {
        t.is_exclave = true;
        t.has_ocean_access = false;
        t.years_isolated_from_core = 30;
    }

    // 10. closed_population_violations (non-zero external spawn after Year 0)
    if world.initial_year0_population == 0 {
        world.initial_year0_population = world.people.iter().filter(|p| p.alive).count() as u32;
    }
    world.external_spawns_after_y0 = 1;

    // 11. orphaned_wanderer_or_refugee (unfounded wanderer band with zero members)
    let first_culture_id = world
        .cultures
        .first()
        .map(|c| c.id)
        .unwrap_or(CultureId(0));
    world.wanderer_bands.push(WandererBand {
        id: 999,
        leader: leader_id,
        members: Vec::new(),
        culture_id: first_culture_id,
        tile: world.towns[0].center,
        target_site: world.towns[0].center,
        town_name: "Ghost Band".to_string(),
        campfire_lit: false,
        camp_days: 0,
        founded_town: None,
        is_nomadic: false,
        nomad_migrations_left: 0,
        nomad_raid_cooldown: 0,
    });

    let diag = run_diagnostics(&world);
    assert!(diag.memory_bank_slot_overflow >= 1);
    assert!(diag.biome_cap_or_precept_contradiction >= 1);
    assert!(diag.ore_reserve_underflow_or_negative_scar >= 1);
    assert!(diag.stu_tracker_count_desync >= 1);
    assert!(diag.dangling_arc_actor_or_town >= 1);
    assert!(diag.domicile_gold_conservation >= 1);
    assert!(diag.trade_post_landlocked_or_ruined >= 1);
    assert!(diag.timelapse_frame_monotonic >= 1);
    assert!(diag.persistent_inland_exclaves >= 1);
    assert!(diag.closed_population_violations >= 1);
    assert!(diag.orphaned_wanderer_or_refugee >= 1);
    assert!(diag.total_forbidden_violations() >= 11);

    let report = format_diagnostics_report(&diag);
    for key in [
        "memory_bank_slot_overflow",
        "biome_cap_or_precept_contradiction",
        "ore_reserve_underflow_or_negative_scar",
        "stu_tracker_count_desync",
        "dangling_arc_actor_or_town",
        "domicile_gold_conservation",
        "trade_post_landlocked_or_ruined",
        "timelapse_frame_monotonic",
        "persistent_inland_exclaves",
        "closed_population_violations",
        "orphaned_wanderer_or_refugee",
    ] {
        assert!(
            report.contains(&format!("FAIL {}:", key)),
            "format_diagnostics_report must report FAIL {}:\n{}",
            key,
            report
        );
    }
}

#[test]
fn w6_director_init_shock_and_step_year() {
    let mut world =
        SimWorld::new_with_rules(60903, WorldPreset::Classic, small_settled_rules());
    director::init_director(&mut world);

    assert_eq!(world.director.phase, DirectorPhase::BuildUp);
    assert_eq!(world.director.phase_years_elapsed, 0);
    assert_eq!(world.director.deck.len(), ShockCard::ALL.len());
    assert!(world.director.active_shocks.is_empty());
    assert_eq!(world.director.total_shocks_triggered, 0);

    let start_year = world.clock.year;
    director::trigger_shock(&mut world, ShockCard::VolcanicWinter);
    assert_eq!(world.director.total_shocks_triggered, 1);
    assert_eq!(world.director.active_shocks.len(), 1);
    assert_eq!(
        world.director.active_shocks[0].card,
        ShockCard::VolcanicWinter
    );
    assert_eq!(world.director.active_shocks[0].started_year, start_year);
    assert!(world.director.active_shocks[0].ends_year > start_year);

    let ends_year = world.director.active_shocks[0].ends_year;
    director::step_year_director(&mut world);
    assert_eq!(world.director.phase_years_elapsed, 1);
    assert_eq!(
        world.director.active_shocks.len(),
        1,
        "Shock must remain active before ends_year"
    );

    world.clock.year = ends_year;
    director::step_year_director(&mut world);
    assert_eq!(world.director.phase_years_elapsed, 2);
    assert!(
        world.director.active_shocks.is_empty(),
        "Expired shock must be cleared once clock.year >= ends_year"
    );
}

#[test]
fn w6_story_arcs_reconcile_on_death_or_ruin() {
    let mut world =
        SimWorld::new_with_rules(60904, WorldPreset::ThreeCrowns, small_settled_rules());
    let living_towns: Vec<TownId> = world
        .towns
        .iter()
        .filter(|t| t.alive && !t.residents.is_empty())
        .map(|t| t.id)
        .collect();
    assert!(living_towns.len() >= 2, "Need >= 2 living towns");

    let town_a = living_towns[0];
    let town_b = living_towns[1];
    let actor_a = world.town(town_a).unwrap().residents[0];
    let actor_b = world.town(town_b).unwrap().residents[0];

    world.story_arcs.push(StoryArc {
        id: 10,
        kind: StoryArcKind::ExiledPretender,
        stage: ArcStage::Rising,
        title: "Pretender's Claim".to_string(),
        primary_actor: actor_a,
        secondary_actor: None,
        town_id: town_a,
        target_town: Some(town_b),
        started_year: 1,
        progress: 40,
        summary: "Test actor death reconciliation".to_string(),
        event_log: Vec::new(),
    });
    world.story_arcs.push(StoryArc {
        id: 11,
        kind: StoryArcKind::BorderWarden,
        stage: ArcStage::Climax,
        title: "Warden of the Frontier".to_string(),
        primary_actor: actor_b,
        secondary_actor: None,
        town_id: town_b,
        target_town: None,
        started_year: 1,
        progress: 70,
        summary: "Test town ruin reconciliation".to_string(),
        event_log: Vec::new(),
    });

    assert_eq!(arcs::active_arc_count_for_town(&world, town_a), 1);
    assert_eq!(arcs::active_arc_count_for_town(&world, town_b), 1);

    // Kill actor_a and ruin town_b, then reconcile.
    if let Some(p) = world.person_mut(actor_a) {
        p.alive = false;
    }
    if let Some(t) = world.town_mut(town_b) {
        t.alive = false;
    }

    arcs::reconcile_on_death_or_ruin(&mut world);

    assert_eq!(world.story_arcs[0].stage, ArcStage::Failed);
    assert_eq!(world.story_arcs[1].stage, ArcStage::Failed);
    assert_eq!(arcs::active_arc_count_for_town(&world, town_a), 0);
    assert_eq!(arcs::active_arc_count_for_town(&world, town_b), 0);
    assert_eq!(run_diagnostics(&world).dangling_arc_actor_or_town, 0);
}

#[test]
fn w6_regional_struggles_record_catalyst_updates_points() {
    let mut world =
        SimWorld::new_with_rules(60905, WorldPreset::Classic, small_settled_rules());
    let region_id = world
        .regions
        .first()
        .map(|r| r.id)
        .expect("World must have at least one BiomeRegion");
    let realm_id = world.titles[0].id;

    world.struggles.push(RegionalStruggle {
        id: 1,
        name: "Marchland Contest".to_string(),
        region_id,
        phase: StrugglePhase::Opportunity,
        hostility_pts: 0,
        conciliation_pts: 0,
        participating_realms: vec![realm_id],
        started_year: 1,
        ended_year: None,
        ends_when: "Hostility or conciliation threshold reached".to_string(),
        event_log: Vec::new(),
    });

    struggles::record_catalyst(&mut world, region_id, StruggleCatalyst::BorderSkirmish, 15);
    struggles::record_catalyst(&mut world, region_id, StruggleCatalyst::SiegeFall, 25);
    struggles::record_catalyst(&mut world, region_id, StruggleCatalyst::Embargo, 10);
    assert_eq!(world.struggles[0].hostility_pts, 50);
    assert_eq!(world.struggles[0].conciliation_pts, 0);

    struggles::record_catalyst(&mut world, region_id, StruggleCatalyst::TradePact, 12);
    struggles::record_catalyst(&mut world, region_id, StruggleCatalyst::RoyalMarriage, 18);
    struggles::record_catalyst(&mut world, region_id, StruggleCatalyst::FaithConversion, 5);
    assert_eq!(world.struggles[0].hostility_pts, 50);
    assert_eq!(world.struggles[0].conciliation_pts, 35);

    // Ended struggles ignore further catalysts.
    world.struggles[0].phase = StrugglePhase::Ended;
    struggles::record_catalyst(&mut world, region_id, StruggleCatalyst::SiegeFall, 100);
    struggles::record_catalyst(&mut world, region_id, StruggleCatalyst::TradePact, 100);
    assert_eq!(world.struggles[0].hostility_pts, 50);
    assert_eq!(world.struggles[0].conciliation_pts, 35);
}

#[test]
fn w6_narrative_db_stu_bits_and_notable_memory_cap() {
    let mut world =
        SimWorld::new_with_rules(60906, WorldPreset::Classic, small_settled_rules());
    world.stu_tracker = StUSurpriseTracker::default();

    assert!(narrative_db::record_stu_bit(&mut world, 0));
    assert!(!narrative_db::record_stu_bit(&mut world, 0));
    assert!(narrative_db::record_stu_bit(&mut world, 7));
    assert!(narrative_db::record_stu_bit(&mut world, 63));
    assert!(!narrative_db::record_stu_bit(&mut world, 64));

    assert_eq!(
        world.stu_tracker.turning_point_count,
        world.stu_tracker.seen_bits.count_ones()
    );
    assert_eq!(world.stu_tracker.turning_point_count, 3);
    assert_eq!(run_diagnostics(&world).stu_tracker_count_desync, 0);

    // NotableMemoryBank caps both personal and world slots at <= 6, retaining highest weights.
    let mut bank = NotableMemoryBank::default();
    for i in 1..=10u8 {
        narrative_db::push_notable_memory(
            &mut bank,
            TimedMemory {
                year: i as u32,
                group: MemoryGroup::Personal,
                weight: i,
                tag: format!("p_{}", i),
                text: format!("Personal event {}", i),
            },
        );
    }
    for i in 1..=9u8 {
        narrative_db::push_notable_memory(
            &mut bank,
            TimedMemory {
                year: i as u32,
                group: MemoryGroup::World,
                weight: i,
                tag: format!("w_{}", i),
                text: format!("World event {}", i),
            },
        );
    }

    assert_eq!(bank.personal.len(), 6);
    assert_eq!(bank.world.len(), 6);
    assert!(
        bank.personal.iter().all(|m| m.weight >= 5),
        "Personal memory cap should evict lowest-weight entries: {:?}",
        bank.personal
    );
    assert!(
        bank.world.iter().all(|m| m.weight >= 4),
        "World memory cap should evict lowest-weight entries: {:?}",
        bank.world
    );
}

#[test]
fn w6_world_geography_landmarks_quirks_ecology_and_town_edges() {
    assert_eq!(BiomeArchetype::ALL.len(), 6);
    for arch in BiomeArchetype::ALL {
        assert!(!arch.label().trim().is_empty());
    }

    assert_eq!(LandmarkKind::ALL.len(), 8);
    for lm in LandmarkKind::ALL {
        assert!(!lm.label().trim().is_empty());
    }

    assert_eq!(WorldSeedQuirk::ALL.len(), 4);
    for q in WorldSeedQuirk::ALL {
        assert!(!q.label().trim().is_empty());
    }

    let eco = TileEcology::default();
    assert_eq!(eco.ore_reserve, 0);
    assert_eq!(eco.forest_scar, 0);
    assert_eq!(eco.soil_scar, 0);
    assert_eq!(eco.ash_cover, 0);

    // Verify new BiomeRegionKind variants exist and are distinct.
    let new_regions: BTreeSet<BiomeRegionKind> = [
        BiomeRegionKind::Jungle,
        BiomeRegionKind::Savanna,
        BiomeRegionKind::Taiga,
    ]
    .into_iter()
    .collect();
    assert_eq!(new_regions.len(), 3);

    // Verify fresh towns default to control == 100 and TownEdge/EdgeKind schema round-trips.
    let mut world =
        SimWorld::new_with_rules(60907, WorldPreset::Classic, small_settled_rules());
    let living: Vec<TownId> = world
        .towns
        .iter()
        .filter(|t| t.alive)
        .map(|t| t.id)
        .collect();
    assert!(living.len() >= 2, "Need >= 2 living towns");
    for &tid in &living {
        assert_eq!(
            world.town(tid).unwrap().control,
            100,
            "Freshly generated town {:?} must default to control == 100",
            tid
        );
    }

    let a = living[0];
    let b = living[1];
    let c = world.town(a).unwrap().center;
    world.town_edges = vec![
        TownEdge {
            a,
            b,
            kind: EdgeKind::Overland,
            distance: 14,
            chokepoint_tile: None,
        },
        TownEdge {
            a,
            b,
            kind: EdgeKind::River,
            distance: 18,
            chokepoint_tile: Some(c),
        },
        TownEdge {
            a,
            b,
            kind: EdgeKind::MountainPass,
            distance: 22,
            chokepoint_tile: Some(c),
        },
        TownEdge {
            a,
            b,
            kind: EdgeKind::SeaLane,
            distance: 30,
            chokepoint_tile: None,
        },
    ];
    let json = save::to_json_save(&world).expect("Save with TownEdges must succeed");
    let reloaded = save::from_json_save(&json).expect("Reload with TownEdges must succeed");
    assert_eq!(reloaded.town_edges.len(), 4);
    assert_eq!(reloaded.town_edges[2].kind, EdgeKind::MountainPass);
}

#[test]
fn w6_kingdom_empire_promotion_prefix_hygiene_and_khanate_titles() {
    assert_eq!(GovernmentForm::SteppeKhanate.label(), "Steppe Khanate");
    assert_eq!(
        GovernmentForm::SteppeKhanate.ruler_title(TitleTier::Empire, false),
        "Great Khan"
    );
    assert_eq!(
        GovernmentForm::SteppeKhanate.ruler_title(TitleTier::Kingdom, false),
        "Khan"
    );
    assert_eq!(
        GovernmentForm::SteppeKhanate.ruler_title(TitleTier::Duchy, false),
        "Khan"
    );
    assert_eq!(
        GovernmentForm::SteppeKhanate.ruler_title(TitleTier::Barony, true),
        "Khan"
    );

    for tier in [
        TitleTier::Barony,
        TitleTier::Duchy,
        TitleTier::Kingdom,
        TitleTier::Empire,
    ] {
        assert_eq!(
            GovernmentForm::PeasantCommune.ruler_title(tier, false),
            "Tribune"
        );
    }

    assert_eq!(
        titles::strip_tier_prefix("Kingdom of Duchy of Oakhaven"),
        "Oakhaven"
    );
    assert_eq!(
        titles::strip_tier_prefix("Empire of Kingdom of Barony of Aldermere"),
        "Aldermere"
    );

    // Promote a realm through Duchy -> Kingdom -> Empire and verify clean title naming & zero doubled prefixes.
    let mut world =
        SimWorld::new_with_rules(60908, WorldPreset::ThreeCrowns, small_settled_rules());
    let realms = independent_free_realms(&world);
    assert!(!realms.is_empty(), "Need at least one independent realm");

    let mut cur = realms[0];
    for target_tier in [TitleTier::Duchy, TitleTier::Kingdom, TitleTier::Empire] {
        if let Ok(promoted) = titles::promote_realm_to_tier(&mut world, cur, target_tier) {
            cur = promoted;
        }
    }

    let forbidden_double_prefixes = [
        "Kingdom of Grand Duchy of",
        "Kingdom of Kingdom",
        "Empire of Kingdom of",
        "Empire of Empire",
        "Duchy of Duchy",
        "Barony of Barony",
        "Baron of Barony of",
    ];
    for title in world.titles.iter().filter(|t| t.dissolved_year.is_none()) {
        for bad in forbidden_double_prefixes {
            assert!(
                !title.name.contains(bad),
                "Title '{}' must never contain double prefix '{}'",
                title.name,
                bad
            );
        }
    }

    let diag = run_diagnostics(&world);
    assert_eq!(diag.duplicate_or_malformed_realm_names, 0);
    assert_eq!(diag.ruler_living_outside_ruled_realm, 0);
}

#[test]
fn w6_god_tools_gating_respects_rules_flag() {
    let mut rules = small_settled_rules();
    rules.god_tools_enabled = false;
    let mut world = SimWorld::new_with_rules(60909, WorldPreset::Classic, rules);
    director::init_director(&mut world);

    let town_id = world
        .towns
        .iter()
        .find(|t| t.alive)
        .map(|t| t.id)
        .expect("Need a living town");
    let food_before = world.town(town_id).unwrap().granary_food;

    // Rejected when rules.god_tools_enabled == false.
    let res_bless_off = inhabit::execute_command(
        &mut world,
        PlayerCommand::GodToolBlessTown { town_id },
    );
    assert!(
        !res_bless_off.ok,
        "GodToolBlessTown must be rejected when god_tools_enabled == false"
    );
    assert_eq!(world.town(town_id).unwrap().granary_food, food_before);

    let res_shock_off = inhabit::execute_command(
        &mut world,
        PlayerCommand::GodToolTriggerShock {
            card: ShockCard::RedDeath,
        },
    );
    assert!(
        !res_shock_off.ok,
        "GodToolTriggerShock must be rejected when god_tools_enabled == false"
    );
    assert_eq!(world.director.total_shocks_triggered, 0);

    // Accepted when rules.god_tools_enabled == true.
    world.rules.god_tools_enabled = true;

    let res_bless_on = inhabit::execute_command(
        &mut world,
        PlayerCommand::GodToolBlessTown { town_id },
    );
    assert!(
        res_bless_on.ok,
        "GodToolBlessTown must succeed when god_tools_enabled == true: {}",
        res_bless_on.message
    );
    assert!(world.town(town_id).unwrap().granary_food > food_before);

    let res_shock_on = inhabit::execute_command(
        &mut world,
        PlayerCommand::GodToolTriggerShock {
            card: ShockCard::RedDeath,
        },
    );
    assert!(
        res_shock_on.ok,
        "GodToolTriggerShock must succeed when god_tools_enabled == true: {}",
        res_shock_on.message
    );
    assert_eq!(world.director.total_shocks_triggered, 1);
}

#[test]
fn w6_phonetics_aesthetics_precepts_and_28_milestones() {
    assert_eq!(MilestoneKind::ALL.len(), 28);
    let unique_ms: BTreeSet<MilestoneKind> = MilestoneKind::ALL.iter().copied().collect();
    assert_eq!(unique_ms.len(), 28);

    let mut seen_tiers: BTreeSet<MilestoneTier> = BTreeSet::new();
    for m in MilestoneKind::ALL {
        assert!(!m.label().trim().is_empty());
        seen_tiers.insert(m.tier());
    }
    assert_eq!(
        seen_tiers.len(),
        4,
        "All 4 MilestoneTier levels (Bronze/Silver/Gold/Mythic) must be represented"
    );

    assert_eq!(CulturalObsession::ALL.len(), 6);
    for ob in CulturalObsession::ALL {
        assert!(!ob.label().trim().is_empty());
    }

    assert_eq!(FaithPrecept::ALL.len(), 6);
    let unique_precepts: BTreeSet<FaithPrecept> = FaithPrecept::ALL.iter().copied().collect();
    assert_eq!(unique_precepts.len(), 6);

    assert_eq!(PhoneticProfile::ALL.len(), 6);
    let unique_phonetics: BTreeSet<PhoneticProfile> =
        PhoneticProfile::ALL.iter().copied().collect();
    assert_eq!(unique_phonetics.len(), 6);

    let aesthetics = CultureAesthetics::default();
    assert_ne!(aesthetics.primary_rgb, [0, 0, 0]);
    assert_ne!(aesthetics.accent_rgb, [0, 0, 0]);
}

#[test]
fn w6_non_state_geopolitics_and_domicile_gold_conservation() {
    let mut world =
        SimWorld::new_with_rules(60910, WorldPreset::ThreeCrowns, small_settled_rules());
    let realms = independent_free_realms(&world);
    assert!(realms.len() >= 2, "Need >= 2 independent realms");
    let realm_a = realms[0];
    let realm_b = realms[1];
    let host_town = world
        .title(realm_b)
        .and_then(|t| t.capital_town.or(t.town_id))
        .expect("Target realm must have a capital town");
    let leader_id = world
        .people
        .iter()
        .find(|p| p.alive)
        .map(|p| p.id)
        .unwrap();

    let (circ_before, expected_before) = compute_world_gold_totals(&world);

    world.diplomatic_plays.push(DiplomaticPlay {
        id: 1,
        initiator_realm: realm_a,
        target_realm: realm_b,
        target_town: Some(host_town),
        demand_label: "Border Concession".to_string(),
        escalation: 25,
        supporters_atk: vec![realm_a],
        supporters_def: vec![realm_b],
        started_year: 1,
        resolves_year: 3,
        resolved: false,
    });
    world.trade_posts.push(ForeignTradePost {
        id: 1,
        owner_realm: realm_a,
        host_town,
        built_year: 1,
        active: true,
        seasonal_revenue: 15,
    });
    world.spy_networks.push(SpyNetwork {
        id: 1,
        owner_realm: realm_a,
        target_town: host_town,
        strength: 30,
        compromised: false,
        last_operation: None,
        ops_completed: 0,
        operation_log: Vec::new(),
    });
    world.domiciles.push(LandlessDomicile {
        id: 1,
        name: "Free Company of the Stag".to_string(),
        kind: DomicileKind::AdventurerCamp,
        purpose: CampPurpose::MercenaryService,
        leader_id,
        members: vec![leader_id],
        tile: world.town(host_town).unwrap().center,
        treasury: 150,
        provisions: 40,
        active: true,
        founded_year: 1,
    });
    world.economy_ledger.total_minted_gold = world
        .economy_ledger
        .total_minted_gold
        .saturating_add(150);

    let (circ_after, expected_after) = compute_world_gold_totals(&world);
    assert_eq!(
        circ_after,
        circ_before + 150,
        "compute_world_gold_totals must count active LandlessDomicile treasury"
    );
    assert_eq!(expected_after, expected_before + 150);

    let diag = run_diagnostics(&world);
    assert_eq!(diag.gold_conservation_drift, 0);
    assert_eq!(diag.dangling_play_or_domicile_ref, 0);
    assert_eq!(diag.domicile_gold_conservation, 0);
    assert_eq!(diag.trade_post_landlocked_or_ruined, 0);
}

#[test]
fn w6_cross_agent_wiring_smoke_test() {
    let mut world =
        SimWorld::new_with_rules(60911, WorldPreset::ThreeCrowns, small_settled_rules());

    // 1. HistoricalDirector init + step_year_director
    director::init_director(&mut world);
    director::step_year_director(&mut world);
    assert_eq!(world.director.phase_years_elapsed, 1);

    // 2. RegionalStruggle catalyst hook
    let region_id = world.regions[0].id;
    let realms = independent_free_realms(&world);
    assert!(realms.len() >= 2, "Need >= 2 independent realms");
    world.struggles.push(RegionalStruggle {
        id: 1,
        name: "Smoke Struggle".to_string(),
        region_id,
        phase: StrugglePhase::Opportunity,
        hostility_pts: 0,
        conciliation_pts: 0,
        participating_realms: vec![realms[0], realms[1]],
        started_year: 1,
        ended_year: None,
        ends_when: "Ends on peace or conquest".to_string(),
        event_log: Vec::new(),
    });
    struggles::record_catalyst(&mut world, region_id, StruggleCatalyst::TradePact, 10);
    assert_eq!(world.struggles[0].conciliation_pts, 10);

    // 3. Systemic crisis hook (safe at both early and late years)
    climate::maybe_trigger_systemic_crisis(&mut world);

    // 4. Physical envoy proposal arrival hook
    let realm_a = realms[0];
    let realm_b = realms[1];
    let origin_town = world
        .title(realm_a)
        .and_then(|t| t.capital_town.or(t.town_id))
        .expect("realm_a capital");
    let dest_town = world
        .title(realm_b)
        .and_then(|t| t.capital_town.or(t.town_id))
        .expect("realm_b capital");
    let envoy_id = world.town(origin_town).unwrap().residents[0];
    let _resolved = diplomacy::resolve_envoy_proposal(
        &mut world,
        envoy_id,
        origin_town,
        dest_town,
        PactKind::TradeCharter,
        realm_b,
    );

    assert_zero_forbidden(&world, "Wave 6 cross-agent wiring smoke test");
}

// ============================================================================
// WAVE 6B: CLOSED-SYSTEM THERMOSTAT, HUMAN CLARITY & MATERIAL CULTURE
// ============================================================================

fn assert_closed_population_conservation(world: &SimWorld, ctx: &str) {
    let living = world.people.iter().filter(|p| p.alive).count() as u32;
    assert!(
        world.initial_year0_population > 0,
        "{}: initial_year0_population must be > 0",
        ctx
    );
    assert_eq!(
        world.initial_year0_population.saturating_add(world.total_births),
        living.saturating_add(world.total_deaths),
        "{}: closed population conservation failed (init={} + births={} != living={} + deaths={})",
        ctx,
        world.initial_year0_population,
        world.total_births,
        living,
        world.total_deaths
    );
    assert_eq!(
        world.external_spawns_after_y0, 0,
        "{}: external_spawns_after_y0 must be 0, got {}",
        ctx, world.external_spawns_after_y0
    );
    let diag = run_diagnostics(world);
    assert_eq!(
        diag.closed_population_violations, 0,
        "{}: closed_population_violations must be 0",
        ctx
    );
}

#[test]
fn w6b_closed_population_conservation_and_roundtrip() {
    let mut world =
        SimWorld::new_with_rules(61001, WorldPreset::ThreeCrowns, small_settled_rules());
    assert_closed_population_conservation(&world, "fresh Year-1 world");

    world.step_years(60);
    assert_closed_population_conservation(&world, "after 60 years");
    assert!(
        world.total_births > 0,
        "Expected organic births over 60 years, got 0"
    );
    assert!(
        world.total_deaths > 0,
        "Expected natural/organic deaths over 60 years, got 0"
    );

    // JSON Save -> Reload -> Resume 5 years
    let json = save::to_json_save(&world).expect("JSON save must succeed");
    let mut reloaded_json = save::from_json_save(&json).expect("JSON reload must succeed");
    assert_eq!(
        reloaded_json.initial_year0_population,
        world.initial_year0_population
    );
    assert_eq!(reloaded_json.total_births, world.total_births);
    assert_eq!(reloaded_json.total_deaths, world.total_deaths);
    assert_eq!(
        reloaded_json.external_spawns_after_y0,
        world.external_spawns_after_y0
    );
    assert_closed_population_conservation(&reloaded_json, "after JSON reload");
    reloaded_json.step_years(5);
    assert_closed_population_conservation(&reloaded_json, "after JSON reload + 5y resume");

    // Binary (bincode) Save -> Reload -> Resume 5 years
    let bin = save::to_binary_save(&world).expect("Binary save must succeed");
    let mut reloaded_bin = save::from_binary_save(&bin).expect("Binary reload must succeed");
    assert_eq!(
        reloaded_bin.initial_year0_population,
        world.initial_year0_population
    );
    assert_eq!(reloaded_bin.total_births, world.total_births);
    assert_eq!(reloaded_bin.total_deaths, world.total_deaths);
    assert_eq!(
        reloaded_bin.external_spawns_after_y0,
        world.external_spawns_after_y0
    );
    assert_closed_population_conservation(&reloaded_bin, "after bincode reload");
    reloaded_bin.step_years(5);
    assert_closed_population_conservation(&reloaded_bin, "after bincode reload + 5y resume");
}

#[test]
fn w6b_staggered_founder_age_pyramid() {
    let world =
        SimWorld::new_with_rules(61002, WorldPreset::ThreeCrowns, standard_settled_rules());

    let mut children = 0usize;
    let mut prime_adults = 0usize;
    let mut mature_adults = 0usize;
    let mut elders = 0usize;
    let mut age_histogram: BTreeMap<u16, usize> = BTreeMap::new();
    let mut total_living = 0usize;

    for p in world.people.iter().filter(|p| p.alive) {
        total_living += 1;
        *age_histogram.entry(p.age).or_insert(0) += 1;
        match p.age {
            2..=15 => children += 1,
            16..=30 => prime_adults += 1,
            31..=46 => mature_adults += 1,
            47.. => elders += 1,
            _ => {}
        }
    }

    assert!(total_living >= 40, "Need >= 40 living Year-1 people, got {}", total_living);
    assert!(
        children > 0,
        "Year-1 pyramid must include children (2..=15), got 0"
    );
    assert!(
        prime_adults > 0,
        "Year-1 pyramid must include prime adults (16..=30), got 0"
    );
    assert!(
        mature_adults > 0,
        "Year-1 pyramid must include mature adults (31..=46), got 0"
    );
    assert!(
        elders > 0,
        "Year-1 pyramid must include elders (47+), got 0"
    );

    let max_single_age = age_histogram.values().copied().max().unwrap_or(0);
    assert!(
        max_single_age * 4 < total_living,
        "Year-1 population must not have a synchronized cohort block (max single age count = {} / {})",
        max_single_age,
        total_living
    );
    assert!(
        age_histogram.len() >= 20,
        "Year-1 population should span >= 20 distinct ages, got {}",
        age_histogram.len()
    );
}

#[test]
fn w6b_wild_food_logistic_k_gompertz_and_plague_immunity() {
    // 1. Staggered founder age sampler
    let mut rng = SimRng::from_seed(61003);
    let mut c_child = 0usize;
    let mut c_prime = 0usize;
    let mut c_mature = 0usize;
    let mut c_elder = 0usize;
    let mut hist: BTreeMap<u8, usize> = BTreeMap::new();
    for _ in 0..400 {
        let age = demography::roll_staggered_founder_age(&mut rng);
        *hist.entry(age).or_insert(0) += 1;
        match age {
            2..=15 => c_child += 1,
            16..=30 => c_prime += 1,
            31..=46 => c_mature += 1,
            47.. => c_elder += 1,
            _ => {}
        }
    }
    assert!(c_child > 0 && c_prime > 0 && c_mature > 0 && c_elder > 0,
        "roll_staggered_founder_age must cover all 4 brackets: child={} prime={} mature={} elder={}",
        c_child, c_prime, c_mature, c_elder
    );
    assert!(
        hist.values().copied().max().unwrap_or(0) < 80,
        "roll_staggered_founder_age must not bunch into a single synchronized cohort"
    );

    // 2. Wild food base + seasonal wild food drop under VolcanicWinter
    let mut world =
        SimWorld::new_with_rules(61003, WorldPreset::ThreeCrowns, small_settled_rules());
    let tid = world
        .towns
        .iter()
        .find(|t| t.alive && !t.residents.is_empty())
        .map(|t| t.id)
        .expect("Need a living town");
    let center = world.town(tid).unwrap().center;
    let wild_base = demography::compute_town_wild_food_base(&world, center);
    assert!(wild_base > 0, "Living town center must yield wild_food_base > 0");
    if let Some(t) = world.town_mut(tid) {
        t.wild_food_base = wild_base;
    }

    world.director.active_shocks.clear();
    assert!(!world.director.has_volcanic_winter());
    let normal_wild = demography::seasonal_wild_food(&world, world.town(tid).unwrap());
    assert!(normal_wild > 0, "Normal seasonal_wild_food must be > 0");

    world.director.active_shocks.push(ActiveWorldShock {
        card: ShockCard::VolcanicWinter,
        started_year: world.clock.year,
        ends_year: world.clock.year + 4,
        target_town: Some(tid),
        target_realm: None,
        summary: "Test volcanic winter".to_string(),
    });
    assert!(world.director.has_volcanic_winter());
    let winter_wild = demography::seasonal_wild_food(&world, world.town(tid).unwrap());
    assert!(
        winter_wild < normal_wild,
        "seasonal_wild_food must drop under VolcanicWinter (normal={}, winter={})",
        normal_wild,
        winter_wild
    );
    world.director.active_shocks.clear();

    // 3. Logistic carrying capacity (K, crowding_bp)
    let (k_cap, crowding_bp) = demography::compute_town_carrying_capacity(&world, world.town(tid).unwrap());
    assert!(k_cap > 0, "compute_town_carrying_capacity must return K > 0");
    assert!(crowding_bp > 0, "Populated town must have crowding_bp > 0");

    // 4. Seasonal fertility_bp (high when uncrowded+fed, drops when overcrowded/high-literacy, 0 when starving)
    let base_town = world.town(tid).unwrap().clone();

    let mut t_good = base_town.clone();
    t_good.crowding_bp = 4_000;
    t_good.literacy_pct = 5;
    t_good.consecutive_starve_seasons = 0;
    let fert_good = demography::seasonal_fertility_bp(&t_good, 8);

    let mut t_crowded = t_good.clone();
    t_crowded.crowding_bp = 12_000;
    let fert_crowded = demography::seasonal_fertility_bp(&t_crowded, 8);

    let mut t_literate = t_good.clone();
    t_literate.literacy_pct = 85;
    let fert_literate = demography::seasonal_fertility_bp(&t_literate, 8);

    let mut t_starving = t_good.clone();
    t_starving.consecutive_starve_seasons = 2;
    let fert_starving = demography::seasonal_fertility_bp(&t_starving, 0);

    assert!(fert_good > 0, "Uncrowded well-fed town must have positive fertility_bp");
    assert!(
        fert_crowded < fert_good,
        "Overcrowding must reduce fertility_bp (good={}, crowded={})",
        fert_good,
        fert_crowded
    );
    assert!(
        fert_literate < fert_good,
        "High literacy must reduce fertility_bp (good={}, literate={})",
        fert_good,
        fert_literate
    );
    assert_eq!(
        fert_starving, 0,
        "Starving town (food_months=0) must have 0 fertility_bp, got {}",
        fert_starving
    );

    // 5. Gompertz-Makeham seasonal_mortality_bp (smooth monotonic rise past age 40, medicine lowers, starvation escalates)
    let m40 = demography::seasonal_mortality_bp(40, &t_good, false, false, false, false);
    let m50 = demography::seasonal_mortality_bp(50, &t_good, false, false, false, false);
    let m60 = demography::seasonal_mortality_bp(60, &t_good, false, false, false, false);
    let m70 = demography::seasonal_mortality_bp(70, &t_good, false, false, false, false);
    let m80 = demography::seasonal_mortality_bp(80, &t_good, false, false, false, false);
    assert!(
        m40 <= m50 && m50 <= m60 && m60 <= m70 && m70 <= m80 && m80 > m40,
        "seasonal_mortality_bp must rise smoothly and monotonically past age 40: {:?}",
        [m40, m50, m60, m70, m80]
    );

    let m65_no_med = demography::seasonal_mortality_bp(65, &t_good, false, false, false, false);
    let m65_med = demography::seasonal_mortality_bp(65, &t_good, true, false, false, false);
    assert!(
        m65_med < m65_no_med,
        "Medicine must lower seasonal mortality hazard (no_med={}, med={})",
        m65_no_med,
        m65_med
    );

    let m35_fed = demography::seasonal_mortality_bp(35, &t_good, false, false, false, false);
    let m35_starve = demography::seasonal_mortality_bp(35, &t_starving, false, false, true, false);
    assert!(
        m35_starve > m35_fed,
        "Starvation must escalate seasonal mortality hazard (fed={}, starve={})",
        m35_fed,
        m35_starve
    );

    // 6. Plague immunity bitmask, density firebreak, and lazaretto mitigation
    let mut person = world
        .people
        .iter()
        .find(|p| p.alive)
        .expect("Need a living person")
        .clone();
    let strain_id: u16 = 3;
    let base_virulence_bp: u16 = 1_200;

    person.immune_strains_mask = 1u64 << (strain_id % 64);
    let exp_immune =
        plague::seasonal_plague_exposure_bp(&person, &t_good, strain_id, base_virulence_bp, false);
    assert_eq!(
        exp_immune, 0,
        "Person with immune_strains_mask bit set for strain {} must have 0 exposure",
        strain_id
    );

    person.immune_strains_mask = 0;
    let mut tiny_hamlet = t_good.clone();
    tiny_hamlet.residents = (0..6).map(PersonId).collect();
    tiny_hamlet.crowding_bp = 3_000;

    let mut packed_capital = t_good.clone();
    packed_capital.residents = (0..80).map(PersonId).collect();
    packed_capital.crowding_bp = 11_500;

    let exp_hamlet = plague::seasonal_plague_exposure_bp(
        &person,
        &tiny_hamlet,
        strain_id,
        base_virulence_bp,
        false,
    );
    let exp_capital = plague::seasonal_plague_exposure_bp(
        &person,
        &packed_capital,
        strain_id,
        base_virulence_bp,
        false,
    );
    assert!(exp_capital > 0, "Packed capital must have positive plague exposure");
    assert!(
        exp_hamlet < exp_capital,
        "Density firebreak must give tiny hamlet lower exposure than packed capital (hamlet={}, capital={})",
        exp_hamlet,
        exp_capital
    );

    let exp_capital_lazaretto = plague::seasonal_plague_exposure_bp(
        &person,
        &packed_capital,
        strain_id,
        base_virulence_bp,
        true,
    );
    assert!(
        exp_capital_lazaretto < exp_capital,
        "Lazaretto must reduce seasonal plague exposure (without={}, with={})",
        exp_capital,
        exp_capital_lazaretto
    );
}

#[test]
fn w6b_black_swan_min_year_duration_and_cooldown() {
    let mut rules = small_settled_rules();
    rules.director_pacing = DirectorPacing::Normal;
    let mut world = SimWorld::new_with_rules(61004, WorldPreset::ThreeCrowns, rules);
    director::init_director(&mut world);

    // Year 7 on Normal pacing must NOT trigger a Black Swan (min year >= 50)
    world.clock.year = 7;
    world.director.phase = DirectorPhase::Peak;
    world.director.phase_years_elapsed = 2;
    world.director.tension = 95;
    director::step_year_director(&mut world);
    assert_eq!(
        world.director.total_shocks_triggered, 0,
        "Director must NOT trigger a Black Swan at Year 7 on Normal pacing"
    );
    assert!(world.director.active_shocks.is_empty());

    // Cooldown must block back-to-back shocks even past Year 50
    world.clock.year = 60;
    world.director.phase = DirectorPhase::Peak;
    world.director.phase_years_elapsed = 2;
    world.director.tension = 95;
    world.director.cooldown_until_year = 85;
    director::step_year_director(&mut world);
    assert_eq!(
        world.director.total_shocks_triggered, 0,
        "Director must NOT trigger a shock while cooldown_until_year (85) > current year (60)"
    );
    assert!(world.director.active_shocks.is_empty());

    // Triggering RedDeath must last multiple years (not 1 summer!) and set cooldown on expiry
    world.clock.year = 90;
    world.director.cooldown_until_year = 0;
    director::trigger_shock(&mut world, ShockCard::RedDeath);
    assert_eq!(world.director.active_shocks.len(), 1);
    let sh = &world.director.active_shocks[0];
    assert_eq!(sh.card, ShockCard::RedDeath);
    assert!(
        sh.ends_year >= sh.started_year + 2,
        "RedDeath must last multiple years, not 1 summer (started={}, ends={})",
        sh.started_year,
        sh.ends_year
    );
    let ends_year = sh.ends_year;

    // Still active 1 year later
    world.clock.year = 91;
    director::step_year_director(&mut world);
    assert_eq!(
        world.director.active_shocks.len(),
        1,
        "RedDeath must remain active 1 year after start"
    );

    // Expires at ends_year and enforces cooldown_until_year > ends_year
    world.clock.year = ends_year;
    director::step_year_director(&mut world);
    assert!(
        world.director.active_shocks.is_empty(),
        "RedDeath must expire once clock.year >= ends_year"
    );
    assert!(
        world.director.cooldown_until_year > ends_year,
        "Expiring a Black Swan must set cooldown_until_year > ends_year (ends={}, cooldown={})",
        ends_year,
        world.director.cooldown_until_year
    );
}

#[test]
fn w6b_struggles_pacing_prefix_and_effects() {
    let mut world =
        SimWorld::new_with_rules(61005, WorldPreset::ThreeCrowns, small_settled_rules());
    world.struggles.clear();

    // Must NOT seed struggles before Year 20
    for y in 1..20u32 {
        world.clock.year = y;
        struggles::step_year_struggles(&mut world);
        assert!(
            world.struggles.is_empty(),
            "step_year_struggles must NOT seed a struggle before Year 20 (seeded at Year {})",
            y
        );
    }

    let region_id = world.regions[0].id;
    let realms = independent_free_realms(&world);
    assert!(realms.len() >= 2, "Need >= 2 independent realms");

    world.clock.year = 25;
    world.struggles.push(RegionalStruggle {
        id: 1,
        name: "Borderland Contest".to_string(),
        region_id,
        phase: StrugglePhase::Opportunity,
        hostility_pts: 0,
        conciliation_pts: 0,
        participating_realms: vec![realms[0], realms[1]],
        started_year: 25,
        ended_year: None,
        ends_when: "Hostility or Conciliation reaches 100.".to_string(),
        event_log: Vec::new(),
    });

    assert_eq!(
        struggles::active_struggle_phase_for_region(&world, region_id),
        Some(StrugglePhase::Opportunity)
    );

    struggles::record_catalyst(&mut world, region_id, StruggleCatalyst::BorderSkirmish, 50);
    assert!(
        !world.struggles[0].event_log.is_empty(),
        "record_catalyst must append a human-readable entry to RegionalStruggle.event_log"
    );
    let ends_lower = world.struggles[0].ends_when.trim_start().to_ascii_lowercase();
    assert!(
        !ends_lower.starts_with("ends when:"),
        "RegionalStruggle.ends_when must NOT start with redundant 'Ends when:' prefix, got '{}'",
        world.struggles[0].ends_when
    );
    assert_eq!(
        struggles::active_struggle_phase_for_region(&world, region_id),
        Some(world.struggles[0].phase)
    );

    // Ended struggle returns None for active_struggle_phase_for_region
    world.struggles[0].phase = StrugglePhase::Ended;
    assert_eq!(
        struggles::active_struggle_phase_for_region(&world, region_id),
        None
    );
}

#[test]
fn w6b_ship_crew_bounded_by_town_population() {
    let mut world = SimWorld::new_with_rules(
        61006,
        WorldPreset::TwinContinentsStrait,
        standard_settled_rules(),
    );

    // Find a coastal town with ocean access, give it maritime tech + dock + materials,
    // and ensure any ship built for it has crew_count bounded by its population.
    let coastal_tid = world
        .towns
        .iter()
        .find(|t| t.alive && t.has_ocean_access && t.residents.len() >= 10)
        .map(|t| t.id);

    if let Some(tid) = coastal_tid {
        if let Some(t) = world.town_mut(tid) {
            t.known_techs.insert(TechId::Sailing);
            t.known_techs.insert(TechId::Shipbuilding);
            t.treasury = t.treasury.max(400);
            t.stockpiles[GoodKind::Timber as usize] =
                t.stockpiles[GoodKind::Timber as usize].max(80);
            t.stockpiles[GoodKind::Cloth as usize] =
                t.stockpiles[GoodKind::Cloth as usize].max(30);
        }
    }

    // Track ships as they launch season-by-season so we check crew_count against
    // the home town's population at launch (e.g. never 18 sailors for a 14-person town!).
    let mut checked_ship_ids: BTreeSet<ShipId> = BTreeSet::new();
    for _ in 0..80 {
        world.step_days(15);
        for ship in &world.ships {
            if !ship.active || checked_ship_ids.contains(&ship.id) {
                continue;
            }
            checked_ship_ids.insert(ship.id);
            if let Some(ot) = ship.owner_town {
                if let Some(town) = world.town(ot) {
                    if town.alive && !town.residents.is_empty() {
                        let pop = town.residents.len();
                        assert!(
                            (ship.crew_count as usize) <= pop,
                            "Ship {:?} crew_count ({}) must be bounded by home town {} population ({})",
                            ship.id,
                            ship.crew_count,
                            town.name,
                            pop
                        );
                    }
                }
            }
        }
    }

    assert!(
        !checked_ship_ids.is_empty(),
        "Expected at least one ship to launch over 20 years on TwinContinentsStrait"
    );
}

#[test]
fn w6b_landmark_no_double_sunken_prefix() {
    let presets = [
        (61007, WorldPreset::Classic),
        (61017, WorldPreset::ShatteredArchipelago),
        (61027, WorldPreset::TwinContinentsStrait),
        (61037, WorldPreset::OldWorldAndNewWorld),
    ];

    let mut total_landmarks = 0usize;
    for (seed, preset) in presets {
        let world = SimWorld::new_with_rules(seed, preset, small_settled_rules());
        for lm in &world.landmarks {
            total_landmarks += 1;
            let trimmed = lm.name.trim();
            assert!(
                !trimmed.is_empty(),
                "Landmark {:?} on {:?} must have a non-empty name",
                lm.id,
                preset
            );
            assert!(
                !trimmed.to_ascii_lowercase().contains("sunken sunken"),
                "Landmark '{}' on {:?} must never contain 'Sunken Sunken'",
                trimmed,
                preset
            );
            let words: Vec<&str> = trimmed.split_whitespace().collect();
            for pair in words.windows(2) {
                assert!(
                    !pair[0].eq_ignore_ascii_case(pair[1]),
                    "Landmark '{}' on {:?} contains adjacent duplicate word '{}'",
                    trimmed,
                    preset,
                    pair[0]
                );
            }
        }
    }

    assert!(
        total_landmarks > 0,
        "Expected landmarks across test presets to be audited"
    );
}

#[test]
fn w6b_year1_phonetic_naming_and_ruin_unrest_honesty() {
    let mut world =
        SimWorld::new_with_rules(61008, WorldPreset::ThreeCrowns, standard_settled_rules());

    // Year-1 town names must be non-empty and unique
    let mut town_names: BTreeSet<String> = BTreeSet::new();
    let living_towns: Vec<&Town> = world.towns.iter().filter(|t| t.alive).collect();
    assert!(!living_towns.is_empty(), "Need living Year-1 towns");
    for t in &living_towns {
        let name = t.name.trim();
        assert!(!name.is_empty(), "Town {:?} must have a non-empty name", t.id);
        assert!(
            town_names.insert(name.to_ascii_lowercase()),
            "Duplicate Year-1 town name detected: '{}'",
            name
        );
    }

    // Year-1 house names must be non-empty and unique
    let mut house_names: BTreeSet<String> = BTreeSet::new();
    assert!(!world.houses.is_empty(), "Need Year-1 houses");
    for h in &world.houses {
        let name = h.name.trim();
        assert!(!name.is_empty(), "House {:?} must have a non-empty name", h.id);
        assert!(
            house_names.insert(name.to_ascii_lowercase()),
            "Duplicate Year-1 house name detected: '{}'",
            name
        );
    }

    // Town.last_unrest_breakdown & HistoricalRuin.fall_cause round-trip cleanly across JSON + bincode
    let target_tid = world.towns.iter().find(|t| t.alive).unwrap().id;
    let expected_breakdown = vec![
        "Heavy taxation (+8)".to_string(),
        "Winter grain shortage (+12)".to_string(),
    ];
    world.town_mut(target_tid).unwrap().last_unrest_breakdown = expected_breakdown.clone();

    let expected_fall_cause = "Abandoned after three consecutive winters of famine".to_string();
    let ruin_id = RuinId(world.ruins.len() as u32);
    let tile = world.town(target_tid).unwrap().center;
    world.ruins.push(HistoricalRuin {
        id: ruin_id,
        old_town_name: "Ashford".to_string(),
        tile,
        founded_year: 1,
        fell_year: 42,
        fall_cause: expected_fall_cause.clone(),
        buried_gold: 0,
        buried_stone: 10,
        lost_techs: Vec::new(),
        buried_artifacts: Vec::new(),
        delved_count: 0,
        resettled: false,
    });

    let json = save::to_json_save(&world).expect("JSON save must succeed");
    let reloaded_json = save::from_json_save(&json).expect("JSON reload must succeed");
    assert_eq!(
        reloaded_json.town(target_tid).unwrap().last_unrest_breakdown,
        expected_breakdown
    );
    assert_eq!(
        reloaded_json.ruins.last().unwrap().fall_cause,
        expected_fall_cause
    );

    let bin = save::to_binary_save(&world).expect("Binary save must succeed");
    let reloaded_bin = save::from_binary_save(&bin).expect("Binary reload must succeed");
    assert_eq!(
        reloaded_bin.town(target_tid).unwrap().last_unrest_breakdown,
        expected_breakdown
    );
    assert_eq!(
        reloaded_bin.ruins.last().unwrap().fall_cause,
        expected_fall_cause
    );
}

// ============================================================================
// WAVE 6C: VIABLE STARTERS, REVOLT DREAD, BANDIT/CAMP HYGIENE, 92ND INVARIANT,
//          GOV TIER PREFIXES, ACTIVE SPY OPS, STRUGGLE EFFECTS, PLAGUE & WALLS
// ============================================================================

#[test]
fn w6c_viable_starter_populations_and_rescaled_stages() {
    // 1. Exact rescaled SettlementStage::from_pop bands
    assert_eq!(SettlementStage::from_pop(0), SettlementStage::Camp);
    assert_eq!(SettlementStage::from_pop(12), SettlementStage::Camp);
    assert_eq!(SettlementStage::from_pop(26), SettlementStage::Camp);
    assert_eq!(SettlementStage::from_pop(27), SettlementStage::Hamlet);
    assert_eq!(SettlementStage::from_pop(44), SettlementStage::Hamlet);
    assert_eq!(SettlementStage::from_pop(45), SettlementStage::Village);
    assert_eq!(SettlementStage::from_pop(79), SettlementStage::Village);
    assert_eq!(SettlementStage::from_pop(80), SettlementStage::Town);
    assert_eq!(SettlementStage::from_pop(139), SettlementStage::Town);
    assert_eq!(SettlementStage::from_pop(140), SettlementStage::City);
    assert_eq!(SettlementStage::from_pop(219), SettlementStage::City);
    assert_eq!(SettlementStage::from_pop(220), SettlementStage::Metropolis);
    assert_eq!(SettlementStage::from_pop(400), SettlementStage::Metropolis);

    // 2. Standard seed with starting_camps: Some(4) on continental and archipelago presets
    for (seed, preset) in [
        (63001, WorldPreset::OldWorldAndNewWorld),
        (63002, WorldPreset::ShatteredArchipelago),
    ] {
        let rules = WorldRules {
            map_size: WorldSize::Standard,
            starting_camps: Some(4),
            wanderer_start: false,
            ..Default::default()
        };
        let world = SimWorld::new_with_rules(seed, preset, rules);

        let living_towns: Vec<&Town> = world.towns.iter().filter(|t| t.alive).collect();
        assert!(
            living_towns.len() >= 2,
            "{:?}: expected >= 2 living Y1 D1 starting camps, got {}",
            preset,
            living_towns.len()
        );

        let mut seen_centers: BTreeSet<(u16, u16)> = BTreeSet::new();
        for t in &living_towns {
            assert!(
                seen_centers.insert(t.center),
                "{:?}: duplicate starting town center tile {:?}",
                preset,
                t.center
            );
            let alive_res = t
                .residents
                .iter()
                .filter(|&&pid| world.person(pid).is_some_and(|p| p.alive))
                .count();
            assert!(
                alive_res >= 12,
                "{:?}: Y1 D1 camp '{}' started with non-viable pop {} (< 12)",
                preset,
                t.name,
                alive_res
            );
        }

        // Staggered ages across Y1 D1 founders
        let mut distinct_ages: BTreeSet<u16> = BTreeSet::new();
        let mut has_child = false;
        let mut has_prime = false;
        let mut has_mature = false;
        for p in world.people.iter().filter(|p| p.alive) {
            distinct_ages.insert(p.age);
            if (2..=15).contains(&p.age) {
                has_child = true;
            } else if (16..=32).contains(&p.age) {
                has_prime = true;
            } else if p.age >= 33 {
                has_mature = true;
            }
        }
        assert!(
            distinct_ages.len() >= 10 && has_child && has_prime && has_mature,
            "{:?}: Y1 D1 camps must have staggered ages (distinct={}, child={}, prime={}, mature={})",
            preset,
            distinct_ages.len(),
            has_child,
            has_prime,
            has_mature
        );

        let exact_living = world.living_population() as u32;
        assert_eq!(
            world.initial_year0_population, exact_living,
            "{:?}: initial_year0_population ({}) must equal exact Y1 D1 living_population ({})",
            preset, world.initial_year0_population, exact_living
        );
    }
}

#[test]
fn w6c_natural_revolt_cooldown_and_war_chest_conservation() {
    let mut world =
        SimWorld::new_with_rules(63010, WorldPreset::ThreeCrowns, small_settled_rules());

    let (gold_before, net_minted_before) = compute_world_gold_totals(&world);
    assert_eq!(gold_before as i64 - net_minted_before, 0, "Fresh world must have 0 gold drift");

    let target_tid = world
        .towns
        .iter()
        .find(|t| t.alive && t.treasury >= 25)
        .or_else(|| world.towns.iter().find(|t| t.alive))
        .expect("Need a living town")
        .id;

    // Ensure target town has >= 20g in treasury by transferring from a resident if needed (conserving gold)
    if world.town(target_tid).unwrap().treasury < 20 {
        let mut needed = 20 - world.town(target_tid).unwrap().treasury;
        let mut collected = 0u32;
        for p in &mut world.people {
            if p.alive && p.wealth > 0 && needed > 0 {
                let take = p.wealth.min(needed);
                p.wealth -= take;
                needed -= take;
                collected += take;
            }
        }
        world.town_mut(target_tid).unwrap().treasury += collected;
    }
    let move_amt = world.town(target_tid).unwrap().treasury.min(20);
    assert!(move_amt > 0, "Need positive gold to test rebel_war_chest conservation");

    // Move gold from treasury -> rebel_war_chest and verify zero conservation drift
    {
        let t = world.town_mut(target_tid).unwrap();
        t.treasury -= move_amt;
        t.rebel_war_chest = t.rebel_war_chest.saturating_add(move_amt);
        t.pacification_dread = 75;
        t.rebel_organization = 42;
    }
    let (gold_after_in, net_minted_after_in) = compute_world_gold_totals(&world);
    assert_eq!(
        gold_after_in, gold_before,
        "compute_world_gold_totals must include Town::rebel_war_chest"
    );
    assert_eq!(
        gold_after_in as i64 - net_minted_after_in, 0,
        "Moving gold into rebel_war_chest must produce 0 gold drift"
    );

    // JSON & bincode round-trip for pacification_dread, rebel_organization, rebel_war_chest
    let json = save::to_json_save(&world).expect("JSON save must succeed");
    let reloaded_json = save::from_json_save(&json).expect("JSON reload must succeed");
    let tj = reloaded_json.town(target_tid).unwrap();
    assert_eq!(tj.pacification_dread, 75);
    assert_eq!(tj.rebel_organization, 42);
    assert_eq!(tj.rebel_war_chest, move_amt);

    let bin = save::to_binary_save(&world).expect("Binary save must succeed");
    let reloaded_bin = save::from_binary_save(&bin).expect("Binary reload must succeed");
    let tb = reloaded_bin.town(target_tid).unwrap();
    assert_eq!(tb.pacification_dread, 75);
    assert_eq!(tb.rebel_organization, 42);
    assert_eq!(tb.rebel_war_chest, move_amt);

    // Move gold back out of rebel_war_chest -> treasury and verify zero drift
    {
        let t = world.town_mut(target_tid).unwrap();
        t.rebel_war_chest -= move_amt;
        t.treasury += move_amt;
    }
    let (gold_after_out, net_minted_after_out) = compute_world_gold_totals(&world);
    assert_eq!(gold_after_out, gold_before);
    assert_eq!(gold_after_out as i64 - net_minted_after_out, 0);

    // High pacification_dread suppresses immediate repeat riot eruption
    {
        let t = world.town_mut(target_tid).unwrap();
        t.pacification_dread = 90;
        t.unrest = 85;
        t.in_riot = false;
    }
    let mut riot_seasons_under_high_dread = 0usize;
    for _ in 0..4 {
        if let Some(t) = world.town_mut(target_tid) {
            t.pacification_dread = t.pacification_dread.max(85);
            t.unrest = t.unrest.max(85);
        }
        world.step_days(30);
        if world.town(target_tid).is_some_and(|t| t.in_riot) {
            riot_seasons_under_high_dread += 1;
        }
    }
    assert_eq!(
        riot_seasons_under_high_dread, 0,
        "High pacification_dread (>= 85) must suppress immediate consecutive riots (got {} riot seasons)",
        riot_seasons_under_high_dread
    );

    // Multi-decade sim preserves gold conservation with zero drift
    world.step_years(55);
    let diag = run_diagnostics(&world);
    assert_eq!(
        diag.gold_conservation_drift, 0,
        "60-year sim must maintain 0 gold_conservation_drift"
    );
    let (final_circ, final_net_minted) = compute_world_gold_totals(&world);
    assert_eq!(final_circ as i64 - final_net_minted, 0, "Final world gold drift must be 0");
}

#[test]
fn w6c_no_road_bandit_numbered_names_and_no_empty_landless_camps() {
    let mut world =
        SimWorld::new_with_rules(63020, WorldPreset::Classic, standard_settled_rules());
    world.step_years(50);

    for camp in &world.camps {
        assert!(
            !camp.name.contains("Road Bandits #"),
            "LandlessCamp {:?} has legacy numbered name '{}'",
            camp.id,
            camp.name
        );
        if camp.active {
            assert!(
                !camp.members.is_empty(),
                "Active LandlessCamp {:?} ('{}') must not have 0 members",
                camp.id,
                camp.name
            );
        }
    }

    for dom in &world.domiciles {
        assert!(
            !dom.name.contains("Road Bandits #"),
            "LandlessDomicile {} has legacy numbered name '{}'",
            dom.id,
            dom.name
        );
        if dom.active {
            assert!(
                !dom.members.is_empty(),
                "Active LandlessDomicile {} ('{}') must not have 0 members",
                dom.id,
                dom.name
            );
        }
    }
}

#[test]
fn w6c_no_shared_head_of_faith_or_antagonistic_traditions() {
    // 1. CulturalTradition::are_antagonistic unit checks (symmetric)
    assert!(CulturalTradition::MaritimeBanking.are_antagonistic(CulturalTradition::SteppeHorsemanship));
    assert!(CulturalTradition::SteppeHorsemanship.are_antagonistic(CulturalTradition::MaritimeBanking));
    assert!(CulturalTradition::SacredLiturgies.are_antagonistic(CulturalTradition::HighlandRaiding));
    assert!(CulturalTradition::HighlandRaiding.are_antagonistic(CulturalTradition::SacredLiturgies));
    assert!(CulturalTradition::MaritimeBanking.are_antagonistic(CulturalTradition::HighlandRaiding));
    assert!(CulturalTradition::CharteredGuilds.are_antagonistic(CulturalTradition::HighlandRaiding));

    assert!(!CulturalTradition::FeudalLevies.are_antagonistic(CulturalTradition::MasterSmithcraft));
    assert!(!CulturalTradition::ScholarlyChronicles.are_antagonistic(CulturalTradition::SacredLiturgies));
    assert!(!CulturalTradition::MaritimeBanking.are_antagonistic(CulturalTradition::CharteredGuilds));

    // 2. Diagnostics detects both shared head_of_faith and antagonistic cultural traditions
    let mut probe =
        SimWorld::new_with_rules(63030, WorldPreset::ThreeCrowns, small_settled_rules());
    let shared_hof = probe
        .people
        .iter()
        .find(|p| p.alive)
        .expect("Need a living person")
        .id;
    let base_idx = probe.faiths.len() as u32;
    for offset in 0..2u32 {
        probe.faiths.push(Faith {
            id: FaithId(base_idx + offset),
            name: format!("Probe Faith {}", offset),
            color_idx: offset as u8,
            founder_id: None,
            head_of_faith: Some(shared_hof),
            holy_site_town: None,
            parent_faith: None,
            is_heresy: false,
            is_syncretic: false,
            doctrines: Vec::new(),
            fervor: 60,
            founded_year: 1,
            clerical_decadence: 0,
            syncretic_with: BTreeSet::new(),
            organization: FaithOrganization::default(),
            formed_year: 1,
            liturgical_language_heritage: None,
            precepts: Vec::new(),
        });
    }
    if let Some(c) = probe.cultures.first_mut() {
        c.traditions.clear();
        c.traditions.push(CulturalTradition::MaritimeBanking);
        c.traditions.push(CulturalTradition::SteppeHorsemanship);
    }
    let probe_diag = run_diagnostics(&probe);
    assert!(
        probe_diag.shared_head_of_faith_or_antagonistic_traditions >= 2,
        "Diagnostics must catch both shared head_of_faith and antagonistic traditions, got {}",
        probe_diag.shared_head_of_faith_or_antagonistic_traditions
    );
    let probe_report = format_diagnostics_report(&probe_diag);
    assert!(
        probe_report.contains("FAIL shared_head_of_faith_or_antagonistic_traditions:"),
        "Report must include FAIL shared_head_of_faith_or_antagonistic_traditions:\n{}",
        probe_report
    );

    // 3. Organic 80-year runs across two seeds maintain 0 violations
    for (seed, preset) in [
        (63031, WorldPreset::ThreeCrowns),
        (63032, WorldPreset::Classic),
    ] {
        let mut world = SimWorld::new_with_rules(seed, preset, small_settled_rules());
        world.step_years(80);
        let diag = run_diagnostics(&world);
        assert_eq!(
            diag.shared_head_of_faith_or_antagonistic_traditions, 0,
            "{:?} seed {} had {} shared_head_of_faith_or_antagonistic_traditions after 80 years",
            preset, seed, diag.shared_head_of_faith_or_antagonistic_traditions
        );
    }
}

#[test]
fn w6c_unique_government_realm_tier_prefixes() {
    let all_forms = [
        GovernmentForm::TribalChiefdom,
        GovernmentForm::FeudalMonarchy,
        GovernmentForm::MaritimeRepublic,
        GovernmentForm::FreeCharteredCity,
        GovernmentForm::Theocracy,
        GovernmentForm::HighlandClan,
        GovernmentForm::PeasantCommune,
        GovernmentForm::SteppeKhanate,
    ];
    let all_tiers = [
        TitleTier::Barony,
        TitleTier::Duchy,
        TitleTier::Kingdom,
        TitleTier::Empire,
    ];

    for form in all_forms {
        for tier in all_tiers {
            let prefix = form.tier_prefix(tier);
            assert!(
                !prefix.trim().is_empty(),
                "{:?} / {:?} tier_prefix must be non-empty",
                form,
                tier
            );
        }
    }

    // Distinct Kingdom and Empire prefixes across all 8 government forms
    let kingdom_prefixes: BTreeSet<&'static str> = all_forms
        .iter()
        .map(|f| f.tier_prefix(TitleTier::Kingdom))
        .collect();
    let empire_prefixes: BTreeSet<&'static str> = all_forms
        .iter()
        .map(|f| f.tier_prefix(TitleTier::Empire))
        .collect();
    assert_eq!(
        kingdom_prefixes.len(),
        all_forms.len(),
        "Every GovernmentForm must have a distinct Kingdom prefix, got {:?}",
        kingdom_prefixes
    );
    assert_eq!(
        empire_prefixes.len(),
        all_forms.len(),
        "Every GovernmentForm must have a distinct Empire prefix, got {:?}",
        empire_prefixes
    );

    // Exact flavor-accurate strings from contract
    assert_eq!(GovernmentForm::SteppeKhanate.tier_prefix(TitleTier::Kingdom), "Khanate");
    assert_eq!(GovernmentForm::SteppeKhanate.tier_prefix(TitleTier::Empire), "Khaganate");
    assert_eq!(GovernmentForm::MaritimeRepublic.tier_prefix(TitleTier::Empire), "Thalassocracy");
    assert_eq!(GovernmentForm::Theocracy.tier_prefix(TitleTier::Empire), "Holy Dominion");
    assert_eq!(GovernmentForm::PeasantCommune.tier_prefix(TitleTier::Kingdom), "Commonwealth");
    assert_eq!(GovernmentForm::PeasantCommune.tier_prefix(TitleTier::Empire), "Grand Commune");
    assert_eq!(GovernmentForm::HighlandClan.tier_prefix(TitleTier::Empire), "Great Clan Union");
    assert_eq!(GovernmentForm::FreeCharteredCity.tier_prefix(TitleTier::Empire), "Grand Commonwealth");
}

#[test]
fn w6c_active_spy_network_operations_and_logs() {
    let mut world =
        SimWorld::new_with_rules(63040, WorldPreset::ThreeCrowns, small_settled_rules());
    world.step_years(5);

    let realms = independent_free_realms(&world);
    assert!(realms.len() >= 2, "Need >= 2 independent free realms");
    let owner_realm = realms[0];
    let enemy_realm = realms[1];
    let target_town = prepare_war_pair(&mut world, owner_realm, enemy_realm)
        .expect("Need a living enemy capital town");

    // Ensure owner_realm has a living adult Spymaster on its council
    if world.title(owner_realm).unwrap().council.spymaster.is_none() {
        let cap_a = world
            .title(owner_realm)
            .and_then(|t| t.capital_town.or(t.town_id))
            .expect("Owner realm needs a capital");
        let candidate = world
            .town(cap_a)
            .unwrap()
            .residents
            .iter()
            .copied()
            .find(|&pid| world.person(pid).is_some_and(|p| p.alive && p.age >= 18));
        if let Some(spymaster_id) = candidate {
            world.title_mut(owner_realm).unwrap().council.spymaster = Some(spymaster_id);
        }
    }

    let net_id = world.spy_networks.iter().map(|s| s.id).max().unwrap_or(0) + 1;
    world.spy_networks.push(SpyNetwork {
        id: net_id,
        owner_realm,
        target_town,
        strength: 75,
        compromised: false,
        last_operation: None,
        ops_completed: 0,
        operation_log: Vec::new(),
    });

    let mut observed_op = false;
    let mut observed_log = false;
    for _ in 0..16 {
        world.step_days(30);
        if let Some(sn) = world
            .spy_networks
            .iter()
            .find(|s| s.owner_realm == owner_realm && s.target_town == target_town)
        {
            if sn.ops_completed >= 1 || sn.last_operation.is_some() {
                observed_op = true;
            }
            if !sn.operation_log.is_empty() {
                observed_log = true;
            }
            if observed_op && observed_log {
                break;
            }
        }
    }

    assert!(
        observed_op,
        "Active SpyNetwork at strength 75 must execute operations (ops_completed >= 1 or last_operation.is_some())"
    );
    assert!(
        observed_log,
        "Active SpyNetwork operations must append entries to operation_log"
    );
}

#[test]
fn w6c_struggle_resolution_has_concrete_effects() {
    let mut world =
        SimWorld::new_with_rules(63050, WorldPreset::ThreeCrowns, small_settled_rules());
    world.struggles.clear();

    let realms = independent_free_realms(&world);
    assert!(realms.len() >= 2, "Need >= 2 independent realms");
    let region_id = world.regions[0].id;
    world.clock.year = 30;

    // 1. Hostility resolution
    world.struggles.push(RegionalStruggle {
        id: 1,
        name: "Iron Marches Contest".to_string(),
        region_id,
        phase: StrugglePhase::Hostility,
        hostility_pts: 90,
        conciliation_pts: 10,
        participating_realms: vec![realms[0], realms[1]],
        started_year: 20,
        ended_year: None,
        ends_when: "Hostility or Conciliation reaches 100.".to_string(),
        event_log: Vec::new(),
    });

    let chron_before = world.chronicle.len();
    struggles::record_catalyst(&mut world, region_id, StruggleCatalyst::SiegeFall, 20);
    if world.struggles[0].phase != StrugglePhase::Ended {
        struggles::step_year_struggles(&mut world);
    }

    let s0 = &world.struggles[0];
    assert_eq!(
        s0.phase,
        StrugglePhase::Ended,
        "Struggle reaching 100 hostility_pts must resolve to StrugglePhase::Ended"
    );
    assert!(
        s0.ended_year.is_some(),
        "Resolved struggle must record ended_year"
    );
    assert!(
        !s0.event_log.is_empty(),
        "Resolved struggle must populate event_log"
    );
    assert!(
        world.chronicle.len() > chron_before,
        "Struggle resolution must log a concrete Chronicle outcome rather than ending silently"
    );

    // 2. Conciliation resolution
    let region_id_2 = world
        .regions
        .get(1)
        .map(|r| r.id)
        .unwrap_or(region_id);
    world.clock.year = 40;
    world.struggles.push(RegionalStruggle {
        id: 2,
        name: "Silver Valley Accord".to_string(),
        region_id: region_id_2,
        phase: StrugglePhase::Conciliation,
        hostility_pts: 15,
        conciliation_pts: 90,
        participating_realms: vec![realms[0], realms[1]],
        started_year: 30,
        ended_year: None,
        ends_when: "Hostility or Conciliation reaches 100.".to_string(),
        event_log: Vec::new(),
    });

    let chron_before_2 = world.chronicle.len();
    struggles::record_catalyst(&mut world, region_id_2, StruggleCatalyst::TradePact, 20);
    if world.struggles[1].phase != StrugglePhase::Ended {
        struggles::step_year_struggles(&mut world);
    }

    let s1 = &world.struggles[1];
    assert_eq!(
        s1.phase,
        StrugglePhase::Ended,
        "Struggle reaching 100 conciliation_pts must resolve to StrugglePhase::Ended"
    );
    assert!(s1.ended_year.is_some());
    assert!(!s1.event_log.is_empty());
    assert!(
        world.chronicle.len() > chron_before_2,
        "Conciliation struggle resolution must record a concrete Chronicle outcome"
    );
}

#[test]
fn w6c_plague_lethality_causes_real_deaths() {
    let mut world =
        SimWorld::new_with_rules(63060, WorldPreset::ThreeCrowns, standard_settled_rules());
    world.step_years(5);

    let target_tid = world
        .towns
        .iter()
        .filter(|t| t.alive && t.plague_id.is_none() && t.residents.len() >= 18)
        .max_by_key(|t| t.residents.len())
        .map(|t| t.id)
        .expect("Need a living town with >= 18 residents");

    // Clear prior immunity for residents of target_tid so the fresh strain can genuinely infect
    let res_ids = world.town(target_tid).unwrap().residents.clone();
    for pid in res_ids {
        if let Some(p) = world.person_mut(pid) {
            p.immune_strains_mask = 0;
        }
    }

    let plague_id = plague::spawn_plague_at_town(
        &mut world,
        target_tid,
        Some("Crimson Fever".to_string()),
        55,
        "Wave 6C blind TDD lethality check",
    )
    .expect("spawn_plague_at_town must succeed on a living unplagued town");

    for _ in 0..6 {
        world.step_days(30);
    }

    let wave = world
        .plagues
        .iter()
        .find(|w| w.id == plague_id)
        .expect("PlagueWave must remain recorded");
    assert!(
        wave.total_deaths > 0,
        "Lethal plague (lethality=55) on an un-immune town (>= 18 pop) must cause real plague deaths (got 0)"
    );
}

#[test]
fn w6c_walls_expand_beyond_center_square() {
    let mut world =
        SimWorld::new_with_rules(63070, WorldPreset::Classic, standard_settled_rules());
    world.step_years(4);

    // Pick a living town with plenty of passable land around its center
    let target_tid = world
        .towns
        .iter()
        .filter(|t| t.alive && t.residents.len() >= 12)
        .max_by_key(|t| {
            let (cx, cy) = t.center;
            let mut land = 0usize;
            for dy in -7i32..=7 {
                for dx in -7i32..=7 {
                    let nx = cx as i32 + dx;
                    let ny = cy as i32 + dy;
                    if world.in_bounds(nx, ny)
                        && topology::is_passable_on_foot(&world, nx as u16, ny as u16)
                    {
                        land += 1;
                    }
                }
            }
            land
        })
        .map(|t| t.id)
        .expect("Need a living town");

    let center = world.town(target_tid).unwrap().center;

    // Grant Masonry + Palisades + materials + treasury
    if let Some(t) = world.town_mut(target_tid) {
        t.known_techs.insert(TechId::Palisades);
        t.known_techs.insert(TechId::Masonry);
        t.treasury = t.treasury.max(600);
        t.stockpiles[GoodKind::Timber as usize] =
            t.stockpiles[GoodKind::Timber as usize].max(160);
        t.stockpiles[GoodKind::Stone as usize] =
            t.stockpiles[GoodKind::Stone as usize].max(160);
    }

    // Populate >= 12 urban Dwelling buildings extending out to radius 5..=6 around center
    let mut placed = 0usize;
    'outer: for r in [5i32, 6, 4] {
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
                let (ux, uy) = (nx as u16, ny as u16);
                if !topology::is_passable_on_foot(&world, ux, uy)
                    || world.tile(ux, uy).building.is_some()
                {
                    continue;
                }
                let bid = BuildingId(world.buildings.len() as u32);
                world.buildings.push(Building {
                    id: bid,
                    town_id: target_tid,
                    kind: BuildingKind::Dwelling,
                    tier: 1,
                    tile: (ux, uy),
                    condition: 100,
                    property_id: None,
                    crop_growth: 0,
                    crop_kind: CropKind::default(),
                    soil_health: 100,
                    abandoned_years: 0,
                    great_work: None,
                });
                world.tile_mut(ux, uy).building = Some(bid);
                placed += 1;
                if placed >= 12 {
                    break 'outer;
                }
            }
        }
    }
    assert!(placed >= 10, "Precondition: need >= 10 urban buildings placed");

    // Trigger palisades/stone wall construction and advance so walls complete & expand
    let _ = buildings::upgrade_town_walls(&mut world, target_tid, false);
    world.step_years(4);
    if world.town(target_tid).is_some_and(|t| t.wall_tier < 2) {
        if let Some(t) = world.town_mut(target_tid) {
            t.treasury = t.treasury.max(400);
            t.stockpiles[GoodKind::Stone as usize] =
                t.stockpiles[GoodKind::Stone as usize].max(160);
        }
        let _ = buildings::upgrade_town_walls(&mut world, target_tid, true);
    }
    world.step_years(6);

    let town = world.town(target_tid).unwrap();
    assert!(
        town.wall_tier >= 1,
        "Town '{}' with Masonry + resources must build walls (wall_tier={})",
        town.name,
        town.wall_tier
    );
    assert!(
        !town.wall_tiles.is_empty(),
        "Fortified town '{}' must have non-empty wall_tiles",
        town.name
    );

    let max_wall_radius = town
        .wall_tiles
        .iter()
        .map(|&(wx, wy)| {
            (wx as i32 - center.0 as i32)
                .abs()
                .max((wy as i32 - center.1 as i32).abs())
        })
        .max()
        .unwrap_or(0);
    assert!(
        max_wall_radius > 4,
        "Town '{}' with {} urban buildings should expand wall_tiles beyond a radius <= 4 center box (max_wall_radius={})",
        town.name,
        placed,
        max_wall_radius
    );
}
