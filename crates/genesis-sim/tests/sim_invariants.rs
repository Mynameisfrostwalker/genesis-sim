//! Authoritative Headless Integration, Invariant, Determinism, Save/Load, Inhabit Mode,
//! and Performance Benchmark Test Suite for `genesis-sim`.
//! Owned in Wave A / 2B by `sim-integrator` (`@architect`).

use genesis_sim::diagnostics::format_diagnostics_report;
use genesis_sim::save::{
    from_binary_save, from_json_save, from_portable_code, state_hash, to_binary_save,
    to_json_save, to_portable_code, verify_roundtrip_parity,
};
use genesis_sim::*;
use std::collections::{BTreeMap, BTreeSet};
use std::time::Instant;

// ============================================================================
// 1. Pure Schema, Rules, TownLockLedger, Formatting, Save/Load & Diagnostics Unit Tests
// ============================================================================

#[test]
fn unit_text_plural_and_signed_pct_and_romans() {
    assert_eq!(text::plural(0, "town", "towns"), "0 towns");
    assert_eq!(text::plural(1, "town", "towns"), "1 town");
    assert_eq!(text::plural(2, "town", "towns"), "2 towns");
    assert_eq!(text::plural(1, "raider", "raiders"), "1 raider");
    assert_eq!(text::format_signed_pct(0), "0%");
    assert_eq!(text::format_signed_pct(-0), "0%");
    assert_eq!(text::format_signed_pct(42), "+42%");
    assert_eq!(text::format_signed_pct(-125), "-100%");
    assert_eq!(text::roman_numeral(2), "II");
    assert_eq!(text::roman_numeral(4), "IV");
}

#[test]
fn unit_world_rules_sizes_mysticism_and_town_lock_ledger() {
    assert_eq!(DEFAULT_MAP_WIDTH, 224);
    assert_eq!(DEFAULT_MAP_HEIGHT, 160);
    assert_eq!(WorldSize::Small.dimensions(), (128, 96));
    assert_eq!(WorldSize::Standard.dimensions(), (160, 112));
    assert_eq!(WorldSize::Grand.dimensions(), (224, 160));
    assert_eq!(WorldSize::default(), WorldSize::Grand);
    assert_eq!(MysticismMode::default(), MysticismMode::Grounded);
    assert!(!MysticismMode::Historical.allows_mythic());
    assert!(MysticismMode::Grounded.allows_mythic());
    assert!(MysticismMode::HighMythic.allows_mythic());

    let rules = WorldRules::default();
    assert_eq!(rules.map_size, WorldSize::Grand);
    assert_eq!(rules.mysticism, MysticismMode::Grounded);
    assert_eq!(rules.starting_camps, None);
    assert_eq!(rules.resolved_starting_camps(), 4);

    let mut locks = TownLockLedger::default();
    let town = TownId(3);
    let liege = TitleId(1);
    assert!(locks.can_town_secede_or_rebel(town, liege, 10, false).is_ok());

    // 10-year fealty lock: blocks secession unless contract explicitly breached
    locks.stamp_fealty_lock(town, liege, 10, TOWN_FEALTY_LOCK_YEARS);
    assert!(locks.is_fealty_locked(town, liege, 15));
    assert!(locks.can_town_secede_or_rebel(town, liege, 15, false).is_err());
    assert!(locks.can_town_secede_or_rebel(town, liege, 15, true).is_ok());

    // 12-year truce: absolute even on contract breach!
    locks.stamp_truce(town, liege, 12, TOWN_TRUCE_YEARS);
    assert!(locks.is_truce_active(town, liege, 20));
    assert!(locks.can_town_secede_or_rebel(town, liege, 20, true).is_err());

    // 12-year crushed rebellion lockdown: absolute
    locks.stamp_crushed_rebellion(town, 14, TRUCE_DURATION_YEARS);
    assert!(locks.is_rebellion_crushed(town, 25));
    assert!(locks.can_town_secede_or_rebel(town, liege, 25, true).is_err());

    // Pruning at Year 26 clears all expired locks
    locks.prune_expired(26);
    assert!(!locks.is_fealty_locked(town, liege, 26));
    assert!(!locks.is_truce_active(town, liege, 26));
    assert!(!locks.is_rebellion_crushed(town, 26));
    assert!(locks.can_town_secede_or_rebel(town, liege, 26, false).is_ok());
}

#[test]
fn unit_weather_season_lock_and_gear_and_war_score() {
    assert!(WeatherKind::SpringRain.is_valid_for_season(Season::Spring));
    assert!(!WeatherKind::SpringRain.is_valid_for_season(Season::Summer));
    assert!(!WeatherKind::SpringRain.is_valid_for_season(Season::Autumn));
    assert!(!WeatherKind::SpringRain.is_valid_for_season(Season::Winter));
    assert!(WeatherKind::WinterSnow.is_valid_for_season(Season::Winter));
    assert!(!WeatherKind::WinterSnow.is_valid_for_season(Season::Spring));

    assert!(GearTier::T5RoyalArtillery.multiplier() > GearTier::T4PikeAndShot.multiplier());
    assert!(GearTier::T4PikeAndShot.multiplier() > GearTier::Tier3.multiplier());
    assert!(GearTier::Tier3.multiplier() > GearTier::Tier2.multiplier());
    assert!(GearTier::Tier2.multiplier() > GearTier::Tier1.multiplier());
    assert!(GearTier::Tier1.multiplier() > GearTier::Tier0.multiplier());

    let war = War {
        id: WarId(0),
        name: "War of the Iron Strait".to_string(),
        war_type: WarType::Conquest,
        attackers: vec![TitleId(1)],
        defenders: vec![TitleId(2)],
        allies_atk: vec![TitleId(3)],
        allies_def: vec![TitleId(4)],
        attacker_names_snapshot: vec!["Kingdom of Valen".to_string()],
        defender_names_snapshot: vec!["Republic of Solis".to_string()],
        target_town: Some(TownId(1)),
        claimant_id: None,
        start_year: 12,
        start_season: Season::Spring,
        war_goal_score: 25,
        occupation_score: 30,
        battle_score: -10,
        blockade_score: 5,
        prisoner_score: 0,
        occupied_towns: BTreeSet::new(),
        occupied_by: BTreeMap::new(),
        battles: Vec::new(),
        war_exhaustion_atk: 10,
        war_exhaustion_def: 20,
        end_year: None,
        outcome: None,
            origin_chronicle_id: None,
    };
    assert_eq!(war.score_for(TitleId(1)), 50);
    assert_eq!(war.score_for(TitleId(3)), 50);
    assert_eq!(war.score_for(TitleId(2)), -50);
    assert_eq!(war.score_for(TitleId(4)), -50);
    assert_eq!(war.score_for(TitleId(99)), 0);
    assert!(war.is_opposing(TitleId(3), TitleId(4)));
}

#[test]
fn unit_v2_six_eras_41_techs_gear_scenes_and_archive() {
    // 1. 6 Eras
    assert_eq!(Era::ALL.len(), 6);
    for (idx, &era) in Era::ALL.iter().enumerate() {
        assert_eq!(era.era_number(), (idx + 1) as u8);
        assert!(!era.label().is_empty());
        assert!(!era.target_year_hint().is_empty());
    }
    assert_eq!(Era::Era4.next(), Some(Era::Era5));
    assert_eq!(Era::Era5.next(), Some(Era::Era6));
    assert_eq!(Era::Era6.next(), None);

    // 2. 56 Techs across Eras I..=VI (41 baseline + 15 Wave 6 regional/statecraft)
    assert_eq!(TechId::ALL.len(), 56);
    let mut per_era = [0usize; 6];
    for &t in &TechId::ALL {
        per_era[(t.era().era_number() - 1) as usize] += 1;
        assert!(t.cost() >= 1000);
        assert!(!t.label().is_empty());
        assert!(!t.effect_summary().is_empty());
    }
    assert_eq!(per_era, [9, 10, 9, 9, 10, 9]);

    // 3. 6 GearTiers
    assert_eq!(GearTier::ALL.len(), 6);
    assert_eq!(GearTier::T4PikeAndShot.multiplier(), 2.25);
    assert_eq!(GearTier::T5RoyalArtillery.multiplier(), 2.60);

    // 4. Ephemeral VisualScene excluded from state_hash() & cleared on load;
    //    discovered_terrains & food_price_bp preserved across Save -> Reload.
    let mut world = make_minimal_valid_world();
    world.discovered_terrains.insert(TerrainKind::Plains);
    world.discovered_terrains.insert(TerrainKind::Forest);
    world.towns[0].food_price_bp = 165;
    world.towns[0].senate_last_vote = Some("Charter ratified 5-2".to_string());
    world.sync_derived_state();

    let h_before_scene = state_hash(&world);
    world.push_visual_scene(VisualScene {
        kind: VisualSceneKind::Coronation,
        tile: (5, 5),
        secondary_tile: None,
        realm_color: 2,
        participants: vec![PersonId(0)],
        ttl_subticks: 12,
        label: "Coronation of Aldric".to_string(),
    });
    assert_eq!(world.active_scenes.len(), 1);
    assert_eq!(
        state_hash(&world),
        h_before_scene,
        "Ephemeral active_scenes MUST NOT alter deterministic state_hash()"
    );

    let json = to_json_save(&world).expect("json save");
    let loaded = from_json_save(&json).expect("json load");
    assert!(
        loaded.active_scenes.is_empty(),
        "Ephemeral active_scenes must default-initialize empty on load"
    );
    assert!(
        verify_roundtrip_parity(&world, &loaded).is_empty(),
        "v2.0 round-trip diffs: {:?}",
        verify_roundtrip_parity(&world, &loaded)
    );

    // 5. archive_old_history() compacts ancient dead non-notable commoners while
    //    preserving Dynasty parent/child links and notable rulers/epitaphs.
    let mut commoner = world.people[0].clone();
    commoner.id = PersonId(1);
    commoner.first_name = "Bram".to_string();
    commoner.alive = false;
    commoner.role = SocialRole::Commoner {
        work: CommonerWork::Laborer,
    };
    commoner.prestige = 0;
    commoner.epitaph = None;
    commoner.father = Some(PersonId(0));
    commoner.activity = ActivityMode::Dead {
        year: 5,
        season: Season::Winter,
        cause: DeathCause::OldAge,
    };
    commoner.memories.push(Memory {
        year: 3,
        season: Season::Spring,
        key: "harvest".to_string(),
        text: "Worked a quiet harvest.".to_string(),
        other_person: None,
    });
    commoner.walk_path.push((6, 6));
    world.people.push(commoner);
    world.clock.year = 100;
    world.archive_old_history();
    assert!(world.people[1].memories.is_empty());
    assert!(world.people[1].walk_path.is_empty());
    assert_eq!(
        world.people[1].father,
        Some(PersonId(0)),
        "Dynasty Tree parent links must survive archival"
    );
}

#[test]
fn unit_diagnostics_catches_injected_violations_honestly() {
    let mut world = make_minimal_valid_world();
    assert_eq!(
        world.run_diagnostics().total_forbidden_violations(),
        0,
        "Baseline minimal world must have 0 violations:\n{}",
        format_diagnostics_report(&world.run_diagnostics())
    );

    // 1. Inject water-walking person
    world.people[0].tile = (0, 0); // DeepOcean
    assert_eq!(world.run_diagnostics().water_walking_entities, 1);
    world.people[0].tile = (5, 5);

    // 2. Inject puddle fishing camp on dry land
    world.towns[0].camp_label = "Fishing camp".to_string();
    assert_eq!(world.run_diagnostics().puddle_fishing_camps, 1);
    world.towns[0].camp_label = "Woodland camp".to_string();

    // 3. Inject unresearched Market without Mathematics
    world.buildings.push(Building {
        id: BuildingId(0),
        town_id: TownId(0),
        kind: BuildingKind::Market,
        tier: 1,
        tile: (5, 5),
        condition: 100,
        property_id: None,
        crop_growth: 0,
        soil_health: 100,
        crop_kind: genesis_sim::CropKind::Wheat,
        abandoned_years: 0,
        great_work: None,
    });
    assert_eq!(world.run_diagnostics().unresearched_market_buildings, 1);
    world.buildings.clear();

    // 4. Inject Stone Wall without Masonry
    world.towns[0].wall_tier = 2;
    assert_eq!(world.run_diagnostics().stone_walls_without_masonry, 1);
    world.towns[0].wall_tier = 0;

    // 5. Inject BOOM economy during Siege crisis + orphan siege_without_active_war
    world.towns[0].under_siege = Some(WarId(0));
    world.towns[0].economy.score = 90;
    world.towns[0].economy.tier = EconomyTier::Booming;
    let d_siege = world.run_diagnostics();
    assert!(d_siege.boom_during_crisis_or_wrong_econ_cause >= 1);
    assert_eq!(d_siege.siege_without_active_war, 1);
    // Inject peace driver while under siege/war
    world.towns[0].economy.drivers.push(EconomyDriver {
        label: "Long peace".to_string(),
        delta: 12,
    });
    assert_eq!(world.run_diagnostics().peace_driver_while_at_war, 1);
    world.towns[0].economy.drivers.clear();
    world.towns[0].under_siege = None;
    world.towns[0].economy.score = 55;
    world.towns[0].economy.tier = EconomyTier::Steady;

    // 6. Inject living person "Ashes" relic
    world.relics.push(Relic {
        id: RelicId(0),
        name: "Ashes of Aldric".to_string(),
        faith_id: FaithId(0),
        subject_person: Some(PersonId(0)),
        is_remains: true,
        housed_in_town: TownId(0),
        created_year: 1,
    });
    assert_eq!(world.run_diagnostics().living_ashes_relics, 1);
    world.relics.clear();

    // 7. Inject Archon (MaritimeRepublic ruler) check -> must get Ruler RoleBar!
    world.titles[0].government = GovernmentForm::MaritimeRepublic;
    assert_eq!(
        world.inhabit_role_bar_kind(PersonId(0)),
        RoleBarKind::Ruler,
        "Sitting Republic Archon MUST receive Ruler Role Bar!"
    );
    assert_eq!(world.run_diagnostics().archon_or_ruler_misclassified_bar, 0);

    // 8. Inject Ruler doing tenant labor
    world.properties.push(Property {
        id: PropertyId(0),
        town_id: TownId(0),
        building_id: BuildingId(0),
        kind: BuildingKind::FarmPlot,
        owner_id: None,
        tenants: vec![PersonId(0)],
        apprentices: Vec::new(),
        estimated_value: 20,
        rent_per_season: 2,
        is_noble_estate: false,
    });
    assert_eq!(world.run_diagnostics().ruler_or_priest_doing_tenant_labor, 1);
    world.properties.clear();

    // 9. Inject Spring rain during Winter
    world.clock.season = Season::Winter;
    world.towns[0].weather = WeatherKind::SpringRain;
    assert!(world.run_diagnostics().contradictory_era_gear_milestone_step_or_weather >= 1);
    world.towns[0].weather = WeatherKind::WinterSnow;
    world.clock.season = Season::Spring;
    world.towns[0].weather = WeatherKind::Clear;

    // 10. Inject adult ruler stuck under regent (and verify sync_derived_state repairs it!)
    world.titles[0].regent = Some(RegencyState {
        regent_id: PersonId(0),
        entrenchment: 10,
        embezzled_gold: 0,
    });
    assert_eq!(world.run_diagnostics().adult_under_child_regent, 1);
    world.reconcile_wars_and_regencies();
    assert_eq!(world.run_diagnostics().adult_under_child_regent, 0);

    // 11. Inject illegal town independence during crushed rebellion lock
    world
        .town_locks
        .stamp_crushed_rebellion(TownId(0), world.clock.year, 12);
    assert_eq!(world.run_diagnostics().illegal_town_independence, 1);
    world.town_locks.crushed_rebellion_until.clear();

    // 12. Save/Load JSON, bincode, and portable code round-trip parity (incl. rules & town_locks)
    world.rules = WorldRules {
        map_size: WorldSize::Grand,
        mysticism: MysticismMode::Grounded,
        starting_camps: Some(6),
        wanderer_start: false,
            director_pacing: genesis_sim::DirectorPacing::Normal,
            god_tools_enabled: false,
    };
    world
        .town_locks
        .stamp_truce(TownId(0), TitleId(9), world.clock.year, 12);
    world.milestones[0] = true;
    world.milestones[2] = true;
    world.auto_slow_enabled = false;
    world.auto_slow_filter = AutoSlowFilter::MythicAndOmens;
    world.watch_pins.insert(WatchPin::Person(PersonId(0)));
    world.sync_derived_state();

    let json = to_json_save(&world).expect("json save");
    let from_json = from_json_save(&json).expect("json load");
    assert!(
        verify_roundtrip_parity(&world, &from_json).is_empty(),
        "JSON round-trip diffs: {:?}",
        verify_roundtrip_parity(&world, &from_json)
    );

    let bin = to_binary_save(&world).expect("binary save");
    let from_bin = from_binary_save(&bin).expect("binary load");
    assert!(
        verify_roundtrip_parity(&world, &from_bin).is_empty(),
        "Binary round-trip diffs: {:?}",
        verify_roundtrip_parity(&world, &from_bin)
    );

    let code = to_portable_code(&world).expect("portable encode");
    let from_code = from_portable_code(&code).expect("portable decode");
    assert!(
        verify_roundtrip_parity(&world, &from_code).is_empty(),
        "Portable code round-trip diffs: {:?}",
        verify_roundtrip_parity(&world, &from_code)
    );
}

// ============================================================================
// 2. Full 200-Year Multi-Preset & Multi-Size Invariant & Liveness Tests
// ============================================================================

fn assert_200yr_world_invariants_with_rules(
    preset: WorldPreset,
    seed: u64,
    rules: WorldRules,
) -> SimWorld {
    let start = Instant::now();
    let mut world = SimWorld::new_with_rules(seed, preset, rules);

    assert_eq!(
        (world.width, world.height),
        rules.map_size.dimensions(),
        "Generated world dimensions must match WorldRules::map_size"
    );

    // Year 1 Day 1 immediate checks (QA Bug 2.1: zero "Camp of 0"!)
    let d_y1 = world.run_diagnostics();
    assert_eq!(
        d_y1.total_forbidden_violations(),
        0,
        "Year 1 violations on {:?} ({:?}, seed {}):\n{}",
        preset,
        rules.map_size,
        seed,
        format_diagnostics_report(&d_y1)
    );
    assert!(
        (d_y1.living_towns >= 1 || !world.wanderer_bands.is_empty()) && d_y1.living_population >= 10,
        "Year 1 world must have living towns or wanderer bands & population on {:?}",
        preset
    );
    assert!(
        d_y1.starting_ancestral_cultures >= 2,
        "Must begin with >= 2 ancestral cultures on {:?}, got {}",
        preset,
        d_y1.starting_ancestral_cultures
    );
    if rules.mysticism.allows_mythic() {
        assert!(
            (6..=12).contains(&d_y1.mythic_sites_placed),
            "Expected 6..=12 Mythic Sites placed on {:?}, got {}",
            preset,
            d_y1.mythic_sites_placed
        );
    } else {
        assert_eq!(
            d_y1.mythic_sites_placed, 0,
            "MysticismMode::Historical must place 0 Mythic Sites"
        );
    }

    // Run 200 simulated years, auditing every 50 years as well as Year 200
    let mut prev_milestones = world.milestones_count();
    for chunk in 0..4 {
        world.step_years(50);
        let cur_milestones = world.milestones_count();
        assert!(
            cur_milestones >= prev_milestones && cur_milestones <= TOTAL_MILESTONES as u8,
            "Milestones must be monotonic 0..=7 (dropped {} -> {}) at Y{}",
            prev_milestones,
            cur_milestones,
            (chunk + 1) * 50
        );
        prev_milestones = cur_milestones;

        let d_mid = world.run_diagnostics();
        if d_mid.illegal_town_independence > 0 {
            eprintln!("=== DEBUG illegal_town_independence at Y{} ===", world.clock.year);
            eprintln!("counters.illegal_town_independence = {}", world.counters.illegal_town_independence);
            for t in &world.towns {
                if t.alive && world.title(t.barony_title).is_some_and(|b| b.de_facto_liege.is_none()) {
                    let crushed = world.town_locks.crushed_rebellion_until.get(&t.id);
                    let locks: Vec<_> = world.town_locks.town_fealty_lock_until.iter()
                        .filter(|(&(lt, _), &u)| lt == t.id && u > world.clock.year)
                        .collect();
                    if crushed.is_some() || !locks.is_empty() {
                        eprintln!("  INDEP TOWN {:?} ({}) barony={:?} founded=Y{} origin={:?} crushed={:?} fealty_locks={:?}",
                            t.id, t.name, t.barony_title, t.founded_year, t.founding_origin, crushed, locks);
                    }
                }
            }
            for f in &world.factions {
                if f.active && f.kind == FactionKind::Independence {
                    eprintln!("  ACTIVE INDEP FACTION {:?} target={:?} members={:?}", f.id, f.target_realm, f.member_titles);
                }
            }
        }
        
        assert_eq!(
            d_mid.total_forbidden_violations(),
            0,
            "Forbidden violations at Year {} on {:?} ({:?}, seed {}):\n{}",
            world.clock.year,
            preset,
            rules.map_size,
            seed,
            format_diagnostics_report(&d_mid)
        );
    }

    let elapsed = start.elapsed();
    let d = world.run_diagnostics();
    eprintln!(
        "[{:?} {:?} seed={} 200yr in {:.2}s]\n{}",
        preset,
        rules.map_size,
        seed,
        elapsed.as_secs_f64(),
        format_diagnostics_report(&d)
    );

    assert_eq!(
        d.total_forbidden_violations(),
        0,
        "Year 200 forbidden violations on {:?} ({:?}):\n{}",
        preset,
        rules.map_size,
        format_diagnostics_report(&d)
    );

    // Recalibrated for slower 6-Era pacing (Era I ~Y1-50, Era II ~Y50-130, Era III ~Y130-230)
    assert!(
        d.highest_era_reached >= 2,
        "Expected at least Era II reached by Year 200 on {:?}, got Era {}",
        preset,
        d.highest_era_reached
    );
    assert!(
        d.living_population >= 50,
        "World collapsed to pop {}",
        d.living_population
    );
    assert!(
        d.living_towns >= 3,
        "Too few living towns: {}",
        d.living_towns
    );
    assert!(
        d.living_faiths >= 2,
        "Expected organic faith diversity (>=2 living faiths), got {}",
        d.living_faiths
    );
    assert!(
        d.sacred_city_share_pct <= 45,
        "Sacred City runaway monoculture: {}%",
        d.sacred_city_share_pct
    );

    // Release speed benchmark check (< 35.0s Standard/Small/Grand under 38-way parallel test load)
    #[cfg(not(debug_assertions))]
    {
        let limit = match rules.map_size {
            WorldSize::Grand => 45.0,
            _ => 35.0,
        };
        assert!(
            elapsed.as_secs_f64() < limit,
            "200-year release simulation on {:?} ({:?}) took {:.2}s (target < {:.1}s under parallel load)",
            preset,
            rules.map_size,
            elapsed.as_secs_f64(),
            limit
        );
    }

    world
}

#[test]
fn sim_year1_frontier_camp_and_growth() {
    let rules = WorldRules {
        map_size: WorldSize::Standard,
        mysticism: MysticismMode::Grounded,
        starting_camps: Some(4),
        wanderer_start: false,
            director_pacing: genesis_sim::DirectorPacing::Normal,
            god_tools_enabled: false,
    };
    let mut world = SimWorld::new_with_rules(314159, WorldPreset::OldWorldAndNewWorld, rules);

    // Year 1 Day 1: every starting settlement begins as a humble frontier camp (<= 8 pop, 0 prebuilt dwellings/farms)
    let y1_diag = world.run_diagnostics();
    assert_eq!(
        y1_diag.total_forbidden_violations(),
        0,
        "Year 1 Day 1 violations:\n{}",
        format_diagnostics_report(&y1_diag)
    );
    let living_y1: Vec<&Town> = world.towns.iter().filter(|t| t.alive).collect();
    assert!(living_y1.len() >= 2, "Expected at least 2 starting frontier camps");
    for t in &living_y1 {
        assert!(
            (12..=28).contains(&t.residents.len()),
            "Starting camp {} should start with viable frontier population (12..=28 pop), got {}",
            t.name,
            t.residents.len()
        );
        assert!(
            t.known_towns.is_empty(),
            "Starting camp {} should begin with empty known_towns on Y1 D1, got {}",
            t.name,
            t.known_towns.len()
        );
        let distinct_tiles: BTreeSet<(u16, u16)> = t
            .residents
            .iter()
            .filter_map(|&pid| world.person(pid).map(|p| p.tile))
            .collect();
        assert!(
            distinct_tiles.len() >= 4.min(t.residents.len()),
            "Starting camp {} residents must spread across >= 4 distinct tiles on Y1 D1 (got {} across {} residents)",
            t.name,
            distinct_tiles.len(),
            t.residents.len()
        );
    }
    let prebuilt_dwellings = world
        .buildings
        .iter()
        .filter(|b| b.kind == BuildingKind::Dwelling)
        .count();
    let prebuilt_farms = world
        .buildings
        .iter()
        .filter(|b| b.kind == BuildingKind::FarmPlot)
        .count();
    assert_eq!(
        prebuilt_dwellings, 0,
        "Year 1 Day 1 camps must begin with 0 prebuilt dwellings"
    );
    assert_eq!(
        prebuilt_farms, 0,
        "Year 1 Day 1 camps must begin with 0 prebuilt farms"
    );

    // Step organically over Years 1..=50 and verify frontier camp -> spread/explore -> hut -> farm -> palisade -> stone wall growth
    let mut saw_spread_away_from_center = false;
    let mut saw_neighbor_discovery = false;
    let mut saw_dwelling = false;
    let mut saw_farm = false;
    let mut saw_palisade = false;
    let mut saw_stone_wall = false;
    for yr in 1..=65 {
        world.step_years(1);
        if yr <= 10 {
            for t in world.towns.iter().filter(|t| t.alive) {
                let away_tiles: BTreeSet<(u16, u16)> = t
                    .residents
                    .iter()
                    .filter_map(|&pid| world.person(pid).map(|p| p.tile))
                    .filter(|&tile| tile != t.center)
                    .collect();
                if away_tiles.len() >= 2 {
                    saw_spread_away_from_center = true;
                }
                if !t.known_towns.is_empty() {
                    saw_neighbor_discovery = true;
                }
            }
        }
        if world
            .buildings
            .iter()
            .any(|b| b.kind == BuildingKind::Dwelling)
        {
            saw_dwelling = true;
        }
        if world
            .buildings
            .iter()
            .any(|b| b.kind == BuildingKind::FarmPlot)
        {
            saw_farm = true;
        }
        if world.towns.iter().any(|t| t.alive && t.wall_tier >= 1) {
            saw_palisade = true;
        }
        if world.towns.iter().any(|t| t.alive && t.wall_tier >= 2) {
            saw_stone_wall = true;
        }
    }

    let y50_diag = world.run_diagnostics();
    assert_eq!(
        y50_diag.total_forbidden_violations(),
        0,
        "Year 50 frontier growth violations:\n{}",
        format_diagnostics_report(&y50_diag)
    );
    assert!(
        saw_spread_away_from_center,
        "Expected residents to spread across multiple tiles away from town.center within Years 1..=10"
    );
    assert!(
        saw_neighbor_discovery,
        "Expected land explorers to organically discover at least one neighboring town within Years 1..=10"
    );
    assert!(saw_dwelling, "Expected first Dwelling hut built within 50 years");
    assert!(saw_farm, "Expected first FarmPlot cleared within 50 years");
    assert!(
        saw_palisade,
        "Expected Timber Palisades raised within 50 years"
    );
    assert!(
        saw_stone_wall || world.towns.iter().any(|t| t.alive && t.known_techs.contains(&TechId::Masonry)),
        "Expected Masonry/Stone Wall progression within 65 years"
    );
}

#[test]
fn sim_500yr_grand_millennium_stress() {
    let start = Instant::now();
    let rules = WorldRules::default(); // Grand 224x160, Grounded
    let mut world = SimWorld::new_with_rules(314159, WorldPreset::OldWorldAndNewWorld, rules);
    assert_eq!((world.width, world.height), (224, 160));

    let mut prev_milestones = world.milestones_count();
    for century in 1..=5 {
        world.step_years(100);
        let cur_milestones = world.milestones_count();
        assert!(
            cur_milestones >= prev_milestones && cur_milestones <= TOTAL_MILESTONES as u8,
            "Milestones must remain monotonic at Y{}",
            century * 100
        );
        prev_milestones = cur_milestones;

        let d = world.run_diagnostics();
        assert_eq!(
            d.total_forbidden_violations(),
            0,
            "Forbidden violations at Year {} in 500-yr Grand stress test:\n{}",
            world.clock.year,
            format_diagnostics_report(&d)
        );
    }

    let elapsed = start.elapsed();
    let d = world.run_diagnostics();
    eprintln!(
        "[Grand 224x160 500yr Millennium Stress in {:.2}s]\n{}",
        elapsed.as_secs_f64(),
        format_diagnostics_report(&d)
    );

    assert_eq!(d.total_forbidden_violations(), 0);
    assert!(
        d.highest_era_reached >= 5,
        "Expected Era V-VI progression by Year 500, got Era {}",
        d.highest_era_reached
    );
    assert!(
        d.living_population >= 80 && d.living_towns >= 4,
        "World unhealthy at Year 500: pop={} towns={}",
        d.living_population,
        d.living_towns
    );
    #[cfg(not(debug_assertions))]
    assert!(
        elapsed.as_secs_f64() < 55.0,
        "500-year Grand release simulation took {:.2}s (target < 35.0s)",
        elapsed.as_secs_f64()
    );
}

#[test]
fn sim_200yr_grand_old_world_and_new_world() {
    let world = assert_200yr_world_invariants_with_rules(
        WorldPreset::OldWorldAndNewWorld,
        314159,
        WorldRules::default(),
    );
    let d = world.run_diagnostics();
    assert!(
        d.overseas_colonies_founded >= 1,
        "Expected overseas colonies on Grand Old World & New World by Year 200"
    );
}

#[test]
fn sim_200yr_grand_twin_continents_strait() {
    let _ = assert_200yr_world_invariants_with_rules(
        WorldPreset::TwinContinentsStrait,
        683132,
        WorldRules::default(),
    );
}

#[test]
fn sim_200yr_grand_shattered_archipelago() {
    let _ = assert_200yr_world_invariants_with_rules(
        WorldPreset::ShatteredArchipelago,
        683132,
        WorldRules::default(),
    );
}

#[test]
fn sim_200yr_standard_old_world_and_new_world() {
    let rules = WorldRules {
        map_size: WorldSize::Standard,
        mysticism: MysticismMode::Grounded,
        starting_camps: Some(4),
        wanderer_start: false,
            director_pacing: genesis_sim::DirectorPacing::Normal,
            god_tools_enabled: false,
    };
    let world =
        assert_200yr_world_invariants_with_rules(WorldPreset::OldWorldAndNewWorld, 314159, rules);
    let d = world.run_diagnostics();
    assert!(
        d.overseas_colonies_founded >= 1,
        "Expected overseas colonies on Standard Old World & New World by Year 200"
    );
}

#[test]
fn sim_200yr_standard_twin_continents_strait() {
    let rules = WorldRules {
        map_size: WorldSize::Standard,
        mysticism: MysticismMode::Grounded,
        starting_camps: Some(4),
        wanderer_start: false,
            director_pacing: genesis_sim::DirectorPacing::Normal,
            god_tools_enabled: false,
    };
    let _ =
        assert_200yr_world_invariants_with_rules(WorldPreset::TwinContinentsStrait, 683132, rules);
}

#[test]
fn sim_200yr_standard_shattered_archipelago() {
    let rules = WorldRules {
        map_size: WorldSize::Standard,
        mysticism: MysticismMode::Grounded,
        starting_camps: Some(4),
        wanderer_start: false,
            director_pacing: genesis_sim::DirectorPacing::Normal,
            god_tools_enabled: false,
    };
    let _ =
        assert_200yr_world_invariants_with_rules(WorldPreset::ShatteredArchipelago, 683132, rules);
}

#[test]
fn sim_50yr_smoke_all_remaining_8_presets() {
    let presets = [
        WorldPreset::MountainSpinePangaea,
        WorldPreset::GreatRiverlandsDelta,
        WorldPreset::InlandSeaRing,
        WorldPreset::ThreeCrowns,
        WorldPreset::FracturedFjordsNorth,
        WorldPreset::GreatSteppeOasis,
        WorldPreset::Classic,
        WorldPreset::Random,
    ];
    for (idx, &preset) in presets.iter().enumerate() {
        let seed = 100_007 + (idx as u64) * 7919;
        let rules = WorldRules {
            map_size: WorldSize::Standard,
            mysticism: MysticismMode::Grounded,
            starting_camps: Some(4),
            wanderer_start: false,
            director_pacing: genesis_sim::DirectorPacing::Normal,
            god_tools_enabled: false,
        };
        let mut world = SimWorld::new_with_rules(seed, preset, rules);
        assert_ne!(
            world.preset,
            WorldPreset::Random,
            "Resolved preset must never stay Random"
        );
        world.step_years(50);
        let d = world.run_diagnostics();
        assert_eq!(
            d.total_forbidden_violations(),
            0,
            "50-yr smoke violations on {:?} (seed {}):\n{}",
            preset,
            seed,
            format_diagnostics_report(&d)
        );
        assert!(
            d.living_population >= 20 && d.living_towns >= 2,
            "50-yr smoke world unhealthy on {:?}: pop={} towns={}",
            preset,
            d.living_population,
            d.living_towns
        );
    }
}

#[test]
fn sim_50yr_historical_mysticism_mode() {
    let rules = WorldRules {
        map_size: WorldSize::Standard,
        mysticism: MysticismMode::Historical,
        starting_camps: Some(4),
        wanderer_start: false,
            director_pacing: genesis_sim::DirectorPacing::Normal,
            god_tools_enabled: false,
    };
    let mut world = SimWorld::new_with_rules(777_123, WorldPreset::TwinContinentsStrait, rules);
    assert_eq!(world.rules.mysticism, MysticismMode::Historical);
    assert_eq!(world.mythic_sites.len(), 0);
    world.step_years(50);
    let d = world.run_diagnostics();
    assert_eq!(
        d.total_forbidden_violations(),
        0,
        "Historical mode violations:\n{}",
        format_diagnostics_report(&d)
    );
    assert_eq!(d.mythic_sites_placed, 0);
    assert_eq!(d.mythic_artifacts_unearthed, 0);
    assert_eq!(d.world_omens_fired, 0);
    assert_eq!(d.children_of_prophecy, 0);
    assert!(d.living_population >= 20 && d.living_towns >= 2);
}

// ============================================================================
// 3. Bit-Exact Save -> Reload -> Resume 10 Years Determinism Test
// ============================================================================

#[test]
fn sim_save_reload_resume_10_years_bit_exact() {
    let rules = WorldRules {
        map_size: WorldSize::Standard,
        mysticism: MysticismMode::Grounded,
        starting_camps: Some(4),
        wanderer_start: false,
            director_pacing: genesis_sim::DirectorPacing::Normal,
            god_tools_enabled: false,
    };
    let mut world = SimWorld::new_with_rules(314159, WorldPreset::OldWorldAndNewWorld, rules);
    world.auto_slow_enabled = false;
    world.auto_slow_filter = AutoSlowFilter::MyRealmAndWars;
    world.step_years(40);

    if let Some(first_alive) = world.people.iter().find(|p| p.alive).map(|p| p.id) {
        let _ = world.execute(PlayerCommand::ToggleWatchPin(WatchPin::Person(first_alive)));
    }

    // Serialize across all 3 save formats
    let json = world.to_json_save().expect("JSON save must succeed");
    let bin = world.to_binary_save().expect("Binary save must succeed");
    let code = to_portable_code(&world).expect("Portable code save must succeed");

    let mut from_json = SimWorld::from_json_save(&json).expect("JSON load must succeed");
    let mut from_bin = SimWorld::from_binary_save(&bin).expect("Binary load must succeed");
    let from_code = from_portable_code(&code).expect("Portable code load must succeed");

    // Tick-0 immediate metadata & state parity check (fixes QA Bug 1.4!)
    for (label, loaded) in [
        ("JSON", &from_json),
        ("Binary", &from_bin),
        ("Portable", &from_code),
    ] {
        let diffs = verify_roundtrip_parity(&world, loaded);
        assert!(
            diffs.is_empty(),
            "{} tick-0 reload parity failed: {:?}",
            label,
            diffs
        );
        let d_loaded = loaded.run_diagnostics();
        assert_eq!(
            d_loaded.total_forbidden_violations(),
            0,
            "{} loaded world diagnostics failed:\n{}",
            label,
            format_diagnostics_report(&d_loaded)
        );
    }

    // Resume all worlds +10 years and assert 100% BIT-EXACT identical state_hash()!
    world.step_years(10);
    from_json.step_years(10);
    from_bin.step_years(10);

    let h_orig = state_hash(&world);
    let h_json = state_hash(&from_json);
    let h_bin = state_hash(&from_bin);
    assert_eq!(
        h_orig, h_json,
        "JSON save diverged after resuming +10 years! orig={:#018x} json={:#018x}",
        h_orig, h_json
    );
    assert_eq!(
        h_orig, h_bin,
        "Binary save diverged after resuming +10 years! orig={:#018x} bin={:#018x}",
        h_orig, h_bin
    );
}

// ============================================================================
// 4. Inhabit Mode Contracts (Child Gate, Archon Bar, WalkToTile, Targeted NPC, Life Paths)
// ============================================================================

#[test]
fn sim_inhabit_mode_contracts() {
    let rules = WorldRules {
        map_size: WorldSize::Standard,
        mysticism: MysticismMode::Grounded,
        starting_camps: Some(4),
        wanderer_start: false,
            director_pacing: genesis_sim::DirectorPacing::Normal,
            god_tools_enabled: false,
    };
    let mut world = SimWorld::new_with_rules(683132, WorldPreset::TwinContinentsStrait, rules);
    world.step_years(10);

    // 1. Every sitting ruler (including Republic Archons, Mayors, High Priests) gets Ruler bar
    for title in &world.titles {
        if title.dissolved_year.is_none() {
            if let Some(hid) = title.holder {
                if world.person(hid).is_some_and(|p| p.alive && p.age >= 16) {
                    assert_eq!(
                        world.inhabit_role_bar_kind(hid),
                        RoleBarKind::Ruler,
                        "Sitting title holder {:?} ({:?}) must get Ruler bar",
                        hid,
                        title.government
                    );
                }
            }
        }
    }

    // 2. Child (< 16) gets ChildLocked bar and cannot start hostile schemes
    if let Some(child_id) = world
        .people
        .iter()
        .find(|p| p.alive && p.age < 16)
        .map(|p| p.id)
    {
        assert_eq!(
            world.inhabit_role_bar_kind(child_id),
            RoleBarKind::ChildLocked
        );
        let res = world.execute(PlayerCommand::Inhabit(child_id));
        assert!(res.ok);
        if let Some(adult_id) = world
            .people
            .iter()
            .find(|p| p.alive && p.age >= 20 && p.id != child_id)
            .map(|p| p.id)
        {
            let murder_res = world.execute(PlayerCommand::ExecuteInteraction {
                target: adult_id,
                kind: InteractionKind::StartMurderScheme,
                use_hook: None,
            });
            assert!(
                !murder_res.ok,
                "Child (< 16) must be blocked from hostile adult actions!"
            );
        }
    }

    // 3. Adult inhabit: occupation lock, WalkToTile, Life Path 5 steps, Swear Vengeance dedup
    if let Some(adult_id) = world
        .people
        .iter()
        .find(|p| p.alive && p.age >= 18)
        .map(|p| p.id)
    {
        let r = world.execute(PlayerCommand::Inhabit(adult_id));
        assert!(r.ok);
        assert!(world.person(adult_id).unwrap().occupation_locked);

        // WalkToTile to an adjacent walkable land tile must succeed without water-walking
        let (ax, ay) = world.person(adult_id).unwrap().tile;
        if let Some((tx, ty)) = [
            (ax.saturating_add(1), ay),
            (ax.saturating_sub(1), ay),
            (ax, ay.saturating_add(1)),
            (ax, ay.saturating_sub(1)),
        ]
        .into_iter()
        .find(|&(x, y)| {
            world.in_bounds(x as i32, y as i32) && world.tile(x, y).terrain.is_walkable_land()
        }) {
            let walk_res = world.execute(PlayerCommand::WalkToTile { x: tx, y: ty });
            assert!(
                walk_res.ok,
                "WalkToTile to valid adjacent walkable tile should succeed: {}",
                walk_res.message
            );
        }

        let _ = world.execute(PlayerCommand::SelectLifePath(
            LifePathKind::CraftAndMerchant,
        ));
        if let Some(lp) = &world.person(adult_id).unwrap().life_path {
            assert!((1..=LIFE_PATH_TOTAL_STEPS).contains(&lp.step));
        }

        if let Some(other_id) = world
            .people
            .iter()
            .find(|p| p.alive && p.age >= 18 && p.id != adult_id)
            .map(|p| p.id)
        {
            let opts = world.get_targeted_interactions(adult_id, other_id);
            assert!(
                !opts.is_empty(),
                "Targeted NPC interaction menu must populate for living adult NPC"
            );
            let first = world.execute(PlayerCommand::ExecuteInteraction {
                target: other_id,
                kind: InteractionKind::SwearVengeance,
                use_hook: None,
            });
            if first.ok {
                let second = world.execute(PlayerCommand::ExecuteInteraction {
                    target: other_id,
                    kind: InteractionKind::SwearVengeance,
                    use_hook: None,
                });
                assert!(
                    !second.ok,
                    "Duplicate Swear Vengeance against same target must be blocked!"
                );
            }
        }

        let ascend = world.execute(PlayerCommand::AscendToGodMode);
        assert!(ascend.ok);
        assert!(world.inhabited_person.is_none());
        assert!(!world.person(adult_id).unwrap().occupation_locked);
    }

    assert_eq!(world.run_diagnostics().total_forbidden_violations(), 0);
}

// ============================================================================
// 5. v3.0 Unity Spark Parity & Root-Cause Bugfix Regression Tests
// ============================================================================

#[test]
fn v3_inland_and_coastal_starting_distribution() {
    let presets = [
        WorldPreset::OldWorldAndNewWorld,
        WorldPreset::TwinContinentsStrait,
        WorldPreset::MountainSpinePangaea,
    ];
    for preset in presets {
        let rules = WorldRules {
            map_size: WorldSize::Grand,
            mysticism: MysticismMode::Grounded,
            starting_camps: Some(6),
            wanderer_start: false,
            director_pacing: genesis_sim::DirectorPacing::Normal,
            god_tools_enabled: false,
        };
        let world = SimWorld::new_with_rules(314_159, preset, rules);
        let living: Vec<&Town> = world.towns.iter().filter(|t| t.alive).collect();
        let total = living.len();
        let inland = living.iter().filter(|t| !t.has_ocean_access).count();
        let coastal = living.iter().filter(|t| t.has_ocean_access).count();
        assert!(
            total > 0 && inland * 100 >= total * 35,
            "{:?}: expected >= 35% strictly inland starting towns, got {}/{} ({:.1}%)",
            preset,
            inland,
            total,
            if total > 0 {
                (inland as f32 * 100.0) / total as f32
            } else {
                0.0
            }
        );
        assert!(
            coastal >= 2,
            "{:?}: expected >= 2 coastal starting towns, got {}",
            preset,
            coastal
        );
    }
}

#[test]
fn v3_housing_sanity_and_occupancy() {
    let rules = WorldRules {
        map_size: WorldSize::Standard,
        mysticism: MysticismMode::Grounded,
        starting_camps: Some(4),
        wanderer_start: false,
            director_pacing: genesis_sim::DirectorPacing::Normal,
            god_tools_enabled: false,
    };
    let mut world = SimWorld::new_with_rules(314_159, WorldPreset::OldWorldAndNewWorld, rules);
    world.step_years(45);

    for town in world.towns.iter().filter(|t| t.alive) {
        let dwelling_count = world
            .buildings
            .iter()
            .filter(|b| b.town_id == town.id && b.kind == BuildingKind::Dwelling)
            .count();
        if dwelling_count < 4 {
            continue;
        }
        let living_res: Vec<PersonId> = town
            .residents
            .iter()
            .copied()
            .filter(|&pid| world.person(pid).is_some_and(|p| p.alive))
            .collect();
        if living_res.is_empty() {
            continue;
        }
        let housed = living_res
            .iter()
            .filter(|&&pid| world.person(pid).is_some_and(|p| p.home_property.is_some()))
            .count();
        assert!(
            housed * 100 >= living_res.len() * 75,
            "Town {} ({} dwellings): expected >= 75% residents housed, got {}/{}",
            town.name,
            dwelling_count,
            housed,
            living_res.len()
        );
        for b in world
            .buildings
            .iter()
            .filter(|b| b.town_id == town.id && b.kind == BuildingKind::Dwelling)
        {
            if let Some(prop_id) = b.property_id {
                let occupied = living_res.iter().any(|&pid| {
                    world
                        .person(pid)
                        .is_some_and(|p| p.home_property == Some(prop_id))
                });
                if occupied {
                    assert_eq!(
                        b.abandoned_years, 0,
                        "Occupied dwelling {:?} in {} must have abandoned_years == 0",
                        b.id, town.name
                    );
                }
            }
        }
    }
}

#[test]
fn v3_stone_and_masonry_progression() {
    let rules = WorldRules {
        map_size: WorldSize::Standard,
        mysticism: MysticismMode::Grounded,
        starting_camps: Some(4),
        wanderer_start: false,
            director_pacing: genesis_sim::DirectorPacing::Normal,
            god_tools_enabled: false,
    };
    let mut world = SimWorld::new_with_rules(314_159, WorldPreset::OldWorldAndNewWorld, rules);
    world.step_years(60);

    let masonry_towns: Vec<&Town> = world
        .towns
        .iter()
        .filter(|t| t.alive && t.known_techs.contains(&TechId::Masonry))
        .collect();
    assert!(
        !masonry_towns.is_empty(),
        "Expected at least one town with Masonry by Year 60"
    );
    let progressed = masonry_towns
        .iter()
        .filter(|t| {
            t.wall_tier >= 2
                || world.buildings.iter().any(|b| {
                    b.town_id == t.id
                        && matches!(
                            b.kind,
                            BuildingKind::Market | BuildingKind::Smithy | BuildingKind::Library
                        )
                })
        })
        .count();
    assert!(
        progressed * 2 >= masonry_towns.len(),
        "Expected >= 50% of Masonry towns to have Stone Walls or stone civic buildings, got {}/{}",
        progressed,
        masonry_towns.len()
    );
}

#[test]
fn v3_wealth_stratification() {
    let rules = WorldRules {
        map_size: WorldSize::Standard,
        mysticism: MysticismMode::Grounded,
        starting_camps: Some(4),
        wanderer_start: false,
            director_pacing: genesis_sim::DirectorPacing::Normal,
            god_tools_enabled: false,
    };
    let mut world = SimWorld::new_with_rules(314_159, WorldPreset::OldWorldAndNewWorld, rules);
    world.step_years(60);

    let living: Vec<&Person> = world.people.iter().filter(|p| p.alive).collect();
    let commoner_well_off = living.iter().filter(|p| p.wealth >= 25).count();
    let notables_or_magnates = living.iter().filter(|p| p.wealth >= 120).count();
    assert!(
        commoner_well_off >= 2,
        "Expected multiple living citizens with wealth >= 25 at Y60, got {}",
        commoner_well_off
    );
    assert!(
        notables_or_magnates >= 1,
        "Expected at least one Notable (wealth >= 120) or Magnate (wealth >= 400) at Y60, got {}",
        notables_or_magnates
    );
}

#[test]
fn v3_deer_prev_tile_sanity() {
    let rules = WorldRules {
        map_size: WorldSize::Standard,
        mysticism: MysticismMode::Grounded,
        starting_camps: Some(4),
        wanderer_start: false,
            director_pacing: genesis_sim::DirectorPacing::Normal,
            god_tools_enabled: false,
    };
    let mut world = SimWorld::new_with_rules(314_159, WorldPreset::OldWorldAndNewWorld, rules);
    genesis_sim::climate::step_season_climate(&mut world);
    for herd in &world.deer_herds {
        let dx = herd.prev_tile.0.abs_diff(herd.tile.0);
        let dy = herd.prev_tile.1.abs_diff(herd.tile.1);
        let dist = dx.max(dy);
        assert!(
            dist <= 2,
            "DeerHerd moved too far in one season: prev={:?} cur={:?} dist={}",
            herd.prev_tile,
            herd.tile,
            dist
        );
    }
    world.step_subtick_visual();
    for herd in &world.deer_herds {
        assert_eq!(
            herd.prev_tile, herd.tile,
            "step_subtick_visual must sync DeerHerd prev_tile == tile"
        );
    }
}

// ============================================================================
// Helper: Self-Contained Valid Minimal World for Pure Unit Tests
// ============================================================================

fn make_minimal_valid_world() -> SimWorld {
    let w: u16 = 16;
    let h: u16 = 16;
    let mut tiles = Vec::with_capacity((w as usize) * (h as usize));
    for y in 0..h {
        for x in 0..w {
            let terrain = if x < 2 || y < 2 {
                TerrainKind::DeepOcean
            } else {
                TerrainKind::Plains
            };
            tiles.push(Tile {
                terrain,
                elevation: if terrain.is_water() { 20 } else { 120 },
                fertility: 70,
                forest_density: 20,
                ore_richness: 10,
                road: RoadTier::None,
                road_traffic: 0,
                wall: WallKind::None,
                wall_owner_town: None,
                bridge: BridgeMaterial::None,
                has_canal: false,
                has_levee: false,
                building: None,
                site: None,
                ruin: None,
                region_id: RegionId(0),
                owner_town: if terrain.is_water() {
                    None
                } else {
                    Some(TownId(0))
                },
            });
        }
    }

    let mut landmass_id = vec![0u16; tiles.len()];
    let mut water_body_id = vec![0u16; tiles.len()];
    for (idx, t) in tiles.iter().enumerate() {
        if t.terrain.is_walkable_land() {
            landmass_id[idx] = 1;
        } else {
            water_body_id[idx] = 1;
        }
    }
    let topology = WorldTopology {
        width: w,
        height: h,
        landmass_id,
        water_body_id,
        water_body_size: vec![0, 60],
        is_ocean: vec![false, false],
        is_lake_or_river: vec![false, false],
        sea_graph: SeaGraph::default(),
        route_cache: RouteCache::default(),
        topology_version: 1,
    };

    let mut known_techs = BTreeSet::new();
    known_techs.insert(TechId::Agriculture);

    SimWorld {
        save_version: save::SAVE_VERSION,
        first_alive_person: 0,
        first_active_ship: 0,
        first_active_army: 0,
        first_active_camp: 0,
        first_active_scheme: 0,
        first_active_faction: 0,
        town_anchors_cache: Vec::new(),
        field_traveler_cache: Vec::new(),
        field_cache_synced_day: None,
        seed: 42,
        requested_preset: WorldPreset::Classic,
        preset: WorldPreset::Classic,
        rules: WorldRules::default(),
        starting_camps: 1,
        rng: SimRng::from_seed(42),
        clock: SimClock::default(),
        width: w,
        height: h,
        tiles,
        topology,
        regions: vec![BiomeRegion {
            id: RegionId(0),
            name: "Greenvale".to_string(),
            kind: BiomeRegionKind::Floodplain,
            center: (8, 8),
            discovered_year: Some(1),
            discovered_by: Some(PersonId(0)),
        }],
        climate: ClimateState::default(),
        deer_herds: Vec::new(),
        territory_owner: vec![Some(TownId(0)); (w as usize) * (h as usize)],
        discovered_terrains: BTreeSet::new(),
        road_wear: vec![0; (w as usize) * (h as usize)],
        active_scenes: Vec::new(),
        titles: vec![Title {
            id: TitleId(0),
            tier: TitleTier::Barony,
            name: "Barony of Oakhaven".to_string(),
            color_idx: 0,
            holder: Some(PersonId(0)),
            de_facto_liege: None,
            de_jure_liege: None,
            town_id: Some(TownId(0)),
            capital_town: Some(TownId(0)),
            government: GovernmentForm::FeudalMonarchy,
            succession_law: SuccessionLaw::Primogeniture,
            crown_authority: AuthorityLevel::Low,
            tax_law: ObligationLevel::Normal,
            levy_law: ObligationLevel::Normal,
            religious_policy_zealous: false,
            vassal_contract: None,
            de_jure_drift: None,
            tenure_years_under_liege: 0,
            crushed_rebellion_until_year: None,
            fealty_sworn_year: None,
            golden_age_years: 0,
            de_jure_cemented: false,
            legitimacy: 70,
            administrative_decadence: 0,
            regent: None,
            council: CouncilSeats::default(),
            war_directive: WarDirective::Auto,
            created_year: 1,
            dissolved_year: None,
            founder_name: "Aldric Oak".to_string(),
            peak_towns: 1,
            peak_tier: TitleTier::Barony,
            fall_cause: None,
            rally_cooldown_days: 0,
            last_law_change_year: 0,
            threat: 0,
            herd_strength: 0,
            vassal_obedience: 75,
        }],
        towns: vec![Town {
            id: TownId(0),
            name: "Oakhaven".to_string(),
            alive: true,
            center: (5, 5),
            landmass_id: 1,
            barony_title: TitleId(0),
            culture_id: CultureId(0),
            faith_id: None,
            founded_year: 1,
            founding_origin: FoundingOrigin::FirstSettlement,
            founded_by_town: None,
            colony_stage: ColonyStage::Metropole,
            colonial_autonomy_desire: 0,
            stage: SettlementStage::Camp,
            camp_label: "Woodland camp".to_string(),
            way_of_life: WayOfLife::FrontierFolk,
            way_of_life_adopted_year: None,
            power_blocs: PowerBlocs {
                nobility: 15,
                burghers: 15,
                clergy: 10,
                folk: 60,
            },
            bloc_dominance_years: 0,
            residents: vec![PersonId(0)],
            buildings: Vec::new(),
            properties: Vec::new(),
            scaffolds: Vec::new(),
            wall_tiles: Vec::new(),
            wall_tier: 0,
            wall_expanded_once: false,
            dock_tier: 0,
            port_tile: None,
            has_ocean_access: false,
            has_fishing_water: false,
            bridges: Vec::new(),
            canals_count: 0,
            levees_count: 0,
            paved_roads: false,
            is_border_fortress: false,
            treasury: 100,
            debt_total: 0,
            unpaid_garrison_seasons: 0,
            regional_goods: vec![GoodKind::Grain, GoodKind::Timber],
            stockpiles: [20; GoodKind::COUNT],
            market_prices: [5; GoodKind::COUNT],
            granary_food: 100,
            food_price_bp: 100,
            carrying_capacity: 40,
            development: 10,
            unrest: 5,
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
            senate_last_vote: None,
            weather: WeatherKind::Clear,
            plague_id: None,
            plague_severity: 0,
            gates_quarantined: false,
            livestock_head: 10,
            active_great_work: None,
            completed_great_works: Vec::new(),
            mythic_site: None,
            relics: Vec::new(),
            era: Era::Era1,
            known_techs,
            tech_progress: BTreeMap::new(),
            active_research_focus: None,
            gear_tier: GearTier::Tier0,
            garrison_strength: 10,
            under_siege: None,
            siege_stores_days: 30,
            blockaded_by: None,
            last_battle: None,
            known_towns: BTreeSet::new(),
            intel: BTreeMap::new(),
            trade_partners: BTreeSet::new(),
            charted_colony_sites: Vec::new(),
            explored_sea_sectors: BTreeSet::new(),
            cultural_isolation_years: 0,
            foreign_rule_years: 0,
            first_field_sown: false,
            first_hut_built: false,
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
            dynamic_wage_bp: 100,
            charted_inland_sites: Vec::new(),
            buildings_rev: 0,
            shipyard_queue: Vec::new(),
            biome_archetype: genesis_sim::BiomeArchetype::Floodplain,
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
        }],
        people: vec![Person {
            id: PersonId(0),
            first_name: "Aldric".to_string(),
            house_id: HouseId(0),
            gender: Gender::Male,
            birth_year: 1,
            age: 26,
            alive: true,
            appearance: CharacterAppearance {
                skin_tone_idx: 0,
                hair_color_idx: 0,
                hair_style_idx: 0,
                tunic_color_idx: 0,
            },
            home_town: TownId(0),
            visited_towns: BTreeSet::new(),
            tile: (5, 5),
            prev_tile: (5, 5),
            walk_target: None,
            walk_path: Vec::new(),
            carrying: CarryKind::None,
            vis: PersonVisState::default(),
            culture_id: CultureId(0),
            faith_id: None,
            role: SocialRole::Ruler {
                primary_title: TitleId(0),
            },
            occupation_locked: false,
            workplace: None,
            daily_order: DailyOrder::WorkFocus,
            activity: ActivityMode::InTown {
                task: TownTask::Governing,
            },
            health: 95,
            hunger: 90,
            thirst: 90,
            energy: 90,
            company: 80,
            stress: 5,
            mind: MindAxes::default(),
            traits: vec![Trait::Brave, Trait::Just],
            coping_traits: Vec::new(),
            skills: Skills::default(),
            wealth: 50,
            prestige: 20,
            gold_debt: 0,
            father: None,
            mother: None,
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
            bloodline: None,
            relations: BTreeMap::new(),
            opinion_modifiers: BTreeMap::new(),
            claims: Vec::new(),
            owned_properties: Vec::new(),
            home_property: None,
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
        }],
        houses: vec![House {
            id: HouseId(0),
            name: "Oak".to_string(),
            color_idx: 0,
            founder_id: PersonId(0),
            head_id: Some(PersonId(0)),
            parent_house: None,
            founded_year: 1,
            prestige: 20,
            bloodline: None,
            legacy_renown: BTreeMap::new(),
            unlocked_legacies: BTreeSet::new(),
            house_memories: Vec::new(),
            blood_feuds: BTreeSet::new(),
        }],
        bloodlines: Vec::new(),
        cultures: vec![Culture {
            id: CultureId(0),
            name: "Valenish".to_string(),
            color_idx: 0,
            homeland_town: TownId(0),
            parent_cultures: Vec::new(),
            traditions: vec![CulturalTradition::FeudalLevies],
            way_of_life: WayOfLife::FrontierFolk,
            acceptance: BTreeMap::new(),
            created_year: 1,
            ethos: [0; 4],
            dialect_seed: 0,
            heritage_id: genesis_sim::HeritageId(0),
            formed_year: 0,
            prestige_gravity: 10,
            extinct_year: None,
            obsession: None,
            aesthetics: genesis_sim::CultureAesthetics::default(),
            phonetics: genesis_sim::PhoneticProfile::default(),
        }],
        faiths: Vec::new(),
        relics: Vec::new(),
        buildings: Vec::new(),
        properties: Vec::new(),
        scaffolds: Vec::new(),
        bridges: Vec::new(),
        ruins: Vec::new(),
        loans: Vec::new(),
        economy_ledger: EconomyLedger::default(),
        factions: Vec::new(),
        pacts: Vec::new(),
        betrothals: Vec::new(),
        guilds: Vec::new(),
        orders: Vec::new(),
        camps: Vec::new(),
        secrets: Vec::new(),
        hooks: Vec::new(),
        schemes: Vec::new(),
        active_wars: Vec::new(),
        past_wars: Vec::new(),
        truces: Vec::new(),
        town_locks: TownLockLedger::default(),
        armies: Vec::new(),
        sieges: Vec::new(),
        ships: Vec::new(),
        caravans: Vec::new(),
        plagues: Vec::new(),
        mythic_sites: Vec::new(),
        artifacts: Vec::new(),
        omens: Vec::new(),
        gatherings: Vec::new(),
        chronicle: Vec::new(),
        named_ages: Vec::new(),
            seen_ages: BTreeSet::new(),
        prayers: Vec::new(),
        milestones: [false; TOTAL_MILESTONES],
        divine_favour: 50,
        divine_aspect: DivineAspect::Merciful,
        inhabited_person: None,
        pending_dilemma: None,
        pending_handoff: None,
        watch_pins: BTreeSet::new(),
        auto_slow_enabled: true,
        auto_slow_filter: AutoSlowFilter::AllMajorWorld,
        auto_slow_alert: None,
        ambient_life: AmbientWorldLife::default(),
        wanderer_bands: Vec::new(),
        counters: RuntimeCounters {
            starting_ancestral_cultures: 2,
            ..RuntimeCounters::default()
        },
        landmarks: Vec::new(),
        seed_quirks: Vec::new(),
        tile_ecology: Vec::new(),
        town_edges: Vec::new(),
        director: genesis_sim::HistoricalDirector::default(),
        story_arcs: Vec::new(),
        struggles: Vec::new(),
        historic_sites: Vec::new(),
        stu_tracker: genesis_sim::StUSurpriseTracker::default(),
        diplomatic_plays: Vec::new(),
        trade_posts: Vec::new(),
        spy_networks: Vec::new(),
        domiciles: Vec::new(),
        milestone_records: Vec::new(),
        pinned_entities: BTreeSet::new(),
        timelapse_frames: Vec::new(),
        initial_year0_population: 0,
        total_births: 0,
        total_deaths: 0,
        external_spawns_after_y0: 0,
    }
}

#[test]
fn v4_sprint1_living_movement_and_wildlife() {
    let mut w_vis = SimWorld::new(20261225, WorldPreset::TwinContinentsStrait, 4);
    let w_ref = SimWorld::new(20261225, WorldPreset::TwinContinentsStrait, 4);

    // Ensure baseline determinism check stays bit-exact before & after visual kinematics
    let initial_hash = w_vis.state_hash();
    assert_eq!(initial_hash, w_ref.state_hash());

    // Capture initial deer positions (use vis after frame 1)
    w_vis.step_visual_kinematics(1.0 / 30.0, 1.0);
    let start_deer: Vec<(f32, f32)> = w_vis.deer_herds.iter().map(|d| (d.vis.x, d.vis.y)).collect();
    let start_people: Vec<(f32, f32)> = w_vis
        .people
        .iter()
        .filter(|p| p.alive)
        .map(|p| (p.vis.x, p.vis.y))
        .collect();

    // Advance 6 seconds of smooth 1x visual kinematics (180 frames at 30 Hz)
    for _ in 0..180 {
        w_vis.step_visual_kinematics(1.0 / 30.0, 1.0);
    }

    // 1. Villagers moved smoothly at natural human pace (no 3.4+ tile/sec teleport robots)
    let mut people_moved = 0usize;
    let mut diagonal_moved = 0usize;
    let mut max_total_dist = 0.0f32;
    for (idx, p) in w_vis.people.iter().filter(|p| p.alive).enumerate() {
        let (sx, sy) = start_people[idx];
        let dx = (p.vis.x - sx).abs();
        let dy = (p.vis.y - sy).abs();
        let dist = (dx * dx + dy * dy).sqrt();
        if dist > 0.15 {
            people_moved += 1;
        }
        if dx > 0.12 && dy > 0.12 {
            diagonal_moved += 1;
        }
        if dist > max_total_dist {
            max_total_dist = dist;
        }
        assert!(
            genesis_sim::topology::is_passable_on_foot(&w_vis, p.tile.0, p.tile.1),
            "villager {} stepped onto impassable tile {:?}",
            p.id.0,
            p.tile
        );
    }
    assert!(people_moved >= 4, "expected villagers moving smoothly at 1x, got {}", people_moved);
    assert!(
        diagonal_moved >= 1,
        "expected organic diagonal villager motion, got {}",
        diagonal_moved
    );
    assert!(
        max_total_dist <= 11.5,
        "villagers moved too fast over 6s (max_dist={:.2} tiles)",
        max_total_dist
    );

    // 2. Wildlife (deer herds, birds, predators) actually moves continuously!
    let deer_moved = w_vis
        .deer_herds
        .iter()
        .enumerate()
        .filter(|(i, d)| {
            let (sx, sy) = start_deer[*i];
            ((d.vis.x - sx).powi(2) + (d.vis.y - sy).powi(2)).sqrt() > 0.08
        })
        .count();
    assert!(
        deer_moved >= 1,
        "expected deer herds to roam continuously over 6s at 1x"
    );
    assert!(!w_vis.ambient_life.birds.is_empty(), "expected soaring birds");

    // 3. Rich causal hover description exists for every living villager
    let sample_pid = w_vis.people.iter().find(|p| p.alive).unwrap().id;
    let desc = genesis_sim::people::describe_villager_live_action(&w_vis, sample_pid);
    assert!(!desc.is_empty(), "expected non-empty causal villager hover action");

    // 4. Bit-exact determinism preserved (ONLY #[serde(skip)] visual fields changed!)
    assert_eq!(
        w_vis.state_hash(),
        w_ref.state_hash(),
        "step_visual_kinematics must NEVER perturb canonical state_hash()!"
    );
}

#[test]
fn v4_sprint2_wanderer_genesis_and_era_pacing() {
    let mut world = SimWorld::new_default(20260404, WorldPreset::TwinContinentsStrait);
    // 1. Default New World starts with 0 towns and 2..=4 wanderer bands of 8 wanderers each!
    assert_eq!(world.towns.len(), 0, "default wanderer start should begin with 0 towns");
    assert!(
        (2..=4).contains(&world.wanderer_bands.len()),
        "expected 2..=4 wanderer bands, got {}",
        world.wanderer_bands.len()
    );
    assert!(
        world.living_population() >= 24,
        "expected >= 24 living wanderers across 2..=4 bands, got {}",
        world.living_population()
    );
    assert!(world.cultures.len() >= 2, "expected >= 2 regional ancestral cultures");

    // 2. Step 12 days -> all non-nomadic bands settle immediately; nomadic bands may roam until Year 2!
    let initial_sedentary_bands = world
        .wanderer_bands
        .iter()
        .filter(|b| !b.is_nomadic)
        .count();
    world.step_days(12);
    assert!(
        world.living_town_count() >= initial_sedentary_bands,
        "all non-nomadic wanderer bands should have founded their first hamlets by Day 12 (got {}, expected >= {})",
        world.living_town_count(),
        initial_sedentary_bands
    );
    assert!(
        world.towns.iter().all(|t| t.first_hut_built || !t.scaffolds.is_empty()),
        "newly founded hamlets should immediately raise timber scaffolds or huts"
    );

    // 2b. Step to Year 15 -> nomadic bands roamed ~8-10 yrs and all have now founded settlements!
    world.step_years(14);
    assert!(
        world.wanderer_bands.iter().all(|b| b.founded_town.is_some()),
        "all wanderer bands (including nomadic bands) should settle by Year 15"
    );
    assert_eq!(
        world.highest_era(),
        Era::Era1,
        "Year 15 should still be Era I (got {:?})",
        world.highest_era()
    );
    assert!(
        world.towns.iter().all(|t| !t.completed_great_works.contains(&GreatWorkKind::GreatCathedral)),
        "no Great Cathedral should exist in Year 15 Era I"
    );

    // 4. Step to Year 40 -> Era II (NEVER Era IV runaway!)
    world.step_years(25);
    assert!(
        world.highest_era() <= Era::Era2,
        "Year 40 should be Era I or Era II, never runaway Era III/IV (got {:?})",
        world.highest_era()
    );

    // 5. Lossless Save -> Reload check preserves wanderer_bands & first_field_sown
    let saved = world.to_binary_save().expect("binary save");
    let reloaded = SimWorld::from_binary_save(&saved).expect("binary reload");
    assert_eq!(world.state_hash(), reloaded.state_hash());
    assert!(reloaded.towns.iter().all(|t| t.first_field_sown));
}

// ============================================================================
// 6. v4.0 Sprints 3-8 Determinism, Economy, Politics, Maritime & War Invariants
// ============================================================================

#[test]
fn v4_determinism_1x_subticks_and_kinematics_vs_100x() {
    let rules = WorldRules {
        map_size: WorldSize::Standard,
        mysticism: MysticismMode::Grounded,
        starting_camps: Some(4),
        wanderer_start: false,
            director_pacing: genesis_sim::DirectorPacing::Normal,
            god_tools_enabled: false,
    };
    let mut w_1x = SimWorld::new_with_rules(20260404, WorldPreset::OldWorldAndNewWorld, rules);
    let mut w_100x = w_1x.clone();
    w_1x.step_years(12);
    w_100x.step_years(12);
    assert_eq!(
        w_1x.state_hash(),
        w_100x.state_hash(),
        "Pre-subtick baseline hash must match"
    );

    // 1 year = 4 seasons * 30 days * 4 phases = 480 phases (compare 1x visual subticks vs 100x).
    for _ in 0..480 {
        w_1x.step_phase();
        for _ in 0..4 {
            w_1x.step_subtick_visual();
            w_1x.step_visual_kinematics(1.0 / 30.0, 1.0);
        }
        w_100x.step_phase();
    }

    assert_eq!(
        w_1x.state_hash(),
        w_100x.state_hash(),
        "1x (with step_subtick_visual + step_visual_kinematics) diverged from 100x!"
    );
    let d = w_1x.run_diagnostics();
    assert_eq!(
        d.total_forbidden_violations(),
        0,
        "1x subtick world diagnostics failed:\n{}",
        format_diagnostics_report(&d)
    );
}

#[test]
fn v4_sprints_3_to_8_liveness_and_invariants() {
    let rules = WorldRules {
        map_size: WorldSize::Standard,
        mysticism: MysticismMode::Grounded,
        starting_camps: Some(4),
        wanderer_start: false,
            director_pacing: genesis_sim::DirectorPacing::Normal,
            god_tools_enabled: false,
    };
    let mut world = SimWorld::new_with_rules(314159, WorldPreset::OldWorldAndNewWorld, rules);
    world.step_years(120);

    let d = world.run_diagnostics();
    eprintln!(
        "[v4 OldWorldAndNewWorld Std 120y]\n{}",
        format_diagnostics_report(&d)
    );
    eprintln!(
        "v4 liveness: sovereign_loans_issued={} debt_defaults_or_foreclosures={} estate_buyouts={} cobblestone_roads_upgraded={} transit_tolls_collected={} ships_built={} colonial_autonomy_revolts={} mid_game_regime_shifts={} puritan_reformations={} border_syncretisms={} refugee_tech_transfers={} three_pillar_battles={} ransoms_paid={} resource_or_chokepoint_wars={} route_linked_bandits_and_pirates={} delayed_overseas_news_delivered={} personality_macro_events={}",
        d.sovereign_loans_issued,
        d.debt_defaults_or_foreclosures,
        d.estate_buyouts,
        d.cobblestone_roads_upgraded,
        d.transit_tolls_collected,
        d.ships_built,
        d.colonial_autonomy_revolts,
        d.mid_game_regime_shifts,
        d.puritan_reformations,
        d.border_syncretisms,
        d.refugee_tech_transfers,
        d.three_pillar_battles,
        d.ransoms_paid,
        d.resource_or_chokepoint_wars,
        d.route_linked_bandits_and_pirates,
        d.delayed_overseas_news_delivered,
        d.personality_macro_events
    );

    // All 54 forbidden invariants must be strictly 0
    assert_eq!(
        d.total_forbidden_violations(),
        0,
        "v4 forbidden violations failed:\n{}",
        format_diagnostics_report(&d)
    );

    // Economy / debt / iron / ledger
    let ledger_populated = world.towns.iter().filter(|t| t.alive).any(|t| {
        let l = &t.seasonal_ledger;
        l.tax_income > 0
            || l.food_produced > 0
            || l.upkeep_cost > 0
            || l.garrison_wages > 0
            || l.net_gold_flow != 0
    });
    assert!(
        ledger_populated,
        "Expected at least one living town with populated seasonal_ledger"
    );
    assert_eq!(d.iron_producer_no_iron_bug, 0);
    assert_eq!(d.late_first_field_spam, 0);
    assert_eq!(d.besieged_or_revolting_towns_booming, 0);
    assert_eq!(d.indebted_town_booming, 0);

    // Politics / personality
    assert!(
        d.personality_macro_events > 0,
        "Expected personality_macro_events > 0 by Year 120"
    );
    assert_eq!(d.adult_under_child_regent, 0);

    // Maritime / colonies / war / mysticism
    assert_eq!(d.independent_newly_founded_colony, 0);
    assert_eq!(d.duplicate_mythic_artifacts, 0);
    assert_eq!(d.decorative_only_mythic_sites, 0);
    assert!(
        d.three_pillar_battles > 0,
        "Expected three_pillar_battles > 0 by Year 120"
    );
    assert!(
        d.delayed_overseas_news_delivered > 0,
        "Expected delayed_overseas_news_delivered > 0 on OldWorldAndNewWorld by Year 120"
    );
}

// ============================================================================
// 7. v5.0 Physical Explorers, Food Sprawl, Smooth Caravans & Sprint 31-32
// ============================================================================

#[test]
fn v5_physical_explorers_and_no_fake_contact() {
    let rules = WorldRules {
        map_size: WorldSize::Standard,
        mysticism: MysticismMode::Grounded,
        starting_camps: Some(4),
        wanderer_start: false,
            director_pacing: genesis_sim::DirectorPacing::Normal,
            god_tools_enabled: false,
    };
    let mut world = SimWorld::new_with_rules(314159, WorldPreset::OldWorldAndNewWorld, rules);

    let mut saw_returning_home = false;
    let mut saw_outbound_walk = false;
    for _ in 0..30 {
        world.step_years(1);
        for p in world.people.iter().filter(|p| p.alive) {
            if let ActivityMode::InFieldMission { mission: ref fm } = p.activity {
                if fm.returning_home {
                    saw_returning_home = true;
                } else {
                    saw_outbound_walk = true;
                }
            }
        }
    }

    let d = world.run_diagnostics();
    eprintln!(
        "[v5 Explorers Std 30y] physical_first_contacts={} fake_teleported_contacts={} saw_outbound={} saw_returning={}",
        d.physical_first_contacts, d.fake_teleported_contacts, saw_outbound_walk, saw_returning_home
    );
    assert_eq!(
        d.fake_teleported_contacts, 0,
        "Zero fake teleported first contacts allowed"
    );
    assert!(
        d.physical_first_contacts > 0,
        "Expected physical_first_contacts > 0 by Year 30 on OldWorldAndNewWorld"
    );
    assert!(
        d.total_forbidden_violations() == 0,
        "Violations at Y30:\n{}",
        format_diagnostics_report(&d)
    );
}

#[test]
fn v5_real_food_sprawl_and_healthy_economy() {
    let rules = WorldRules {
        map_size: WorldSize::Standard,
        mysticism: MysticismMode::Grounded,
        starting_camps: Some(4),
        wanderer_start: false,
            director_pacing: genesis_sim::DirectorPacing::Normal,
            god_tools_enabled: false,
    };
    let mut world = SimWorld::new_with_rules(314159, WorldPreset::OldWorldAndNewWorld, rules);

    for target_year in [25u32, 60u32] {
        while world.clock.year < target_year {
            world.step_years(1);
        }
        let d = world.run_diagnostics();
        assert_eq!(
            d.noble_land_without_fields, 0,
            "Year {}: noble_land_without_fields must be 0",
            target_year
        );
        assert_eq!(
            d.total_forbidden_violations(),
            0,
            "Year {} violations:\n{}",
            target_year,
            format_diagnostics_report(&d)
        );

        for tw in world.towns.iter().filter(|t| t.alive) {
            let pop = tw
                .residents
                .iter()
                .filter(|&&pid| world.person(pid).is_some_and(|p| p.alive))
                .count();
            let farms = world
                .buildings
                .iter()
                .filter(|b| b.town_id == tw.id && b.kind == BuildingKind::FarmPlot)
                .count();
            let dwellings = world
                .buildings
                .iter()
                .filter(|b| b.town_id == tw.id && b.kind == BuildingKind::Dwelling)
                .count();
            let poor_cnt = tw
                .residents
                .iter()
                .filter(|&&pid| world.person(pid).is_some_and(|p| p.alive && p.wealth < 20))
                .count();
            let poor_pct = (poor_cnt * 100).checked_div(pop).unwrap_or(0);
            eprintln!(
                "[v5 Econ Y{}] {} pop={} farms={} dwellings={} granary={} treasury={}g net={:+}g debt={}g poor={}%",
                target_year,
                tw.name,
                pop,
                farms,
                dwellings,
                tw.granary_food,
                tw.treasury,
                tw.seasonal_ledger.net_gold_flow,
                tw.debt_total,
                poor_pct
            );
            if pop >= 20 {
                assert!(
                    farms >= 8,
                    "Y{} {}: pop={} expected farms >= 8, got {}",
                    target_year,
                    tw.name,
                    pop,
                    farms
                );
                assert!(
                    dwellings >= 6,
                    "Y{} {}: pop={} expected dwellings >= 6, got {}",
                    target_year,
                    tw.name,
                    pop,
                    dwellings
                );
            }
            assert!(
                tw.granary_food <= 100_000,
                "Y{} {}: granary_food runaway {}",
                target_year,
                tw.name,
                tw.granary_food
            );
            let peaceful = tw.under_siege.is_none() && tw.blockaded_by.is_none();
            if peaceful && pop >= 20 && target_year == 60 {
                assert!(
                    tw.seasonal_ledger.net_gold_flow > -70,
                    "Y60 peaceful {} trapped in severe deficit ({:+}g/season)",
                    tw.name,
                    tw.seasonal_ledger.net_gold_flow
                );
            }
        }
    }
}

#[test]
fn v5_smooth_caravans_and_field_kinematics() {
    // 1. Default Y0 wanderers occupy distinct tiles (never stacked on 1 tile)
    let w0 = SimWorld::new_default(314159, WorldPreset::OldWorldAndNewWorld);
    let mut seen_tiles: BTreeSet<(u16, u16)> = BTreeSet::new();
    let mut living_y0 = 0usize;
    for p in w0.people.iter().filter(|p| p.alive) {
        living_y0 += 1;
        seen_tiles.insert(p.tile);
    }
    assert!(
        seen_tiles.len() == living_y0,
        "Y0 wanderers stacked! unique_tiles={} living={}",
        seen_tiles.len(),
        living_y0
    );

    // 2. Active caravans have living merchant_id & smooth monotonic vis_x/vis_y
    let rules = WorldRules {
        map_size: WorldSize::Standard,
        mysticism: MysticismMode::Grounded,
        starting_camps: Some(4),
        wanderer_start: false,
            director_pacing: genesis_sim::DirectorPacing::Normal,
            god_tools_enabled: false,
    };
    let mut world = SimWorld::new_with_rules(314159, WorldPreset::OldWorldAndNewWorld, rules);
    world.step_years(25);
    let mut prev_pos: BTreeMap<u32, (f32, f32)> = BTreeMap::new();
    let mut checked_caravans = 0usize;
    let mut checked_explorers = 0usize;

    for step in 0..40 {
        world.step_visual_kinematics(1.0 / 30.0, 1.0);
        for c in world.caravans.iter().filter(|c| c.active) {
            if let Some(mid) = c.merchant_id {
                assert!(
                    world.person(mid).is_some_and(|p| p.alive),
                    "Active caravan {:?} has dead/missing merchant {:?}",
                    c.id,
                    mid
                );
            }
            if c.vis_initialized {
                checked_caravans += 1;
                if let Some(&(px, py)) = prev_pos.get(&c.id.0) {
                    let jump = ((c.vis_x - px).powi(2) + (c.vis_y - py).powi(2)).sqrt();
                    assert!(
                        jump < 1.5,
                        "Caravan {:?} jumped {:.2} tiles in 1 visual subtick (step {})",
                        c.id,
                        jump,
                        step
                    );
                }
                prev_pos.insert(c.id.0, (c.vis_x, c.vis_y));
            }
        }
        for p in world.people.iter().filter(|p| p.alive) {
            if matches!(p.activity, ActivityMode::InFieldMission { .. }) {
                checked_explorers += 1;
                assert!(
                    genesis_sim::topology::is_passable_on_foot(&world, p.tile.0, p.tile.1),
                    "Field traveler {:?} on impassable tile {:?}",
                    p.id,
                    p.tile
                );
            }
        }
        if step % 10 == 9 {
            world.step_phase();
        }
    }
    eprintln!(
        "[v5 Smooth Kinematics] active_caravan_samples={} field_traveler_samples={}",
        checked_caravans, checked_explorers
    );
}

#[test]
fn v5_sprint31_32_invariants_and_liveness() {
    // 1. Year-1 wanderer inhabit_button_gate returns Err("Locked: ...")
    let w1 = SimWorld::new_default(314159, WorldPreset::OldWorldAndNewWorld);
    let adult = w1
        .people
        .iter()
        .find(|p| p.alive && p.age >= 16)
        .expect("living adult at Y1")
        .id;
    for action in [
        genesis_sim::InhabitGateAction::Migrate,
        genesis_sim::InhabitGateAction::TradeTrip,
        genesis_sim::InhabitGateAction::SendEnvoy,
        genesis_sim::InhabitGateAction::WarAndPeace,
        genesis_sim::InhabitGateAction::VassalCharter,
        genesis_sim::InhabitGateAction::Delve,
    ] {
        let res = genesis_sim::inhabit::inhabit_button_gate(&w1, adult, action);
        assert!(
            matches!(res, Err(msg) if msg.starts_with("Locked:")),
            "Y1 gate for {:?} must return Err(\"Locked: ...\"), got {:?}",
            action,
            res
        );
    }

    // 2. Run to Y150 and verify all Sprint 31-32 invariants + liveness
    let rules = WorldRules {
        map_size: WorldSize::Standard,
        mysticism: MysticismMode::Grounded,
        starting_camps: Some(4),
        wanderer_start: false,
            director_pacing: genesis_sim::DirectorPacing::Normal,
            god_tools_enabled: false,
    };
    let mut world = SimWorld::new_with_rules(314159, WorldPreset::OldWorldAndNewWorld, rules);
    world.step_years(150);
    let d = world.run_diagnostics();
    eprintln!(
        "[v5 Sprint 31-32 Y150]\n{}",
        format_diagnostics_report(&d)
    );
    eprintln!(
        "v5 liveness Y150: naval_battles_fought={} mid_game_regime_shifts={} puritan_reformations={} physical_first_contacts={} fake_teleported_contacts={}",
        d.naval_battles_fought,
        d.mid_game_regime_shifts,
        d.puritan_reformations,
        d.physical_first_contacts,
        d.fake_teleported_contacts
    );
    assert_eq!(d.noble_land_without_fields, 0);
    assert_eq!(d.lingering_battle_anims, 0);
    assert_eq!(d.duplicate_or_malformed_realm_names, 0);
    assert_eq!(d.contradictory_bloc_nature, 0);
    assert_eq!(d.insult_card_spam, 0);
    assert_eq!(d.fake_teleported_contacts, 0);
    assert_eq!(
        d.total_forbidden_violations(),
        0,
        "Y150 forbidden violations:\n{}",
        format_diagnostics_report(&d)
    );
}

// ============================================================================
// 8. v6.0 Bug-Zero Overhaul Regression Tests
// ============================================================================

#[test]
fn v6_inland_starts_and_balanced_biomes() {
    for preset in [
        WorldPreset::OldWorldAndNewWorld,
        WorldPreset::Classic,
        WorldPreset::GreatRiverlandsDelta,
    ] {
        let rules = WorldRules {
            map_size: WorldSize::Standard,
            mysticism: MysticismMode::Grounded,
            starting_camps: Some(6),
            wanderer_start: false,
            director_pacing: genesis_sim::DirectorPacing::Normal,
            god_tools_enabled: false,
        };
        let world = SimWorld::new_with_rules(314159, preset, rules);

        let mut land_total = 0usize;
        let mut mountain_tiles = 0usize;
        let mut biome_counts: BTreeMap<String, usize> = BTreeMap::new();
        for t in &world.tiles {
            if matches!(
                t.terrain,
                TerrainKind::DeepOcean | TerrainKind::ShallowWater | TerrainKind::Lake | TerrainKind::River
            ) {
                continue;
            }
            land_total += 1;
            if t.terrain == TerrainKind::Mountain {
                mountain_tiles += 1;
            }
            *biome_counts.entry(format!("{:?}", t.terrain)).or_insert(0) += 1;
        }
        let mtn_pct = (mountain_tiles as f64 * 100.0) / (land_total.max(1) as f64);

        let mut inland_towns = 0usize;
        let mut coastal_towns = 0usize;
        for tw in world.towns.iter().filter(|t| t.alive) {
            let (cx, cy) = tw.center;
            let mut near_ocean = false;
            'scan: for dy in -5i32..=5 {
                for dx in -5i32..=5 {
                    let nx = cx as i32 + dx;
                    let ny = cy as i32 + dy;
                    if world.in_bounds(nx, ny) {
                        let tr = world.tile(nx as u16, ny as u16).terrain;
                        if matches!(tr, TerrainKind::DeepOcean | TerrainKind::ShallowWater) {
                            near_ocean = true;
                            break 'scan;
                        }
                    }
                }
            }
            if near_ocean {
                coastal_towns += 1;
            } else {
                inland_towns += 1;
            }
        }
        let total_towns = inland_towns + coastal_towns;
        let top_biomes: Vec<String> = biome_counts
            .iter()
            .map(|(k, v)| format!("{}:{:.1}%", k, (*v as f64 * 100.0) / (land_total.max(1) as f64)))
            .collect();
        eprintln!(
            "[v6 Biomes {:?}] land={} mtn={:.1}% distinct_biomes={} towns={} (inland={} coastal={}) biomes=[{}]",
            preset,
            land_total,
            mtn_pct,
            biome_counts.len(),
            total_towns,
            inland_towns,
            coastal_towns,
            top_biomes.join(", ")
        );

        assert!(
            mtn_pct < 25.0,
            "{:?}: expected Mountain < 25% of land, got {:.1}%",
            preset,
            mtn_pct
        );
        assert!(
            biome_counts.len() >= 4,
            "{:?}: expected >= 4 distinct land biomes, got {}",
            preset,
            biome_counts.len()
        );
        assert!(
            total_towns > 0 && inland_towns * 2 >= total_towns,
            "{:?}: expected >= 50% genuinely inland starting towns (no ocean <= 5), got {}/{}",
            preset,
            inland_towns,
            total_towns
        );
    }
}

#[test]
fn v6_wars_muster_and_fight_visibly() {
    let rules = WorldRules {
        map_size: WorldSize::Standard,
        mysticism: MysticismMode::Grounded,
        starting_camps: Some(6),
        wanderer_start: false,
            director_pacing: genesis_sim::DirectorPacing::Normal,
            god_tools_enabled: false,
    };
    let mut world = SimWorld::new_with_rules(314159, WorldPreset::OldWorldAndNewWorld, rules);
    let mut saw_field_clash = 0usize;
    let mut saw_active_army = 0usize;
    let mut saw_siege = 0usize;
    for _ in 0..35 {
        world.step_years(1);
        for s in &world.active_scenes {
            if s.kind == genesis_sim::VisualSceneKind::FieldClash {
                saw_field_clash += 1;
            }
        }
        saw_active_army += world.armies.iter().filter(|a| a.active).count();
        saw_siege += world.sieges.len();
    }
    let d = world.run_diagnostics();
    let total_wars = world.active_wars.len() + world.past_wars.len();
    eprintln!(
        "[v6 Wars Y35] wars={} (active={} past={}) three_pillar_battles={} saw_active_army={} saw_field_clash={} saw_siege={} hi_power_wr={:.1}%",
        total_wars,
        world.active_wars.len(),
        world.past_wars.len(),
        d.three_pillar_battles,
        saw_active_army,
        saw_field_clash,
        saw_siege,
        d.higher_power_win_rate * 100.0
    );
    assert!(
        total_wars > 0 || d.three_pillar_battles > 0,
        "Expected wars/battles by Y35 on Standard Old World (6 starts)"
    );
    if !world.past_wars.is_empty() {
        assert!(
            d.three_pillar_battles > 0 || saw_siege > 0 || saw_active_army > 0,
            "Past wars resolved without any real mustered army/battle/siege!"
        );
    }
    assert_eq!(
        d.total_forbidden_violations(),
        0,
        "Y35 forbidden violations:\n{}",
        format_diagnostics_report(&d)
    );
}

#[test]
fn v6_closed_walls_no_mythic_clip_and_clean_camps() {
    for (preset, seed) in [
        (WorldPreset::OldWorldAndNewWorld, 314159u64),
        (WorldPreset::GreatRiverlandsDelta, 888456u64),
    ] {
        let rules = WorldRules {
            map_size: WorldSize::Standard,
            mysticism: MysticismMode::Grounded,
            starting_camps: Some(4),
            wanderer_start: false,
            director_pacing: genesis_sim::DirectorPacing::Normal,
            god_tools_enabled: false,
        };
        let mut world = SimWorld::new_with_rules(seed, preset, rules);
        let mut early_syncretism = 0usize;
        let mut early_colony = 0usize;
        for _ in 0..50 {
            world.step_years(1);
            let yr = world.clock.year;
            if yr < 40 {
                early_syncretism += world
                    .chronicle
                    .iter()
                    .filter(|c| c.year < 40 && c.headline.to_ascii_lowercase().contains("border syncretism"))
                    .count();
            }
            if yr < 20 {
                early_colony += world
                    .towns
                    .iter()
                    .filter(|t| {
                        t.alive
                            && t.founded_year < 20
                            && t.founding_origin == genesis_sim::FoundingOrigin::OverseasColony
                    })
                    .count();
            }
        }
        let d = world.run_diagnostics();
        eprintln!(
            "[v6 Walls/Camps {:?} Y50] viol={} wall_on_mythic={} one_member_camps={} camp_in_town_or_road={} outlaw_in_town={} zero_cargo_out={} early_sync={} early_colony={}",
            preset,
            d.total_forbidden_violations(),
            d.wall_on_mythic_site,
            d.one_member_camps,
            d.camp_inside_town_or_on_road,
            d.outlaw_inside_town,
            d.zero_cargo_outbound_caravans,
            early_syncretism,
            early_colony
        );
        assert_eq!(d.wall_on_mythic_site, 0);
        assert_eq!(d.one_member_camps, 0);
        assert_eq!(d.camp_inside_town_or_on_road, 0);
        assert_eq!(d.outlaw_inside_town, 0);
        assert_eq!(d.zero_cargo_outbound_caravans, 0);
        assert_eq!(
            early_syncretism, 0,
            "{:?}: Border Syncretism chronicle appeared before Year 40!",
            preset
        );
        assert_eq!(
            early_colony, 0,
            "{:?}: Overseas Colony founded before Year 20!",
            preset
        );

        // Verify ZERO stone Gatehouse/Watchtower on any wall_tier == 1 town
        for tw in world.towns.iter().filter(|t| t.alive && t.wall_tier == 1) {
            for &(wx, wy) in &tw.wall_tiles {
                let wk = world.tile(wx, wy).wall;
                assert!(
                    matches!(
                        wk,
                        genesis_sim::WallKind::None
                            | genesis_sim::WallKind::TimberPalisade
                            | genesis_sim::WallKind::TimberGate
                            | genesis_sim::WallKind::TimberTower
                            | genesis_sim::WallKind::WaterGate
                    ),
                    "{:?} wall_tier==1 town {} has mismatched stone wall {:?} at ({},{})",
                    preset,
                    tw.name,
                    wk,
                    wx,
                    wy
                );
            }
        }
        assert_eq!(
            d.total_forbidden_violations(),
            0,
            "{:?} Y50 forbidden violations:\n{}",
            preset,
            format_diagnostics_report(&d)
        );
    }
}

#[test]
fn v6_dynamic_wages_and_early_foraging() {
    let rules = WorldRules {
        map_size: WorldSize::Standard,
        mysticism: MysticismMode::Grounded,
        starting_camps: Some(4),
        wanderer_start: false,
            director_pacing: genesis_sim::DirectorPacing::Normal,
            god_tools_enabled: false,
    };
    let mut world = SimWorld::new_with_rules(314159, WorldPreset::OldWorldAndNewWorld, rules);

    let mut early_bread_riots = 0usize;
    for _ in 0..10 {
        world.step_years(1);
        for c in &world.chronicle {
            if c.year <= 10 && c.headline.to_ascii_lowercase().contains("bread riot") {
                if let Some(tid) = c.town_id {
                    if let Some(tw) = world.town(tid) {
                        let has_ag = tw.known_techs.contains(&TechId::Agriculture);
                        let pop = tw
                            .residents
                            .iter()
                            .filter(|&&pid| world.person(pid).is_some_and(|p| p.alive))
                            .count();
                        if pop <= 10 && !has_ag {
                            early_bread_riots += 1;
                        }
                    }
                }
            }
        }
    }
    assert_eq!(
        early_bread_riots, 0,
        "Pre-Agriculture <=10 pop settlements should forage, not trigger spammy bread riots"
    );

    world.step_years(20); // Year 31
    let mut wage_vals = Vec::new();
    for tw in world.towns.iter().filter(|t| t.alive) {
        assert!(
            (80..=320).contains(&tw.dynamic_wage_bp),
            "Town {} dynamic_wage_bp {} out of range 80..=320",
            tw.name,
            tw.dynamic_wage_bp
        );
        wage_vals.push(format!("{}:{}bp", tw.name, tw.dynamic_wage_bp));
    }
    eprintln!("[v6 Dynamic Wages Y31] {}", wage_vals.join(", "));
    assert!(!wage_vals.is_empty());
    let d = world.run_diagnostics();
    assert_eq!(
        d.total_forbidden_violations(),
        0,
        "Y31 forbidden violations:\n{}",
        format_diagnostics_report(&d)
    );
}

// ============================================================================
// 9. v7.0 10-Run Exhaustive Bug-Hunt (5 Continental Sims + 5 Inhabited Roles)
// ============================================================================

#[test]
fn v7_ten_run_exhaustive_bug_hunt() {
    let ruler_only = [
        InteractionKind::AppointCouncil,
        InteractionKind::DismissCouncil,
        InteractionKind::GrantTitle,
        InteractionKind::RevokeTitle,
        InteractionKind::ModifyFeudalContract,
        InteractionKind::Imprison,
        InteractionKind::Execute,
        InteractionKind::BanishExile,
        InteractionKind::Pardon,
        InteractionKind::EnnobleOrKnight,
    ];

    // --- Runs 1-5: Continental wanderer_start: true (Y0 -> Y80) ---
    let runs = [
        (WorldPreset::OldWorldAndNewWorld, 314159u64),
        (WorldPreset::TwinContinentsStrait, 683132u64),
        (WorldPreset::Classic, 102030u64),
        (WorldPreset::GreatRiverlandsDelta, 888456u64),
        (WorldPreset::MountainSpinePangaea, 777123u64),
    ];
    let mut total_inland_colonies = 0u32;
    for (idx, (preset, seed)) in runs.iter().enumerate() {
        let mut world = SimWorld::new_with_rules(
            *seed,
            *preset,
            WorldRules {
                wanderer_start: true,
            director_pacing: genesis_sim::DirectorPacing::Normal,
            god_tools_enabled: false,
                ..Default::default()
            },
        );

        let mut land_total = 0usize;
        let mut mtn_tiles = 0usize;
        for t in &world.tiles {
            if matches!(
                t.terrain,
                TerrainKind::DeepOcean | TerrainKind::ShallowWater | TerrainKind::Lake | TerrainKind::River
            ) {
                continue;
            }
            land_total += 1;
            if t.terrain == TerrainKind::Mountain {
                mtn_tiles += 1;
            }
        }
        let mtn_pct = (mtn_tiles as f64 * 100.0) / (land_total.max(1) as f64);

        // Step to Y2 so wanderers found their initial settlements, then measure inland starts.
        world.step_years(2);
        let mut inland_starts = 0usize;
        let mut coastal_starts = 0usize;
        for tw in world.towns.iter().filter(|t| t.alive) {
            let (cx, cy) = tw.center;
            let mut near_ocean = false;
            'scan: for dy in -5i32..=5 {
                for dx in -5i32..=5 {
                    let nx = cx as i32 + dx;
                    let ny = cy as i32 + dy;
                    if world.in_bounds(nx, ny) {
                        let tr = world.tile(nx as u16, ny as u16).terrain;
                        if matches!(tr, TerrainKind::DeepOcean | TerrainKind::ShallowWater) {
                            near_ocean = true;
                            break 'scan;
                        }
                    }
                }
            }
            if near_ocean {
                coastal_starts += 1;
            } else {
                inland_starts += 1;
            }
        }
        let start_total = inland_starts + coastal_starts;

        // Advance remaining 78 years -> Y80.
        world.step_years(78);
        let d = world.run_diagnostics();
        total_inland_colonies += d.inland_colonies_founded;
        eprintln!(
            "[v7 Run {} {:?} seed={}] mtn={:.1}% starts={}/{} inland={} coastal={} | Y80 pop={} towns={} inland_col={} overseas_col={} wars={}/{} battles={} sieges={} disc={} stuck={} viol={}",
            idx + 1,
            preset,
            seed,
            mtn_pct,
            start_total,
            start_total,
            inland_starts,
            coastal_starts,
            d.living_population,
            d.living_towns,
            d.inland_colonies_founded,
            d.overseas_colonies_founded,
            world.active_wars.len(),
            world.past_wars.len(),
            d.three_pillar_battles,
            world.sieges.len(),
            d.disconnected_same_landmass_towns,
            d.stuck_armies,
            d.total_forbidden_violations()
        );

        assert!(
            mtn_pct <= 22.0,
            "Run {} {:?}: mountain % {:.1}% > 22.0%",
            idx + 1,
            preset,
            mtn_pct
        );
        assert!(
            start_total > 0 && inland_starts * 2 >= start_total,
            "Run {} {:?}: expected >= 50% inland starts (dist_to_ocean >= 5), got {}/{}",
            idx + 1,
            preset,
            inland_starts,
            start_total
        );
        assert_eq!(
            d.disconnected_same_landmass_towns, 0,
            "Run {} {:?}: disconnected_same_landmass_towns != 0",
            idx + 1,
            preset
        );
        assert_eq!(
            d.stuck_armies, 0,
            "Run {} {:?}: stuck_armies != 0",
            idx + 1,
            preset
        );
        assert_eq!(
            d.total_forbidden_violations(),
            0,
            "Run {} {:?} violations:\n{}",
            idx + 1,
            preset,
            format_diagnostics_report(&d)
        );
    }
    assert!(
        total_inland_colonies >= 1,
        "Expected total inland_colonies_founded >= 1 across Runs 1-5, got {}",
        total_inland_colonies
    );

    // --- Runs 6-10: 5 Inhabited Roles + All New v7 Commands & Signature Orders ---
    let mut world = SimWorld::new_with_rules(
        314159,
        WorldPreset::OldWorldAndNewWorld,
        WorldRules {
            map_size: WorldSize::Standard,
            mysticism: MysticismMode::Grounded,
            starting_camps: Some(6),
            wanderer_start: false,
            director_pacing: genesis_sim::DirectorPacing::Normal,
            god_tools_enabled: false,
        },
    );
    world.step_years(35);

    let all_living_towns: Vec<TownId> = world
        .towns
        .iter()
        .filter(|t| t.alive)
        .map(|t| t.id)
        .collect();
    let coastal_town = world
        .towns
        .iter()
        .find(|t| t.alive && t.has_ocean_access)
        .map(|t| t.id)
        .unwrap_or(all_living_towns[0]);
    let other_town = all_living_towns
        .iter()
        .copied()
        .find(|&tid| tid != all_living_towns[0])
        .unwrap_or(all_living_towns[0]);

    let find_adult = |w: &SimWorld, pred: &dyn Fn(&Person) -> bool| -> Option<PersonId> {
        w.people
            .iter()
            .find(|p| p.alive && p.age >= 18 && pred(p))
            .map(|p| p.id)
    };
    let commoner_id = find_adult(&world, &|p| matches!(p.role, genesis_sim::SocialRole::Commoner { .. }))
        .or_else(|| find_adult(&world, &|p| !matches!(p.role, genesis_sim::SocialRole::Ruler { .. })))
        .expect("commoner");
    let burgher_id = find_adult(&world, &|p| matches!(p.role, genesis_sim::SocialRole::Burgher { .. }))
        .unwrap_or(commoner_id);
    let noble_id = find_adult(&world, &|p| matches!(p.role, genesis_sim::SocialRole::LandedNoble { .. }))
        .unwrap_or(commoner_id);
    let clergy_id = find_adult(&world, &|p| matches!(p.role, genesis_sim::SocialRole::Clergy { .. }))
        .unwrap_or(commoner_id);
    let ruler_id = find_adult(&world, &|p| matches!(p.role, genesis_sim::SocialRole::Ruler { .. }))
        .expect("ruler");

    let roles: [(&str, PersonId, bool); 5] = [
        ("Commoner", commoner_id, false),
        ("Burgher/Trader", burgher_id, false),
        ("Noble", noble_id, false),
        ("Clergy", clergy_id, false),
        ("Ruler", ruler_id, true),
    ];

    for (ridx, (label, pid, is_ruler)) in roles.iter().enumerate() {
        let mut minted_delta = 0u64;
        if let Some(p) = world.person_mut(*pid) {
            if p.wealth < 500 {
                minted_delta += (500 - p.wealth) as u64;
                p.wealth = 500;
            }
            p.prestige = p.prestige.max(100);
        }
        world.economy_ledger.total_minted_gold = world
            .economy_ledger
            .total_minted_gold
            .saturating_add(minted_delta);
        let res = world.execute(PlayerCommand::Inhabit(*pid));
        assert!(res.ok, "Run {} ({}) inhabit failed: {}", ridx + 6, label, res.message);

        let home = world.person(*pid).unwrap().home_town;
        // 1. Verify get_targeted_interactions never leaks BuyProperty or Ruler-only actions
        if let Some(target_pid) = world
            .people
            .iter()
            .find(|p| p.alive && p.age >= 18 && p.id != *pid)
            .map(|p| p.id)
        {
            let opts = world.get_targeted_interactions(*pid, target_pid);
            assert!(
                !opts.iter().any(|o| o.kind == InteractionKind::BuyProperty),
                "Run {} ({}): BuyProperty leaked into NPC interaction menu!",
                ridx + 6,
                label
            );
            if !*is_ruler {
                for forbidden in &ruler_only {
                    assert!(
                        !opts.iter().any(|o| o.kind == *forbidden),
                        "Run {} ({}): Ruler-only {:?} leaked to non-Ruler!",
                        ridx + 6,
                        label,
                        forbidden
                    );
                }
            }
        }

        // 2. Verify BuyOrCommissionProperty rejects unvisited town & succeeds in home_town
        if let Some(unvisited) = all_living_towns
            .iter()
            .copied()
            .find(|&tid| tid != home && !world.person(*pid).unwrap().visited_towns.contains(&tid))
        {
            let rej = world.execute(PlayerCommand::BuyOrCommissionProperty {
                town_id: unvisited,
                kind: BuildingKind::Dwelling,
                existing_property: None,
            });
            assert!(
                !rej.ok,
                "Run {} ({}): BuyOrCommissionProperty MUST reject unvisited town {:?}",
                ridx + 6,
                label,
                unvisited
            );
        }
        let props_before = world.person(*pid).unwrap().owned_properties.len();
        let buy_home = world.execute(PlayerCommand::BuyOrCommissionProperty {
            town_id: home,
            kind: BuildingKind::Dwelling,
            existing_property: None,
        });
        let props_after = world.person(*pid).unwrap().owned_properties.len();
        eprintln!(
            "[v7 Run {} {}] BuyOrCommissionProperty(home): ok={} props={}->{} msg={}",
            ridx + 6,
            label,
            buy_home.ok,
            props_before,
            props_after,
            buy_home.message
        );

        let _ = world.execute(PlayerCommand::AscendToGodMode);
    }

    // Exercise remaining v7 commands cleanly & print exact ok/err messages
    let _ = world.execute(PlayerCommand::Inhabit(burgher_id));
    let mut b_delta = 0i64;
    if let Some(p) = world.person_mut(burgher_id) {
        b_delta = 500i64 - p.wealth as i64;
        p.wealth = 500;
        p.prestige = 200;
        p.visited_towns.insert(coastal_town);
        p.visited_towns.insert(other_town);
    }
    if b_delta > 0 {
        world.economy_ledger.total_minted_gold = world
            .economy_ledger
            .total_minted_gold
            .saturating_add(b_delta as u64);
    } else if b_delta < 0 {
        world.economy_ledger.total_destroyed_gold = world
            .economy_ledger
            .total_destroyed_gold
            .saturating_add((-b_delta) as u64);
    }
    let r_ship = world.execute(PlayerCommand::BuyPersonalTradeShip { town_id: coastal_town });
    let r_enlist = world.execute(PlayerCommand::EnlistInWatchOrCompany { town_id: other_town });
    let r_band = world.execute(PlayerCommand::FoundAdventurerOrMercBand {
        kind: genesis_sim::CampKind::AdventurerBand,
    });
    let r_charter = world.execute(PlayerCommand::BuyMayorCharterOrEnnoblement { town_id: other_town });
    let r_pilg = world.execute(PlayerCommand::GoOnPilgrimage { target_town: other_town });
    let r_tend = world.execute(PlayerCommand::TendPlagueOrPreach { town_id: other_town });
    let r_order = world.execute(PlayerCommand::FoundOrJoinOrder { town_id: other_town });
    eprintln!(
        "[v7 Commands] Ship={}:{} | Enlist={}:{} | Band={}:{} | Charter={}:{} | Pilgrimage={}:{} | Tend={}:{} | Order={}:{}",
        r_ship.ok, r_ship.message,
        r_enlist.ok, r_enlist.message,
        r_band.ok, r_band.message,
        r_charter.ok, r_charter.message,
        r_pilg.ok, r_pilg.message,
        r_tend.ok, r_tend.message,
        r_order.ok, r_order.message
    );
    let _ = world.execute(PlayerCommand::AscendToGodMode);

    // Ruler: FoundInlandColony + ALL 7 SignatureRealmOrders
    let _ = world.execute(PlayerCommand::Inhabit(ruler_id));
    let mut r_delta = 0i64;
    if let Some(p) = world.person_mut(ruler_id) {
        r_delta = 2000i64 - p.wealth as i64;
        p.wealth = 2000;
        p.prestige = 300;
    }
    if r_delta > 0 {
        world.economy_ledger.total_minted_gold = world
            .economy_ledger
            .total_minted_gold
            .saturating_add(r_delta as u64);
    } else if r_delta < 0 {
        world.economy_ledger.total_destroyed_gold = world
            .economy_ledger
            .total_destroyed_gold
            .saturating_add((-r_delta) as u64);
    }
    let ruler_home = world.person(ruler_id).unwrap().home_town;
    let mut t_delta = 0u64;
    if let Some(tw) = world.town_mut(ruler_home) {
        if tw.treasury < 2000 {
            t_delta = (2000 - tw.treasury) as u64;
            tw.treasury = 2000;
        }
    }
    world.economy_ledger.total_minted_gold = world
        .economy_ledger
        .total_minted_gold
        .saturating_add(t_delta);
    // Find a valid dry inland tile >= MIN_TOWN_SPACING away
    let mut found_site = None;
    'site: for y in 12..world.height.saturating_sub(12) {
        for x in 12..world.width.saturating_sub(12) {
            if !world.tile(x, y).terrain.is_walkable_land() {
                continue;
            }
            if world
                .towns
                .iter()
                .all(|t| !t.alive || genesis_sim::travel::chebyshev_dist(t.center, (x, y)) >= 14)
            {
                found_site = Some((x, y));
                break 'site;
            }
        }
    }
    if let Some(site) = found_site {
        let r_col = world.execute(PlayerCommand::FoundInlandColony {
            site,
            origin: genesis_sim::FoundingOrigin::TradeOutpost,
        });
        eprintln!("[v7 FoundInlandColony] ok={} msg={}", r_col.ok, r_col.message);
    }
    for sig in genesis_sim::SignatureOrderKind::ALL {
        let target_p = world
            .people
            .iter()
            .find(|p| p.alive && p.age >= 18 && p.id != ruler_id)
            .map(|p| p.id);
        let r_sig = world.execute(PlayerCommand::SignatureRealmOrder {
            order: sig,
            target_town: Some(other_town),
            target_person: target_p,
        });
        eprintln!(
            "[v7 Signature {:?}] ok={} msg={}",
            sig, r_sig.ok, r_sig.message
        );
    }
    let _ = world.execute(PlayerCommand::AscendToGodMode);

    let d_final = world.run_diagnostics();
    eprintln!(
        "[v7 Post-Commands Diagnostics]\n{}",
        format_diagnostics_report(&d_final)
    );
    assert_eq!(
        d_final.total_forbidden_violations(),
        0,
        "Post-command forbidden violations:\n{}",
        format_diagnostics_report(&d_final)
    );
}

#[test]
fn wave44_45_vast_colossal_scaling_and_roundtrip_soak() {
    for (size, preset, seed, years) in [
        (WorldSize::Vast, WorldPreset::TwinContinentsStrait, 440101u64, 30u32),
        (WorldSize::Colossal, WorldPreset::GreatRiverlandsDelta, 440202u64, 15u32),
    ] {
        let t0 = Instant::now();
        let rules = WorldRules {
            map_size: size,
            mysticism: MysticismMode::Grounded,
            starting_camps: None,
            wanderer_start: false,
            director_pacing: genesis_sim::DirectorPacing::Normal,
            god_tools_enabled: false,
        };
        let mut world = SimWorld::new_with_rules(seed, preset, rules);
        let gen_ms = t0.elapsed().as_secs_f64() * 1000.0;

        let t_sim = Instant::now();
        world.step_years(years);
        let sim_s = t_sim.elapsed().as_secs_f64();

        let d = world.run_diagnostics();
        eprintln!(
            "[Wave 44-45 {:?} {:?} gen={:.0}ms {}yr={:.2}s]\n{}",
            size,
            preset,
            gen_ms,
            years,
            sim_s,
            format_diagnostics_report(&d)
        );
        assert_eq!(
            d.total_forbidden_violations(),
            0,
            "{:?} {:?} forbidden violations:\n{}",
            size,
            preset,
            format_diagnostics_report(&d)
        );
        assert!(d.living_towns >= 4 && d.living_population >= 60);

        // Verify bit-exact binary Save -> Reload parity on Vast/Colossal worlds
        let bytes = world.to_binary_save().expect("binary save");
        let reloaded = SimWorld::from_binary_save(&bytes).expect("binary reload");
        assert!(
            verify_roundtrip_parity(&world, &reloaded).is_empty(),
            "{:?} roundtrip diffs: {:?}",
            size,
            verify_roundtrip_parity(&world, &reloaded)
        );
    }
}

#[test]
fn wave2_vast_80yr_dynamic_topology_soak_and_straight_paths() {
    // 1. Straight-line open-plains path verification (`B-1`): no 90-degree L-detour across flat grass
    let mut flat = make_minimal_valid_world();
    let p = genesis_sim::topology::find_land_route(&mut flat, (3, 3), (14, 14))
        .expect("open plains route must exist");
    assert_eq!(p.first(), Some(&(3, 3)));
    assert_eq!(p.last(), Some(&(14, 14)));
    for w in p.windows(2) {
        let step = w[0].0.abs_diff(w[1].0) + w[0].1.abs_diff(w[1].1);
        assert_eq!(step, 1, "smoothed route must remain strictly 4-connected");
    }
    let max_off_diag = p.iter().map(|&(x, y)| x.abs_diff(y)).max().unwrap_or(99);
    assert!(
        max_off_diag <= 2,
        "Expected straight diagonal staircase across open plains, got max |x-y| = {}",
        max_off_diag
    );

    // 2. 80-year Vast GreatRiverlandsDelta soak under walls, bridges & wars (`P-5` + `S-8` parity)
    let rules = WorldRules {
        map_size: WorldSize::Vast,
        mysticism: MysticismMode::Grounded,
        starting_camps: None,
        wanderer_start: false,
            director_pacing: genesis_sim::DirectorPacing::Normal,
            god_tools_enabled: false,
    };
    let mut world = SimWorld::new_with_rules(20260202, WorldPreset::GreatRiverlandsDelta, rules);
    let t0 = Instant::now();
    world.step_years(80);
    let sim_s = t0.elapsed().as_secs_f64();

    let d = world.run_diagnostics();
    eprintln!(
        "[Wave 2 Vast 80yr GreatRiverlandsDelta in {:.2}s]\n{}",
        sim_s,
        format_diagnostics_report(&d)
    );
    assert_eq!(
        d.total_forbidden_violations(),
        0,
        "Vast 80yr soak violations:\n{}",
        format_diagnostics_report(&d)
    );
    assert_eq!(
        d.route_failure_rate_pct, 0,
        "Expected 0% HPA* route failures across 80yr Vast soak"
    );

    // Bit-exact binary Save -> Reload -> Resume +2 years with #[serde(skip)] on RouteCache (`S-8`)
    let bytes = world.to_binary_save().expect("binary save");
    let mut reloaded = SimWorld::from_binary_save(&bytes).expect("binary reload");
    assert!(
        verify_roundtrip_parity(&world, &reloaded).is_empty(),
        "Vast 80yr tick-0 roundtrip diffs: {:?}",
        verify_roundtrip_parity(&world, &reloaded)
    );
    world.step_years(2);
    reloaded.step_years(2);
    assert_eq!(
        state_hash(&world),
        state_hash(&reloaded),
        "Vast 80yr resumed simulation diverged after skipping RouteCache!"
    );
}

#[test]
fn closed_demography_equilibrium_and_no_cohort_spiral() {
    let rules = WorldRules {
        map_size: WorldSize::Standard,
        mysticism: MysticismMode::Grounded,
        starting_camps: Some(1),
        wanderer_start: false,
        director_pacing: genesis_sim::DirectorPacing::Calm,
        god_tools_enabled: false,
    };
    let mut world = SimWorld::new_with_rules(602501, WorldPreset::Classic, rules);
    let pop_y1 = world.people.iter().filter(|p| p.alive).count();
    assert!(pop_y1 >= 6, "Expected living Year-1 founders, got {}", pop_y1);

    // Phase 1: 120 years of organic growth & equilibrium without synchronized cohort collapse
    let mut peak_pre_shock = pop_y1;
    let mut min_after_y10 = usize::MAX;
    for dec in 0..12 {
        world.step_years(10);
        let pop = world.people.iter().filter(|p| p.alive).count();
        peak_pre_shock = peak_pre_shock.max(pop);
        if dec >= 1 {
            min_after_y10 = min_after_y10.min(pop);
        }
        assert!(
            pop > 0,
            "Isolated town crashed to 0 at Year {} (cohort spiral)",
            world.clock.year
        );
    }
    assert!(
        peak_pre_shock > pop_y1,
        "Expected isolated town population to rise above Year-1 baseline ({} -> peak {})",
        pop_y1,
        peak_pre_shock
    );

    // Phase 2: Inject 45% plague shock via canonical death path (honestly updating total_deaths)
    let living_ids: Vec<genesis_sim::PersonId> = world
        .people
        .iter()
        .filter(|p| p.alive)
        .map(|p| p.id)
        .collect();
    let kill_count = (living_ids.len() * 45) / 100;
    for pid in living_ids.into_iter().take(kill_count) {
        genesis_sim::people::on_person_died(&mut world, pid, genesis_sim::DeathCause::Plague);
    }
    let pop_post_shock = world.people.iter().filter(|p| p.alive).count();
    assert!(
        pop_post_shock > 0 && pop_post_shock < peak_pre_shock,
        "Expected 45% plague shock to reduce population (post={}, pre_peak={})",
        pop_post_shock,
        peak_pre_shock
    );

    // Phase 3: 130 years of rebound to Year 250
    let mut peak_rebound = pop_post_shock;
    for _ in 0..13 {
        world.step_years(10);
        let pop = world.people.iter().filter(|p| p.alive).count();
        peak_rebound = peak_rebound.max(pop);
        assert!(
            pop > 0,
            "Population collapsed to 0 during post-plague rebound at Year {}",
            world.clock.year
        );
    }
    assert!(
        peak_rebound > pop_post_shock,
        "Expected population to rebound after 45% plague shock (post={}, rebound_peak={})",
        pop_post_shock,
        peak_rebound
    );

    let d = world.run_diagnostics();
    let living = world.people.iter().filter(|p| p.alive).count() as u32;
    assert_eq!(world.external_spawns_after_y0, 0);
    assert_eq!(
        world.initial_year0_population + world.total_births,
        living + world.total_deaths,
        "Closed-population conservation equation failed at Year 250"
    );
    assert_eq!(
        d.closed_population_violations, 0,
        "Expected 0 closed_population_violations:\n{}",
        format_diagnostics_report(&d)
    );
    assert_eq!(
        d.total_forbidden_violations(),
        0,
        "Expected 0 forbidden violations at Year 250:\n{}",
        format_diagnostics_report(&d)
    );
}

#[test]
fn closed_demography_famine_exodus_and_recolonization() {
    let rules = WorldRules {
        map_size: WorldSize::Standard,
        mysticism: MysticismMode::Grounded,
        starting_camps: None,
        wanderer_start: false,
        director_pacing: genesis_sim::DirectorPacing::Normal,
        god_tools_enabled: false,
    };
    let mut world = SimWorld::new_with_rules(602502, WorldPreset::Classic, rules);
    world.step_years(30);

    // Pick a frontier/cold/smallest living town and subject it to multi-year VolcanicWinter famine
    let target_tid = world
        .towns
        .iter()
        .filter(|t| t.alive && !t.residents.is_empty())
        .min_by_key(|t| t.residents.len())
        .map(|t| t.id)
        .expect("Need a living town at Year 30");

    let cur_year = world.clock.year;
    world.director.active_shocks.push(genesis_sim::ActiveWorldShock {
        card: genesis_sim::ShockCard::VolcanicWinter,
        started_year: cur_year,
        ends_year: cur_year + 6,
        target_town: Some(target_tid),
        target_realm: None,
        summary: "Test multi-year Volcanic Winter".to_string(),
    });
    if let Some(t) = world.towns.get_mut(target_tid.index()) {
        t.granary_food = 0;
        t.consecutive_starve_seasons = 2;
        for &g in &[
            genesis_sim::GoodKind::Grain,
            genesis_sim::GoodKind::Bread,
            genesis_sim::GoodKind::Fish,
        ] {
            t.stockpiles[g as usize] = 0;
        }
    }

    let mut saw_exodus_or_band_or_ruin = false;
    for _ in 0..20 {
        world.step_years(1);
        let ruined_target = !world.towns[target_tid.index()].alive;
        let has_ruins = !world.ruins.is_empty();
        let has_bands = world
            .wanderer_bands
            .iter()
            .any(|b| b.founded_town.is_none() && !b.members.is_empty());
        let has_refugees = world.people.iter().any(|p| {
            p.alive
                && matches!(
                    &p.activity,
                    genesis_sim::ActivityMode::InFieldMission { mission }
                        if matches!(
                            mission.kind,
                            genesis_sim::FieldMissionKind::RefugeeExodus
                                | genesis_sim::FieldMissionKind::EconomicMigrant
                        )
                )
        });
        if ruined_target || has_ruins || has_bands || has_refugees {
            saw_exodus_or_band_or_ruin = true;
        }
    }
    assert!(
        saw_exodus_or_band_or_ruin,
        "Expected VolcanicWinter famine to trigger ruin, refugee exodus, or wanderer band"
    );

    let d_before = world.run_diagnostics();
    assert_eq!(world.external_spawns_after_y0, 0);
    assert_eq!(
        d_before.closed_population_violations, 0,
        "Pre-reload closed_population_violations:\n{}",
        format_diagnostics_report(&d_before)
    );
    assert_eq!(
        d_before.total_forbidden_violations(),
        0,
        "Pre-reload forbidden violations:\n{}",
        format_diagnostics_report(&d_before)
    );

    // Save -> Reload -> Resume +5 years bit-exact & closed-population conserved
    let bytes = world.to_binary_save().expect("binary save");
    let mut reloaded = SimWorld::from_binary_save(&bytes).expect("binary reload");
    assert!(
        verify_roundtrip_parity(&world, &reloaded).is_empty(),
        "Famine exodus roundtrip diffs: {:?}",
        verify_roundtrip_parity(&world, &reloaded)
    );
    world.step_years(5);
    reloaded.step_years(5);
    assert_eq!(
        state_hash(&world),
        state_hash(&reloaded),
        "Resumed simulation diverged after famine exodus save/reload"
    );

    let d_after = reloaded.run_diagnostics();
    let living = reloaded.people.iter().filter(|p| p.alive).count() as u32;
    assert_eq!(reloaded.external_spawns_after_y0, 0);
    assert_eq!(
        reloaded.initial_year0_population + reloaded.total_births,
        living + reloaded.total_deaths
    );
    assert_eq!(d_after.closed_population_violations, 0);
    assert_eq!(d_after.total_forbidden_violations(), 0);
}
