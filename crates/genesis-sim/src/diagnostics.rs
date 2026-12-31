//! Authoritative `SimDiagnostics` invariant auditor checking ALL 31 forbidden `== 0` counters
//! PLUS 11 structural zero-counters and 35 organic liveness/richness metrics directly on live state.
//! Owned in Wave 2B by `sim-integrator`.

use crate::id::{PersonId, TitleId, TownId};
use crate::types::*;
use crate::world::SimWorld;
use std::collections::{BTreeMap, BTreeSet};

/// Runs a complete, zero-loophole structural, simulation, formatting, and liveness audit over `world`.
#[allow(clippy::field_reassign_with_default)]
pub fn run_diagnostics(world: &SimWorld) -> SimDiagnostics {
    let mut d = SimDiagnostics::default();

    // ------------------------------------------------------------------------
    // Seed monotonic runtime counters recorded during ticks
    // ------------------------------------------------------------------------
    d.in_field_walk_home_aborts = world.counters.in_field_walk_home_aborts;
    d.siege_breaches_by_civilians = world.counters.siege_breaches_by_civilians;
    d.unknown_cross_town_leaks = world.counters.unknown_cross_town_leaks;
    d.early_archetypes_before_y20 = world.counters.early_archetypes_before_y20;
    d.close_or_young_divergences = world.counters.close_or_young_divergences;
    d.colony_dumped_while_empty_islands_exist =
        world.counters.colony_dumped_while_empty_islands_exist;
    d.amphibious_landed_inside_walls = world.counters.amphibious_landed_inside_walls;
    d.amphibious_siege_without_blockade = world.counters.amphibious_siege_without_blockade;
    d.imprisoned_own_faith_leader = world.counters.imprisoned_own_faith_leader;
    d.child_illegal_actions = world.counters.child_illegal_actions;
    d.bloodless_conquest_adventures = world.counters.bloodless_conquest_adventures;
    d.truce_violations = world.counters.truce_violations;
    d.slain_and_captured_same_person = world.counters.slain_and_captured_same_person;
    d.bloodless_battle_logs = world.counters.bloodless_battle_logs;
    d.zero_convert_chronicle_spam = world.counters.zero_convert_chronicle_spam;
    d.war_score_desync_truce_overlap_or_revolt_12yr = world
        .counters
        .rebel_redeclared_within_12yrs
        .saturating_add(world.counters.prisoner_started_faction_or_war);
    // 7 critical pp. 43-80 monotonic counters
    d.illegal_town_independence = world.counters.illegal_town_independence;
    d.war_score_100_snapback = world.counters.war_score_100_snapback;
    d.siege_without_active_war = world.counters.siege_without_active_war;
    d.adult_under_child_regent = world.counters.adult_under_child_regent;
    d.traitor_remains_heir = world.counters.traitor_remains_heir;
    d.peace_driver_while_at_war = world.counters.peace_driver_while_at_war;
    d.vassal_foreign_war_drift = world.counters.vassal_foreign_war_drift;

    // ------------------------------------------------------------------------
    // 1. Water-walking entities & 2. Ships blocked by islands
    // ------------------------------------------------------------------------
    for p in &world.people {
        if !p.alive {
            if matches!(p.activity, ActivityMode::Imprisoned { .. }) {
                d.slain_and_captured_same_person += 1;
            }
            continue;
        }
        let embarked = match &p.activity {
            ActivityMode::AtSea { .. } => true,
            ActivityMode::InArmy { army_id } => world
                .armies
                .get(army_id.index())
                .is_some_and(|a| a.embarked_ship.is_some()),
            _ => false,
        };
        if !embarked && !is_walkable_tile(world, p.tile) {
            d.water_walking_entities += 1;
        }
    }
    for army in &world.armies {
        if !army.active {
            continue;
        }
        if army.embarked_ship.is_none() && !is_walkable_tile(world, army.tile) {
            d.water_walking_entities += 1;
        }
        for &sid in &army.soldiers {
            if !world.person(sid).is_some_and(|p| p.alive) {
                d.orphaned_dangling_ids += 1;
            }
        }
    }
    for caravan in &world.caravans {
        if !caravan.active {
            continue;
        }
        if !is_walkable_tile(world, caravan.tile) {
            d.water_walking_entities += 1;
        }
        if let (Some(orig), Some(dest)) =
            (world.town(caravan.origin_town), world.town(caravan.target_town))
        {
            if orig.alive
                && dest.alive
                && caravan.origin_town != caravan.target_town
                && !orig.known_towns.contains(&caravan.target_town)
            {
                d.unknown_cross_town_leaks += 1;
            }
        }
    }
    for camp in &world.camps {
        if !camp.active {
            continue;
        }
        if !is_walkable_tile(world, camp.tile) {
            d.water_walking_entities += 1;
        }
    }
    for ship in &world.ships {
        if !ship.active {
            continue;
        }
        if !is_navigable_water_tile(world, ship.tile)
            || ship.path.iter().any(|&pt| !is_navigable_water_tile(world, pt))
        {
            d.ships_blocked_by_islands += 1;
        }
    }

    // ------------------------------------------------------------------------
    // Precompute exempt roles (Rulers, Regents, Clergy, Head of Faith, LandedNobles)
    // ------------------------------------------------------------------------
    let mut exempt_from_menial: BTreeSet<PersonId> = BTreeSet::new();
    for title in &world.titles {
        if title.dissolved_year.is_none() {
            if let Some(h) = title.holder {
                exempt_from_menial.insert(h);
            }
            if let Some(reg) = &title.regent {
                exempt_from_menial.insert(reg.regent_id);
            }
        }
    }
    for faith in &world.faiths {
        if let Some(head) = faith.head_of_faith {
            exempt_from_menial.insert(head);
        }
    }
    for p in &world.people {
        if p.alive && p.role.is_exempt_from_menial_labor() {
            exempt_from_menial.insert(p.id);
        }
    }

    // ------------------------------------------------------------------------
    // Precompute active war realms & active faction membership
    // ------------------------------------------------------------------------
    let mut realms_at_war: BTreeSet<TitleId> = BTreeSet::new();
    for war in &world.active_wars {
        for &r in war.attackers.iter().chain(war.allies_atk.iter()) {
            realms_at_war.insert(r);
        }
        for &r in war.defenders.iter().chain(war.allies_def.iter()) {
            realms_at_war.insert(r);
        }
    }

    let mut faction_member_counts: BTreeMap<TitleId, u32> = BTreeMap::new();
    for fac in &world.factions {
        if !fac.active {
            continue;
        }
        if let Some(leader) = world.person(fac.leader_id) {
            if !leader.alive || matches!(leader.activity, ActivityMode::Imprisoned { .. }) {
                d.war_score_desync_truce_overlap_or_revolt_12yr += 1;
            }
        } else {
            d.orphaned_dangling_ids += 1;
        }
        for &tid in &fac.member_titles {
            *faction_member_counts.entry(tid).or_insert(0) += 1;
            match world.title(tid) {
                None => d.orphaned_dangling_ids += 1,
                Some(t) => {
                    if fac.kind == FactionKind::Independence {
                        if let Some(town_id) = t.town_id {
                            if world
                                .town_locks
                                .can_town_secede_or_rebel(
                                    town_id,
                                    fac.target_realm,
                                    world.clock.year,
                                    false,
                                )
                                .is_err()
                            {
                                d.illegal_town_independence += 1;
                            }
                        }
                    }
                    if t.dissolved_year.is_some() {
                        d.orphaned_dangling_ids += 1;
                    }
                    if let Some(holder_id) = t.holder {
                        if world
                            .person(holder_id)
                            .is_some_and(|p| matches!(p.activity, ActivityMode::Imprisoned { .. }))
                        {
                            d.war_score_desync_truce_overlap_or_revolt_12yr += 1;
                        }
                    }
                }
            }
        }
    }
    for &count in faction_member_counts.values() {
        if count > 1 {
            d.multi_faction_members += count - 1;
        }
    }

    // ------------------------------------------------------------------------
    // Audit Towns (Ports, Fishing Camps, Tech Gates, Known World, Archetypes,
    // Colonies, Crown Domain, Economy Caps, Era, Gear, Weather, Year-1 Pop)
    // ------------------------------------------------------------------------
    let living_towns_count = world.living_town_count();
    let expected_known_denom = living_towns_count.saturating_sub(1);
    let mut ways_of_life_seen: BTreeSet<WayOfLife> = BTreeSet::new();
    let mut sacred_city_count: usize = 0;

    if !world
        .climate
        .global_weather
        .is_valid_for_season(world.clock.season)
    {
        d.contradictory_era_gear_milestone_step_or_weather += 1;
    }

    for town in &world.towns {
        if !town.alive {
            continue;
        }
        ways_of_life_seen.insert(town.way_of_life);
        if town.way_of_life == WayOfLife::SacredCity {
            sacred_city_count += 1;
        }

        // #13 Nameless towns
        if is_nameless(&town.name) {
            d.nameless_entities_or_cultures += 1;
        }

        // Year 1 Day 1 zero-pop towns check
        if world.clock.year == 1 && world.clock.total_days <= 1 && town.residents.is_empty() {
            d.uninitialized_year1_zero_pop_towns += 1;
        }

        // Dangling / dead residents
        for &pid in &town.residents {
            if !world.person(pid).is_some_and(|p| p.alive) {
                d.orphaned_dangling_ids += 1;
            }
        }

        // #3 Landlocked trade ports
        let has_dock_building = world
            .buildings
            .iter()
            .any(|b| b.town_id == town.id && b.kind == BuildingKind::Dock);
        if town.dock_tier > 0 || town.port_tile.is_some() || has_dock_building {
            let ocean_ok = town.has_ocean_access
                && match town.port_tile {
                    Some(pt) => has_ocean_within_radius(world, pt, 2),
                    None => has_ocean_within_radius(world, town.center, 8),
                };
            if !ocean_ok {
                d.landlocked_trade_ports += 1;
            }
        }

        // #4 Puddle fishing camps
        if town.camp_label.to_ascii_lowercase().contains("fishing") {
            let fishing_ok =
                town.has_fishing_water && has_fishing_water_within_radius(world, town.center, 8);
            if !fishing_ok {
                d.puddle_fishing_camps += 1;
            }
        }

        // #7 Stone walls / stone arch bridges without Masonry
        let has_masonry = town.known_techs.contains(&TechId::Masonry);
        if !has_masonry {
            if town.wall_tier >= 2 {
                d.stone_walls_without_masonry += 1;
            }
            if town.wall_tiles.iter().any(|&(x, y)| {
                world.in_bounds(x as i32, y as i32) && world.tile(x, y).wall == WallKind::StoneWall
            }) {
                d.stone_walls_without_masonry += 1;
            }
            if world
                .bridges
                .iter()
                .any(|b| b.town_id == town.id && b.material == BridgeMaterial::StoneArch)
            {
                d.stone_walls_without_masonry += 1;
            }
            if world
                .scaffolds
                .iter()
                .any(|s| s.town_id == town.id && s.is_wall && s.target_tier >= 2)
            {
                d.stone_walls_without_masonry += 1;
            }
        }

        // #8 Unresearched Market buildings (strict Mathematics gate!)
        if !town.known_techs.contains(&TechId::Mathematics) {
            for b in &world.buildings {
                if b.town_id == town.id && b.kind == BuildingKind::Market {
                    d.unresearched_market_buildings += 1;
                }
            }
            for s in &world.scaffolds {
                if s.town_id == town.id && s.kind == BuildingKind::Market {
                    d.unresearched_market_buildings += 1;
                }
            }
        }

        // #9 Trade partners must be in known_towns
        for &partner in &town.trade_partners {
            if partner != town.id
                && world.town(partner).is_some_and(|ot| ot.alive)
                && !town.known_towns.contains(&partner)
            {
                d.unknown_cross_town_leaks += 1;
            }
        }

        // #10 Known world denominator exact match
        let (known_cnt, denom) = world.known_world_counts(town.id);
        if denom != expected_known_denom || known_cnt > denom {
            d.wrong_known_world_denominator += 1;
        }

        // #11 Early settled Way of Life before Year 16
        if town.way_of_life != WayOfLife::FrontierFolk
            && (town.way_of_life_adopted_year.is_some_and(|yr| yr < 16) || world.clock.year < 16) {
                d.early_archetypes_before_y20 += 1;
            }

        // #16 Overseas colony must inherit base Era I+II tech AND start with Wooden Pier
        if town.founding_origin == FoundingOrigin::OverseasColony {
            let tech_ok = town.known_techs.contains(&TechId::Sailing)
                && town.known_techs.contains(&TechId::Agriculture)
                && town.known_techs.len() >= 5;
            let pier_ok = town.dock_tier >= 1 || has_dock_building;
            if !tech_ok || !pier_ok {
                d.overseas_colony_zero_tech_or_no_pier += 1;
            }
        }

        // #24 Crown Domain vs Vassal mutual exclusivity
        if crate::titles::is_crown_domain(world, town.id) {
            if let Some(barony) = world.title(town.barony_title) {
                if barony.vassal_contract.is_some() {
                    d.crown_domain_and_vassal_conflict += 1;
                }
            }
            if faction_member_counts.contains_key(&town.barony_title) {
                d.crown_domain_and_vassal_conflict += 1;
            }
        }

        // #43 Illegal town independence while bound by crushed-rebellion or active fealty lock
        if world
            .title(town.barony_title)
            .is_some_and(|b| b.de_facto_liege.is_none())
        {
            if world
                .town_locks
                .is_rebellion_crushed(town.id, world.clock.year)
            {
                d.illegal_town_independence += 1;
            }
            for (&(locked_town, liege_id), &until) in &world.town_locks.town_fealty_lock_until {
                if locked_town == town.id
                    && until > world.clock.year
                    && liege_id != town.barony_title
                    && world
                        .title(liege_id)
                        .is_some_and(|lt| lt.dissolved_year.is_none())
                {
                    d.illegal_town_independence += 1;
                }
            }
        }

        // #45 Siege without active war on Town::under_siege
        if let Some(wid) = town.under_siege {
            if !world.active_wars.iter().any(|w| w.id == wid) {
                d.siege_without_active_war += 1;
            }
        }

        // #28 Economy hard crisis ceilings & honest driver text
        let top_realm = crate::titles::top_liege(world, town.barony_title);
        let at_war_now = realms_at_war.contains(&top_realm)
            || realms_at_war.contains(&town.barony_title)
            || town.under_siege.is_some();
        let severe_crisis = town.under_siege.is_some()
            || town.in_revolt
            || town.in_riot
            || town.plague_severity >= 40;
        let moderate_strain = town.blockaded_by.is_some()
            || town.guild_strike_active
            || at_war_now
            || town.debt_total > town.treasury.saturating_mul(2).saturating_add(150);

        if (severe_crisis && town.economy.score > 34)
            || (moderate_strain && town.economy.score > 69)
        {
            d.boom_during_crisis_or_wrong_econ_cause += 1;
        }
        if EconomyTier::from_score(town.economy.score) != town.economy.tier {
            d.boom_during_crisis_or_wrong_econ_cause += 1;
        }
        // #48 Peace economy driver while realm or town is actively at war
        if at_war_now
            && town.economy.drivers.iter().any(|drv| {
                let low = drv.label.to_ascii_lowercase();
                drv.delta > 0 && low.contains("peace")
            })
        {
            d.peace_driver_while_at_war += 1;
        }
        let realm_tax_low = world
            .title(top_realm)
            .is_some_and(|t| t.tax_law == ObligationLevel::Low);
        if realm_tax_low
            && town.economy.drivers.iter().any(|drv| {
                let low = drv.label.to_ascii_lowercase();
                drv.delta < 0 && (low.contains("harsh tax") || low.contains("high tax"))
            })
        {
            d.boom_during_crisis_or_wrong_econ_cause += 1;
        }

        // #30 Weather season match, Era requirement accuracy, Gear tier tech gate
        if !town.weather.is_valid_for_season(world.clock.season) {
            d.contradictory_era_gear_milestone_step_or_weather += 1;
        }
        let era_check = world.era_check(town.id);
        if (!era_check.missing_clauses.is_empty() && era_check.met_count >= era_check.total_count)
            || era_check.met_count > era_check.total_count
        {
            d.contradictory_era_gear_milestone_step_or_weather += 1;
        }
        if town.gear_tier == GearTier::T5RoyalArtillery
            && !town.known_techs.contains(&TechId::FieldArtillery)
        {
            d.contradictory_era_gear_milestone_step_or_weather += 1;
        }
        if town.gear_tier >= GearTier::T4PikeAndShot
            && !town.known_techs.contains(&TechId::PikeAndShot)
        {
            d.contradictory_era_gear_milestone_step_or_weather += 1;
        }
        if town.gear_tier >= GearTier::Tier3 && !town.known_techs.contains(&TechId::SteelArms) {
            d.contradictory_era_gear_milestone_step_or_weather += 1;
        }
        if town.gear_tier >= GearTier::Tier2 && !town.known_techs.contains(&TechId::Metallurgy) {
            d.contradictory_era_gear_milestone_step_or_weather += 1;
        }
    }

    // ------------------------------------------------------------------------
    // Audit TitleGraph (#13, #23, headless_realms, dual_capital_rulers)
    // ------------------------------------------------------------------------
    let mut indep_crowns_by_holder: BTreeMap<PersonId, Vec<(TitleId, Option<TownId>)>> =
        BTreeMap::new();

    for title in &world.titles {
        if title.dissolved_year.is_some() {
            continue;
        }
        if is_nameless(&title.name) {
            d.nameless_entities_or_cultures += 1;
        }
        if title.tier == TitleTier::Empire
            && title.name.to_ascii_lowercase().contains("of kingdom of")
        {
            d.self_vassal_or_stale_vassal_king_titles += 1;
        }

        // Holder validity & headless realms
        let has_living_town = title
            .town_id
            .and_then(|tid| world.town(tid))
            .is_some_and(|t| t.alive)
            || title
                .capital_town
                .and_then(|tid| world.town(tid))
                .is_some_and(|t| t.alive);
        match title.holder {
            None => {
                if has_living_town {
                    d.headless_realms += 1;
                }
            }
            Some(hid) => match world.person(hid) {
                None => d.orphaned_dangling_ids += 1,
                Some(h) if !h.alive => {
                    if has_living_town {
                        d.headless_realms += 1;
                    }
                }
                Some(h) => {
                    // #46 Adult non-imprisoned ruler still stuck under a regent, OR child/dead regent
                    if let Some(reg) = &title.regent {
                        let regent_invalid = !world
                            .person(reg.regent_id)
                            .is_some_and(|rp| rp.alive && rp.age >= 16);
                        let free_adult_holder = h.age >= 16
                            && !matches!(h.activity, ActivityMode::Imprisoned { .. });
                        if regent_invalid || free_adult_holder {
                            d.adult_under_child_regent += 1;
                        }
                    }
                    // #47 Traitor / realm-prisoner / capital-exile must NEVER remain chosen heir
                    if let Some(heir_id) =
                        crate::titles::choose_heir(world, title.id, Some(hid))
                    {
                        if let Some(heir) = world.person(heir_id) {
                            let imprisoned_by_this_realm = matches!(
                                heir.activity,
                                ActivityMode::Imprisoned { captor_realm, .. }
                                    if captor_realm == title.id
                            );
                            let exiled_from_cap = title.capital_town.is_some()
                                && heir.exiled_from == title.capital_town;
                            if heir.traitor_revocation_cause
                                || imprisoned_by_this_realm
                                || exiled_from_cap
                            {
                                d.traitor_remains_heir += 1;
                            }
                        }
                    }
                }
            },
        }

        // Liege acyclicity, strict tier ordering, no self-vassal, no stale Vassal King
        if let Some(liege_id) = title.de_facto_liege {
            if liege_id == title.id {
                d.self_vassal_or_stale_vassal_king_titles += 1;
            } else if let Some(liege) = world.title(liege_id) {
                if liege.tier <= title.tier || liege.dissolved_year.is_some() {
                    d.self_vassal_or_stale_vassal_king_titles += 1;
                }
                if title.holder.is_some()
                    && title.holder == liege.holder
                    && title.vassal_contract.is_some()
                {
                    d.self_vassal_or_stale_vassal_king_titles += 1;
                }
                // Cycle check
                let mut cur = liege.de_facto_liege;
                for _ in 0..8 {
                    let Some(cid) = cur else {
                        break;
                    };
                    if cid == title.id {
                        d.self_vassal_or_stale_vassal_king_titles += 1;
                        break;
                    }
                    cur = world.title(cid).and_then(|t| t.de_facto_liege);
                }
            } else {
                d.orphaned_dangling_ids += 1;
            }
        } else {
            // Independent title must never display as "Vassal King"
            if crate::titles::displayed_ruler_title(world, title.id) == "Vassal King"
                || title.name.to_ascii_lowercase().contains("vassal king")
            {
                d.self_vassal_or_stale_vassal_king_titles += 1;
            }
            if title.tier >= TitleTier::Kingdom {
                if let Some(hid) = title.holder {
                    indep_crowns_by_holder
                        .entry(hid)
                        .or_default()
                        .push((title.id, title.capital_town));
                }
            }
        }
    }

    for crowns in indep_crowns_by_holder.values() {
        if crowns.len() >= 2 {
            let distinct_caps: BTreeSet<TownId> =
                crowns.iter().filter_map(|&(_, cap)| cap).collect();
            if distinct_caps.len() >= 2 {
                d.dual_capital_rulers += (distinct_caps.len() - 1) as u32;
            }
        }
    }

    // ------------------------------------------------------------------------
    // Audit People (#13, #25, #26, #27, #30, child_illegal_actions, dangling)
    // ------------------------------------------------------------------------
    let unfounded_wanderers: BTreeSet<PersonId> = world
        .wanderer_bands
        .iter()
        .filter(|b| b.founded_town.is_none())
        .flat_map(|b| b.members.iter().copied())
        .collect();

    for p in &world.people {
        if !p.alive {
            continue;
        }
        if is_nameless(&p.first_name) {
            d.nameless_entities_or_cultures += 1;
        }
        if world.town(p.home_town).is_none() && !unfounded_wanderers.contains(&p.id) {
            d.orphaned_dangling_ids += 1;
        }

        // #25 Sitting ruler Role Bar classification (Archons/Mayors/High Priests holding a title or regency!)
        if p.age >= 16
            && (crate::titles::primary_title(world, p.id).is_some()
                || crate::titles::regency_title(world, p.id).is_some())
            && world.inhabit_role_bar_kind(p.id) != RoleBarKind::Ruler {
                d.archon_or_ruler_misclassified_bar += 1;
            }

        // Child age-gating (< 16)
        if p.age < 16
            && world.inhabit_role_bar_kind(p.id) != RoleBarKind::ChildLocked {
                d.child_illegal_actions += 1;
            }

        // #26 Exempt roles cannot have Commoner role
        if exempt_from_menial.contains(&p.id) && matches!(p.role, SocialRole::Commoner { .. }) {
            d.ruler_or_priest_doing_tenant_labor += 1;
        }

        // #27 Exiled character must never remain inside banishing town
        if let Some(banished_town) = p.exiled_from {
            if let Some(town) = world.town(banished_town) {
                if town.residents.contains(&p.id)
                    || (matches!(p.activity, ActivityMode::InTown { .. })
                        && p.home_town == banished_town)
                {
                    d.exiled_inside_banishing_town += 1;
                } else if town.alive {
                    let dx = p.tile.0.abs_diff(town.center.0);
                    let dy = p.tile.1.abs_diff(town.center.1);
                    if dx <= 3 && dy <= 3 {
                        d.exiled_inside_banishing_town += 1;
                    }
                }
            }
        }
        if let ActivityMode::WildernessExile { banished_from, .. } = p.activity {
            if world
                .town(banished_from)
                .is_some_and(|t| t.residents.contains(&p.id))
            {
                d.exiled_inside_banishing_town += 1;
            }
        }

        // #30 Life Path step bounds (`1..=5`)
        if let Some(lp) = &p.life_path {
            if lp.step == 0 || lp.step > LIFE_PATH_TOTAL_STEPS {
                d.contradictory_era_gear_milestone_step_or_weather += 1;
            }
        }
    }

    // #26 Exempt roles in Property::tenants
    for prop in &world.properties {
        for &tid in &prop.tenants {
            if !world.person(tid).is_some_and(|p| p.alive) {
                d.orphaned_dangling_ids += 1;
            }
            if exempt_from_menial.contains(&tid) {
                d.ruler_or_priest_doing_tenant_labor += 1;
            }
        }
    }

    // Child owning active hostile scheme
    for scheme in &world.schemes {
        if !scheme.active {
            continue;
        }
        if scheme.kind.is_hostile()
            && world.person(scheme.owner_id).is_some_and(|p| p.alive && p.age < 16)
        {
            d.child_illegal_actions += 1;
        }
    }

    // ------------------------------------------------------------------------
    // Audit Houses, Regions, Cultures & Faiths (#12, #13, #14, #21, #22)
    // ------------------------------------------------------------------------
    for h in &world.houses {
        if is_nameless(&h.name) {
            d.nameless_entities_or_cultures += 1;
        }
    }
    for r in &world.regions {
        if is_nameless(&r.name) {
            d.nameless_entities_or_cultures += 1;
        }
    }
    for c in &world.cultures {
        if is_nameless(&c.name) {
            d.nameless_entities_or_cultures += 1;
        }
        // #12 Young divergence check (single parent means diverged culture)
        if c.parent_cultures.len() == 1 && c.created_year < CULTURE_DIVERGENCE_YEARS as u32 {
            d.close_or_young_divergences += 1;
        }
        // #14 Duplicate traditions in hybrid/diverged culture
        let unique: BTreeSet<CulturalTradition> = c.traditions.iter().copied().collect();
        if unique.len() < c.traditions.len() {
            d.duplicate_hybrid_traditions += (c.traditions.len() - unique.len()) as u32;
        }
    }
    for f in &world.faiths {
        if is_nameless(&f.name) {
            d.nameless_entities_or_cultures += 1;
        }
        // #22 Head of Faith imprisoned by own faith's town or ruler
        if let Some(head_id) = f.head_of_faith {
            if let Some(head) = world.person(head_id) {
                if head.alive {
                    if let ActivityMode::Imprisoned {
                        captor_town,
                        captor_realm,
                        ..
                    } = head.activity
                    {
                        let same_town_faith = world
                            .town(captor_town)
                            .is_some_and(|t| t.faith_id == Some(f.id));
                        let same_ruler_faith = world
                            .title(captor_realm)
                            .and_then(|t| t.holder)
                            .and_then(|pid| world.person(pid))
                            .is_some_and(|p| p.faith_id == Some(f.id));
                        if same_town_faith || same_ruler_faith {
                            d.imprisoned_own_faith_leader += 1;
                        }
                    }
                }
            }
        }
    }
    // #21 Zero living-person "Ashes/Bones" relics
    for relic in &world.relics {
        let low = relic.name.to_ascii_lowercase();
        if relic.is_remains || low.contains("ashes") || low.contains("bones") {
            if let Some(pid) = relic.subject_person {
                if world.person(pid).is_some_and(|p| p.alive) {
                    d.living_ashes_relics += 1;
                }
            }
        }
    }

    // ------------------------------------------------------------------------
    // Audit Diplomacy Pacts, Wars, Truces & Sieges (#9, #13, #29)
    // ------------------------------------------------------------------------
    for pact in &world.pacts {
        let cap_a = world.title(pact.realm_a).and_then(|t| t.capital_town);
        let cap_b = world.title(pact.realm_b).and_then(|t| t.capital_town);
        if let (Some(ta), Some(tb)) = (cap_a, cap_b) {
            if ta != tb {
                if let (Some(town_a), Some(town_b)) = (world.town(ta), world.town(tb)) {
                    if town_a.alive && town_b.alive && !town_a.known_towns.contains(&tb) {
                        d.unknown_cross_town_leaks += 1;
                    }
                }
            }
        }
    }

    for war in &world.active_wars {
        if war.outcome.is_some() || war.end_year.is_some() {
            d.war_score_100_snapback += 1;
        }
        if !war.attackers.is_empty() && !war.defenders.is_empty() {
            let s_atk = war.score_for(war.attackers[0]);
            let s_def = war.score_for(war.defenders[0]);
            if !(-100..=100).contains(&s_atk) || s_atk != -s_def {
                d.war_score_desync_truce_overlap_or_revolt_12yr += 1;
            }
            if s_atk.abs() >= 100
                && war.occupied_towns.is_empty()
                && war.battles.is_empty()
                && war.war_goal_score == 0
            {
                d.war_score_100_snapback += 1;
            }
        }
        // #49 Vassal foreign war drift: vassals cannot wage/join unauthorized foreign wars
        // independently of their top liege (internal rebellion/border wars excepted).
        let is_foreign_war = matches!(
            war.war_type,
            WarType::Conquest
                | WarType::DeJureReunification
                | WarType::HolyWar
                | WarType::Coalition
                | WarType::ResourceChokepoint
                | WarType::DebtWar
                | WarType::MythicSiteWar
        );
        if is_foreign_war {
            let check_side = |members: &[TitleId], opposing: &[TitleId]| -> u32 {
                let mut bad = 0u32;
                for &tid in members {
                    let top = crate::titles::top_liege(world, tid);
                    if top != tid && !war.involves(top) {
                        // Vassal fighting an outside realm while its own top liege is not in the war
                        let fighting_foreign = opposing
                            .iter()
                            .any(|&opp| crate::titles::top_liege(world, opp) != top);
                        if fighting_foreign {
                            bad += 1;
                        }
                    } else if top != tid && war.is_opposing(tid, top) {
                        // Vassal fighting on the opposite side of its own liege in a foreign war
                        bad += 1;
                    }
                }
                bad
            };
            d.vassal_foreign_war_drift += check_side(&war.attackers, &war.defenders);
            d.vassal_foreign_war_drift += check_side(&war.defenders, &war.attackers);
        }
        for &a in war.attackers.iter().chain(war.allies_atk.iter()) {
            for &b in war.defenders.iter().chain(war.allies_def.iter()) {
                if crate::war::have_active_truce(world, a, b) {
                    d.war_score_desync_truce_overlap_or_revolt_12yr += 1;
                }
            }
        }
        for b in &war.battles {
            if b.attacker_count == 0 || b.defender_count == 0 {
                d.bloodless_battle_logs += 1;
            }
        }
    }
    for war in world.active_wars.iter().chain(world.past_wars.iter()) {
        for snap in war
            .attacker_names_snapshot
            .iter()
            .chain(war.defender_names_snapshot.iter())
        {
            if is_nameless(snap) || snap.to_ascii_lowercase().contains("a lost realm") {
                d.nameless_entities_or_cultures += 1;
            }
        }
    }
    for siege in &world.sieges {
        if !world.active_wars.iter().any(|w| w.id == siege.war_id)
            || world.town(siege.town_id).is_some_and(|t| !t.alive)
        {
            d.siege_without_active_war += 1;
        }
    }

    // ------------------------------------------------------------------------
    // Audit Mythic Sites & Unique Mythic Artifacts (#19, #20)
    // ------------------------------------------------------------------------
    for site in &world.mythic_sites {
        if let Some(tid) = site.controlling_town {
            if let Some(town) = world.town(tid) {
                // Only flag after a full year of control so newly claimed sites aren't false positives
                if town.alive
                    && world.clock.year >= town.founded_year.saturating_add(2)
                    && world.clock.year >= 5
                    && site.effect_ticks == 0
                {
                    d.decorative_only_mythic_sites += 1;
                }
            }
        }
    }
    let mut mythic_kind_counts: BTreeMap<ArtifactKind, u32> = BTreeMap::new();
    for art in &world.artifacts {
        if art.kind.is_mythic() || art.is_mythic {
            *mythic_kind_counts.entry(art.kind).or_insert(0) += 1;
        }
    }
    for &cnt in mythic_kind_counts.values() {
        if cnt > 1 {
            d.duplicate_mythic_artifacts += cnt - 1;
        }
    }

    // ------------------------------------------------------------------------
    // Audit Chronicle Pluralization & Zero-Convert Spam (#30, zero_convert)
    // ------------------------------------------------------------------------
    let scan_start = world.chronicle.len().saturating_sub(200);
    for entry in &world.chronicle[scan_start..] {
        let low = entry.headline.to_ascii_lowercase();
        if low.contains("won 0 converts") || low.contains("converted 0 ") {
            d.zero_convert_chronicle_spam += 1;
        }
        if low.contains(" 1 towns")
            || low.contains(" 1 raiders")
            || low.contains(" 1 years")
            || low.contains(" 1 ships")
            || low.contains(" 1 soldiers")
        {
            d.contradictory_era_gear_milestone_step_or_weather += 1;
        }
    }

    // #30 Milestones bounds & #31 Resolved preset sanity
    if (world.milestones_count() as usize) > TOTAL_MILESTONES {
        d.contradictory_era_gear_milestone_step_or_weather += 1;
    }
    if world.preset == WorldPreset::Random {
        d.post_load_state_or_metadata_mismatch += 1;
    }

    // ------------------------------------------------------------------------
    // Organic Liveness & Richness Metrics
    // ------------------------------------------------------------------------
    d.living_population = world.living_population() as u32;
    d.living_towns = living_towns_count as u32;
    d.historical_ruins = world.ruins.len() as u32;
    d.starting_ancestral_cultures = world.counters.starting_ancestral_cultures;
    d.living_cultures = world
        .towns
        .iter()
        .filter(|t| t.alive)
        .map(|t| t.culture_id)
        .collect::<BTreeSet<_>>()
        .len() as u32;
    d.living_faiths = world
        .towns
        .iter()
        .filter(|t| t.alive)
        .filter_map(|t| t.faith_id)
        .collect::<BTreeSet<_>>()
        .len() as u32;
    d.distinct_ways_of_life = ways_of_life_seen.len() as u32;
    d.sacred_city_share_pct = (sacred_city_count * 100)
        .checked_div(living_towns_count)
        .unwrap_or(0) as u8;
    d.highest_era_reached = world.highest_era() as u8;
    d.de_jure_duchies_created = world.counters.de_jure_duchies_created;
    d.de_jure_vassal_kingdoms_created = world.counters.de_jure_vassal_kingdoms_created;
    d.de_jure_drifts_completed = world.counters.de_jure_drifts_completed;
    d.de_jure_empires_cemented = world.counters.de_jure_empires_cemented;
    d.ai_traitor_revocations = world.counters.ai_traitor_revocations;
    d.personal_unions_formed = world.counters.personal_unions_formed;
    d.active_ai_schemes = world
        .schemes
        .iter()
        .filter(|s| s.active && Some(s.owner_id) != world.inhabited_person)
        .count() as u32;
    d.total_schemes_started = world.counters.total_schemes_started;
    d.sieges_fallen = world.counters.sieges_fallen;
    d.army_field_camps = world.counters.army_field_camps;
    d.army_forages = world.counters.army_forages;
    d.overseas_colonies_founded = world.counters.overseas_colonies_founded;
    d.naval_battles_fought = world.counters.naval_battles_fought;
    d.active_ships = world.ships.iter().filter(|s| s.active).count() as u32;
    d.mythic_sites_placed = world.mythic_sites.len() as u32;
    d.mythic_delves_completed = world.counters.mythic_delves_completed;
    d.mythic_artifacts_unearthed = world
        .artifacts
        .iter()
        .filter(|a| a.is_mythic || a.kind.is_mythic())
        .count() as u32;
    d.mythic_artifacts_changed_hands = world
        .artifacts
        .iter()
        .filter(|a| a.is_mythic || a.kind.is_mythic())
        .map(|a| a.times_changed_hands as u32)
        .sum();
    d.world_omens_fired = world.counters.world_omens_fired;
    d.children_of_prophecy = world
        .people
        .iter()
        .filter(|p| p.child_of_prophecy)
        .count() as u32;
    d.bloodlines_founded = world.bloodlines.len() as u32;
    d.peacetime_gatherings_held = world.counters.peacetime_gatherings_held;
    d.milestones_unlocked = world.milestones_count();
    d.higher_gear_battles = world.counters.higher_gear_battles;
    d.higher_gear_wins = world.counters.higher_gear_wins;
    d.route_failure_rate_pct = (world.topology.route_cache.failed_searches * 100)
        .checked_div(world.topology.route_cache.total_searches)
        .map_or(0, |v| v.min(100) as u8);
    d.alliance_calls_honoured = world.counters.alliance_calls_honoured;
    d.allied_armies_fought = world.counters.allied_armies_fought;
    d.allied_siege_reliefs = world.counters.allied_siege_reliefs;
    d.intra_realm_relief_shipments = world.counters.intra_realm_relief_shipments;
    d.crown_infra_grants = world.counters.crown_infra_grants;
    d.new_world_intra_colony_trades = world.counters.new_world_intra_colony_trades;
    d.archipelago_colonies_by_y100 = world.counters.archipelago_colonies_by_y100;
    d.higher_power_battles = world.counters.higher_power_battles;
    d.higher_power_wins = world.counters.higher_power_wins;
    d.higher_power_win_rate = if d.higher_power_battles > 0 {
        (d.higher_power_wins as f32) / (d.higher_power_battles as f32)
    } else {
        0.0
    };
    d.independent_newly_founded_colony = world.counters.independent_newly_founded_colony;
    d.iron_producer_no_iron_bug = world.counters.iron_producer_no_iron_bug;
    d.late_first_field_spam = world.counters.late_first_field_spam;
    d.besieged_or_revolting_towns_booming = world.counters.besieged_or_revolting_towns_booming;
    d.indebted_town_booming = world.counters.indebted_town_booming;
    d.sovereign_loans_issued = world.counters.sovereign_loans_issued;
    d.debt_defaults_or_foreclosures = world.counters.debt_defaults_or_foreclosures;
    d.estate_buyouts = world.counters.estate_buyouts;
    d.land_concentration_revolts = world.counters.land_concentration_revolts;
    d.supply_starved_gear_degrades = world.counters.supply_starved_gear_degrades;
    d.resource_or_chokepoint_wars = world.counters.resource_or_chokepoint_wars;
    d.route_linked_bandits_and_pirates = world.counters.route_linked_bandits_and_pirates;
    d.cobblestone_roads_upgraded = world.counters.cobblestone_roads_upgraded;
    d.transit_tolls_collected = world.counters.transit_tolls_collected;
    d.delayed_overseas_news_delivered = world.counters.delayed_overseas_news_delivered;
    d.rumor_leads_generated = world.counters.rumor_leads_generated;
    d.ships_built = world.counters.ships_built;
    d.ships_sunk_or_captured = world.counters.ships_sunk_or_captured;
    d.commerce_raids_at_sea = world.counters.commerce_raids_at_sea;
    d.forward_outposts_founded = world.counters.forward_outposts_founded;
    d.colonial_autonomy_revolts = world.counters.colonial_autonomy_revolts;
    d.three_pillar_battles = world.counters.three_pillar_battles;
    d.ransoms_paid = world.counters.ransoms_paid;
    d.personality_macro_events = world.counters.personality_macro_events;
    d.mid_game_regime_shifts = world.counters.mid_game_regime_shifts;
    d.claimant_wars_fought = world.counters.claimant_wars_fought;
    d.liberty_faction_demands = world.counters.liberty_faction_demands;
    d.regency_events_or_coups = world.counters.regency_events_or_coups;
    d.vassal_border_wars = world.counters.vassal_border_wars;
    d.mercenary_mutinies = world.counters.mercenary_mutinies;
    d.refugee_tech_transfers = world.counters.refugee_tech_transfers;
    d.puritan_reformations = world.counters.puritan_reformations;
    d.border_syncretisms = world.counters.border_syncretisms;

    // v5 Sprint 31-32 invariants
    d.physical_first_contacts = world.counters.physical_first_contacts;
    d.fake_teleported_contacts = world.counters.fake_teleported_contacts;
    d.insult_card_spam = world.counters.insult_card_spam_events;

    // 1. noble_land_without_fields: no town with 0 FarmPlots or lacking Agriculture may have noble FarmPlot estates
    for tw in &world.towns {
        if !tw.alive {
            continue;
        }
        let has_ag = tw.known_techs.contains(&TechId::Agriculture);
        let farm_count = tw
            .buildings
            .iter()
            .filter(|bid| {
                world
                    .buildings
                    .get(bid.index())
                    .is_some_and(|b| b.kind == BuildingKind::FarmPlot && b.abandoned_years == 0)
            })
            .count();
        if farm_count == 0 || !has_ag {
            let bad_estates = tw
                .properties
                .iter()
                .filter(|pid| {
                    world.properties.get(pid.index()).is_some_and(|pr| {
                        pr.is_noble_estate && pr.kind == BuildingKind::FarmPlot
                    })
                })
                .count() as u32;
            d.noble_land_without_fields = d.noble_land_without_fields.saturating_add(bad_estates);
        }
    }

    // 2. lingering_battle_anims: war/siege VFX must not persist when wars/sieges are inactive or ttl == 0
    // (short-lived raid/bandit/nomad skirmishes with ttl > 0 are legitimate peacetime scenes)
    let any_siege = world.towns.iter().any(|t| t.alive && t.under_siege.is_some());
    for sc in &world.active_scenes {
        let is_combat = matches!(
            sc.kind,
            VisualSceneKind::FieldClash | VisualSceneKind::SiegeAssault
        );
        let is_non_war_skirmish = sc.kind == VisualSceneKind::FieldClash && {
            let low = sc.label.to_ascii_lowercase();
            low.contains("raid") || low.contains("bandit") || low.contains("nomad")
        };
        if is_combat
            && (sc.ttl_subticks == 0
                || (!is_non_war_skirmish && world.active_wars.is_empty() && !any_siege))
        {
            d.lingering_battle_anims = d.lingering_battle_anims.saturating_add(1);
        }
    }

    // 3. duplicate_or_malformed_realm_names: unique clean names, no parenthetical duplicates or doubled prefixes
    let mut seen_realm_names: BTreeSet<String> = BTreeSet::new();
    for title in &world.titles {
        if title.dissolved_year.is_some() || title.de_facto_liege.is_some() {
            continue;
        }
        let nm = title.name.trim();
        let malformed = nm.contains(" (")
            || nm.contains("Kingdom of Kingdom")
            || nm.contains("Duchy of Duchy")
            || nm.contains("Empire of Empire")
            || nm.contains("Barony of Barony");
        if malformed || !seen_realm_names.insert(nm.to_string()) {
            d.duplicate_or_malformed_realm_names =
                d.duplicate_or_malformed_realm_names.saturating_add(1);
        }
    }

    // 4. contradictory_bloc_nature: bloc >= 65% for >= 6 years must not sit in contradictory gov form
    for tw in &world.towns {
        if !tw.alive || tw.bloc_dominance_years < 6 {
            continue;
        }
        let Some(top_r) = crate::titles::town_top_realm(world, tw.id) else {
            continue;
        };
        if crate::titles::realm_capital_town(world, top_r) != Some(tw.id) {
            continue;
        }
        let Some(gov) = world.title(top_r).map(|t| t.government) else {
            continue;
        };
        let b = tw.power_blocs;
        let bad = (b.nobility >= 65 && gov == GovernmentForm::FreeCharteredCity)
            || (b.burghers >= 65 && gov == GovernmentForm::TribalChiefdom)
            || (b.clergy >= 65 && matches!(gov, GovernmentForm::MaritimeRepublic | GovernmentForm::TribalChiefdom));
        if bad {
            d.contradictory_bloc_nature = d.contradictory_bloc_nature.saturating_add(1);
        }
    }

    // --- v6 Hard Forbidden Checks (ALL MUST == 0!) ---
    // 1. Outbound active caravans must carry real cargo (`amount > 0`)
    for car in &world.caravans {
        if car.active && !car.returning && car.amount == 0 {
            d.zero_cargo_outbound_caravans = d.zero_cargo_outbound_caravans.saturating_add(1);
        }
    }
    // 2. Active LandlessCamps must have >= 2 living members AND sit strictly outside towns and off roads
    for camp in &world.camps {
        if !camp.active {
            continue;
        }
        let living_members = camp
            .members
            .iter()
            .filter(|&&pid| world.person(pid).is_some_and(|p| p.alive))
            .count();
        if living_members < 2 {
            d.one_member_camps = d.one_member_camps.saturating_add(1);
        }
        let near_town = world.towns.iter().any(|t| {
            if !t.alive {
                return false;
            }
            let wall_r = t
                .wall_tiles
                .iter()
                .map(|&(wx, wy)| wx.abs_diff(t.center.0).max(wy.abs_diff(t.center.1)))
                .max()
                .unwrap_or(0);
            let min_r = wall_r.saturating_add(1).max(5);
            t.center.0.abs_diff(camp.tile.0).max(t.center.1.abs_diff(camp.tile.1)) < min_r
        });
        let tile = world.tile(camp.tile.0, camp.tile.1);
        if near_town || tile.building.is_some() || tile.road != RoadTier::None {
            d.camp_inside_town_or_on_road = d.camp_inside_town_or_on_road.saturating_add(1);
        }
    }
    // 3. Living Outlaws must NEVER sit calmly as InTown villagers inside a settlement
    for p in &world.people {
        if p.alive
            && matches!(
                p.role,
                SocialRole::Outcast {
                    kind: OutcastKind::Outlaw
                }
            )
            && matches!(p.activity, ActivityMode::InTown { .. })
        {
            d.outlaw_inside_town = d.outlaw_inside_town.saturating_add(1);
        }
    }
    // 4. Walls must NEVER be placed on top of Mythic Sites
    for tile in &world.tiles {
        if tile.wall != WallKind::None && tile.site.is_some() {
            d.wall_on_mythic_site = d.wall_on_mythic_site.saturating_add(1);
        }
    }

    // --- v7 Hard Forbidden Checks (ALL MUST == 0!) ---
    d.inland_colonies_founded = world.counters.inland_colonies_founded;
    d.role_leaked_interactions = world.counters.role_leaked_interactions;

    // 1. Active unembarked non-besieging armies must not remain stalled for >= 16 daytime phases
    for army in &world.armies {
        if !army.active || army.embarked_ship.is_some() {
            continue;
        }
        let is_besieging = world
            .sieges
            .iter()
            .any(|s| s.besieger_army == army.id);
        if !is_besieging && army.stuck_phases >= 16 {
            d.stuck_armies = d.stuck_armies.saturating_add(1);
        }
    }

    // 2. Living towns on the same physical continent (connected across non-water tiles)
    // must share a valid non-zero walkable landmass_id (catches mountain-cage splits & stale IDs).
    let living_town_ids: Vec<(TownId, (u16, u16), u16)> = world
        .towns
        .iter()
        .filter(|t| t.alive)
        .map(|t| (t.id, t.center, t.landmass_id))
        .collect();
    if living_town_ids.len() >= 2 {
        let w = world.width as usize;
        let h = world.height as usize;
        let mut continent_id = vec![0u16; w * h];
        let mut next_cid = 0u16;
        let mut queue = std::collections::VecDeque::new();
        for &(_, (tx, ty), _) in &living_town_ids {
            if !world.in_bounds(tx as i32, ty as i32) {
                continue;
            }
            let start = world.tile_idx(tx, ty);
            if continent_id[start] != 0 {
                continue;
            }
            next_cid = next_cid.saturating_add(1);
            continent_id[start] = next_cid;
            queue.clear();
            queue.push_back((tx, ty));
            while let Some((cx, cy)) = queue.pop_front() {
                for (dx, dy) in [(-1i32, 0), (1, 0), (0, -1), (0, 1)] {
                    let nx = cx as i32 + dx;
                    let ny = cy as i32 + dy;
                    if !world.in_bounds(nx, ny) {
                        continue;
                    }
                    let nidx = world.tile_idx(nx as u16, ny as u16);
                    if continent_id[nidx] != 0 {
                        continue;
                    }
                    let nt = world.tiles[nidx];
                    let land_or_bridge = !nt.terrain.is_water()
                        || matches!(nt.bridge, BridgeMaterial::Timber | BridgeMaterial::StoneArch);
                    if land_or_bridge {
                        continent_id[nidx] = next_cid;
                        queue.push_back((nx as u16, ny as u16));
                    }
                }
            }
        }
        for i in 0..living_town_ids.len() {
            let (_a, (ax, ay), al_stored) = living_town_ids[i];
            let ac = if world.in_bounds(ax as i32, ay as i32) {
                continent_id[world.tile_idx(ax, ay)]
            } else {
                0
            };
            let al = crate::topology::nearest_walkable_tile(world, (ax, ay), 3)
                .map(|(px, py)| crate::topology::landmass_at(world, px, py))
                .unwrap_or(al_stored);
            for &(_b, (bx, by), bl_stored) in living_town_ids.iter().skip(i + 1) {
                let bc = if world.in_bounds(bx as i32, by as i32) {
                    continent_id[world.tile_idx(bx, by)]
                } else {
                    0
                };
                if ac != 0 && ac == bc {
                    let bl = crate::topology::nearest_walkable_tile(world, (bx, by), 3)
                        .map(|(px, py)| crate::topology::landmass_at(world, px, py))
                        .unwrap_or(bl_stored);
                    if al == 0 || bl == 0 || al != bl {
                        d.disconnected_same_landmass_towns =
                            d.disconnected_same_landmass_towns.saturating_add(1);
                    }
                }
            }
        }
    }

    // --- Wave 5 Hard Forbidden Checks (ALL MUST == 0!) ---
    // 1. duplicate_title_rulers: at most one living SocialRole::Ruler per TitleId, and it must match title.holder
    let mut title_ruler_counts: BTreeMap<TitleId, u32> = BTreeMap::new();
    for p in &world.people {
        if !p.alive {
            continue;
        }
        if let SocialRole::Ruler { primary_title } = p.role {
            *title_ruler_counts.entry(primary_title).or_insert(0) += 1;
            match world.title(primary_title) {
                None => {
                    d.duplicate_title_rulers = d.duplicate_title_rulers.saturating_add(1);
                }
                Some(t) => {
                    if t.dissolved_year.is_some() || t.holder != Some(p.id) {
                        d.duplicate_title_rulers = d.duplicate_title_rulers.saturating_add(1);
                    }
                }
            }
        }
    }
    for &cnt in title_ruler_counts.values() {
        if cnt > 1 {
            d.duplicate_title_rulers = d.duplicate_title_rulers.saturating_add(cnt - 1);
        }
    }

    // 2. outlaw_owned_properties: active outlaws / wilderness exiles must not retain properties in banishing town/realm
    for p in &world.people {
        if !p.alive {
            continue;
        }
        let is_outlaw = matches!(
            p.role,
            SocialRole::Outcast {
                kind: OutcastKind::Outlaw
            }
        );
        let banished_from = match p.activity {
            ActivityMode::WildernessExile { banished_from, .. } => Some(banished_from),
            _ => None,
        };
        if !is_outlaw && banished_from.is_none() {
            continue;
        }
        let banned_realm = banished_from.and_then(|bt| crate::titles::town_top_realm(world, bt));
        let mut bad_prop = false;
        if let Some(hp) = p.home_property {
            if let Some(prop) = world.properties.get(hp.index()) {
                let in_banished_scope = banished_from == Some(prop.town_id)
                    || (banned_realm.is_some()
                        && crate::titles::town_top_realm(world, prop.town_id) == banned_realm)
                    || is_outlaw;
                if in_banished_scope {
                    bad_prop = true;
                }
            } else if is_outlaw {
                bad_prop = true;
            }
        }
        if !bad_prop {
            for &pid in &p.owned_properties {
                if let Some(prop) = world.properties.get(pid.index()) {
                    let in_banished_scope = banished_from == Some(prop.town_id)
                        || (banned_realm.is_some()
                            && crate::titles::town_top_realm(world, prop.town_id) == banned_realm)
                        || is_outlaw;
                    if in_banished_scope {
                        bad_prop = true;
                        break;
                    }
                } else if is_outlaw {
                    bad_prop = true;
                    break;
                }
            }
        }
        if bad_prop {
            d.outlaw_owned_properties = d.outlaw_owned_properties.saturating_add(1);
        }
    }

    // 3. hostage_outside_captor_realm: living diplomatic hostages must physically reside in captor's realm
    for p in &world.people {
        if !p.alive {
            continue;
        }
        if let Some(captor_realm) = p.is_diplomatic_hostage_of {
            let captor_has_living_town = world.title(captor_realm).is_some_and(|t| {
                t.dissolved_year.is_none()
                    && world
                        .towns
                        .iter()
                        .any(|tw| tw.alive && crate::titles::town_top_realm(world, tw.id) == Some(captor_realm))
            });
            if captor_has_living_town {
                let in_captor_realm =
                    crate::titles::town_top_realm(world, p.home_town) == Some(captor_realm);
                let in_residents = world
                    .town(p.home_town)
                    .is_some_and(|tw| tw.alive && tw.residents.contains(&p.id));
                if !in_captor_realm || !in_residents {
                    d.hostage_outside_captor_realm =
                        d.hostage_outside_captor_realm.saturating_add(1);
                }
            }
        }
    }

    // 4. commoner_royal_alliances: no invalid/commoner-held royal alliances & no zombie betrothal entries
    for pact in &world.pacts {
        let a_valid = world
            .title(pact.realm_a)
            .is_some_and(|t| t.dissolved_year.is_none() && t.holder.is_some());
        let b_valid = world
            .title(pact.realm_b)
            .is_some_and(|t| t.dissolved_year.is_none() && t.holder.is_some());
        if pact.kind == PactKind::Alliance {
            let a_holder_ok = world
                .title(pact.realm_a)
                .and_then(|t| t.holder)
                .and_then(|h| world.person(h))
                .is_some_and(|p| p.alive && !matches!(p.role, SocialRole::Commoner { .. } | SocialRole::Child));
            let b_holder_ok = world
                .title(pact.realm_b)
                .and_then(|t| t.holder)
                .and_then(|h| world.person(h))
                .is_some_and(|p| p.alive && !matches!(p.role, SocialRole::Commoner { .. } | SocialRole::Child));
            if !a_valid || !b_valid || !a_holder_ok || !b_holder_ok {
                d.commoner_royal_alliances = d.commoner_royal_alliances.saturating_add(1);
            }
        }
    }
    for b in &world.betrothals {
        let a_linked = world
            .person(b.person_a)
            .is_some_and(|p| p.alive && p.betrothal == Some(b.id));
        let b_linked = world
            .person(b.person_b)
            .is_some_and(|p| p.alive && p.betrothal == Some(b.id));
        if !a_linked || !b_linked {
            d.commoner_royal_alliances = d.commoner_royal_alliances.saturating_add(1);
        }
    }

    // --- Wave 6 Hard Forbidden Checks (ALL MUST == 0!) ---
    // ruler_living_outside_ruled_realm: living rulers must have `home_town` inside their ruled title/top realm
    // (temporary travel/army visits via `activity` are permitted).
    for p in &world.people {
        if !p.alive {
            continue;
        }
        if let SocialRole::Ruler { primary_title } = p.role {
            let Some(title) = world.title(primary_title) else {
                continue;
            };
            if title.dissolved_year.is_some() || title.holder != Some(p.id) {
                continue;
            }
            let ruled_top = crate::titles::top_liege(world, primary_title);
            let home_top = crate::titles::town_top_realm(world, p.home_town);
            let home_owned = home_top == Some(primary_title)
                || home_top == Some(ruled_top)
                || title.town_id == Some(p.home_town)
                || title.capital_town == Some(p.home_town);
            if !home_owned {
                d.ruler_living_outside_ruled_realm =
                    d.ruler_living_outside_ruled_realm.saturating_add(1);
            }
        }
    }

    // ------------------------------------------------------------------------
    // Wave 6: 16 New Forbidden Invariants (73 -> 89 total!)
    // ------------------------------------------------------------------------
    for arc in &world.story_arcs {
        if !matches!(arc.stage, ArcStage::Resolved | ArcStage::Failed)
            && (!world.people.get(arc.primary_actor.index()).is_some_and(|p| p.alive)
                || !world.towns.get(arc.town_id.index()).is_some_and(|t| t.alive))
        {
            d.dangling_arc_actor_or_town += 1;
        }
    }
    for s in &world.struggles {
        if s.region_id.index() >= world.regions.len() {
            d.dangling_struggle_or_shock_ref += 1;
        }
        for &rid in &s.participating_realms {
            if rid.index() >= world.titles.len() {
                d.dangling_struggle_or_shock_ref += 1;
            }
        }
    }
    for sh in &world.director.active_shocks {
        if let Some(tid) = sh.target_town {
            if tid.index() >= world.towns.len() {
                d.dangling_struggle_or_shock_ref += 1;
            }
        }
        if let Some(rid) = sh.target_realm {
            if rid.index() >= world.titles.len() {
                d.dangling_struggle_or_shock_ref += 1;
            }
        }
    }
    // Gold conservation check (allow 0 drift against ledger once ledger has tracked mints)
    if world.economy_ledger.total_minted_gold > 0 {
        let (circ, expected) = compute_world_gold_totals(world);
        if (circ as i64 - expected).unsigned_abs() > 0 {
            d.gold_conservation_drift += 1;
        }
    }
    for p in &world.people {
        if let Some(bank) = &p.memory_bank {
            if bank.personal.len() > 6 || bank.world.len() > 6 {
                d.memory_bank_slot_overflow += 1;
            }
        }
    }
    for lm in &world.landmarks {
        if world.in_bounds(lm.tile.0 as i32, lm.tile.1 as i32) {
            let tile = world.tile(lm.tile.0, lm.tile.1);
            if tile.site.is_some() || tile.wall != WallKind::None {
                d.landmark_mythic_or_wall_overlap += 1;
            }
        }
    }
    if world.stu_tracker.turning_point_count != world.stu_tracker.seen_bits.count_ones() {
        d.stu_tracker_count_desync += 1;
    }
    for play in &world.diplomatic_plays {
        if !play.resolved
            && (play.initiator_realm.index() >= world.titles.len()
                || play.target_realm.index() >= world.titles.len())
        {
            d.dangling_play_or_domicile_ref += 1;
        }
    }
    for dom in &world.domiciles {
        if dom.active
            && (dom.leader_id.index() >= world.people.len()
                || dom.members.iter().any(|m| m.index() >= world.people.len()))
        {
            d.dangling_play_or_domicile_ref += 1;
        }
        if !dom.active && dom.treasury > 0 {
            d.domicile_gold_conservation += 1;
        }
    }
    for tp in &world.trade_posts {
        if tp.active {
            let ok_town = world.town(tp.host_town).is_some_and(|t| t.alive);
            if !ok_town {
                d.trade_post_landlocked_or_ruined += 1;
            }
        }
    }
    for w in world.timelapse_frames.windows(2) {
        if w[1].year < w[0].year {
            d.timelapse_frame_monotonic += 1;
        }
    }
    // Additional 6 Wave 6 invariants (all 89 checks live!)
    for f in &world.faiths {
        let has_crusade = f.precepts.contains(&FaithPrecept::CrusadingZeal);
        let has_silent = f.precepts.contains(&FaithPrecept::SilentContemplation);
        let has_puritan = f.precepts.contains(&FaithPrecept::PuritanAusterity);
        let has_merch = f.precepts.contains(&FaithPrecept::SacredMerchants);
        if (has_crusade && has_silent) || (has_puritan && has_merch) {
            d.biome_cap_or_precept_contradiction += 1;
        }
    }
    for eco in &world.tile_ecology {
        if eco.forest_scar > 100 || eco.soil_scar > 100 || eco.ash_cover > 100 {
            d.ore_reserve_underflow_or_negative_scar += 1;
        }
    }
    for a in &world.armies {
        if a.active
            && world
                .title(a.realm_id)
                .is_some_and(|t| t.dissolved_year.is_some())
        {
            d.fracture_orphaned_vassal_or_army += 1;
        }
    }
    for t in &world.titles {
        if t.dissolved_year.is_none() {
            if let Some(lid) = t.de_facto_liege {
                if world
                    .title(lid)
                    .is_some_and(|lt| lt.dissolved_year.is_some())
                {
                    d.fracture_orphaned_vassal_or_army += 1;
                }
            }
        }
    }
    for p in &world.people {
        if p.alive
            && matches!(p.activity, ActivityMode::InFieldMission { .. })
            && !is_walkable_tile(world, p.tile)
        {
            d.refugee_or_defector_water_walking += 1;
        }
    }
    for t in &world.towns {
        if t.alive && t.is_exclave && !t.has_ocean_access && t.years_isolated_from_core > 25 {
            d.persistent_inland_exclaves += 1;
        }
    }
    d.disconnected_peace_annexation = world.counters.disconnected_peace_annexation;

    // Wave 6B: Closed-System Demographic Conservation (89 -> 91 total!)
    let living = world.people.iter().filter(|p| p.alive).count() as u32;
    let expected = world
        .initial_year0_population
        .saturating_add(world.total_births);
    if world.initial_year0_population > 0
        && (living.saturating_add(world.total_deaths) != expected
            || world.external_spawns_after_y0 > 0)
    {
        d.closed_population_violations += 1;
    }
    for band in &world.wanderer_bands {
        if band.founded_town.is_some() {
            continue;
        }
        if band.members.is_empty() || !is_walkable_tile(world, band.tile) {
            d.orphaned_wanderer_or_refugee += 1;
            continue;
        }
        for &mid in &band.members {
            if !world.people.get(mid.index()).is_some_and(|p| p.alive) {
                d.orphaned_wanderer_or_refugee += 1;
            }
        }
    }
    for p in &world.people {
        if let ActivityMode::InFieldMission { ref mission } = p.activity {
            if matches!(
                mission.kind,
                FieldMissionKind::EconomicMigrant | FieldMissionKind::RefugeeExodus
            ) && (!p.alive || !is_walkable_tile(world, p.tile))
            {
                d.orphaned_wanderer_or_refugee += 1;
            }
        }
    }

    // 92. shared_head_of_faith_or_antagonistic_traditions
    let mut seen_faith_heads: BTreeSet<PersonId> = BTreeSet::new();
    for faith in &world.faiths {
        if let Some(head) = faith.head_of_faith {
            if !seen_faith_heads.insert(head) {
                d.shared_head_of_faith_or_antagonistic_traditions += 1;
            }
        }
    }
    for culture in &world.cultures {
        for i in 0..culture.traditions.len() {
            for j in (i + 1)..culture.traditions.len() {
                if culture.traditions[i].are_antagonistic(culture.traditions[j]) {
                    d.shared_head_of_faith_or_antagonistic_traditions += 1;
                }
            }
        }
    }

    d
}

/// Computes `(circulating_gold, expected_net_minted)` across every coin holder in the world (`E-1`).
pub fn compute_world_gold_totals(world: &SimWorld) -> (u64, i64) {
    let town_g: u64 = world
        .towns
        .iter()
        .map(|t| t.treasury as u64 + t.rebel_war_chest as u64)
        .sum();
    let person_g: u64 = world.people.iter().map(|p| p.wealth as u64).sum();
    let guild_g: u64 = world.guilds.iter().map(|g| g.treasury as u64).sum();
    let order_g: u64 = world.orders.iter().map(|o| o.treasury as u64).sum();
    let camp_g: u64 = world
        .camps
        .iter()
        .filter(|c| c.active)
        .map(|c| c.treasury as u64)
        .sum();
    let dom_g: u64 = world
        .domiciles
        .iter()
        .filter(|d| d.active)
        .map(|d| d.treasury as u64)
        .sum();
    let car_g: u64 = world
        .caravans
        .iter()
        .filter(|c| c.active)
        .map(|c| c.gold_carried as u64)
        .sum();
    let faith_g: u64 = world
        .economy_ledger
        .faith_treasuries
        .values()
        .map(|&v| v as u64)
        .sum();
    let ruin_g: u64 = world.ruins.iter().map(|r| r.buried_gold as u64).sum();
    let circulating =
        town_g + person_g + guild_g + order_g + camp_g + dom_g + car_g + faith_g + ruin_g;
    let net_minted =
        (world.economy_ledger.total_minted_gold as i64) - (world.economy_ledger.total_destroyed_gold as i64);
    (circulating, net_minted)
}

/// Formats a concise multi-line audit report listing any non-zero forbidden counters + liveness summary.
pub fn format_diagnostics_report(d: &SimDiagnostics) -> String {
    let mut lines = Vec::new();
    let checks: [(&str, u32); 92] = [
        ("water_walking_entities", d.water_walking_entities),
        ("ships_blocked_by_islands", d.ships_blocked_by_islands),
        ("landlocked_trade_ports", d.landlocked_trade_ports),
        ("puddle_fishing_camps", d.puddle_fishing_camps),
        ("in_field_walk_home_aborts", d.in_field_walk_home_aborts),
        ("siege_breaches_by_civilians", d.siege_breaches_by_civilians),
        ("stone_walls_without_masonry", d.stone_walls_without_masonry),
        ("unresearched_market_buildings", d.unresearched_market_buildings),
        ("unknown_cross_town_leaks", d.unknown_cross_town_leaks),
        ("wrong_known_world_denominator", d.wrong_known_world_denominator),
        ("early_archetypes_before_y20", d.early_archetypes_before_y20),
        ("close_or_young_divergences", d.close_or_young_divergences),
        ("nameless_entities_or_cultures", d.nameless_entities_or_cultures),
        ("duplicate_hybrid_traditions", d.duplicate_hybrid_traditions),
        (
            "colony_dumped_while_empty_islands_exist",
            d.colony_dumped_while_empty_islands_exist,
        ),
        (
            "overseas_colony_zero_tech_or_no_pier",
            d.overseas_colony_zero_tech_or_no_pier,
        ),
        ("amphibious_landed_inside_walls", d.amphibious_landed_inside_walls),
        (
            "amphibious_siege_without_blockade",
            d.amphibious_siege_without_blockade,
        ),
        ("decorative_only_mythic_sites", d.decorative_only_mythic_sites),
        ("duplicate_mythic_artifacts", d.duplicate_mythic_artifacts),
        ("living_ashes_relics", d.living_ashes_relics),
        ("imprisoned_own_faith_leader", d.imprisoned_own_faith_leader),
        (
            "self_vassal_or_stale_vassal_king_titles",
            d.self_vassal_or_stale_vassal_king_titles,
        ),
        (
            "crown_domain_and_vassal_conflict",
            d.crown_domain_and_vassal_conflict,
        ),
        ("archon_or_ruler_misclassified_bar", d.archon_or_ruler_misclassified_bar),
        (
            "ruler_or_priest_doing_tenant_labor",
            d.ruler_or_priest_doing_tenant_labor,
        ),
        ("exiled_inside_banishing_town", d.exiled_inside_banishing_town),
        (
            "boom_during_crisis_or_wrong_econ_cause",
            d.boom_during_crisis_or_wrong_econ_cause,
        ),
        (
            "war_score_desync_truce_overlap_or_revolt_12yr",
            d.war_score_desync_truce_overlap_or_revolt_12yr,
        ),
        (
            "contradictory_era_gear_milestone_step_or_weather",
            d.contradictory_era_gear_milestone_step_or_weather,
        ),
        (
            "post_load_state_or_metadata_mismatch",
            d.post_load_state_or_metadata_mismatch,
        ),
        ("orphaned_dangling_ids", d.orphaned_dangling_ids),
        ("headless_realms", d.headless_realms),
        ("dual_capital_rulers", d.dual_capital_rulers),
        ("multi_faction_members", d.multi_faction_members),
        ("child_illegal_actions", d.child_illegal_actions),
        ("bloodless_conquest_adventures", d.bloodless_conquest_adventures),
        ("truce_violations", d.truce_violations),
        ("slain_and_captured_same_person", d.slain_and_captured_same_person),
        ("bloodless_battle_logs", d.bloodless_battle_logs),
        ("zero_convert_chronicle_spam", d.zero_convert_chronicle_spam),
        (
            "uninitialized_year1_zero_pop_towns",
            d.uninitialized_year1_zero_pop_towns,
        ),
        ("illegal_town_independence", d.illegal_town_independence),
        ("war_score_100_snapback", d.war_score_100_snapback),
        ("siege_without_active_war", d.siege_without_active_war),
        ("adult_under_child_regent", d.adult_under_child_regent),
        ("traitor_remains_heir", d.traitor_remains_heir),
        ("peace_driver_while_at_war", d.peace_driver_while_at_war),
        ("vassal_foreign_war_drift", d.vassal_foreign_war_drift),
        (
            "independent_newly_founded_colony",
            d.independent_newly_founded_colony,
        ),
        ("iron_producer_no_iron_bug", d.iron_producer_no_iron_bug),
        ("late_first_field_spam", d.late_first_field_spam),
        (
            "besieged_or_revolting_towns_booming",
            d.besieged_or_revolting_towns_booming,
        ),
        ("indebted_town_booming", d.indebted_town_booming),
        ("noble_land_without_fields", d.noble_land_without_fields),
        ("lingering_battle_anims", d.lingering_battle_anims),
        (
            "duplicate_or_malformed_realm_names",
            d.duplicate_or_malformed_realm_names,
        ),
        ("contradictory_bloc_nature", d.contradictory_bloc_nature),
        ("insult_card_spam", d.insult_card_spam),
        ("fake_teleported_contacts", d.fake_teleported_contacts),
        (
            "zero_cargo_outbound_caravans",
            d.zero_cargo_outbound_caravans,
        ),
        ("one_member_camps", d.one_member_camps),
        (
            "camp_inside_town_or_on_road",
            d.camp_inside_town_or_on_road,
        ),
        ("outlaw_inside_town", d.outlaw_inside_town),
        ("wall_on_mythic_site", d.wall_on_mythic_site),
        ("stuck_armies", d.stuck_armies),
        (
            "disconnected_same_landmass_towns",
            d.disconnected_same_landmass_towns,
        ),
        ("role_leaked_interactions", d.role_leaked_interactions),
        ("duplicate_title_rulers", d.duplicate_title_rulers),
        ("outlaw_owned_properties", d.outlaw_owned_properties),
        ("hostage_outside_captor_realm", d.hostage_outside_captor_realm),
        ("commoner_royal_alliances", d.commoner_royal_alliances),
        ("ruler_living_outside_ruled_realm", d.ruler_living_outside_ruled_realm),
        ("dangling_arc_actor_or_town", d.dangling_arc_actor_or_town),
        ("dangling_struggle_or_shock_ref", d.dangling_struggle_or_shock_ref),
        ("gold_conservation_drift", d.gold_conservation_drift),
        ("memory_bank_slot_overflow", d.memory_bank_slot_overflow),
        ("landmark_mythic_or_wall_overlap", d.landmark_mythic_or_wall_overlap),
        ("biome_cap_or_precept_contradiction", d.biome_cap_or_precept_contradiction),
        ("ore_reserve_underflow_or_negative_scar", d.ore_reserve_underflow_or_negative_scar),
        ("fracture_orphaned_vassal_or_army", d.fracture_orphaned_vassal_or_army),
        ("refugee_or_defector_water_walking", d.refugee_or_defector_water_walking),
        ("stu_tracker_count_desync", d.stu_tracker_count_desync),
        ("dangling_play_or_domicile_ref", d.dangling_play_or_domicile_ref),
        ("domicile_gold_conservation", d.domicile_gold_conservation),
        ("trade_post_landlocked_or_ruined", d.trade_post_landlocked_or_ruined),
        ("timelapse_frame_monotonic", d.timelapse_frame_monotonic),
        ("persistent_inland_exclaves", d.persistent_inland_exclaves),
        ("disconnected_peace_annexation", d.disconnected_peace_annexation),
        ("closed_population_violations", d.closed_population_violations),
        ("orphaned_wanderer_or_refugee", d.orphaned_wanderer_or_refugee),
        (
            "shared_head_of_faith_or_antagonistic_traditions",
            d.shared_head_of_faith_or_antagonistic_traditions,
        ),
    ];

    lines.push(format!(
        "Total forbidden violations (across {} invariants): {}",
        checks.len(),
        d.total_forbidden_violations()
    ));
    for (name, val) in checks {
        if val > 0 {
            lines.push(format!("  FAIL {}: {}", name, val));
        }
    }
    lines.push(format!(
        "Liveness: pop={} towns={} ruins={} cultures={} (start={}) faiths={} ways={} (sacred={}%)",
        d.living_population,
        d.living_towns,
        d.historical_ruins,
        d.living_cultures,
        d.starting_ancestral_cultures,
        d.living_faiths,
        d.distinct_ways_of_life,
        d.sacred_city_share_pct
    ));
    lines.push(format!(
        "History/War/Sea: era={} milestones={}/7 duchies={} empires={} revocations={} PUs={} schemes={}/{} sieges={} camps={} forages={} colonies={} (inland={}) naval={} ships={}",
        d.highest_era_reached,
        d.milestones_unlocked,
        d.de_jure_duchies_created,
        d.de_jure_empires_cemented,
        d.ai_traitor_revocations,
        d.personal_unions_formed,
        d.active_ai_schemes,
        d.total_schemes_started,
        d.sieges_fallen,
        d.army_field_camps,
        d.army_forages,
        d.overseas_colonies_founded,
        d.inland_colonies_founded,
        d.naval_battles_fought,
        d.active_ships
    ));
    lines.push(format!(
        "Allies/Empire: calls={} allied_fights={} reliefs={} intra_relief={} infra_grants={} nw_trades={} arch_y100={} hi_power_wr={:.1}% ({}/{})",
        d.alliance_calls_honoured,
        d.allied_armies_fought,
        d.allied_siege_reliefs,
        d.intra_realm_relief_shipments,
        d.crown_infra_grants,
        d.new_world_intra_colony_trades,
        d.archipelago_colonies_by_y100,
        d.higher_power_win_rate * 100.0,
        d.higher_power_wins,
        d.higher_power_battles
    ));
    lines.push(format!(
        "Mystic/Gear: sites={} delves={} mythic_arts={} (changed={}) omens={} prophecy={} bloodlines={} gatherings={} gear_wins={}/{} route_fail={}%",
        d.mythic_sites_placed,
        d.mythic_delves_completed,
        d.mythic_artifacts_unearthed,
        d.mythic_artifacts_changed_hands,
        d.world_omens_fired,
        d.children_of_prophecy,
        d.bloodlines_founded,
        d.peacetime_gatherings_held,
        d.higher_gear_wins,
        d.higher_gear_battles,
        d.route_failure_rate_pct
    ));
    lines.join("\n")
}

// ============================================================================
// Geometry & String Audit Helpers
// ============================================================================

fn is_nameless(s: &str) -> bool {
    let t = s.trim();
    t.is_empty()
        || t.eq_ignore_ascii_case("nameless")
        || t.eq_ignore_ascii_case("unknown")
        || t.eq_ignore_ascii_case("unnamed")
}

fn is_walkable_tile(world: &SimWorld, (x, y): (u16, u16)) -> bool {
    if !world.in_bounds(x as i32, y as i32) {
        return false;
    }
    let tile = world.tile(x, y);
    tile.terrain.is_walkable_land()
        || matches!(tile.bridge, BridgeMaterial::Timber | BridgeMaterial::StoneArch)
}

fn is_navigable_water_tile(world: &SimWorld, (x, y): (u16, u16)) -> bool {
    if !world.in_bounds(x as i32, y as i32) {
        return false;
    }
    let tile = world.tile(x, y);
    tile.terrain.is_navigable_sea() || tile.terrain.is_water()
}

fn has_ocean_within_radius(world: &SimWorld, (cx, cy): (u16, u16), radius: i32) -> bool {
    let min_x = (cx as i32 - radius).max(0) as u16;
    let max_x = (cx as i32 + radius).min(world.width.saturating_sub(1) as i32) as u16;
    let min_y = (cy as i32 - radius).max(0) as u16;
    let max_y = (cy as i32 + radius).min(world.height.saturating_sub(1) as i32) as u16;
    for y in min_y..=max_y {
        for x in min_x..=max_x {
            let idx = world.tile_idx(x, y);
            let wb = world.topology.water_body_id.get(idx).copied().unwrap_or(0) as usize;
            if wb > 0 && world.topology.is_ocean.get(wb).copied().unwrap_or(false) {
                return true;
            }
        }
    }
    false
}

fn has_fishing_water_within_radius(world: &SimWorld, (cx, cy): (u16, u16), radius: i32) -> bool {
    let min_x = (cx as i32 - radius).max(0) as u16;
    let max_x = (cx as i32 + radius).min(world.width.saturating_sub(1) as i32) as u16;
    let min_y = (cy as i32 - radius).max(0) as u16;
    let max_y = (cy as i32 + radius).min(world.height.saturating_sub(1) as i32) as u16;
    for y in min_y..=max_y {
        for x in min_x..=max_x {
            let tile = world.tile(x, y);
            if tile.terrain == TerrainKind::River {
                return true;
            }
            let idx = world.tile_idx(x, y);
            let wb = world.topology.water_body_id.get(idx).copied().unwrap_or(0) as usize;
            if wb > 0 {
                let ocean = world.topology.is_ocean.get(wb).copied().unwrap_or(false);
                let lake_or_river = world
                    .topology
                    .is_lake_or_river
                    .get(wb)
                    .copied()
                    .unwrap_or(false);
                if ocean || lake_or_river {
                    return true;
                }
            }
        }
    }
    false
}
