//! Blind TDD Integration Test Suite for Wave 5 of `genesis-sim`.
//!
//! Covers:
//! - All 14 user-reported bugs (nomads, Wave 1-4B feature coverage, empire dissolution/stability,
//!   road-aware pathfinding & worldgen presets, church treasury spending & theocracy tithe,
//!   organic government mix, clergy recruitment & MonasticShrine retention, diplomatic hostage
//!   physical relocation, single ruler per title / regency hygiene, multi-phase battles & VFX
//!   cleanup, liberation assault on enemy-occupied friendly towns, outlaw property stripping &
//!   wall exclusion, naval parity & gold conservation, real mortality from WinterExposure /
//!   Dehydration / Starvation).
//! - All P0/P1 audit findings (ruin resettlement end-to-end, commoner royal alliances &
//!   BreakBetrothal / ProposeMarriage hygiene, closed wall rings with zero dry-land C-shaped
//!   breaches, SAVE_VERSION == 2 round-trip parity + Tile.wall_owner_town serde default compat,
//!   zero horse duplication on muster/disband, BuyProperty validation & no center ghosts,
//!   ClanRaidingExpedition camp kind & InTown filter, field_traveler_cache sync & day-boundary
//!   hygiene, zero-cooldown exploits & validation-before-spend, compute_world_gold_totals
//!   conservation & trade_profit sanity, dynamic soil_health depletion/recovery, Dawn vitals,
//!   and multi-seed 72/72 forbidden invariants == 0).

use genesis_sim::diagnostics::{
    compute_world_gold_totals, format_diagnostics_report, run_diagnostics,
};
use genesis_sim::save::{
    from_binary_save, from_json_save, from_portable_code, state_hash, to_binary_save,
    to_json_save, to_portable_code, verify_roundtrip_parity, SAVE_VERSION,
};
use genesis_sim::*;
use std::collections::{BTreeMap, BTreeSet, VecDeque};

fn small_rules() -> WorldRules {
    WorldRules {
        map_size: WorldSize::Small,
        ..Default::default()
    }
}

fn small_settled_rules() -> WorldRules {
    WorldRules {
        map_size: WorldSize::Small,
        wanderer_start: false,
        ..Default::default()
    }
}

fn standard_rules() -> WorldRules {
    WorldRules {
        map_size: WorldSize::Standard,
        ..Default::default()
    }
}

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

// ============================================================================
// 1. Nomads: Natural Movement, Safe Settlement & Exclusion Radius
// ============================================================================

#[test]
fn w5_nomads_move_settle_safely_and_never_camp_inside_town_exclusion() {
    let mut rules = small_rules();
    rules.wanderer_start = true;
    rules.starting_camps = Some(4);
    let mut world = SimWorld::new_with_rules(50101, WorldPreset::GreatSteppeOasis, rules);

    assert!(
        !world.wanderer_bands.is_empty(),
        "wanderer_start should spawn initial wanderer/nomad bands"
    );
    let initial_tiles: BTreeMap<u16, (u16, u16)> = world
        .wanderer_bands
        .iter()
        .map(|b| (b.id, b.tile))
        .collect();

    let mut observed_movement = false;
    for _ in 0..12 {
        world.step_days(2);
        for b in &world.wanderer_bands {
            if let Some(&orig) = initial_tiles.get(&b.id) {
                if b.tile != orig {
                    observed_movement = true;
                }
            }
        }
        assert_eq!(
            run_diagnostics(&world).camp_inside_town_or_on_road,
            0,
            "No camp may ever spawn or park inside town exclusion radius or on road"
        );
    }

    assert!(
        observed_movement || world.living_town_count() > 0,
        "Wanderer/nomad bands must move naturally across the map or settle"
    );

    world.step_years(25);
    assert!(
        world.living_town_count() >= 2,
        "Bands must settle into viable living towns (got {})",
        world.living_town_count()
    );
    for t in world.towns.iter().filter(|t| t.alive) {
        let tile = world.tile(t.center.0, t.center.1);
        assert!(
            tile.terrain.is_walkable_land(),
            "Settled town {} center {:?} must be on walkable land, got {:?}",
            t.name,
            t.center,
            tile.terrain
        );
    }
    assert_zero_forbidden(&world, "nomad movement and settlement (25yr)");
}

// ============================================================================
// 2. Wave 1-4B Feature Coverage: TownLedger, FleetRoster, WayOfLife, buildings_rev
// ============================================================================

#[test]
fn w5_wave1_to_4b_ledger_fleet_way_of_life_and_buildings_rev() {
    let mut world = SimWorld::new_with_rules(50202, WorldPreset::TwinContinentsStrait, standard_rules());
    world.step_years(60);
    assert_zero_forbidden(&world, "Wave 1-4B feature coverage (60yr)");

    let mut saw_nonzero_ledger = false;
    let mut saw_non_frontier_way = false;
    let mut total_fleet_ships: u32 = 0;

    for t in world.towns.iter().filter(|t| t.alive) {
        let l = t.last_season_ledger;
        if l.tax_income != 0 || l.trade_profit != 0 || l.garrison_wages != 0 || l.food_produced != 0 {
            saw_nonzero_ledger = true;
            let expected_net = l.tax_income
                + l.vassal_tribute
                + l.toll_income
                + l.trade_profit
                - l.garrison_wages
                - l.civic_wages
                - l.upkeep_cost;
            // Allow modest rounding/extra line items, but net_gold_flow must stay finite & sign-sane
            assert!(
                (l.net_gold_flow - expected_net).abs() <= 500,
                "Town {} last_season_ledger net_gold_flow={} wildly diverges from components={}",
                t.name,
                l.net_gold_flow,
                expected_net
            );
        }
        if t.way_of_life != WayOfLife::FrontierFolk {
            saw_non_frontier_way = true;
        }
        total_fleet_ships += t.fleet_roster.total() as u32;
    }

    assert!(saw_nonzero_ledger, "Expected active TownLedger entries after 60 years");
    assert!(
        saw_non_frontier_way,
        "Expected at least one town to transition past WayOfLife::FrontierFolk by Year 60"
    );
    assert!(
        total_fleet_ships > 0 || world.counters.ships_built > 0,
        "Expected maritime fleet activity on TwinContinentsStrait by Year 60"
    );

    // Verify Town.buildings_rev increments when a building/scaffold is completed on a living town
    if let Some(tid) = world.towns.iter().find(|t| t.alive).map(|t| t.id) {
        let rev_before = world.town(tid).unwrap().buildings_rev;
        if let Some(t) = world.town_mut(tid) {
            t.treasury = t.treasury.saturating_add(500);
            t.stockpiles[GoodKind::Timber as usize] += 100;
            t.stockpiles[GoodKind::Stone as usize] += 100;
        }
        let queued = buildings::queue_scaffold(&mut world, tid, BuildingKind::Dwelling, 1, None);
        if queued.is_ok() {
            world.step_days(40);
            let rev_after = world.town(tid).unwrap().buildings_rev;
            assert!(
                rev_after > rev_before,
                "Town.buildings_rev must increment when a building completes (before={}, after={})",
                rev_before,
                rev_after
            );
        }
    }
}

// ============================================================================
// 3. Empire Dissolution / Fracture Under Crisis vs Well-Ruled Stability
// ============================================================================

#[test]
fn w5_empire_dissolves_or_fractures_under_sustained_crisis_and_holds_when_stable() {
    let build_empire_world = |seed: u64| -> (SimWorld, TitleId, usize) {
        let mut world = SimWorld::new_with_rules(seed, WorldPreset::ThreeCrowns, small_rules());
        world.step_years(20);
        let living_towns: Vec<TownId> = world.towns.iter().filter(|t| t.alive).map(|t| t.id).collect();
        assert!(living_towns.len() >= 3, "Need >= 3 living towns to form test empire");

        let cap_town = living_towns[0];
        let cap_barony = world.town(cap_town).unwrap().barony_title;
        let emp_id = titles::promote_realm_to_tier(&mut world, cap_barony, TitleTier::Empire)
            .expect("promote_realm_to_tier to Empire must succeed");

        for &vt in living_towns.iter().skip(1) {
            let v_barony = world.town(vt).unwrap().barony_title;
            let v_top = titles::top_liege(&world, v_barony);
            if v_top != emp_id {
                let _ = titles::set_liege(&mut world, v_top, Some(emp_id));
            }
        }
        titles::reconcile_all_titles(&mut world);
        let vassal_count = titles::realm_towns(&world, emp_id).len();
        (world, emp_id, vassal_count)
    };

    // Case A: Sustained imperial crisis (extreme decadence, collapsed legitimacy, unrest, debt)
    let (mut crisis_world, emp_crisis, start_towns_crisis) = build_empire_world(50301);
    for _ in 0..25 {
        if let Some(emp) = crisis_world.title_mut(emp_crisis) {
            if emp.dissolved_year.is_none() {
                emp.administrative_decadence = 98;
                emp.legitimacy = 5;
            }
        }
        for tid in titles::realm_towns(&crisis_world, emp_crisis) {
            if let Some(t) = crisis_world.town_mut(tid) {
                t.unrest = t.unrest.max(75);
                t.debt_total = t.debt_total.max(600);
                t.treasury = 0;
            }
        }
        // Clear any temporary fealty/truce locks so vassals are legally free to fracture
        crisis_world.town_locks.town_fealty_lock_until.clear();
        crisis_world.town_locks.town_truce_until.clear();
        crisis_world.town_locks.crushed_rebellion_until.clear();
        crisis_world.step_years(1);
    }
    let crisis_dissolved = crisis_world
        .title(emp_crisis)
        .is_some_and(|t| t.dissolved_year.is_some());
    let crisis_towns_after = titles::realm_towns(&crisis_world, emp_crisis).len();
    assert!(
        crisis_dissolved || crisis_towns_after < start_towns_crisis,
        "Crisis empire (decadence=98, legitimacy=5, debt=600) stayed immortal with {}/{} towns!",
        crisis_towns_after,
        start_towns_crisis
    );

    // Case B: Well-ruled stable empire (low decadence, high legitimacy, prosperous)
    let (mut stable_world, emp_stable, start_towns_stable) = build_empire_world(50301);
    for _ in 0..12 {
        if let Some(emp) = stable_world.title_mut(emp_stable) {
            emp.administrative_decadence = 0;
            emp.legitimacy = 96;
        }
        for tid in titles::realm_towns(&stable_world, emp_stable) {
            if let Some(t) = stable_world.town_mut(tid) {
                t.unrest = 0;
                t.debt_total = 0;
                t.treasury = t.treasury.max(400);
                t.granary_food = t.granary_food.max(300);
            }
        }
        stable_world.step_years(1);
    }
    let stable_dissolved = stable_world
        .title(emp_stable)
        .is_some_and(|t| t.dissolved_year.is_some());
    let stable_towns_after = titles::realm_towns(&stable_world, emp_stable).len();
    assert!(
        !stable_dissolved && stable_towns_after >= start_towns_stable.saturating_sub(1),
        "Well-ruled stable empire fractured unexpectedly (dissolved={}, towns={}/{})",
        stable_dissolved,
        stable_towns_after,
        start_towns_stable
    );
}

// ============================================================================
// 4. Pathfinding: Road-Aware Routing, Cache Invalidation & No Ping-Pong
// ============================================================================

#[test]
fn w5_pathfinding_prefers_paved_roads_invalidates_cache_and_has_no_loops() {
    let mut world = SimWorld::new_with_rules(50404, WorldPreset::GreatSteppeOasis, small_rules());

    // Carve a clean 26x11 flat Plains test strip inside the map so geometry is 100% deterministic
    let x0 = 20u16;
    let y0 = 20u16;
    for dy in 0..11u16 {
        for dx in 0..26u16 {
            let t = world.tile_mut(x0 + dx, y0 + dy);
            t.terrain = TerrainKind::Plains;
            t.road = RoadTier::None;
            t.wall = WallKind::None;
            t.building = None;
        }
    }
    topology::rebuild_topology(&mut world);

    let start = (x0 + 2, y0 + 5);
    let goal = (x0 + 23, y0 + 5);

    // First route with no roads: should be valid and loop-free
    let base_path = topology::find_land_route(&mut world, start, goal)
        .expect("Base land route across plains must exist");
    let unique_base: BTreeSet<(u16, u16)> = base_path.iter().copied().collect();
    assert_eq!(
        unique_base.len(),
        base_path.len(),
        "Base path must not ping-pong or revisit tiles"
    );

    // Now pave a PavedHighway corridor 2 tiles north (y0 + 3) connecting start to goal
    for y in (y0 + 3)..=(y0 + 5) {
        world.tile_mut(start.0, y).road = RoadTier::PavedHighway;
        world.tile_mut(goal.0, y).road = RoadTier::PavedHighway;
    }
    for x in start.0..=goal.0 {
        world.tile_mut(x, y0 + 3).road = RoadTier::PavedHighway;
    }
    // Bump topology_version so route caches invalidate
    world.topology.topology_version = world.topology.topology_version.wrapping_add(1);

    let road_path = topology::find_land_route(&mut world, start, goal)
        .expect("Road-aware route must exist");
    let paved_steps = road_path
        .iter()
        .filter(|&&(x, y)| {
            matches!(
                world.tile(x, y).road,
                RoadTier::Cobble | RoadTier::PavedHighway
            )
        })
        .count();
    assert!(
        paved_steps * 2 >= road_path.len(),
        "Road-aware pathfinder should prefer PavedHighway over equivalent off-road plains (paved={}/{})",
        paved_steps,
        road_path.len()
    );

    // Now block the paved road with a wall and bump topology_version -> route MUST invalidate & reroute!
    world.tile_mut(x0 + 12, y0 + 3).wall = WallKind::StoneWall;
    world.topology.topology_version = world.topology.topology_version.wrapping_add(1);
    let rerouted = topology::find_land_route(&mut world, start, goal)
        .expect("Rerouted path around wall must exist");
    assert!(
        !rerouted.contains(&(x0 + 12, y0 + 3)),
        "Route cache failed to invalidate after StoneWall blocked the road"
    );
}

// ============================================================================
// 5. Worldgen Presets: InlandSeaRing, TwinContinentsStrait, ShatteredArchipelago
// ============================================================================

#[test]
fn w5_worldgen_presets_produce_valid_distinct_playable_maps() {
    // 1. TwinContinentsStrait: must have >= 2 distinct major landmasses (not fused north/south)
    {
        let mut world = SimWorld::new_with_rules(50501, WorldPreset::TwinContinentsStrait, small_rules());
        let mut land_sizes: BTreeMap<u16, usize> = BTreeMap::new();
        for &lm in &world.topology.landmass_id {
            if lm > 0 {
                *land_sizes.entry(lm).or_insert(0) += 1;
            }
        }
        let major_continents = land_sizes.values().filter(|&&sz| sz >= 400).count();
        assert!(
            major_continents >= 2,
            "TwinContinentsStrait must have >= 2 distinct major continents, got {} (sizes: {:?})",
            major_continents,
            land_sizes
        );
        world.step_years(20);
        assert_zero_forbidden(&world, "TwinContinentsStrait 20yr");
    }

    // 2. InlandSeaRing: must have ocean access & viable habitable land
    {
        let mut world = SimWorld::new_with_rules(50502, WorldPreset::InlandSeaRing, small_rules());
        let ocean_tiles = (0..world.height)
            .flat_map(|y| (0..world.width).map(move |x| (x, y)))
            .filter(|&(x, y)| topology::is_ocean_tile(&world, x, y))
            .count();
        assert!(
            ocean_tiles >= 500,
            "InlandSeaRing must have substantial ocean/inland sea tiles, got {}",
            ocean_tiles
        );
        world.step_years(20);
        assert!(world.living_town_count() >= 3);
        assert_zero_forbidden(&world, "InlandSeaRing 20yr");
    }

    // 3. ShatteredArchipelago: multiple viable islands with habitable land
    {
        let mut world = SimWorld::new_with_rules(50503, WorldPreset::ShatteredArchipelago, small_rules());
        let mut land_sizes: BTreeMap<u16, usize> = BTreeMap::new();
        for &lm in &world.topology.landmass_id {
            if lm > 0 {
                *land_sizes.entry(lm).or_insert(0) += 1;
            }
        }
        let viable_islands = land_sizes.values().filter(|&&sz| sz >= 60).count();
        assert!(
            viable_islands >= 4,
            "ShatteredArchipelago must have >= 4 viable islands (>=60 tiles), got {}",
            viable_islands
        );
        world.step_years(20);
        assert_zero_forbidden(&world, "ShatteredArchipelago 20yr");
    }
}

// ============================================================================
// 6. Church Treasury Active Spending & Theocracy Tithe Precision
// ============================================================================

#[test]
fn w5_church_treasury_actively_spends_and_theocracy_tithe_has_no_truncation_bug() {
    let mut world = SimWorld::new_with_rules(50606, WorldPreset::ThreeCrowns, small_rules());
    world.step_years(35);

    // Ensure at least one living faith exists and fund its treasury well above spending threshold
    let Some(fid) = world
        .towns
        .iter()
        .find_map(|t| if t.alive { t.faith_id } else { None })
    else {
        panic!("Expected at least one living faith by Year 35");
    };

    // Fund treasury via tracked mint so gold conservation remains valid
    let add_gold = 2500u32;
    *world.economy_ledger.faith_treasuries.entry(fid).or_insert(0) += add_gold;
    world.economy_ledger.total_minted_gold += add_gold as u64;

    // Set a faithful town's realm to Theocracy to exercise Theocracy tithe bonus too
    if let Some(tid) = world
        .towns
        .iter()
        .find(|t| t.alive && t.faith_id == Some(fid))
        .map(|t| t.id)
    {
        if let Some(realm_id) = titles::town_top_realm(&world, tid) {
            if let Some(rt) = world.title_mut(realm_id) {
                rt.government = GovernmentForm::Theocracy;
            }
        }
    }

    let before_treasury = world
        .economy_ledger
        .faith_treasuries
        .get(&fid)
        .copied()
        .unwrap_or(0);
    world.step_years(12);
    let after_treasury = world
        .economy_ledger
        .faith_treasuries
        .get(&fid)
        .copied()
        .unwrap_or(0);
    let has_spend_record = world
        .economy_ledger
        .faith_last_spend
        .get(&fid)
        .is_some_and(|s| !s.is_empty());

    assert!(
        has_spend_record || after_treasury < before_treasury,
        "Faith treasury must actively spend on clergy/shrines/monasteries/orders/infirmaries instead of hoarding passively (before={}, after={}, last_spend={:?})",
        before_treasury,
        after_treasury,
        world.economy_ledger.faith_last_spend.get(&fid)
    );
    assert!(
        after_treasury < 4000 || has_spend_record,
        "Church treasury should not hoard >= 4000g with zero expenditure"
    );
}

// ============================================================================
// 7. Organic Government Mix & WayOfLife Variety (Multi-Seed 130yr)
// ============================================================================

#[test]
fn w5_organic_government_mix_feudal_plurality_and_way_of_life_variety() {
    let mut gov_counts: BTreeMap<GovernmentForm, usize> = BTreeMap::new();
    let mut ways_seen: BTreeSet<WayOfLife> = BTreeSet::new();

    for (seed, preset) in [
        (50701u64, WorldPreset::TwinContinentsStrait),
        (50702u64, WorldPreset::ThreeCrowns),
    ] {
        let mut world = SimWorld::new_with_rules(seed, preset, standard_settled_rules());
        world.step_years(130);
        assert_zero_forbidden(&world, &format!("organic gov mix {:?} seed {}", preset, seed));

        let mut counted_realms: BTreeSet<TitleId> = BTreeSet::new();
        for t in world.towns.iter().filter(|t| t.alive) {
            ways_seen.insert(t.way_of_life);
            if let Some(top) = titles::town_top_realm(&world, t.id) {
                if counted_realms.insert(top) {
                    if let Some(title) = world.title(top) {
                        *gov_counts.entry(title.government).or_insert(0) += 1;
                    }
                }
            }
        }
    }

    let settled_govs: BTreeMap<GovernmentForm, usize> = gov_counts
        .iter()
        .filter(|(&g, _)| g != GovernmentForm::TribalChiefdom)
        .map(|(&g, &c)| (g, c))
        .collect();
    let total_settled: usize = settled_govs.values().sum();
    let feudal = settled_govs
        .get(&GovernmentForm::FeudalMonarchy)
        .copied()
        .unwrap_or(0);
    let maritime = settled_govs
        .get(&GovernmentForm::MaritimeRepublic)
        .copied()
        .unwrap_or(0);

    assert!(
        total_settled >= 3,
        "Expected >= 3 settled realms across two 130yr runs, got {:?}",
        gov_counts
    );
    assert!(
        settled_govs.len() >= 2,
        "Expected >= 2 distinct settled GovernmentForms (no monoculture), got {:?}",
        settled_govs
    );
    assert!(
        feudal >= maritime,
        "FeudalMonarchy ({}) should not be overtaken by MaritimeRepublic ({}): {:?}",
        feudal,
        maritime,
        settled_govs
    );
    assert!(
        maritime * 100 <= total_settled * 60,
        "MaritimeRepublic ({}/{}) should not exceed 60% takeover share: {:?}",
        maritime,
        total_settled,
        settled_govs
    );
    assert!(
        ways_seen.len() >= 2,
        "Expected >= 2 distinct WayOfLife values across 130yr runs, got {:?}",
        ways_seen
    );
}

// ============================================================================
// 8. Clergy Recruitment & MonasticShrine Retention
// ============================================================================

#[test]
fn w5_clergy_recruitment_and_monastic_shrine_retention() {
    let mut world = SimWorld::new_with_rules(50808, WorldPreset::ThreeCrowns, small_rules());
    world.step_years(30);

    let Some(tid) = world
        .towns
        .iter()
        .find(|t| t.alive && t.faith_id.is_some())
        .map(|t| t.id)
    else {
        panic!("Expected a living town with a faith by Year 30");
    };
    let fid = world.town(tid).unwrap().faith_id.unwrap();

    // Mark town as a MonasticShrine and ensure it has a Temple and youths maturing at age 15
    if let Some(t) = world.town_mut(tid) {
        t.founding_origin = FoundingOrigin::MonasticShrine;
        t.way_of_life = WayOfLife::SacredCity;
    }
    let has_temple = world
        .buildings
        .iter()
        .any(|b| b.town_id == tid && b.kind == BuildingKind::Temple);
    if !has_temple {
        let center = world.town(tid).unwrap().center;
        let bid = BuildingId(world.buildings.len() as u32);
        world.buildings.push(Building {
            id: bid,
            town_id: tid,
            kind: BuildingKind::Temple,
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
        world.town_mut(tid).unwrap().buildings.push(bid);
    }

    // Seed several 15-year-old youths in this town so youth->adult transition fires immediately
    let base_person = world
        .town(tid)
        .unwrap()
        .residents
        .iter()
        .find_map(|&pid| world.person(pid).cloned())
        .expect("Town must have residents");
    for i in 0..8u32 {
        let new_id = PersonId(world.people.len() as u32);
        let mut youth = base_person.clone();
        youth.id = new_id;
        youth.first_name = format!("Novice{}", i);
        youth.age = 15;
        youth.birth_year = world.clock.year.saturating_sub(15);
        youth.alive = true;
        youth.role = SocialRole::Child;
        youth.faith_id = Some(fid);
        youth.spouse = None;
        youth.betrothal = None;
        youth.children.clear();
        youth.owned_properties.clear();
        youth.home_property = None;
        youth.wealth = 0;
        youth.activity = ActivityMode::InTown {
            task: TownTask::Idle,
        };
        world.people.push(youth);
        world.town_mut(tid).unwrap().residents.push(new_id);
    }

    world.step_years(12);

    let clergy_count = world
        .town(tid)
        .map(|t| {
            t.residents
                .iter()
                .filter(|&&pid| {
                    world
                        .person(pid)
                        .is_some_and(|p| p.alive && matches!(p.role, SocialRole::Clergy { .. }))
                })
                .count()
        })
        .unwrap_or(0);

    assert!(
        clergy_count >= 1,
        "MonasticShrine town with Temple and maturing youths must recruit and retain Clergy (got {})",
        clergy_count
    );
    assert_eq!(
        world.town(tid).unwrap().founding_origin,
        FoundingOrigin::MonasticShrine,
        "MonasticShrine founding_origin must not silently revert"
    );
}

// ============================================================================
// 9. Diplomatic Hostage Physical Relocation & Clean Release
// ============================================================================

#[test]
fn w5_diplomatic_hostage_relocates_to_captor_realm_and_releases_cleanly() {
    let mut world = SimWorld::new_with_rules(50909, WorldPreset::ThreeCrowns, small_rules());
    world.step_years(15);

    let realms: Vec<TitleId> = world
        .towns
        .iter()
        .filter(|t| t.alive)
        .filter_map(|t| titles::town_top_realm(&world, t.id))
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    assert!(realms.len() >= 2, "Need >= 2 distinct living realms");
    let realm_a = realms[0];
    let realm_b = realms[1];
    let holder_a = world.title(realm_a).and_then(|t| t.holder).expect("holder A");
    let town_a = titles::realm_capital_town(&world, realm_a).expect("capital A");

    // Ensure ruler A has a living child age 10 with no guardian
    let child_id = PersonId(world.people.len() as u32);
    let mut child = world.person(holder_a).unwrap().clone();
    child.id = child_id;
    child.first_name = "HostageChild".to_string();
    child.age = 10;
    child.birth_year = world.clock.year.saturating_sub(10);
    child.alive = true;
    child.role = SocialRole::Child;
    child.home_town = town_a;
    child.tile = world.town(town_a).unwrap().center;
    child.father = Some(holder_a);
    child.guardian = None;
    child.spouse = None;
    child.betrothal = None;
    child.children.clear();
    child.owned_properties.clear();
    child.home_property = None;
    child.wealth = 0;
    child.is_diplomatic_hostage_of = None;
    child.activity = ActivityMode::InTown {
        task: TownTask::Playing,
    };
    world.people.push(child);
    world.town_mut(town_a).unwrap().residents.push(child_id);
    world.person_mut(holder_a).unwrap().children.push(child_id);

    diplomacy::exchange_diplomatic_hostage(&mut world, realm_a, realm_b);

    let p = world.person(child_id).unwrap();
    if let Some(captor) = p.is_diplomatic_hostage_of {
        assert_eq!(
            titles::town_top_realm(&world, p.home_town),
            Some(captor),
            "Diplomatic hostage's home_town must physically reside in captor realm"
        );
        assert!(
            world
                .town(p.home_town)
                .is_some_and(|tw| tw.residents.contains(&child_id)),
            "Diplomatic hostage must be listed in captor town's residents"
        );
        let captor_center = world.town(p.home_town).unwrap().center;
        assert!(
            travel::chebyshev_dist(p.tile, captor_center) <= 12
                || matches!(p.activity, ActivityMode::InFieldMission { .. }),
            "Diplomatic hostage must be physically located in captor town or en route"
        );
    }
    assert_eq!(
        run_diagnostics(&world).hostage_outside_captor_realm,
        0,
        "hostage_outside_captor_realm must be 0 immediately after exchange"
    );

    // Step 8 years so the child reaches adulthood and is released cleanly
    world.step_years(8);
    assert_eq!(
        run_diagnostics(&world).hostage_outside_captor_realm,
        0,
        "hostage_outside_captor_realm must remain 0 through release"
    );
}

// ============================================================================
// 10. Single Ruler Per Title (Including Under Regencies)
// ============================================================================

#[test]
fn w5_single_ruler_per_title_including_under_regencies() {
    let mut world = SimWorld::new_with_rules(51010, WorldPreset::ThreeCrowns, small_rules());
    world.step_years(10);

    let target_title = world
        .titles
        .iter()
        .find(|t| t.dissolved_year.is_none() && t.holder.is_some())
        .map(|t| t.id)
        .expect("Need a living title");
    let holder_id = world.title(target_title).unwrap().holder.unwrap();

    // Turn holder into a 6-year-old child ruler and trigger regency
    let birth_yr = world.clock.year.saturating_sub(6);
    if let Some(h) = world.person_mut(holder_id) {
        h.age = 6;
        h.birth_year = birth_yr;
    }
    titles::ensure_regent_for_title(&mut world, target_title);
    titles::reconcile_all_titles(&mut world);

    if let Some(reg) = &world.title(target_title).unwrap().regent {
        let regent = world.person(reg.regent_id).expect("Regent must exist");
        assert!(
            !matches!(
                regent.role,
                SocialRole::Ruler { primary_title } if primary_title == target_title
            ),
            "Regent must NOT hold SocialRole::Ruler for the ward's title!"
        );
    }

    assert_eq!(
        run_diagnostics(&world).duplicate_title_rulers,
        0,
        "duplicate_title_rulers must be 0 under regency"
    );

    world.step_years(40);
    assert_eq!(
        run_diagnostics(&world).duplicate_title_rulers,
        0,
        "duplicate_title_rulers must stay 0 across 40 years of succession/regencies"
    );
}

// ============================================================================
// 11. Multi-Phase Battles, Realistic Casualties & Zero Lingering VFX
// ============================================================================

#[test]
fn w5_multi_phase_battles_realistic_casualties_and_no_lingering_vfx() {
    let mut world = SimWorld::new_with_rules(
        51111,
        WorldPreset::GreatSteppeOasis,
        standard_settled_rules(),
    );
    world.step_years(25);

    // Pick two distinct realms on the same landmass with living towns
    let mut pair: Option<(TitleId, TownId, TitleId, TownId)> = None;
    for ta in world.towns.iter().filter(|t| t.alive && t.residents.len() >= 10) {
        let Some(ra) = titles::town_top_realm(&world, ta.id) else {
            continue;
        };
        let ra_ruler_free = world
            .title(ra)
            .and_then(|t| t.holder)
            .and_then(|hid| world.person(hid))
            .is_some_and(|p| p.alive && !matches!(p.activity, ActivityMode::Imprisoned { .. }));
        if !ra_ruler_free {
            continue;
        }
        for tb in world.towns.iter().filter(|t| t.alive && t.residents.len() >= 10) {
            if tb.landmass_id != ta.landmass_id {
                continue;
            }
            let Some(rb) = titles::town_top_realm(&world, tb.id) else {
                continue;
            };
            let rb_ruler_free = world
                .title(rb)
                .and_then(|t| t.holder)
                .and_then(|hid| world.person(hid))
                .is_some_and(|p| p.alive && !matches!(p.activity, ActivityMode::Imprisoned { .. }));
            let already_at_war = war::are_realms_at_war(&world, ra, rb);
            if ra != rb && rb_ruler_free && !war::have_active_truce(&world, ra, rb) && !already_at_war {
                pair = Some((ra, ta.id, rb, tb.id));
                break;
            }
        }
        if pair.is_some() {
            break;
        }
    }
    let (ra, ta, rb, tb) = pair.expect("Need two populated realms on the same landmass");
    world.town_mut(ta).unwrap().known_towns.insert(tb);
    world.town_mut(tb).unwrap().known_towns.insert(ta);

    let wid = war::declare_war(&mut world, ra, rb, WarType::Conquest, Some(tb), None)
        .expect("declare_war must succeed");

    let a_id = world
        .armies
        .iter()
        .find(|a| a.active && a.war_id == wid && a.realm_id == ra)
        .map(|a| a.id)
        .or_else(|| war::muster_realm_army(&mut world, ra, wid, Some(tb)))
        .expect("Attacker army must muster");
    let b_id = world
        .armies
        .iter()
        .find(|a| a.active && a.war_id == wid && a.realm_id == rb)
        .map(|a| a.id)
        .or_else(|| war::muster_realm_army(&mut world, rb, wid, Some(ta)))
        .expect("Defender army must muster");

    // Place both armies adjacent on walkable land to trigger a field clash cleanly
    let clash_tile = world.armies[a_id.index()].tile;
    world.armies[b_id.index()].tile = clash_tile;
    world.armies[b_id.index()].prev_tile = clash_tile;

    let mut saw_multi_phase = false;
    for _ in 0..16 {
        world.step_phase();
        let a = &world.armies[a_id.index()];
        let b = &world.armies[b_id.index()];
        if a.active && b.active && (a.battle_phase > 0 || b.battle_phase > 0 || a.engaged_with.is_some()) {
            saw_multi_phase = true;
        }
    }

    let battles_recorded: Vec<BattleRecord> = world
        .active_wars
        .iter()
        .chain(world.past_wars.iter())
        .filter(|w| w.id == wid)
        .flat_map(|w| w.battles.iter().cloned())
        .collect();

    assert!(
        saw_multi_phase || !battles_recorded.is_empty(),
        "Opposing armies on the same tile must engage in a multi-phase field battle"
    );
    if let Some(br) = battles_recorded.first() {
        let total_cas = br.attacker_casualties.saturating_add(br.defender_casualties);
        assert!(
            total_cas >= 1,
            "Multi-army field clash must produce realistic casualties, got {}",
            total_cas
        );
    }

    // End war and advance 2 days -> FieldClash VFX must be purged (`lingering_battle_anims == 0`)
    if world.active_wars.iter().any(|w| w.id == wid) {
        war::end_war(&mut world, wid, WarOutcome::WhitePeace);
    }
    world.step_days(2);
    assert_eq!(
        run_diagnostics(&world).lingering_battle_anims,
        0,
        "FieldClash / SiegeAssault VFX must not linger after war ends"
    );
}

// ============================================================================
// 12. Liberation Assault on Enemy-Occupied Friendly Town
// ============================================================================

#[test]
fn w5_liberation_assault_recaptures_enemy_occupied_friendly_town() {
    let mut world =
        SimWorld::new_with_rules(51212, WorldPreset::GreatSteppeOasis, standard_settled_rules());
    world.step_years(20);

    // Find two realms on the same landmass
    let mut pair: Option<(TitleId, TownId, TitleId, TownId)> = None;
    for ta in world.towns.iter().filter(|t| t.alive && t.residents.len() >= 8) {
        let Some(ra) = titles::town_top_realm(&world, ta.id) else {
            continue;
        };
        for tb in world.towns.iter().filter(|t| t.alive) {
            if tb.landmass_id != ta.landmass_id {
                continue;
            }
            let Some(rb) = titles::town_top_realm(&world, tb.id) else {
                continue;
            };
            let rb_ruler_free = world
                .title(rb)
                .and_then(|t| t.holder)
                .and_then(|hid| world.person(hid))
                .is_some_and(|p| p.alive && !matches!(p.activity, ActivityMode::Imprisoned { .. }));
            let already_at_war = war::are_realms_at_war(&world, ra, rb);
            if ra != rb && rb_ruler_free && !war::have_active_truce(&world, ra, rb) && !already_at_war {
                pair = Some((ra, ta.id, rb, tb.id));
                break;
            }
        }
        if pair.is_some() {
            break;
        }
    }
    let (ra, ta, rb, tb) = pair.expect("Need two realms on same landmass");
    world.town_mut(ta).unwrap().known_towns.insert(tb);
    world.town_mut(tb).unwrap().known_towns.insert(ta);

    let wid = war::declare_war(&mut world, rb, ra, WarType::Conquest, Some(ta), None)
        .expect("declare_war must succeed");

    // Mark Realm A's own town `ta` as occupied by enemy Realm B
    if let Some(w) = world.active_wars.iter_mut().find(|w| w.id == wid) {
        w.occupied_towns.insert(ta);
        w.occupied_by.insert(ta, rb);
    }

    // Muster Realm A's liberating army adjacent to `ta` and target `Some(ta)`
    let lib_army = war::muster_realm_army(&mut world, ra, wid, Some(ta))
        .expect("Liberating army must muster");
    let near_ta = travel::find_outside_town_walkable_tile(&world, ta, 1);
    world.armies[lib_army.index()].tile = near_ta;
    world.armies[lib_army.index()].prev_tile = near_ta;
    world.armies[lib_army.index()].target_town = Some(ta);
    world.armies[lib_army.index()].target_tile = world.town(ta).unwrap().center;
    // Deactivate enemy armies so only the liberation assault behavior is tested
    for a in &mut world.armies {
        if a.id != lib_army && a.war_id == wid {
            a.active = false;
        }
    }

    let mut saw_liberation_or_siege = false;
    for _ in 0..40 {
        world.step_phase();
        let still_occupied = world
            .active_wars
            .iter()
            .find(|w| w.id == wid)
            .is_some_and(|w| w.occupied_towns.contains(&ta));
        let besieging_ta = world
            .sieges
            .iter()
            .any(|s| s.town_id == ta && s.besieger_army == lib_army);
        if !still_occupied || besieging_ta {
            saw_liberation_or_siege = true;
            break;
        }
    }

    assert!(
        saw_liberation_or_siege,
        "Friendly army marching to its own enemy-occupied town must assault/besiege to liberate it instead of skipping it"
    );
}

// ============================================================================
// 13. Outlaw Property Stripping & Expanded Wall Exclusion Radius
// ============================================================================

#[test]
fn w5_outlaw_property_stripping_and_expanded_wall_exclusion_radius() {
    let mut world = SimWorld::new_with_rules(51313, WorldPreset::ThreeCrowns, small_rules());
    world.step_years(20);

    let tid = world.towns.iter().find(|t| t.alive).unwrap().id;
    // Give town Masonry & stone walls to test expanded wall exclusion radius
    if let Some(t) = world.town_mut(tid) {
        t.known_techs.insert(TechId::Masonry);
        t.treasury += 500;
        t.stockpiles[GoodKind::Stone as usize] += 200;
        t.stockpiles[GoodKind::Timber as usize] += 200;
    }
    let _ = buildings::upgrade_town_walls(&mut world, tid, true);
    world.step_days(30);

    // Pick a living non-ruler adult resident and assign an owned property + home_property
    let pid = world
        .town(tid)
        .unwrap()
        .residents
        .iter()
        .copied()
        .find(|&id| {
            world.person(id).is_some_and(|p| {
                p.alive
                    && p.age >= 18
                    && !matches!(p.role, SocialRole::Ruler { .. } | SocialRole::Clergy { .. })
            })
        })
        .expect("Need a living adult resident");

    let prop_id = PropertyId(world.properties.len() as u32);
    let bid = world
        .town(tid)
        .unwrap()
        .buildings
        .first()
        .copied()
        .unwrap_or(BuildingId(0));
    world.properties.push(Property {
        id: prop_id,
        town_id: tid,
        building_id: bid,
        kind: BuildingKind::Dwelling,
        owner_id: Some(pid),
        tenants: Vec::new(),
        apprentices: Vec::new(),
        estimated_value: 40,
        rent_per_season: 2,
        is_noble_estate: false,
    });
    if let Some(p) = world.person_mut(pid) {
        p.owned_properties.push(prop_id);
        p.home_property = Some(prop_id);
    }

    // Banish person -> must strip properties in banishing town/realm and place outside wall exclusion
    travel::banish_person(&mut world, pid, tid);
    world.step_days(1);

    let p = world.person(pid).unwrap();
    assert!(
        p.owned_properties.is_empty(),
        "Banished/outlawed person must have owned_properties stripped"
    );
    assert!(
        p.home_property.is_none(),
        "Banished/outlawed person must have home_property cleared"
    );
    let excl_r = politics::town_camp_exclusion_radius(world.town(tid).unwrap());
    let dist = travel::chebyshev_dist(p.tile, world.town(tid).unwrap().center);
    assert!(
        dist >= excl_r.saturating_sub(1),
        "Banished outlaw at dist {} must stay outside town exclusion radius {}",
        dist,
        excl_r
    );
    let diag = run_diagnostics(&world);
    assert_eq!(diag.outlaw_owned_properties, 0);
    assert_eq!(diag.outlaw_inside_town, 0);
}

// ============================================================================
// 14. Naval Parity: Zero Inland-Lake Ships, Zero Island Blocks, Gold Conservation
// ============================================================================

#[test]
fn w5_naval_parity_no_inland_lake_ships_and_gold_conservation() {
    let mut world =
        SimWorld::new_with_rules(51414, WorldPreset::ShatteredArchipelago, standard_rules());
    world.step_years(65);

    let diag = run_diagnostics(&world);
    assert_eq!(
        diag.ships_blocked_by_islands, 0,
        "ships_blocked_by_islands must be 0"
    );
    assert_eq!(
        diag.landlocked_trade_ports, 0,
        "landlocked_trade_ports must be 0"
    );

    for ship in world.ships.iter().filter(|s| s.active) {
        assert!(
            topology::is_ocean_tile(&world, ship.tile.0, ship.tile.1),
            "Active ship {:?} ({:?}) at {:?} is stranded in a non-ocean inland lake!",
            ship.id,
            ship.kind,
            ship.tile
        );
    }

    let (circulating, net_minted) = compute_world_gold_totals(&world);
    assert_eq!(
        circulating as i64, net_minted,
        "Maritime simulation leaked gold: circulating={} vs expected net_minted={}",
        circulating, net_minted
    );
}

// ============================================================================
// 15. Real Mortality: WinterExposure, Dehydration & Non-Siege Starvation
// ============================================================================

#[test]
fn w5_real_mortality_winter_exposure_dehydration_and_starvation() {
    // Subtest A: WinterExposure kills unsheltered, unfueled healthy adult (< 60) in Winter
    {
        let mut world = SimWorld::new_with_rules(
            51501,
            WorldPreset::FracturedFjordsNorth,
            small_settled_rules(),
        );
        world.clock.season = Season::Winter;
        world.clock.day_in_season = 1;
        world.climate.global_weather = WeatherKind::Blizzard;
        let tid = world.towns.iter().find(|t| t.alive).unwrap().id;
        if let Some(t) = world.town_mut(tid) {
            t.weather = WeatherKind::Blizzard;
            t.stockpiles[GoodKind::Firewood as usize] = 0;
            t.stockpiles[GoodKind::Cloth as usize] = 0;
            t.stockpiles[GoodKind::Wool as usize] = 0;
        }
        // Strip shelter and lower health slightly on healthy adults < 60
        let victim_ids: Vec<PersonId> = world
            .town(tid)
            .unwrap()
            .residents
            .iter()
            .copied()
            .filter(|&pid| world.person(pid).is_some_and(|p| p.alive && p.age >= 18 && p.age < 55))
            .collect();
        for &pid in &victim_ids {
            if let Some(p) = world.person_mut(pid) {
                p.home_property = None;
                p.health = 25;
                p.hunger = 90;
                p.thirst = 90;
            }
        }
        for _ in 0..8 {
            world.clock.season = Season::Winter;
            world.climate.global_weather = WeatherKind::Blizzard;
            if let Some(t) = world.town_mut(tid) {
                t.weather = WeatherKind::Blizzard;
                t.stockpiles[GoodKind::Firewood as usize] = 0;
                t.stockpiles[GoodKind::Cloth as usize] = 0;
            }
            world.step_days(1);
        }
        let froze = victim_ids.iter().any(|&pid| {
            matches!(
                world.person(pid).map(|p| &p.activity),
                Some(ActivityMode::Dead {
                    cause: DeathCause::WinterExposure,
                    ..
                })
            )
        });
        assert!(
            froze,
            "Healthy adults (<60) without shelter, firewood, or cloth in a Winter Blizzard must suffer DeathCause::WinterExposure"
        );
    }

    // Subtest B: Dehydration kills adults in drought/no-well conditions
    {
        let mut world = SimWorld::new_with_rules(
            51502,
            WorldPreset::GreatSteppeOasis,
            small_settled_rules(),
        );
        world.clock.season = Season::Summer;
        world.clock.day_in_season = 1;
        world.climate.global_weather = WeatherKind::DroughtHeat;
        let tid = world.towns.iter().find(|t| t.alive).unwrap().id;
        // Remove any Well in town
        world
            .buildings
            .retain(|b| !(b.town_id == tid && b.kind == BuildingKind::Well));
        if let Some(t) = world.town_mut(tid) {
            t.weather = WeatherKind::DroughtHeat;
        }
        let victim_ids: Vec<PersonId> = world
            .town(tid)
            .unwrap()
            .residents
            .iter()
            .copied()
            .filter(|&pid| world.person(pid).is_some_and(|p| p.alive && p.age >= 18 && p.age < 55))
            .collect();
        for &pid in &victim_ids {
            if let Some(p) = world.person_mut(pid) {
                p.thirst = 0;
                p.hunger = 95;
                p.health = 25;
            }
        }
        for _ in 0..10 {
            world.clock.season = Season::Summer;
            world.climate.global_weather = WeatherKind::DroughtHeat;
            if let Some(t) = world.town_mut(tid) {
                t.weather = WeatherKind::DroughtHeat;
            }
            for &pid in &victim_ids {
                if let Some(p) = world.person_mut(pid) {
                    if p.alive {
                        p.thirst = 0;
                    }
                }
            }
            world.step_days(1);
        }
        let dehydrated = victim_ids.iter().any(|&pid| {
            matches!(
                world.person(pid).map(|p| &p.activity),
                Some(ActivityMode::Dead {
                    cause: DeathCause::Dehydration,
                    ..
                })
            )
        });
        assert!(
            dehydrated,
            "Adults with thirst=0 during DroughtHeat with no Well must suffer DeathCause::Dehydration"
        );
    }

    // Subtest C: Non-siege famine kills with DeathCause::Starvation (NOT ChildbirthOrFever)
    {
        let mut world =
            SimWorld::new_with_rules(51503, WorldPreset::ThreeCrowns, small_settled_rules());
        world.clock.season = Season::Autumn;
        world.clock.day_in_season = 1;
        let tid = world.towns.iter().find(|t| t.alive).unwrap().id;
        if let Some(t) = world.town_mut(tid) {
            t.under_siege = None;
            t.granary_food = 0;
            t.stockpiles[GoodKind::Grain as usize] = 0;
            t.stockpiles[GoodKind::Bread as usize] = 0;
            t.stockpiles[GoodKind::Fish as usize] = 0;
        }
        let victim_ids: Vec<PersonId> = world
            .town(tid)
            .unwrap()
            .residents
            .iter()
            .copied()
            .filter(|&pid| world.person(pid).is_some_and(|p| p.alive && p.age >= 18 && p.age < 55))
            .collect();
        for &pid in &victim_ids {
            if let Some(p) = world.person_mut(pid) {
                p.hunger = 0;
                p.thirst = 95;
                p.health = 25;
            }
        }
        for _ in 0..12 {
            if let Some(t) = world.town_mut(tid) {
                t.under_siege = None;
                t.granary_food = 0;
                t.stockpiles[GoodKind::Grain as usize] = 0;
                t.stockpiles[GoodKind::Bread as usize] = 0;
                t.stockpiles[GoodKind::Fish as usize] = 0;
            }
            for &pid in &victim_ids {
                if let Some(p) = world.person_mut(pid) {
                    if p.alive {
                        p.hunger = 0;
                    }
                }
            }
            world.step_days(1);
        }
        let starved = victim_ids.iter().any(|&pid| {
            matches!(
                world.person(pid).map(|p| &p.activity),
                Some(ActivityMode::Dead {
                    cause: DeathCause::Starvation,
                    ..
                })
            )
        });
        assert!(
            starved,
            "Non-siege famine must kill with DeathCause::Starvation (not misclassified as ChildbirthOrFever)"
        );
    }
}

// ============================================================================
// 16. P0 Audit: Ruin Resettlement End-to-End, Artifacts, Gold & Coastal Counter
// ============================================================================

#[test]
fn w5_ruin_decay_clears_buildings_walls_preserves_artifacts_and_conserves_gold() {
    let mut world = SimWorld::new_with_rules(51616, WorldPreset::TwinContinentsStrait, small_rules());
    world.step_years(15);

    let tid = world
        .towns
        .iter()
        .find(|t| t.alive && t.treasury > 0)
        .unwrap()
        .id;
    let center = world.town(tid).unwrap().center;

    // Ensure center has a building, a nearby tile has wall_owner_town = Some(tid), and town has an artifact
    let wall_sample = (center.0.saturating_add(1), center.1);
    if world.in_bounds(wall_sample.0 as i32, wall_sample.1 as i32) {
        world.tile_mut(wall_sample.0, wall_sample.1).wall = WallKind::TimberPalisade;
        world.tile_mut(wall_sample.0, wall_sample.1).wall_owner_town = Some(tid);
        world.town_mut(tid).unwrap().wall_tiles.push(wall_sample);
    }
    let owner_pid = world.town(tid).unwrap().residents.first().copied();
    let art_id = ArtifactId(world.artifacts.len() as u32);
    world.artifacts.push(Artifact {
        id: art_id,
        kind: ArtifactKind::MasterworkCrown,
        name: "Crown of the Fallen".to_string(),
        is_mythic: false,
        creator_name: "Testsmith".to_string(),
        owner_id: owner_pid,
        buried_in_ruin: None,
        created_year: 1,
        times_changed_hands: 0,
            provenance: Vec::new(),
    });
    if let Some(pid) = owner_pid {
        world.person_mut(pid).unwrap().artifacts.push(art_id);
        // Simulate town depopulation so artifact is unowned/buried when town decays
        world.person_mut(pid).unwrap().alive = false;
    }

    let (circ_before, minted_before) = compute_world_gold_totals(&world);
    buildings::decay_town_into_ruin(&mut world, tid, "Plague");
    let (circ_after, minted_after) = compute_world_gold_totals(&world);

    assert_eq!(
        circ_before, circ_after,
        "decay_town_into_ruin must conserve gold (treasury -> buried_gold)"
    );
    assert_eq!(
        minted_before, minted_after,
        "decay_town_into_ruin must not double-mint or destroy gold"
    );
    assert!(
        world.tile(center.0, center.1).building.is_none(),
        "decay_town_into_ruin must clear tile.building on town.center so P-3 resettlement is reachable"
    );
    assert!(
        world.tile(wall_sample.0, wall_sample.1).wall_owner_town != Some(tid),
        "decay_town_into_ruin must clear dead town wall_owner_town"
    );
    let ruin = world.ruins.last().expect("HistoricalRuin must be created");
    assert_eq!(ruin.tile, center);
    assert!(
        !ruin.buried_artifacts.is_empty(),
        "decay_town_into_ruin must preserve unowned/town artifacts into buried_artifacts"
    );
}

// ============================================================================
// 17. P0 Audit: Commoner Betrothals, BreakBetrothal & ProposeMarriage Hygiene
// ============================================================================

#[test]
fn w5_commoner_betrothal_blocks_royal_alliance_and_break_betrothal_removes_entry() {
    let mut world = SimWorld::new_with_rules(
        51717,
        WorldPreset::ThreeCrowns,
        WorldRules {
            map_size: WorldSize::Grand,
            wanderer_start: false,
            ..Default::default()
        },
    );
    // Step up to 15 years until two distinct living realms have opposite-gender unmarried commoners
    let mut pair: Option<(PersonId, PersonId)> = None;
    for _ in 0..=15 {
        let living_towns: Vec<TownId> =
            world.towns.iter().filter(|t| t.alive).map(|t| t.id).collect();
        'outer: for &ta in &living_towns {
            let ra = titles::town_top_realm(&world, ta);
            for &pa in &world.town(ta).unwrap().residents {
                let Some(person_a) = world.person(pa) else {
                    continue;
                };
                if !(person_a.alive
                    && person_a.spouse.is_none()
                    && person_a.betrothal.is_none()
                    && matches!(person_a.role, SocialRole::Commoner { .. }))
                {
                    continue;
                }
                let gender_a = person_a.gender;
                for &tb in &living_towns {
                    if titles::town_top_realm(&world, tb) == ra {
                        continue;
                    }
                    if let Some(pb) =
                        world.town(tb).unwrap().residents.iter().copied().find(|&id| {
                            world.person(id).is_some_and(|p| {
                                p.alive
                                    && p.spouse.is_none()
                                    && p.betrothal.is_none()
                                    && p.gender != gender_a
                                    && matches!(p.role, SocialRole::Commoner { .. })
                            })
                        })
                    {
                        pair = Some((pa, pb));
                        break 'outer;
                    }
                }
            }
        }
        if pair.is_some() {
            break;
        }
        world.step_years(1);
    }
    let (pa, pb) = pair.expect("Need two unmarried commoners in different realms");

    // Set both to age 15 and arrange a commoner betrothal (pact_id: None)
    world.person_mut(pa).unwrap().age = 15;
    world.person_mut(pb).unwrap().age = 15;
    let bid = world.alloc_betrothal_id();
    world.betrothals.push(Betrothal {
        id: bid,
        person_a: pa,
        person_b: pb,
        arranged_year: world.clock.year,
        pact_id: None,
    });
    world.person_mut(pa).unwrap().betrothal = Some(bid);
    world.person_mut(pb).unwrap().betrothal = Some(bid);

    let alliances_before = world
        .pacts
        .iter()
        .filter(|p| p.kind == PactKind::Alliance)
        .count();

    // Test BreakBetrothal first: inhabit pa, break betrothal, verify removed from world.betrothals
    world.inhabited_person = Some(pa);
    let _res = world.execute(PlayerCommand::ExecuteInteraction {
        target: pb,
        kind: InteractionKind::BreakBetrothal,
        use_hook: None,
    });
    assert!(
        !world.betrothals.iter().any(|b| b.id == bid),
        "BreakBetrothal must remove the entry from world.betrothals to prevent zombie auto-marriage"
    );
    assert!(world.person(pa).unwrap().betrothal.is_none());
    assert!(world.person(pb).unwrap().betrothal.is_none());

    // Step 2 years: they must NOT zombie-marry!
    world.step_years(2);
    assert_ne!(
        world.person(pa).unwrap().spouse,
        Some(pb),
        "Broken betrothal must NEVER zombie-marry the pair!"
    );

    // Now test maturing a real commoner betrothal: must NOT forge a sovereign Alliance or crown claim
    if world.person(pa).unwrap().alive
        && world.person(pb).unwrap().alive
        && world.person(pa).unwrap().spouse.is_none()
        && world.person(pb).unwrap().spouse.is_none()
    {
        let bid2 = world.alloc_betrothal_id();
        world.betrothals.push(Betrothal {
            id: bid2,
            person_a: pa,
            person_b: pb,
            arranged_year: world.clock.year,
            pact_id: None,
        });
        world.person_mut(pa).unwrap().betrothal = Some(bid2);
        world.person_mut(pb).unwrap().betrothal = Some(bid2);
        world.step_years(1);

        let alliances_after = world
            .pacts
            .iter()
            .filter(|p| p.kind == PactKind::Alliance)
            .count();
        assert_eq!(
            alliances_after, alliances_before,
            "Commoner marriage must NOT forge a sovereign royal Alliance"
        );
        assert!(
            world.person(pa).unwrap().claims.is_empty() && world.person(pb).unwrap().claims.is_empty(),
            "Commoner marriage must NOT grant foreign crown TitleClaims"
        );
    }

    // Test ProposeMarriage close-kin hygiene: sibling/parent marriage must be rejected
    let parent_id = pa;
    let kid_id = PersonId(world.people.len() as u32);
    let mut kid = world.person(parent_id).unwrap().clone();
    kid.id = kid_id;
    kid.first_name = "KinCheck".to_string();
    kid.age = 18;
    kid.alive = true;
    kid.gender = if kid.gender == Gender::Male {
        Gender::Female
    } else {
        Gender::Male
    };
    kid.father = Some(parent_id);
    kid.spouse = None;
    kid.betrothal = None;
    kid.wealth = 0;
    world.people.push(kid);
    world.inhabited_person = Some(parent_id);
    let kin_res = world.execute(PlayerCommand::ExecuteInteraction {
        target: kid_id,
        kind: InteractionKind::ProposeMarriage,
        use_hook: None,
    });
    assert!(
        !kin_res.ok && world.person(kid_id).unwrap().spouse != Some(parent_id),
        "ProposeMarriage must reject close-kin marriages"
    );
    assert_eq!(run_diagnostics(&world).commoner_royal_alliances, 0);
}

// ============================================================================
// 18. P0 Audit: Closed Wall Rings With Zero Dry-Land C-Shaped Breaches
// ============================================================================

#[test]
fn w5_closed_wall_rings_have_zero_dry_land_c_shaped_breaches() {
    let mut world = SimWorld::new_with_rules(51818, WorldPreset::GreatRiverlandsDelta, standard_rules());
    world.step_years(75);

    let mut checked = 0usize;
    for t in world.towns.iter().filter(|t| t.alive && !t.wall_tiles.is_empty()) {
        // Only check intact non-besieged towns with a substantial wall ring
        if t.under_siege.is_some() || t.wall_tiles.len() < 12 {
            continue;
        }
        checked += 1;

        // BFS from town.center over non-wall, non-water tiles; if it escapes > 25 tiles
        // away from center without crossing a wall/gate/water, there is an open dry-land breach!
        let mut visited: BTreeSet<(u16, u16)> = BTreeSet::new();
        let mut queue: VecDeque<(u16, u16)> = VecDeque::new();
        visited.insert(t.center);
        queue.push_back(t.center);
        let mut escaped = false;

        while let Some((cx, cy)) = queue.pop_front() {
            if travel::chebyshev_dist((cx, cy), t.center) > 22 {
                escaped = true;
                break;
            }
            for (dx, dy) in [(-1i32, 0), (1, 0), (0, -1), (0, 1)] {
                let nx = cx as i32 + dx;
                let ny = cy as i32 + dy;
                if !world.in_bounds(nx, ny) {
                    continue;
                }
                let np = (nx as u16, ny as u16);
                if visited.contains(&np) {
                    continue;
                }
                let tile = world.tile(np.0, np.1);
                if tile.wall != WallKind::None || tile.terrain.is_water() {
                    continue;
                }
                visited.insert(np);
                queue.push_back(np);
            }
        }
        assert!(
            !escaped,
            "Walled town {} (center={:?}, wall_tiles={}) has an open dry-land C-shaped wall breach!",
            t.name,
            t.center,
            t.wall_tiles.len()
        );
    }

    assert!(
        checked >= 1,
        "Expected at least 1 walled town to verify dry-land wall closure"
    );
}

// ============================================================================
// 19. P0 Audit: SAVE_VERSION == 2 Round-Trip Parity & JSON wall_owner_town Compat
// ============================================================================

#[test]
fn w5_save_version_2_roundtrip_parity_and_wall_owner_town_json_compat() {
    assert_eq!(SAVE_VERSION, 2, "Wave 5 save schema must be SAVE_VERSION == 2");

    let mut world = SimWorld::new_with_rules(51919, WorldPreset::TwinContinentsStrait, small_rules());
    world.step_years(25);
    assert_eq!(world.save_version, 2);

    let h0 = state_hash(&world);
    let json = to_json_save(&world).expect("to_json_save");
    let from_json = from_json_save(&json).expect("from_json_save");
    assert!(
        verify_roundtrip_parity(&world, &from_json).is_empty(),
        "JSON round-trip diffs: {:?}",
        verify_roundtrip_parity(&world, &from_json)
    );
    assert_eq!(state_hash(&from_json), h0);

    let bin = to_binary_save(&world).expect("to_binary_save");
    let from_bin = from_binary_save(&bin).expect("from_binary_save");
    assert_eq!(state_hash(&from_bin), h0);

    let code = to_portable_code(&world).expect("to_portable_code");
    let from_code = from_portable_code(&code).expect("from_portable_code");
    assert_eq!(state_hash(&from_code), h0);

    // Backward-compatible JSON deserialization when `wall_owner_town` key is omitted on Tile
    let stripped_json = json.replace(",\"wall_owner_town\":null", "");
    let compat_world = from_json_save(&stripped_json)
        .expect("JSON without Tile.wall_owner_town must still deserialize via #[serde(default)]");
    assert_eq!(compat_world.width, world.width);
    assert_eq!(compat_world.height, world.height);
}

// ============================================================================
// 20. P0 Audit: Zero Horse Duplication on Muster & Disband (Army.horses_mounted)
// ============================================================================

#[test]
fn w5_zero_horse_duplication_on_army_muster_and_disband_with_holy_order() {
    let mut world = SimWorld::new_with_rules(
        52020,
        WorldPreset::GreatSteppeOasis,
        standard_settled_rules(),
    );
    world.step_years(20);

    let mut pair: Option<(TitleId, TownId, TitleId, TownId)> = None;
    for ta in world.towns.iter().filter(|t| t.alive && t.residents.len() >= 10) {
        let Some(ra) = titles::town_top_realm(&world, ta.id) else {
            continue;
        };
        for tb in world.towns.iter().filter(|t| t.alive) {
            let Some(rb) = titles::town_top_realm(&world, tb.id) else {
                continue;
            };
            let rb_ruler_free = world
                .title(rb)
                .and_then(|t| t.holder)
                .and_then(|hid| world.person(hid))
                .is_some_and(|p| p.alive && !matches!(p.activity, ActivityMode::Imprisoned { .. }));
            let already_at_war = war::are_realms_at_war(&world, ra, rb);
            if ra != rb && rb_ruler_free && !war::have_active_truce(&world, ra, rb) && !already_at_war {
                pair = Some((ra, ta.id, rb, tb.id));
                break;
            }
        }
        if pair.is_some() {
            break;
        }
    }
    let (ra, ta, rb, tb) = pair.expect("Need two realms");
    world.town_mut(ta).unwrap().known_towns.insert(tb);
    world.town_mut(tb).unwrap().known_towns.insert(ta);

    // Give town `ta` Horses regional good and exact stockpile of 3 horses, plus a Holy Order
    let initial_horses: u32 = 3;
    if let Some(t) = world.town_mut(ta) {
        if !t.regional_goods.contains(&GoodKind::Horses) {
            t.regional_goods.push(GoodKind::Horses);
        }
        t.stockpiles[GoodKind::Horses as usize] = initial_horses;
    }
    if let Some(fid) = world.town(ta).unwrap().faith_id {
        let oid = OrderId(world.orders.len() as u32);
        world.orders.push(HolyOrder {
            id: oid,
            name: "Order of the Iron Spur".to_string(),
            kind: OrderKind::HolyKnights,
            faith_id: fid,
            grandmaster: None,
            commandery_town: ta,
            members: BTreeSet::new(),
            troops: 10,
            treasury: 100,
        });
    }

    let total_horses_before: u32 = titles::realm_towns(&world, ra)
        .iter()
        .filter_map(|&tid| world.town(tid))
        .map(|t| t.stockpiles[GoodKind::Horses as usize])
        .sum();

    let wid = war::declare_war(&mut world, ra, rb, WarType::Conquest, Some(tb), None)
        .expect("declare_war");
    let army_ids: Vec<ArmyId> = world
        .armies
        .iter()
        .filter(|a| a.active && a.war_id == wid && a.realm_id == ra)
        .map(|a| a.id)
        .collect();
    for aid in army_ids {
        let mounted = world.armies[aid.index()].horses_mounted as u32;
        assert!(
            mounted <= total_horses_before,
            "Army.horses_mounted ({}) cannot exceed available realm horses ({})",
            mounted,
            total_horses_before
        );
        war::disband_army(&mut world, aid);
    }

    let total_horses_after: u32 = titles::realm_towns(&world, ra)
        .iter()
        .filter_map(|&tid| world.town(tid))
        .map(|t| t.stockpiles[GoodKind::Horses as usize])
        .sum();
    assert!(
        total_horses_after <= total_horses_before,
        "Horse duplication exploit detected! Realm horses grew from {} to {} across muster+disband",
        total_horses_before,
        total_horses_after
    );
}

// ============================================================================
// 21. P0 Audit: BuyProperty Enforces can_build & No Ghost Buildings on town.center
// ============================================================================

#[test]
fn w5_buy_property_enforces_can_build_and_forbids_center_ghost_buildings() {
    let mut world =
        SimWorld::new_with_rules(52121, WorldPreset::ThreeCrowns, small_settled_rules());
    let tid = world.towns.iter().find(|t| t.alive).unwrap().id;
    let center = world.town(tid).unwrap().center;

    let residents: Vec<PersonId> = world
        .town(tid)
        .unwrap()
        .residents
        .iter()
        .copied()
        .filter(|&pid| world.person(pid).is_some_and(|p| p.alive && p.age >= 18))
        .collect();
    assert!(residents.len() >= 2, "Need >= 2 adult residents");
    let actor = residents[0];
    let target = residents[1];

    world.inhabited_person = Some(actor);
    world.person_mut(actor).unwrap().wealth += 200;
    world.economy_ledger.total_minted_gold += 200;

    let center_buildings_before = world
        .buildings
        .iter()
        .filter(|b| b.town_id == tid && b.tile == center)
        .count();
    let actor_gold_before = world.person(actor).unwrap().wealth;
    let target_gold_before = world.person(target).unwrap().wealth;

    let res = world.execute(PlayerCommand::ExecuteInteraction {
        target,
        kind: InteractionKind::BuyProperty,
        use_hook: None,
    });

    let center_buildings_after = world
        .buildings
        .iter()
        .filter(|b| b.town_id == tid && b.tile == center)
        .count();
    assert_eq!(
        center_buildings_after, center_buildings_before,
        "BuyProperty must NEVER stack ghost buildings onto town.center"
    );

    if !res.ok {
        assert_eq!(
            world.person(actor).unwrap().wealth,
            actor_gold_before,
            "Failed BuyProperty must not destroy actor gold"
        );
    } else {
        // If it succeeded, no Era I T4 Noble Estate shortcut and gold must be conserved
        let has_t4_estate = world
            .properties
            .iter()
            .any(|pr| pr.owner_id == Some(actor) && pr.is_noble_estate);
        assert!(
            !has_t4_estate || world.town(tid).unwrap().era >= Era::Era3,
            "Era I BuyProperty must not bypass can_build to spawn a T4 Noble Estate"
        );
        let paid = actor_gold_before.saturating_sub(world.person(actor).unwrap().wealth);
        let received = world.person(target).unwrap().wealth.saturating_sub(target_gold_before);
        let (circ, minted) = compute_world_gold_totals(&world);
        assert!(
            received == paid || circ as i64 == minted,
            "BuyProperty must conserve gold (paid={}, received={}, circ={}, minted={})",
            paid,
            received,
            circ,
            minted
        );
    }
}

// ============================================================================
// 22. P0 Audit: ClanRaidingExpedition Spawns Raider Camp & Filters InTown
// ============================================================================

#[test]
fn w5_clan_raiding_expedition_spawns_raider_camp_and_never_kidnaps_non_in_town() {
    let mut world = SimWorld::new_with_rules(52222, WorldPreset::ThreeCrowns, small_rules());
    world.step_years(15);

    let tid = world.towns.iter().find(|t| t.alive && t.residents.len() >= 6).unwrap().id;
    let realm_id = titles::town_top_realm(&world, tid).unwrap();
    world.title_mut(realm_id).unwrap().government = GovernmentForm::HighlandClan;
    let ruler_id = world.title(realm_id).unwrap().holder.unwrap();
    world.inhabited_person = Some(ruler_id);
    world.person_mut(ruler_id).unwrap().wealth += 200;
    world.economy_ledger.total_minted_gold += 200;

    // Mark one adult resident as Imprisoned to verify ClanRaidingExpedition never kidnaps them
    let prisoner_id = world
        .town(tid)
        .unwrap()
        .residents
        .iter()
        .copied()
        .find(|&pid| pid != ruler_id && world.person(pid).is_some_and(|p| p.alive && p.age >= 18))
        .expect("Need another adult resident");
    world.person_mut(prisoner_id).unwrap().activity = ActivityMode::Imprisoned {
        captor_town: tid,
        captor_realm: realm_id,
        since_day: world.clock.total_days,
        ransom_gold: 20,
    };

    let target_town = world
        .towns
        .iter()
        .find(|t| t.alive && t.id != tid && t.landmass_id == world.town(tid).unwrap().landmass_id)
        .map(|t| t.id);
    if let Some(tt) = target_town {
        world.town_mut(tid).unwrap().known_towns.insert(tt);
    }

    let camps_before = world.camps.len();
    let res = world.execute(PlayerCommand::SignatureRealmOrder {
        order: SignatureOrderKind::ClanRaidingExpedition,
        target_town,
        target_person: None,
    });

    if res.ok && world.camps.len() > camps_before {
        let new_camp = &world.camps[camps_before];
        assert_ne!(
            new_camp.kind,
            CampKind::AdventurerBand,
            "ClanRaidingExpedition must spawn a raiding camp (OutlawBand), NOT a delve-only AdventurerBand"
        );
        assert!(
            !new_camp.members.contains(&prisoner_id),
            "ClanRaidingExpedition must filter by ActivityMode::InTown and never kidnap Imprisoned people"
        );
    }
    let (circ, minted) = compute_world_gold_totals(&world);
    assert_eq!(
        circ as i64, minted,
        "ClanRaidingExpedition must not mint untracked gold"
    );
}

// ============================================================================
// 23. P0 Audit: field_traveler_cache Sync & No Day-Boundary Skip
// ============================================================================

#[test]
fn w5_field_traveler_cache_moves_midday_walker_across_day_boundary() {
    let mut world =
        SimWorld::new_with_rules(52323, WorldPreset::GreatSteppeOasis, small_settled_rules());
    // Step to midday (DayPhase::Day)
    world.step_phase();
    let tid = world.towns.iter().find(|t| t.alive).unwrap().id;
    let walker = world
        .town(tid)
        .unwrap()
        .residents
        .iter()
        .copied()
        .find(|&pid| world.person(pid).is_some_and(|p| p.alive && p.age >= 18))
        .expect("Need adult resident");

    let start_tile = world.person(walker).unwrap().tile;
    let lm = topology::landmass_at(&world, start_tile.0, start_tile.1);
    let mut dest = None;
    for r in 8..=16i32 {
        for (dx, dy) in [(r, 0), (-r, 0), (0, r), (0, -r)] {
            let nx = start_tile.0 as i32 + dx;
            let ny = start_tile.1 as i32 + dy;
            if world.in_bounds(nx, ny)
                && topology::is_passable_on_foot(&world, nx as u16, ny as u16)
                && topology::landmass_at(&world, nx as u16, ny as u16) == lm
            {
                dest = Some((nx as u16, ny as u16));
                break;
            }
        }
        if dest.is_some() {
            break;
        }
    }
    let (tx, ty) = dest.expect("Need reachable destination tile");

    world.inhabited_person = Some(walker);
    let res = world.execute(PlayerCommand::WalkToTile { x: tx, y: ty });
    assert!(res.ok, "WalkToTile to reachable land tile must succeed: {}", res.message);

    // Step 2 full days across day boundaries -> walker MUST advance from start_tile!
    world.step_days(2);
    let end_tile = world.person(walker).unwrap().tile;
    assert_ne!(
        end_tile, start_tile,
        "Mid-day WalkToTile traveler froze at {:?} — field_traveler_cache was not registered or skipped day boundary!",
        start_tile
    );
}

// ============================================================================
// 24. P0/P1 Audit: Zero-Cooldown Exploits Blocked & Validation-Before-Spend
// ============================================================================

#[test]
fn w5_zero_cooldown_exploits_blocked_and_failed_interaction_does_not_burn_hook_or_stress() {
    let mut world = SimWorld::new_with_rules(52424, WorldPreset::ThreeCrowns, small_rules());
    world.step_years(10);

    let towns: Vec<TownId> = world.towns.iter().filter(|t| t.alive).map(|t| t.id).collect();
    assert!(towns.len() >= 2);
    let home_t = towns[0];
    let other_t = towns[1];
    world.town_mut(home_t).unwrap().known_towns.insert(other_t);

    let actor = world
        .town(home_t)
        .unwrap()
        .residents
        .iter()
        .copied()
        .find(|&pid| world.person(pid).is_some_and(|p| p.alive && p.age >= 18))
        .unwrap();
    world.inhabited_person = Some(actor);
    world.person_mut(actor).unwrap().wealth += 500;
    world.economy_ledger.total_minted_gold += 500;

    // 1. GoOnPilgrimage cooldown: firing twice back-to-back on the same day must reject the 2nd call
    let first_pilg = world.execute(PlayerCommand::GoOnPilgrimage {
        target_town: other_t,
    });
    if first_pilg.ok {
        let second_pilg = world.execute(PlayerCommand::GoOnPilgrimage {
            target_town: other_t,
        });
        assert!(
            !second_pilg.ok,
            "GoOnPilgrimage must enforce a cooldown and reject immediate zero-cooldown spam"
        );
    }

    // 2. Validation-before-spend: a failing ExecuteInteraction with a Hook must NOT burn Hook/Gold/Stress
    let target = world
        .town(other_t)
        .unwrap()
        .residents
        .first()
        .copied()
        .unwrap();
    let hid = HookId(world.hooks.len() as u32);
    world.hooks.push(Hook {
        id: hid,
        holder_id: actor,
        target_id: target,
        strength: HookStrength::Strong,
        reason: "Test leverage".to_string(),
        secret_id: None,
        created_year: world.clock.year,
        expires_year: None,
        spent: false,
    });
    // Force an invalid interaction (e.g. Execute on a non-prisoner target)
    let stress_before = world.person(actor).unwrap().stress;
    let gold_before = world.person(actor).unwrap().wealth;
    let fail_res = world.execute(PlayerCommand::ExecuteInteraction {
        target,
        kind: InteractionKind::Execute,
        use_hook: Some(hid),
    });
    assert!(!fail_res.ok, "Executing a free non-prisoner must fail");
    assert!(
        !world.hooks[hid.index()].spent,
        "Failed ExecuteInteraction must NOT burn the player's Hook!"
    );
    assert_eq!(
        world.person(actor).unwrap().stress,
        stress_before,
        "Failed ExecuteInteraction must NOT add Stress!"
    );
    assert_eq!(
        world.person(actor).unwrap().wealth,
        gold_before,
        "Failed ExecuteInteraction must NOT deduct Gold!"
    );
}

// ============================================================================
// 25. P0 Audit: World Gold Conservation & Trade Profit Accounting
// ============================================================================

#[test]
fn w5_world_gold_conservation_holds_across_simulation() {
    let mut world = SimWorld::new_with_rules(52525, WorldPreset::TwinContinentsStrait, small_rules());
    for yr in [1u32, 10, 25, 45] {
        let delta = yr.saturating_sub(world.clock.year);
        if delta > 0 {
            world.step_years(delta);
        }
        let (circulating, net_minted) = compute_world_gold_totals(&world);
        assert_eq!(
            circulating as i64, net_minted,
            "Year {}: world gold conservation violated (circulating={} vs net_minted={})",
            world.clock.year, circulating, net_minted
        );
    }
}

// ============================================================================
// 26. P1 Audit: Dynamic soil_health Depletion/Recovery & Dawn Vitals Unpinned
// ============================================================================

#[test]
fn w5_soil_health_depletes_and_recovers_and_dawn_vitals_are_not_pinned() {
    let mut world = SimWorld::new_with_rules(52626, WorldPreset::ThreeCrowns, small_rules());
    world.step_years(8);

    // Part A: soil_health on a FarmPlot without CropRotation must actually deplete below 96
    let farm_id = world
        .buildings
        .iter()
        .find(|b| b.kind == BuildingKind::FarmPlot)
        .map(|b| b.id);
    if let Some(fid) = farm_id {
        let tid = world.buildings[fid.index()].town_id;
        world.town_mut(tid).unwrap().known_techs.remove(&TechId::CropRotation);
        world.buildings[fid.index()].soil_health = 100;
        world.buildings[fid.index()].abandoned_years = 0;

        let mut min_soil = 100u8;
        for _ in 0..12 {
            // 3 full years, checking each season
            world.step_days(DAYS_PER_SEASON as u32);
            if let Some(b) = world.buildings.get(fid.index()) {
                min_soil = min_soil.min(b.soil_health);
            }
        }
        assert!(
            min_soil < 96,
            "soil_health on intensively farmed land without CropRotation must deplete below 96 (min observed={})",
            min_soil
        );

        // Now grant CropRotation and verify soil_health recovers upward
        let before_recovery = world.buildings[fid.index()].soil_health;
        world.town_mut(tid).unwrap().known_techs.insert(TechId::CropRotation);
        world.step_years(3);
        let after_recovery = world.buildings[fid.index()].soil_health;
        assert!(
            after_recovery > before_recovery,
            "soil_health must recover under CropRotation/fallow (before={}, after={})",
            before_recovery,
            after_recovery
        );
    }

    // Part B: Dawn vitals & wake-up — villagers must not stay all Sleeping at Dawn or all pinned at 100
    let mut dawn_awake_seen = false;
    let mut sub_100_energy_or_company = false;
    for _ in 0..20 {
        world.step_phase();
        if world.clock.phase == DayPhase::Dawn {
            for p in world.people.iter().filter(|p| p.alive && p.age >= 18) {
                if matches!(p.activity, ActivityMode::InTown { task } if task != TownTask::Sleeping) {
                    dawn_awake_seen = true;
                }
                if p.energy < 100 || p.company < 100 {
                    sub_100_energy_or_company = true;
                }
            }
        }
    }
    assert!(
        dawn_awake_seen,
        "Villagers must wake up during Dawn rather than staying stuck in TownTask::Sleeping"
    );
    assert!(
        sub_100_energy_or_company,
        "Villager energy/company vitals must fluctuate dynamically rather than staying pinned at 100"
    );
}

// ============================================================================
// 27. Multi-Seed 72/72 Forbidden Invariants == 0
// ============================================================================

#[test]
fn w5_multi_seed_72_forbidden_invariants_zero() {
    for (seed, preset) in [
        (52701u64, WorldPreset::OldWorldAndNewWorld),
        (52702u64, WorldPreset::TwinContinentsStrait),
        (52703u64, WorldPreset::GreatRiverlandsDelta),
    ] {
        let mut world = SimWorld::new_with_rules(seed, preset, small_rules());
        world.step_years(75);
        let diag = run_diagnostics(&world);
        assert_eq!(
            diag.duplicate_title_rulers, 0,
            "duplicate_title_rulers on {:?} seed {}",
            preset, seed
        );
        assert_eq!(
            diag.outlaw_owned_properties, 0,
            "outlaw_owned_properties on {:?} seed {}",
            preset, seed
        );
        assert_eq!(
            diag.hostage_outside_captor_realm, 0,
            "hostage_outside_captor_realm on {:?} seed {}",
            preset, seed
        );
        assert_eq!(
            diag.commoner_royal_alliances, 0,
            "commoner_royal_alliances on {:?} seed {}",
            preset, seed
        );
        assert_eq!(
            diag.total_forbidden_violations(),
            0,
            "72-invariant check failed on {:?} seed {}:\n{}",
            preset,
            seed,
            format_diagnostics_report(&diag)
        );
    }
}
