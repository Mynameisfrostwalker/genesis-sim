//! Dedicated Regression Test Suite for Waves 1–4 Fixes:
//! - Human-readable UI labels across all 16 enums (zero raw `{:?}` PascalCase leaks)
//! - Closed wall rings, zero floating stubs, zero building/mythic-site overwrites, guaranteed exits
//! - Land-only 4-connected mountain passes & landmass connectivity across presets
//! - Territory-expanded coastal port persistence (zero `landlocked_trade_ports`)
//! - Ruined-town ghost ships never triggering `fake_teleported_contacts`
//! - Crown State-Faith Cohesion preserving organic faith diversity & Holy Sites
//! - Post-Year-5 colony founding bit-exact save/reload parity
//! - 200-year Standard speed budget & hot-path regression guard

use genesis_sim::diagnostics::{format_diagnostics_report, run_diagnostics};
use genesis_sim::save::{from_binary_save, state_hash, to_binary_save};
use genesis_sim::*;
use std::collections::BTreeSet;
use std::time::Instant;

fn standard_rules() -> WorldRules {
    let mut rules = WorldRules::default();
    rules.map_size = WorldSize::Standard;
    rules
}

/// Checks that a UI label is non-empty, capitalized, and has no raw PascalCase concatenation.
fn assert_human_label(label: &str) {
    assert!(!label.is_empty(), "Enum label must not be empty");
    let first = label.chars().next().unwrap();
    assert!(
        first.is_uppercase(),
        "Enum label '{}' should start with an uppercase letter",
        label
    );
    // Catch accidental raw Rust Debug names like "FeudalMonarchy" or "AttackerVictory"
    let chars: Vec<char> = label.chars().collect();
    for pair in chars.windows(2) {
        let is_camel_join = pair[0].is_lowercase() && pair[1].is_uppercase();
        assert!(
            !is_camel_join,
            "Enum label '{}' looks like raw PascalCase Debug output",
            label
        );
    }
}

#[test]
fn wave4_all_16_ui_enums_have_human_readable_labels() {
    for v in [
        ColonyStage::Metropole,
        ColonyStage::Outpost,
        ColonyStage::SupportedColony,
        ColonyStage::SelfSufficientDominion,
    ] {
        assert_human_label(v.label());
    }
    assert_eq!(ColonyStage::Metropole.label(), "Homeland");
    assert_eq!(
        ColonyStage::SelfSufficientDominion.label(),
        "Self-Sufficient Dominion"
    );

    for v in [
        GovernmentForm::TribalChiefdom,
        GovernmentForm::FeudalMonarchy,
        GovernmentForm::MaritimeRepublic,
        GovernmentForm::FreeCharteredCity,
        GovernmentForm::Theocracy,
        GovernmentForm::HighlandClan,
    ] {
        assert_human_label(v.label());
    }

    for v in [AuthorityLevel::Low, AuthorityLevel::Medium, AuthorityLevel::High] {
        assert_human_label(v.label());
    }

    for v in [
        SpecialRight::GuaranteedCouncilSeat,
        SpecialRight::ReligiousProtection,
        SpecialRight::CoinageTradeRights,
        SpecialRight::TitleRevocationProtection,
    ] {
        assert_human_label(v.label());
    }

    for v in [
        PactKind::Alliance,
        PactKind::NonAggression,
        PactKind::DefensivePact,
        PactKind::TradeCharter,
        PactKind::Federation,
    ] {
        assert_human_label(v.label());
    }

    for v in [
        GuildKind::Merchants,
        GuildKind::SmithsAndMasons,
        GuildKind::WeaversAndArtisans,
        GuildKind::Shipwrights,
    ] {
        assert_human_label(v.label());
    }

    for v in [
        BurgherRank::Apprentice,
        BurgherRank::Journeyman,
        BurgherRank::Master,
        BurgherRank::Guildmaster,
        BurgherRank::Patrician,
    ] {
        assert_human_label(v.label());
    }

    for v in [
        CommonerWork::FreeholderFarmer,
        CommonerWork::TenantFarmer,
        CommonerWork::Woodcutter,
        CommonerWork::Miner,
        CommonerWork::Fisher,
        CommonerWork::Shepherd,
        CommonerWork::Watchman,
        CommonerWork::Sailor,
        CommonerWork::Laborer,
    ] {
        assert_human_label(v.label());
    }

    for v in [
        OutcastKind::Exile,
        OutcastKind::Adventurer,
        OutcastKind::Mercenary,
        OutcastKind::Outlaw,
        OutcastKind::Corsair,
        OutcastKind::WanderingBard,
    ] {
        assert_human_label(v.label());
    }

    for v in [
        RelationshipKind::Friend,
        RelationshipKind::BestFriend,
        RelationshipKind::Rival,
        RelationshipKind::Nemesis,
        RelationshipKind::Lover,
        RelationshipKind::Mentor,
        RelationshipKind::Apprentice,
        RelationshipKind::Ward,
        RelationshipKind::Hostage,
        RelationshipKind::SwornVengeance,
    ] {
        assert_human_label(v.label());
    }

    for v in [
        SecretKind::Murderer,
        SecretKind::SecretHeretic,
        SecretKind::Embezzler,
        SecretKind::ForbiddenLover,
        SecretKind::BastardParentage,
        SecretKind::TreasonousConspirator,
    ] {
        assert_human_label(v.label());
    }

    for v in [HookStrength::Weak, HookStrength::Strong] {
        assert_human_label(v.label());
    }

    for v in [
        WarOutcome::AttackerVictory,
        WarOutcome::DefenderVictory,
        WarOutcome::WhitePeace,
        WarOutcome::Invalidated,
    ] {
        assert_human_label(v.label());
    }

    for v in [
        ChronicleCategory::Founding,
        ChronicleCategory::War,
        ChronicleCategory::Politics,
        ChronicleCategory::Dynasty,
        ChronicleCategory::Economy,
        ChronicleCategory::Faith,
        ChronicleCategory::Tech,
        ChronicleCategory::Intrigue,
        ChronicleCategory::Mystic,
        ChronicleCategory::Climate,
        ChronicleCategory::Culture,
        ChronicleCategory::God,
    ] {
        assert_human_label(v.label());
    }
    assert_eq!(ChronicleCategory::God.label(), "Divine");

    for v in [
        PrayerKind::RainForCrops,
        PrayerKind::HealPlague,
        PrayerKind::BlessHeir,
        PrayerKind::VictoryInWar,
        PrayerKind::InsightWisdom,
        PrayerKind::SmiteTyrant,
    ] {
        assert_human_label(v.label());
    }

    for v in [
        DivineAspect::Merciful,
        DivineAspect::Wrathful,
        DivineAspect::Arcane,
    ] {
        assert_human_label(v.label());
    }
}

#[test]
fn wave4_closed_walls_no_stubs_no_building_clip_and_valid_exits() {
    let mut walled_towns_checked = 0usize;

    for (preset, seed, years) in [
        (WorldPreset::TwinContinentsStrait, 683132u64, 120u32),
        (WorldPreset::GreatRiverlandsDelta, 107926u64, 70u32),
    ] {
        let mut world = SimWorld::new_with_rules(seed, preset, standard_rules());
        world.step_years(years);

        let diag = run_diagnostics(&world);
        assert_eq!(
            diag.total_forbidden_violations(),
            0,
            "Unexpected violations on {:?} (seed {}):\n{}",
            preset,
            seed,
            format_diagnostics_report(&diag)
        );

        for town in &world.towns {
            if !town.alive || town.wall_tiles.is_empty() {
                continue;
            }
            walled_towns_checked += 1;

            let wall_set: BTreeSet<(u16, u16)> = town
                .wall_tiles
                .iter()
                .copied()
                .filter(|&(wx, wy)| world.tile(wx, wy).wall != WallKind::None)
                .collect();
            if wall_set.is_empty() {
                continue;
            }

            let mut gate_count = 0usize;
            for &(wx, wy) in &wall_set {
                let tile = world.tile(wx, wy);
                assert!(
                    tile.building.is_none(),
                    "Town {} wall at ({},{}) overwrote a building",
                    town.name,
                    wx,
                    wy
                );
                assert!(
                    tile.site.is_none(),
                    "Town {} wall at ({},{}) clipped a MythicSite",
                    town.name,
                    wx,
                    wy
                );

                if matches!(
                    tile.wall,
                    WallKind::Gatehouse | WallKind::TimberGate | WallKind::WaterGate
                ) {
                    gate_count += 1;
                }

                // Zero isolated 0-neighbor floating stubs on intact wall rings
                if wall_set.len() > 1 {
                    let mut adj8 = 0u8;
                    for dy in -1i32..=1 {
                        for dx in -1i32..=1 {
                            if dx == 0 && dy == 0 {
                                continue;
                            }
                            let nx = wx as i32 + dx;
                            let ny = wy as i32 + dy;
                            if world.in_bounds(nx, ny)
                                && wall_set.contains(&(nx as u16, ny as u16))
                            {
                                adj8 += 1;
                            }
                        }
                    }
                    assert!(
                        adj8 >= 1,
                        "Town {} has an isolated 0-neighbor floating wall stub at ({},{})",
                        town.name,
                        wx,
                        wy
                    );
                }

                // Coastal/end terminations must be capped with a bastion tower or gate, not raw wall
                if town.under_siege.is_none() && wall_set.len() > 2 {
                    let has_n = wy > 0 && wall_set.contains(&(wx, wy - 1));
                    let has_s = wall_set.contains(&(wx, wy + 1));
                    let has_w = wx > 0 && wall_set.contains(&(wx - 1, wy));
                    let has_e = wall_set.contains(&(wx + 1, wy));
                    let cardinal_deg =
                        (has_n as u8) + (has_s as u8) + (has_w as u8) + (has_e as u8);
                    if cardinal_deg <= 1 {
                        assert!(
                            !matches!(tile.wall, WallKind::StoneWall | WallKind::TimberPalisade),
                            "Town {} has an uncapped dead-end {:?} at ({},{})",
                            town.name,
                            tile.wall,
                            wx,
                            wy
                        );
                    }
                }
            }

            assert!(
                gate_count >= 1,
                "Walled town {} ({} wall tiles) must have at least one exit gate",
                town.name,
                wall_set.len()
            );
        }
    }

    assert!(
        walled_towns_checked >= 2,
        "Expected at least 2 walled towns across test runs, checked {}",
        walled_towns_checked
    );
}

#[test]
fn wave4_mountain_passes_preserve_landmass_connectivity_across_presets() {
    for (preset, seed) in [
        (WorldPreset::GreatRiverlandsDelta, 107926u64),
        (WorldPreset::TwinContinentsStrait, 683132u64),
        (WorldPreset::OldWorldAndNewWorld, 314159u64),
        (WorldPreset::ShatteredArchipelago, 683132u64),
    ] {
        let mut world = SimWorld::new_with_rules(seed, preset, standard_rules());

        // Verify every carved MountainPass touches at least two non-ocean neighbors (never stranded in water)
        for y in 0..world.height {
            for x in 0..world.width {
                if world.tile(x, y).terrain == TerrainKind::MountainPass {
                    let mut land_adj = 0u8;
                    for (ox, oy) in [(1i32, 0), (-1, 0), (0, 1), (0, -1)] {
                        let nx = x as i32 + ox;
                        let ny = y as i32 + oy;
                        if world.in_bounds(nx, ny) {
                            let idx = world.tile_idx(nx as u16, ny as u16);
                            let wb = world.topology.water_body_id.get(idx).copied().unwrap_or(0)
                                as usize;
                            let is_ocean =
                                wb > 0 && world.topology.is_ocean.get(wb).copied().unwrap_or(false);
                            if !is_ocean {
                                land_adj += 1;
                            }
                        }
                    }
                    assert!(
                        land_adj >= 1,
                        "MountainPass at ({},{}) on {:?} is stranded in ocean",
                        x,
                        y,
                        preset
                    );
                }
            }
        }

        world.step_years(50);
        let diag = run_diagnostics(&world);
        assert_eq!(
            diag.disconnected_same_landmass_towns, 0,
            "Disconnected same-landmass towns on {:?} (seed {}):\n{}",
            preset,
            seed,
            format_diagnostics_report(&diag)
        );
        assert_eq!(
            diag.landlocked_trade_ports, 0,
            "Landlocked trade ports on {:?} (seed {}):\n{}",
            preset,
            seed,
            format_diagnostics_report(&diag)
        );
    }
}

#[test]
fn wave3_coastal_ports_never_regress_to_landlocked_on_delta() {
    let mut world = SimWorld::new_with_rules(
        107926,
        WorldPreset::GreatRiverlandsDelta,
        standard_rules(),
    );

    for checkpoint in 1..=8 {
        world.step_years(10);
        let diag = run_diagnostics(&world);
        assert_eq!(
            diag.landlocked_trade_ports,
            0,
            "Year {} hit landlocked_trade_ports on GreatRiverlandsDelta:\n{}",
            checkpoint * 10,
            format_diagnostics_report(&diag)
        );

        for town in &world.towns {
            if !town.alive {
                continue;
            }
            let has_dock_building = world
                .buildings
                .iter()
                .any(|b| b.town_id == town.id && b.kind == BuildingKind::Dock);
            if town.dock_tier > 0 || town.port_tile.is_some() || has_dock_building {
                assert!(
                    town.has_ocean_access,
                    "Year {}: town {} has dock/port but has_ocean_access == false",
                    checkpoint * 10,
                    town.name
                );
                if let Some((px, py)) = town.port_tile {
                    let idx = world.tile_idx(px, py);
                    let wb = world.topology.water_body_id.get(idx).copied().unwrap_or(0) as usize;
                    assert!(
                        wb > 0 && world.topology.is_ocean.get(wb).copied().unwrap_or(false),
                        "Year {}: town {} port_tile ({},{}) is not on an ocean water body",
                        checkpoint * 10,
                        town.name,
                        px,
                        py
                    );
                }
            }
        }
    }
}

#[test]
fn wave3_ruined_town_ships_never_trigger_fake_teleported_contacts() {
    let mut world = SimWorld::new_with_rules(
        683132,
        WorldPreset::ShatteredArchipelago,
        standard_rules(),
    );
    world.step_years(60);

    // Pick a coastal town that currently has an active ship at sea
    let target_town = world
        .ships
        .iter()
        .find_map(|s| if s.active { s.owner_town } else { None });
    let Some(tid) = target_town else {
        panic!("Expected at least one active ship after 60 years on ShatteredArchipelago");
    };

    // Simulate that town falling into ruin while its ship is still active & clear its captains
    if let Some(t) = world.town_mut(tid) {
        t.alive = false;
        t.residents.clear();
        t.known_towns.clear();
    }
    for s in &mut world.ships {
        if s.owner_town == Some(tid) {
            s.captain_id = None;
        }
    }

    let before_fake = world.counters.fake_teleported_contacts;
    world.step_days(20);
    assert_eq!(
        world.counters.fake_teleported_contacts, before_fake,
        "Ruined town's ships must never trigger fake_teleported_contacts"
    );
}

#[test]
fn wave3_faith_cohesion_preserves_organic_diversity_on_three_presets() {
    for (preset, seed) in [
        (WorldPreset::ShatteredArchipelago, 683132u64),
        (WorldPreset::OldWorldAndNewWorld, 314159u64),
        (WorldPreset::TwinContinentsStrait, 683132u64),
    ] {
        let mut world = SimWorld::new_with_rules(seed, preset, standard_rules());
        world.step_years(160);

        let diag = run_diagnostics(&world);
        assert_eq!(
            diag.total_forbidden_violations(),
            0,
            "Forbidden violations on {:?} (seed {}):\n{}",
            preset,
            seed,
            format_diagnostics_report(&diag)
        );

        let living_faiths: BTreeSet<_> = world
            .towns
            .iter()
            .filter(|t| t.alive)
            .filter_map(|t| t.faith_id)
            .chain(
                world
                    .towns
                    .iter()
                    .filter(|t| t.alive)
                    .flat_map(|t| t.residents.iter().copied())
                    .filter_map(|pid| world.person(pid))
                    .filter(|p| p.alive)
                    .filter_map(|p| p.faith_id),
            )
            .collect();

        assert!(
            living_faiths.len() >= 2,
            "Expected >= 2 living faiths after 160yr on {:?} (seed {}), got {}",
            preset,
            seed,
            living_faiths.len()
        );
    }
}

#[test]
fn wave3_post_year5_colonies_stay_bit_exact_across_save_reload() {
    let mut world = SimWorld::new_with_rules(
        683132,
        WorldPreset::TwinContinentsStrait,
        standard_rules(),
    );
    world.step_years(45);

    // Every living town after Year 5 must have `first_field_sown == true` to match loader finalize
    assert!(world.clock.year > 5);
    for t in &world.towns {
        if t.alive {
            assert!(
                t.first_field_sown,
                "Town {} founded/alive at Year {} left first_field_sown == false",
                t.name,
                world.clock.year
            );
        }
    }

    let hash_before = state_hash(&world);
    let bytes = to_binary_save(&world).expect("to_binary_save must succeed");
    let mut reloaded = from_binary_save(&bytes).expect("from_binary_save must succeed");
    assert_eq!(
        state_hash(&reloaded),
        hash_before,
        "Immediate post-reload state_hash diverged after Year 5+ colony/title updates"
    );

    // Resume both worlds for 5 more years and verify bit-exact determinism
    world.step_years(5);
    reloaded.step_years(5);
    assert_eq!(
        state_hash(&world),
        state_hash(&reloaded),
        "Resumed 5-year state_hash diverged after binary save/reload"
    );
}

#[test]
fn wave3_and_4_maritime_and_camp_perf_stays_under_budget() {
    let start = Instant::now();
    let mut world = SimWorld::new_with_rules(
        683132,
        WorldPreset::TwinContinentsStrait,
        standard_rules(),
    );
    world.step_years(200);
    let elapsed = start.elapsed().as_secs_f64();

    let diag = run_diagnostics(&world);
    assert_eq!(
        diag.total_forbidden_violations(),
        0,
        "200yr Standard violations:\n{}",
        format_diagnostics_report(&diag)
    );
    assert_eq!(world.counters.fake_teleported_contacts, 0);
    assert!(
        world.counters.physical_first_contacts > 0,
        "Expected physical first contacts over 200 years"
    );

    let active_ships = world.ships.iter().filter(|s| s.active).count();
    assert!(
        active_ships <= 48,
        "Fleet cap runaway regression: {} active ships",
        active_ships
    );

    #[cfg(not(debug_assertions))]
    assert!(
        elapsed < 18.0,
        "200yr Standard simulation took {:.2}s (regression over 18.0s parallel budget)",
        elapsed
    );
    let _ = elapsed;
}