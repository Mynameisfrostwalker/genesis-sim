//! Causal Chronicle (`sparked_by` / `led_to`), Named Wars & Historical Ages, Character Epitaphs,
//! Peacetime Gatherings (Grand Fairs, Tournaments, Pilgrimages), Monotonic 7-Bit Milestones,
//! and Auto-Slow alert matching.
//! Owned in Wave 2B by `sim-war-mystic`.

use crate::id::{ChronicleId, GatheringId, PersonId, TitleId, TownId};
use crate::types::{
    text, ActivityMode, AutoSlowAlert, AutoSlowFilter, BuildingKind, ChronicleCategory,
    ChronicleEntry, ClimateCycle, DeathCause, Era, FoundingOrigin, GatheringKind, GreatWorkKind,
    NamedAge, PeacetimeGathering, SettlementStage, TechId, TitleTier, WarType,
};
use crate::world::SimWorld;

/// Seasonal peacetime gatherings (Grand Market Fairs, Knightly Tournaments, Holy Pilgrimages),
/// wandering bards/scholars/artisans, and monotonic milestone checks.
pub fn step_season_gatherings_and_milestones(world: &mut SimWorld) {
    update_milestones(world);

    // Peacetime gatherings occur in Spring, Summer, or Autumn in prosperous, peaceful towns.
    if world.clock.season != crate::types::Season::Winter {
        maybe_host_peacetime_gathering(world);
    }

    // Wandering bards, scholars, and master artisans circulate between known peaceful towns.
    maybe_wandering_visitor(world);
}

/// Annual Named Age transitions, systemic crises, and monotonic milestone checks.
/// (Epitaphs are generated strictly at death time.)
pub fn step_year_history(world: &mut SimWorld) {
    update_milestones(world);
    evaluate_named_age_transition(world);
    crate::climate::maybe_trigger_systemic_crisis(world);
    // Final end-of-year title/ruler reconciliation after `buildings::step_year_ecology_and_ruins`
    // and `mystic::step_year_mystic` so ruined towns or late-year title changes never leave
    // `duplicate_title_rulers` or `ruler_living_outside_ruled_realm`!
    crate::titles::reconcile_all_titles(world);
}

/// Monotonically updates the 7-bit `SimWorld::milestones` array (never decrements!).
///
/// Bits:
/// - 0: First Stone Walls
/// - 1: First Kingdom Crowned
/// - 2: First Overseas Colony Founded
/// - 3: First Mythic Artifact Unearthed
/// - 4: First Era III Metropolis (or Era III City)
/// - 5: First Grand Cathedral or Grand Monument
/// - 6: First Empire or Era IV Dawn
pub fn update_milestones(world: &mut SimWorld) {
    // O(active_field_travelers) end-of-day Outlaw & WildernessExile property hygiene (`outlaw_owned_properties == 0`):
    // avoids scanning all living people every day (full sweep + hostage reconciliation run in `reconcile_all_titles`).
    let mut strip_outlaws: Vec<PersonId> = Vec::new();
    let mut strip_exiles: Vec<(PersonId, TownId)> = Vec::new();
    for &idx in &world.field_traveler_cache {
        let Some(p) = world.people.get(idx) else {
            continue;
        };
        if !p.alive || (p.home_property.is_none() && p.owned_properties.is_empty()) {
            continue;
        }
        if matches!(
            p.role,
            crate::types::SocialRole::Outcast {
                kind: crate::types::OutcastKind::Outlaw
            }
        ) {
            strip_outlaws.push(p.id);
        } else if let crate::types::ActivityMode::WildernessExile { banished_from, .. } = p.activity
        {
            strip_exiles.push((p.id, banished_from));
        }
    }
    for oid in strip_outlaws {
        crate::politics::strip_outlaw_properties(world, oid);
    }
    for (eid, bt) in strip_exiles {
        crate::travel::enforce_exile_integrity_for_person(world, eid, bt);
    }

    if world.milestones.iter().all(|&b| b) {
        update_28_milestone_records(world);
        return; // Fast path once all 7 legacy milestones are unlocked
    }
    let m0 = !world.milestones[0] && world.towns.iter().any(|t| t.alive && t.wall_tier >= 2);
    let m1 = !world.milestones[1]
        && world
            .titles
            .iter()
            .any(|t| t.dissolved_year.is_none() && t.tier >= TitleTier::Kingdom);
    let m2 = !world.milestones[2]
        && (world.counters.overseas_colonies_founded > 0
            || world
                .towns
                .iter()
                .any(|t| t.founding_origin == FoundingOrigin::OverseasColony));
    let m3 = !world.milestones[3] && world.artifacts.iter().any(|a| a.is_mythic);
    let m4 = !world.milestones[4]
        && world.towns.iter().any(|t| {
            t.alive
                && t.era >= Era::Era3
                && (t.stage >= SettlementStage::City || t.development >= 65)
        });
    let m5 = !world.milestones[5]
        && (world.towns.iter().any(|t| {
            t.completed_great_works.contains(&GreatWorkKind::GreatCathedral)
                || t.completed_great_works
                    .contains(&GreatWorkKind::GrandMonument)
        }) || world
            .buildings
            .iter()
            .any(|b| b.kind == BuildingKind::Temple && b.tier >= 4));
    let m6 = !world.milestones[6]
        && (world
            .titles
            .iter()
            .any(|t| t.dissolved_year.is_none() && t.tier == TitleTier::Empire)
            || world.towns.iter().any(|t| t.alive && t.era >= Era::Era4));

    let checks: [(usize, bool, &str, &str); 7] = [
        (
            0,
            m0,
            "Milestone: First Stone Walls Raised",
            "Master masons raised the world's first dressed-stone ramparts.",
        ),
        (
            1,
            m1,
            "Milestone: First Kingdom Crowned",
            "Regional lords swore fealty beneath a sovereign royal crown.",
        ),
        (
            2,
            m2,
            "Milestone: First Overseas Colony Founded",
            "Seafarers charted empty shores across open water and built a permanent pier.",
        ),
        (
            3,
            m3,
            "Milestone: First Mythic Artifact Unearthed",
            "A legendary relic of power emerged from ancient ground into mortal hands.",
        ),
        (
            4,
            m4,
            "Milestone: First High Medieval Metropolis",
            "A great city entered Era III with thriving guilds, stone walls, and bustling trade.",
        ),
        (
            5,
            m5,
            "Milestone: First Great Monument or Cathedral Completed",
            "Generations of builders raised a lasting wonder of stone and faith.",
        ),
        (
            6,
            m6,
            if world.highest_era() >= Era::Era4 {
                "Milestone: Dawn of Era IV"
            } else {
                "Milestone: First Empire Crowned"
            },
            if world.highest_era() >= Era::Era4 {
                "Civilisation stepped into the Renaissance and Exploration age of grand engineering."
            } else {
                "A sovereign crown united kingdoms and duchies beneath the world's first Empire."
            },
        ),
    ];

    for (idx, achieved, headline, why) in checks {
        if achieved && !world.milestones[idx] {
            world.milestones[idx] = true;
            if world.clock.year > 1 || world.clock.total_days > 0 {
                log_chronicle(
                    world,
                    ChronicleCategory::Politics,
                    true,
                    headline.to_string(),
                    why.to_string(),
                    None,
                    None,
                    Vec::new(),
                    None,
                );
            }
        }
    }

    update_28_milestone_records(world);
}

/// Monotonically records unlocked Wave 6 tiered `MilestoneRecord`s (`MilestoneKind::ALL`, 28 total).
fn update_28_milestone_records(world: &mut SimWorld) {
    use crate::types::{MilestoneKind, MilestoneRecord};
    if world.milestone_records.len() >= MilestoneKind::ALL.len() {
        return;
    }
    let year = world.clock.year;
    let has = |k: MilestoneKind, recs: &[MilestoneRecord]| recs.iter().any(|r| r.kind == k);
    let alive_pop = world.people.iter().filter(|p| p.alive).count();
    let max_era = world.highest_era();

    let candidates: [(MilestoneKind, bool, &str); 20] = [
        (
            MilestoneKind::FirstHearth,
            world.towns.iter().any(|t| t.alive),
            "The first permanent hearth was kindled.",
        ),
        (
            MilestoneKind::FirstFarm,
            world
                .buildings
                .iter()
                .any(|b| b.kind == BuildingKind::FarmPlot),
            "The first cultivated fields were ploughed.",
        ),
        (
            MilestoneKind::FirstPier,
            world.towns.iter().any(|t| t.alive && t.dock_tier >= 1),
            "The first harbour pier opened the sea lanes.",
        ),
        (
            MilestoneKind::FirstContact,
            world.counters.physical_first_contacts > 0
                || world.towns.iter().any(|t| !t.known_towns.is_empty()),
            "Scouts established first contact between distant settlements.",
        ),
        (
            MilestoneKind::FirstGuild,
            !world.guilds.is_empty(),
            "Burghers chartered the world's first trade guild.",
        ),
        (
            MilestoneKind::FirstDuchy,
            world
                .titles
                .iter()
                .any(|t| t.dissolved_year.is_none() && t.tier >= TitleTier::Duchy),
            "A regional lord elevated their demesne into a Duchy.",
        ),
        (
            MilestoneKind::FirstKingdom,
            world.milestones[1],
            "Regional lords swore fealty beneath a royal crown.",
        ),
        (
            MilestoneKind::FirstEmpire,
            world
                .titles
                .iter()
                .any(|t| t.dissolved_year.is_none() && t.tier == TitleTier::Empire),
            "An imperial crown united kingdoms beneath a single sovereign.",
        ),
        (
            MilestoneKind::GreatCathedralBuilt,
            world.milestones[5],
            "Generations raised a Great Cathedral or Monument.",
        ),
        (
            MilestoneKind::FirstOverseasColony,
            world.milestones[2],
            "Seafarers planted the first overseas colony.",
        ),
        (
            MilestoneKind::FirstInlandColony,
            world.counters.inland_colonies_founded > 0,
            "Pioneers established a permanent inland frontier settlement.",
        ),
        (
            MilestoneKind::ThousandSouls,
            alive_pop >= 1000,
            "World population surpassed one thousand living souls.",
        ),
        (
            MilestoneKind::TwoThousandSouls,
            alive_pop >= 2000,
            "World population surpassed two thousand living souls.",
        ),
        (
            MilestoneKind::EraThreeReached,
            max_era >= Era::Era3,
            "Civilisation entered the High Medieval Era III.",
        ),
        (
            MilestoneKind::EraFourReached,
            max_era >= Era::Era4,
            "Civilisation dawned into Era IV.",
        ),
        (
            MilestoneKind::EraFiveReached,
            max_era >= Era::Era5,
            "Civilisation entered Era V.",
        ),
        (
            MilestoneKind::EraSixReached,
            max_era >= Era::Era6,
            "Civilisation reached the Enlightenment Era VI.",
        ),
        (
            MilestoneKind::FirstTradeLeague,
            world
                .pacts
                .iter()
                .any(|p| p.kind == crate::types::PactKind::TradeCharter),
            "Merchant realms signed the first Trade Charter.",
        ),
        (
            MilestoneKind::MasterworkHoard,
            world.artifacts.len() >= 5,
            "Five or more legendary artifacts circulated in the known world.",
        ),
        (
            MilestoneKind::ThousandYears,
            year >= 1000,
            "A full millennium of recorded history endured.",
        ),
    ];

    for (kind, unlocked, desc) in candidates {
        if unlocked && !has(kind, &world.milestone_records) {
            world.milestone_records.push(MilestoneRecord {
                kind,
                unlocked_year: year,
                description: desc.to_string(),
            });
        }
    }
}

/// Appends a causal entry to `SimWorld::chronicle`, links `sparked_by` -> `led_to`,
/// and checks customizable `AutoSlowFilter` alerts.
#[allow(clippy::too_many_arguments)]
pub fn log_chronicle(
    world: &mut SimWorld,
    category: ChronicleCategory,
    major: bool,
    headline: String,
    why: String,
    town_id: Option<TownId>,
    tile: Option<(u16, u16)>,
    actors: Vec<PersonId>,
    sparked_by: Option<ChronicleId>,
) -> ChronicleId {
    // Hard guard against `"won 0 converts"` / `"0 converts"` chronicle spam.
    let lower = headline.to_ascii_lowercase();
    if lower.contains("0 convert") {
        let last_id = world
            .chronicle
            .last()
            .map(|e| e.id)
            .unwrap_or(ChronicleId(0));
        return last_id;
    }

    // Deduplicate identical same-season headlines on the same town (prevents double riot/war logs).
    let cur_year = world.clock.year;
    let cur_season = world.clock.season;
    if let Some(dup) = world.chronicle.iter().rev().take(24).find(|e| {
        e.year == cur_year
            && e.season == cur_season
            && e.town_id == town_id
            && e.headline == headline
    }) {
        return dup.id;
    }

    // Strip any accidental baked-in "Why: " prefix and weave atmospheric apophenia phrasing
    // via `narrative_db::format_apophenia_why` (never producing "Why: Why: ").
    let raw_why = why
        .strip_prefix("Why: ")
        .or_else(|| why.strip_prefix("why: "))
        .unwrap_or(&why)
        .to_string();
    let clean_why = crate::narrative_db::format_apophenia_why(world, category, raw_why);

    if major {
        let stu_bit: u8 = match category {
            ChronicleCategory::War => 0,
            ChronicleCategory::Politics => 1,
            ChronicleCategory::Dynasty => 2,
            ChronicleCategory::Economy => 3,
            ChronicleCategory::Faith => 4,
            ChronicleCategory::Tech => 5,
            ChronicleCategory::Climate => 6,
            ChronicleCategory::Mystic => 7,
            _ => 8,
        };
        let _ = crate::narrative_db::record_stu_bit(world, stu_bit);
    }

    // Automatically wire causal `sparked_by` -> `led_to` links when no explicit parent was passed,
    // matching recent (<= 2 years) events sharing the same town or actors along real causal chains.
    let resolved_sparked_by = sparked_by.or_else(|| {
        let lower_hl = headline.to_ascii_lowercase();
        let is_effect_event = matches!(
            category,
            ChronicleCategory::War
                | ChronicleCategory::Politics
                | ChronicleCategory::Dynasty
                | ChronicleCategory::Economy
                | ChronicleCategory::Faith
                | ChronicleCategory::Climate
                | ChronicleCategory::Intrigue
        );
        if !is_effect_event {
            return None;
        }
        world
            .chronicle
            .iter()
            .rev()
            .take(48)
            .find(|prev| {
                if cur_year > prev.year.saturating_add(2) {
                    return false;
                }
                let same_town = town_id.is_some() && prev.town_id == town_id;
                let shared_actor = !actors.is_empty()
                    && actors.iter().any(|a| prev.actors.contains(a));
                if !same_town && !shared_actor {
                    return false;
                }
                let prev_hl = prev.headline.to_ascii_lowercase();
                // Real causal edges:
                // 1) Succession / Personal Union / Dynasty sparked by Death or Marriage
                if (lower_hl.contains("inherited") || lower_hl.contains("united crowns") || lower_hl.contains("personal union"))
                    && (prev_hl.contains("died") || prev_hl.contains("slain") || prev_hl.contains("executed") || prev_hl.contains("inherited"))
                {
                    return true;
                }
                // 2) War / Siege / Battle / Peace sparked by War, Faction, Strike, Succession, or Personal Union
                if category == ChronicleCategory::War
                    && (prev.category == ChronicleCategory::War
                        || prev_hl.contains("faction")
                        || prev_hl.contains("liberty")
                        || prev_hl.contains("strike")
                        || prev_hl.contains("united crowns")
                        || prev_hl.contains("personal union")
                        || prev_hl.contains("mutinied")
                        || prev_hl.contains("raid"))
                {
                    return true;
                }
                // 3) Regime Shift / Commune / Charter / Assembly / Palace Coup / Bread Riot / Execution
                if category == ChronicleCategory::Politics
                    && (prev_hl.contains("strike")
                        || prev_hl.contains("riot")
                        || prev_hl.contains("revolt")
                        || prev_hl.contains("coup")
                        || prev_hl.contains("famine")
                        || prev_hl.contains("ruin")
                        || prev_hl.contains("tax")
                        || prev_hl.contains("usury")
                        || prev_hl.contains("faction")
                        || prev_hl.contains("war")
                        || prev_hl.contains("senate")
                        || prev_hl.contains("parliament")
                        || prev_hl.contains("commune")
                        || prev_hl.contains("inherited"))
                {
                    return true;
                }
                // 4) Plague / Crisis / Gathering / Bounty / Guild chapter sparked by Gathering, War, or Plague
                if (lower_hl.contains("plague") || lower_hl.contains("pestilence") || lower_hl.contains("superspreader"))
                    && (prev_hl.contains("fair")
                        || prev_hl.contains("tournament")
                        || prev_hl.contains("pilgrimage")
                        || prev_hl.contains("plague")
                        || prev_hl.contains("siege"))
                {
                    return true;
                }
                // 5) Shared actor chain across Politics/War/Dynasty/Intrigue/Economy
                shared_actor
                    && prev.category != category
                    && matches!(
                        prev.category,
                        ChronicleCategory::War
                            | ChronicleCategory::Politics
                            | ChronicleCategory::Dynasty
                            | ChronicleCategory::Intrigue
                            | ChronicleCategory::Economy
                    )
            })
            .map(|e| e.id)
    });

    let id = ChronicleId(world.chronicle.len() as u32);
    let resolved_tile = tile.or_else(|| town_id.and_then(|tid| world.town(tid).map(|t| t.center)));
    let entry = ChronicleEntry {
        id,
        year: cur_year,
        season: cur_season,
        category,
        major,
        headline: headline.clone(),
        why: clean_why,
        town_id,
        tile: resolved_tile,
        actors: actors.clone(),
        sparked_by: resolved_sparked_by,
        led_to: Vec::new(),
    };
    world.chronicle.push(entry);
    if let Some(parent_id) = resolved_sparked_by {
        if let Some(parent) = world.chronicle.get_mut(parent_id.index()) {
            parent.led_to.push(id);
        }
    }

    if major && world.auto_slow_enabled {
        let matches_filter = match world.auto_slow_filter {
            AutoSlowFilter::AllMajorWorld => true,
            AutoSlowFilter::MythicAndOmens => {
                matches!(category, ChronicleCategory::Mystic | ChronicleCategory::God)
            }
            AutoSlowFilter::MyHouse => {
                if let Some(inhabited) = world.inhabited_person {
                    let my_house = world.person(inhabited).map(|p| p.house_id);
                    my_house.is_some()
                        && (actors.iter().any(|&a| {
                            world.person(a).map(|p| p.house_id) == my_house
                        }) || town_id.is_some_and(|tid| {
                            world
                                .town(tid)
                                .and_then(|t| world.title(t.barony_title))
                                .and_then(|ti| ti.holder)
                                .and_then(|h| world.person(h))
                                .map(|p| p.house_id)
                                == my_house
                        }))
                } else {
                    false
                }
            }
            AutoSlowFilter::MyRealmAndWars => {
                if category == ChronicleCategory::War {
                    true
                } else if let Some(inhabited) = world.inhabited_person {
                    let my_realm = crate::titles::primary_title(world, inhabited)
                        .map(|t| crate::titles::top_liege(world, t))
                        .or_else(|| {
                            world
                                .person(inhabited)
                                .and_then(|p| world.town(p.home_town))
                                .map(|t| crate::titles::top_liege(world, t.barony_title))
                        });
                    town_id.is_some_and(|tid| {
                        world
                            .town(tid)
                            .map(|t| crate::titles::top_liege(world, t.barony_title))
                            == my_realm
                    })
                } else {
                    false
                }
            }
        };

        if matches_filter {
            world.auto_slow_alert = Some(AutoSlowAlert {
                chronicle_id: id,
                headline,
                tile: resolved_tile,
            });
        }
    }

    id
}

/// Generates a rich, deduplicated, non-empty historical war name using preserved realm/town/site names.
pub fn generate_war_name(
    world: &SimWorld,
    attacker: TitleId,
    defender: TitleId,
    war_type: WarType,
    target_town: Option<TownId>,
) -> String {
    let atk_name = world
        .title(attacker)
        .map(|t| t.name.as_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("the Challengers");
    let def_name = world
        .title(defender)
        .map(|t| t.name.as_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("the Crown");
    let town_name = target_town
        .and_then(|tid| world.town(tid))
        .map(|t| t.name.as_str())
        .filter(|s| !s.is_empty());

    let site_name = target_town
        .and_then(|tid| world.town(tid))
        .and_then(|t| t.mythic_site)
        .and_then(|sid| world.mythic_sites.get(sid.index()))
        .map(|s| s.kind.name());

    let base = match war_type {
        WarType::MythicSiteWar => {
            if let Some(sn) = site_name {
                format!("War of {}", sn)
            } else if let Some(tn) = town_name {
                format!("War for the Relics of {}", tn)
            } else {
                format!("{} Sacred Relic War", atk_name)
            }
        }
        WarType::Independence => format!("{} War of Independence", atk_name),
        WarType::ColonialIndependence => format!("{} Colonial War of Independence", atk_name),
        WarType::LibertyCharter => format!("{} Liberty War against {}", atk_name, def_name),
        WarType::RegencyCoup => format!("{} Regency Civil War", def_name),
        WarType::Claimant => format!("War of the {} Succession", def_name),
        WarType::HolyWar => {
            if let Some(tn) = town_name {
                format!("Holy War for {}", tn)
            } else {
                format!("{} Crusade against {}", atk_name, def_name)
            }
        }
        WarType::DeJureReunification => {
            if let Some(tn) = town_name {
                format!("Reunification of {}", tn)
            } else {
                format!("{} Reunification War", atk_name)
            }
        }
        WarType::Coalition => format!("Grand Coalition against {}", def_name),
        WarType::ResourceChokepoint => {
            if let Some(tn) = town_name {
                format!("Trade and Chokepoint War for {}", tn)
            } else {
                format!("{} Resource War", atk_name)
            }
        }
        WarType::DebtWar => format!("Debt Enforcement War against {}", def_name),
        WarType::BorderRaid => {
            if let Some(tn) = town_name {
                format!("Border Raid on {}", tn)
            } else {
                format!("{} Border Raid", atk_name)
            }
        }
        WarType::Conquest => {
            if let Some(tn) = town_name {
                format!("Conquest of {}", tn)
            } else {
                format!("{}–{} War", atk_name, def_name)
            }
        }
    };

    let prior = world
        .past_wars
        .iter()
        .chain(world.active_wars.iter())
        .filter(|w| w.name.ends_with(&base))
        .count();

    match prior {
        0 => format!("The {}", base),
        1 => format!("The Second {}", base),
        2 => format!("The Third {}", base),
        3 => format!("The Fourth {}", base),
        n => format!("The {}th {}", n + 1, base),
    }
}

/// Automatically compiles a rich 2-3 sentence Named Historical Biography & Epitaph (`E-11`)
/// summarizing titles, wars won, settlements founded, great works, artifacts held, and lineage.
pub fn generate_epitaph(world: &SimWorld, person_id: PersonId, cause: DeathCause) -> String {
    let Some(p) = world.person(person_id) else {
        return "Remembered only in fading ink.".to_string();
    };
    let name = world.full_name(person_id);
    let town_name = world
        .town(p.home_town)
        .map(|t| t.name.as_str())
        .unwrap_or("the frontier");
    let primary_trait = p
        .traits
        .first()
        .map(|t| t.label())
        .unwrap_or("steadfast");

    let primary_tid = crate::titles::primary_title(world, person_id);
    let role_phrase = if let Some(tid) = primary_tid {
        let title_label = crate::titles::displayed_ruler_title(world, tid);
        let realm_name = world
            .title(tid)
            .map(|t| t.name.as_str())
            .unwrap_or(town_name);
        format!("{} of {}", title_label, realm_name)
    } else {
        match p.role {
            crate::types::SocialRole::Clergy { is_head: true, .. } => {
                format!("Head of Faith in {}", town_name)
            }
            crate::types::SocialRole::Clergy { .. } => format!("Priest of {}", town_name),
            crate::types::SocialRole::LandedNoble { .. } => format!("Noble of {}", town_name),
            crate::types::SocialRole::Burgher { craft, .. } => {
                format!("{} of {}", craft.label(), town_name)
            }
            crate::types::SocialRole::Outcast { .. } => format!("Wanderer from {}", town_name),
            crate::types::SocialRole::Child => format!("Child of {}", town_name),
            _ => format!("Soul of {}", town_name),
        }
    };

    // Compile concrete lifetime deeds (wars won, titles/towns founded, great works, relics held)
    let mut deeds: Vec<String> = Vec::new();
    let adult_year = p.birth_year.saturating_add(16);
    if let Some(tid) = primary_tid {
        let top = crate::titles::top_liege(world, tid);
        let wars_won = world
            .past_wars
            .iter()
            .filter(|w| {
                w.end_year.is_some_and(|ey| ey >= adult_year && ey <= world.clock.year)
                    && ((w.outcome == Some(crate::types::WarOutcome::AttackerVictory)
                        && (w.is_attacker_side(top) || w.is_attacker_side(tid)))
                        || (w.outcome == Some(crate::types::WarOutcome::DefenderVictory)
                            && (w.is_defender_side(top) || w.is_defender_side(tid))))
            })
            .count();
        if wars_won > 0 {
            deeds.push(format!("triumphed in {}", text::plural(wars_won, "war", "wars")));
        }
    }
    let founded_cnt = world
        .titles
        .iter()
        .filter(|t| t.founder_name == name && t.created_year >= p.birth_year)
        .count();
    if founded_cnt > 0 {
        deeds.push(format!("founded {}", text::plural(founded_cnt, "realm", "realms")));
    }
    if let Some(gw) = world
        .town(p.home_town)
        .and_then(|t| t.completed_great_works.last().copied())
    {
        if primary_tid.is_some() {
            deeds.push(format!("oversaw the {}", gw.label()));
        }
    }
    if !p.artifacts.is_empty() {
        let art_names: Vec<String> = p
            .artifacts
            .iter()
            .take(2)
            .filter_map(|aid| world.artifacts.get(aid.index()).map(|a| a.name.clone()))
            .collect();
        if !art_names.is_empty() {
            deeds.push(format!("bore {}", art_names.join(" and ")));
        }
    }

    let deed_sentence = if !deeds.is_empty() {
        format!("In life they {}.", deeds.join(", "))
    } else if p.child_of_prophecy {
        "Spoken of in prophecy and remembered across the age.".to_string()
    } else if p.prestige >= 120 {
        "Honoured in song and chronicle for a formidable legacy.".to_string()
    } else if p.children.len() >= 3 {
        format!(
            "Left behind {} to carry their house forward.",
            text::plural(p.children.len(), "child", "children")
        )
    } else {
        "Known to neighbours as a steadfast pillar of their times.".to_string()
    };

    format!(
        "{}, {} ({} years), {} in Year {}.\nRemembered as a {} soul. {}",
        name,
        role_phrase,
        p.age,
        cause.label(),
        world.clock.year,
        primary_trait.to_ascii_lowercase(),
        deed_sentence
    )
}

fn maybe_host_peacetime_gathering(world: &mut SimWorld) {
    // Throttle repetitive gathering chronicle spam: at most 1 gathering every 3 years world-wide,
    // and each town waits at least 15 years between hosting gatherings!
    let last_gathering_year = world.gatherings.last().map(|g| g.year).unwrap_or(0);
    if world.clock.year < last_gathering_year.saturating_add(3) {
        return;
    }

    let mut eligible_towns: Vec<TownId> = world
        .towns
        .iter()
        .filter(|t| {
            let top = crate::titles::top_liege(world, t.barony_title);
            t.alive
                && t.under_siege.is_none()
                && !crate::war::is_realm_at_war(world, top)
                && !crate::war::is_realm_at_war(world, t.barony_title)
                && !t.in_riot
                && !t.in_revolt
                && t.plague_id.is_none()
                && t.treasury >= 65
                && t.residents.len() >= 10
                && !world
                    .gatherings
                    .iter()
                    .any(|g| g.host_town == t.id && world.clock.year < g.year.saturating_add(15))
        })
        .map(|t| t.id)
        .collect();

    if eligible_towns.is_empty() {
        return;
    }
    if !world.rng.chance_pct(22) {
        return;
    }

    let host_idx = world.rng.gen_range_usize(eligible_towns.len());
    let host_town = eligible_towns.swap_remove(host_idx);
    host_peacetime_gathering(world, host_town);
}

/// Hosts a Grand Market Fair, Knightly Tournament, or Holy Pilgrimage in `host_town`.
pub fn host_peacetime_gathering(world: &mut SimWorld, host_town: TownId) -> Option<GatheringId> {
    let (town_name, tile, has_faith, has_heraldry, nobles_pct, burghers_pct, clergy_pct) = {
        let t = world.town(host_town)?;
        let top = crate::titles::top_liege(world, t.barony_title);
        if !t.alive
            || t.under_siege.is_some()
            || crate::war::is_realm_at_war(world, top)
            || crate::war::is_realm_at_war(world, t.barony_title)
        {
            return None;
        }
        (
            t.name.clone(),
            t.center,
            t.faith_id.is_some(),
            t.known_techs.contains(&TechId::FeudalHeraldry),
            t.power_blocs.nobility,
            t.power_blocs.burghers,
            t.power_blocs.clergy,
        )
    };

    let kind = if has_faith && clergy_pct >= burghers_pct && clergy_pct >= nobles_pct && world.rng.chance_pct(55) {
        GatheringKind::HolyPilgrimage
    } else if (has_heraldry || nobles_pct >= 28) && world.rng.chance_pct(50) {
        GatheringKind::KnightlyTournament
    } else {
        GatheringKind::GrandMarketFair
    };

    let mut champion_or_guest: Option<PersonId> = None;
    let mut visiting_source_towns: Vec<TownId> = Vec::new();
    let host_lm = world.town(host_town).map(|t| t.landmass_id).unwrap_or(0);

    let (headline, why) = match kind {
        GatheringKind::GrandMarketFair => {
            let known_partners: Vec<TownId> = world
                .town(host_town)
                .map(|t| {
                    t.known_towns
                        .iter()
                        .copied()
                        .filter(|&other| {
                            other != host_town
                                && crate::diplomacy::can_towns_interact(world, host_town, other, true, false)
                        })
                        .take(4)
                        .collect()
                })
                .unwrap_or_default();

            // Dispatch up to 2 real walking merchants from neighboring same-landmass partner towns!
            for &partner in known_partners.iter().take(2) {
                visiting_source_towns.push(partner);
                let same_lm = world
                    .town(partner)
                    .is_some_and(|pt| pt.alive && !pt.gates_quarantined && (host_lm == 0 || pt.landmass_id == host_lm));
                if same_lm {
                    let walker = world.town(partner).and_then(|pt| {
                        pt.residents.iter().copied().find(|&pid| {
                            Some(pid) != world.inhabited_person
                                && !crate::titles::is_sitting_ruler(world, pid)
                                && world.person(pid).is_some_and(|p| {
                                    p.alive
                                        && (18..=58).contains(&p.age)
                                        && !p.occupation_locked
                                        && matches!(p.activity, ActivityMode::InTown { .. })
                                        && matches!(p.role, crate::types::SocialRole::Burgher { .. })
                                })
                        })
                    });
                    if let Some(wpid) = walker {
                        let _ = crate::travel::start_field_mission(
                            world,
                            wpid,
                            crate::types::FieldMissionKind::Tournament(host_town),
                            partner,
                            tile,
                            None,
                        );
                    }
                }
            }

            let host_culture = world.town(host_town).map(|t| t.culture_id);
            // Conserved fair revenue drawn from visiting partner towns' merchant purses (zero free money printing!)
            let mut fair_profit = 0u32;
            for &partner in &known_partners {
                let fee = world
                    .town(partner)
                    .map(|pt| 6u32.min(pt.treasury / 10))
                    .unwrap_or(0);
                fair_profit += crate::economy::transfer_town_gold(world, partner, host_town, fee);
            }
            if let Some(t) = world.town_mut(host_town) {
                t.development = t.development.saturating_add(1);
                t.trade_trips_this_year = t.trade_trips_this_year.saturating_add(2);
                t.unrest = t.unrest.saturating_sub(4);
                t.seasonal_ledger.trade_profit =
                    t.seasonal_ledger.trade_profit.saturating_add(fair_profit as i32);
            }
            world.economy_ledger.total_trade_volume_gold = world
                .economy_ledger
                .total_trade_volume_gold
                .saturating_add(fair_profit as u64);

            // Boost cultural acceptance with visiting known partner towns.
            if let Some(hc) = host_culture {
                for partner in &known_partners {
                    if let Some(pc) = world.town(*partner).map(|t| t.culture_id) {
                        if pc != hc {
                            if let Some(c) = world.cultures.get_mut(hc.index()) {
                                let entry = c.acceptance.entry(pc).or_insert(35);
                                *entry = (*entry).saturating_add(3).min(100);
                            }
                            if let Some(c) = world.cultures.get_mut(pc.index()) {
                                let entry = c.acceptance.entry(hc).or_insert(35);
                                *entry = (*entry).saturating_add(3).min(100);
                            }
                        }
                    }
                }
            }

            // Pick wealthiest local merchant as honored guest.
            let residents = world
                .town(host_town)
                .map(|t| t.residents.clone())
                .unwrap_or_default();
            champion_or_guest = residents
                .iter()
                .copied()
                .filter(|&pid| world.person(pid).is_some_and(|p| p.alive && p.age >= 16))
                .max_by_key(|&pid| {
                    world
                        .person(pid)
                        .map(|p| (p.skills.trading as u32) * 10 + p.wealth)
                        .unwrap_or(0)
                });
            if let Some(guest) = champion_or_guest {
                if let Some(p) = world.person_mut(guest) {
                    p.skills.trading = p.skills.trading.saturating_add(2).min(100);
                    p.prestige += 12;
                    p.stress = p.stress.saturating_sub(10);
                }
            }

            (format!("Grand Market Fair held in {}", town_name), format!(
                "Peace and brimming stalls drew merchants from {} ({}g fair revenue).",
                text::plural(known_partners.len().max(1), "neighbouring town", "neighbouring towns"),
                fair_profit
            ))
        }
        GatheringKind::KnightlyTournament => {
            // Dispatch up to 3 real traveling knights/warriors from peaceful same-landmass partner towns!
            let tourney_partners: Vec<TownId> = world
                .town(host_town)
                .map(|t| {
                    t.known_towns
                        .iter()
                        .copied()
                        .filter(|&other| {
                            other != host_town
                                && world.town(other).is_some_and(|ot| {
                                    ot.alive
                                        && ot.under_siege.is_none()
                                        && !ot.gates_quarantined
                                        && (host_lm == 0 || ot.landmass_id == host_lm)
                                })
                                && crate::diplomacy::can_towns_interact(world, host_town, other, true, false)
                        })
                        .take(3)
                        .collect()
                })
                .unwrap_or_default();
            for &partner in &tourney_partners {
                visiting_source_towns.push(partner);
                let knight_opt = world.town(partner).and_then(|pt| {
                    pt.residents
                        .iter()
                        .copied()
                        .filter(|&pid| {
                            Some(pid) != world.inhabited_person
                                && !crate::titles::is_sitting_ruler(world, pid)
                                && world.person(pid).is_some_and(|p| {
                                    p.alive
                                        && (18..=52).contains(&p.age)
                                        && !p.occupation_locked
                                        && matches!(p.activity, ActivityMode::InTown { .. })
                                        && (p.is_knight || p.skills.combat >= 35)
                                })
                        })
                        .max_by_key(|&pid| {
                            world
                                .person(pid)
                                .map(|p| (p.is_knight, p.skills.combat))
                                .unwrap_or((false, 0))
                        })
                });
                if let Some(kpid) = knight_opt {
                    let _ = crate::travel::start_field_mission(
                        world,
                        kpid,
                        crate::types::FieldMissionKind::Tournament(host_town),
                        partner,
                        tile,
                        None,
                    );
                }
            }

            let residents = world
                .town(host_town)
                .map(|t| t.residents.clone())
                .unwrap_or_default();
            let mut entrants: Vec<(PersonId, u32)> = residents
                .iter()
                .copied()
                .filter_map(|pid| {
                    let (combat, is_knight, leadership) = {
                        let p = world.person(pid)?;
                        if !p.alive || p.age < 16 || !matches!(p.activity, ActivityMode::InTown { .. }) {
                            return None;
                        }
                        (p.skills.combat as u32, p.is_knight, p.skills.leadership as u32)
                    };
                    let roll = world.rng.gen_range_u32(0, 35);
                    let score = combat
                        + (if is_knight { 15 } else { 0 })
                        + (leadership / 3)
                        + roll;
                    Some((pid, score))
                })
                .collect();
            entrants.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));

            let prize_paid = if let Some(&(winner, _)) = entrants.first() {
                champion_or_guest = Some(winner);
                let prize = crate::economy::transfer_person_town_gold(world, winner, host_town, 20, false);
                let actual_prize = if prize == 0 {
                    let avail = world.town(host_town).map(|t| t.treasury.min(20)).unwrap_or(0);
                    if let Some(t) = world.town_mut(host_town) {
                        t.treasury = t.treasury.saturating_sub(avail);
                    }
                    if let Some(p) = world.person_mut(winner) {
                        p.wealth = p.wealth.saturating_add(avail);
                    }
                    avail
                } else {
                    prize
                };
                if let Some(p) = world.person_mut(winner) {
                    p.prestige += 28;
                    p.skills.combat = p.skills.combat.saturating_add(3).min(100);
                    p.stress = p.stress.saturating_sub(15);
                }
                crate::people::add_memory_dedup(
                    world,
                    winner,
                    format!("tourney_win_{}_{}", host_town.0, world.clock.year),
                    format!("Won the Knightly Tournament at {}", town_name),
                    None,
                );
                // Tournament fellowship bond & jousting injury outcomes between top finalists!
                if let Some(&(runner_up, _)) = entrants.get(1) {
                    if world.rng.chance_pct(65) {
                        crate::people::add_opinion_modifier(
                            world,
                            winner,
                            runner_up,
                            "Tournament comrade".to_string(),
                            18,
                            Some(15),
                        );
                        crate::people::add_opinion_modifier(
                            world,
                            runner_up,
                            winner,
                            "Tournament comrade".to_string(),
                            18,
                            Some(15),
                        );
                        if world.rng.chance_pct(35) {
                            crate::people::set_relationship(
                                world,
                                winner,
                                runner_up,
                                crate::types::RelationshipKind::Friend,
                            );
                        }
                    } else if !crate::people::is_town_fragile(world, host_town) {
                        // Jousting tilt injury (non-lethal wound/bruise + memory)
                        if let Some(rp) = world.person_mut(runner_up) {
                            rp.health = rp.health.saturating_sub(12).max(25);
                            rp.stress = rp.stress.saturating_add(8).min(100);
                        }
                        crate::people::add_memory_dedup(
                            world,
                            runner_up,
                            format!("tourney_inj_{}_{}", host_town.0, world.clock.year),
                            format!("Unhorsed in the lists at {}", town_name),
                            Some(winner),
                        );
                    }
                }
                actual_prize
            } else {
                0
            };

            if let Some(t) = world.town_mut(host_town) {
                t.unrest = t.unrest.saturating_sub(5);
            }

            let champ_name = champion_or_guest
                .map(|id| world.full_name(id))
                .unwrap_or_else(|| "a local champion".to_string());
            (format!("{} won the Knightly Tournament of {}", champ_name, town_name), format!(
                "Warriors and nobles tested arms in peacetime lists for a {}g purse and glory.",
                prize_paid
            ))
        }
        GatheringKind::HolyPilgrimage => {
            let faith_id = world.town(host_town).and_then(|t| t.faith_id);
            if let Some(fid) = faith_id {
                if let Some(f) = world.faiths.get_mut(fid.index()) {
                    f.fervor = f.fervor.saturating_add(3).min(100);
                }
                let offering = world
                    .town_mut(host_town)
                    .map(|t| {
                        let o = 10u32.min(t.treasury / 6);
                        t.treasury -= o;
                        o
                    })
                    .unwrap_or(0);
                if offering > 0 {
                    let e = world.economy_ledger.faith_treasuries.entry(fid).or_insert(0);
                    *e = (*e).saturating_add(offering);
                }

                // Dispatch up to 3 real walking pilgrims from neighboring known same-landmass towns!
                let neighbor_towns: Vec<TownId> = world
                    .towns
                    .iter()
                    .filter(|t| {
                        t.alive
                            && t.id != host_town
                            && t.faith_id == Some(fid)
                            && t.under_siege.is_none()
                            && !t.gates_quarantined
                            && t.residents.len() >= 10
                            && (host_lm == 0 || t.landmass_id == host_lm)
                            && t.known_towns.contains(&host_town)
                    })
                    .map(|t| t.id)
                    .take(3)
                    .collect();
                for n_tid in neighbor_towns {
                    visiting_source_towns.push(n_tid);
                    let walker = world.town(n_tid).and_then(|t| {
                        t.residents.iter().copied().find(|&pid| {
                            Some(pid) != world.inhabited_person
                                && !crate::titles::is_sitting_ruler(world, pid)
                                && world.person(pid).is_some_and(|p| {
                                    p.alive
                                        && (18..=58).contains(&p.age)
                                        && !p.occupation_locked
                                        && p.faith_id == Some(fid)
                                        && matches!(p.activity, ActivityMode::InTown { .. })
                                })
                        })
                    });
                    if let Some(wpid) = walker {
                        let _ = crate::travel::start_field_mission(
                            world,
                            wpid,
                            crate::types::FieldMissionKind::Pilgrimage(host_town),
                            n_tid,
                            tile,
                            None,
                        );
                    }
                }
            }
            let residents = world
                .town(host_town)
                .map(|t| t.residents.clone())
                .unwrap_or_default();
            let mut lifted_curse_for: Option<PersonId> = None;
            for pid in residents.iter().take(12) {
                if let Some(p) = world.person_mut(*pid) {
                    if p.alive {
                        p.stress = p.stress.saturating_sub(12);
                    }
                }
                // Penitent pilgrimage can lift a hereditary Bloodline Curse!
                if lifted_curse_for.is_none() {
                    let has_curse = world
                        .person(*pid)
                        .and_then(|p| p.bloodline)
                        .and_then(|bid| world.bloodlines.get(bid.index()))
                        .is_some_and(|b| b.kind.is_curse() && b.lifted_year.is_none());
                    if has_curse && world.rng.chance_pct(40) {
                        lifted_curse_for = Some(*pid);
                    }
                }
            }
            if let Some(pid) = lifted_curse_for {
                crate::mystic::lift_bloodline_curse(world, pid, "a penitent Holy Pilgrimage");
                champion_or_guest = Some(pid);
            } else {
                champion_or_guest = residents.first().copied();
            }

            if let Some(t) = world.town_mut(host_town) {
                t.unrest = t.unrest.saturating_sub(6);
            }

            (format!("Holy Pilgrimage gathered at {}", town_name), "Devout pilgrims brought offerings, calmed restless hearts, and deepened faith."
                .to_string())
        }
    };

    let id = GatheringId(world.gatherings.len() as u32);
    world.gatherings.push(PeacetimeGathering {
        id,
        kind,
        host_town,
        year: world.clock.year,
        season: world.clock.season,
        champion_or_guest,
    });
    world.counters.peacetime_gatherings_held =
        world.counters.peacetime_gatherings_held.saturating_add(1);

    let actors = champion_or_guest.into_iter().collect();
    let gathering_cid = log_chronicle(
        world,
        match kind {
            GatheringKind::GrandMarketFair => ChronicleCategory::Economy,
            GatheringKind::KnightlyTournament => ChronicleCategory::Politics,
            GatheringKind::HolyPilgrimage => ChronicleCategory::Faith,
        },
        false,
        headline,
        why,
        Some(host_town),
        Some(tile),
        actors,
        None,
    );

    // Superspreader plague risk: if any visiting partner town has an active plague, crowds can seed an outbreak!
    let plagued_visitor = visiting_source_towns.iter().copied().find(|&vt| {
        world
            .town(vt)
            .is_some_and(|t| t.plague_id.is_some() || t.plague_severity >= 15)
    });
    if let Some(src_plague_town) = plagued_visitor {
        let host_pop_ok = world
            .town(host_town)
            .is_some_and(|t| t.alive && t.plague_id.is_none() && t.residents.len() >= 16);
        if host_pop_ok && world.rng.chance_pct(35) {
            let src_name = world
                .town(src_plague_town)
                .map(|t| t.name.clone())
                .unwrap_or_else(|| "a distant town".to_string());
            crate::plague::spawn_plague_at_town(
                world,
                host_town,
                Some(format!("The {} Gathering Pestilence", town_name)),
                22,
                "Crowded visitors from an infected town spread contagion through the gathering.",
            );
            log_chronicle(
                world,
                ChronicleCategory::Climate,
                true,
                format!("Superspreader plague struck {} during the gathering", town_name),
                format!(
                    "Travellers arriving from plagued {} carried sickness into the crowded festival.",
                    src_name
                ),
                Some(host_town),
                Some(tile),
                Vec::new(),
                Some(gathering_cid),
            );
        }
    }
    Some(id)
}

/// Wandering Bards, Scholars, and Master Artisans carry tales, prestige, and tech between known towns.
fn maybe_wandering_visitor(world: &mut SimWorld) {
    if !world.rng.chance_pct(22) || world.towns.len() < 2 {
        return;
    }
    let living: Vec<TownId> = world
        .towns
        .iter()
        .filter(|t| t.alive && t.under_siege.is_none() && t.plague_id.is_none())
        .map(|t| t.id)
        .collect();
    if living.len() < 2 {
        return;
    }
    let dest = living[world.rng.gen_range_usize(living.len())];
    let known_sources: Vec<TownId> = world
        .town(dest)
        .map(|t| {
            t.known_towns
                .iter()
                .copied()
                .filter(|&src| {
                    src != dest
                        && crate::diplomacy::can_towns_interact(world, src, dest, true, false)
                })
                .collect()
        })
        .unwrap_or_default();
    if known_sources.is_empty() {
        return;
    }
    let src = known_sources[world.rng.gen_range_usize(known_sources.len())];

    // Dispatch a REAL physical Traveling Scholar carrying a specific Tech manuscript on the map!
    let shared_tech: Option<TechId> = {
        let (Some(ts), Some(td)) = (world.town(src), world.town(dest)) else {
            return;
        };
        let same_lm = ts.landmass_id != 0 && ts.landmass_id == td.landmass_id;
        let src_has_seat_of_learning = ts.founding_origin == FoundingOrigin::MonasticShrine
            || ts.buildings.iter().any(|bid| {
                world
                    .buildings
                    .get(bid.index())
                    .is_some_and(|b| b.kind == BuildingKind::Library)
            })
            || crate::titles::realm_capital_town(
                world,
                crate::titles::top_liege(world, ts.barony_title),
            ) == Some(src);
        if !same_lm || !src_has_seat_of_learning {
            None
        } else {
            ts.known_techs
                .iter()
                .copied()
                .find(|tech| tech.era() <= td.era && !td.known_techs.contains(tech))
        }
    };

    if let Some(tech) = shared_tech {
        let scholar_opt = world.town(src).and_then(|t| {
            t.residents
                .iter()
                .copied()
                .filter(|&pid| {
                    Some(pid) != world.inhabited_person
                        && !crate::titles::is_sitting_ruler(world, pid)
                        && !world.economy_ledger.scholar_manuscripts.contains_key(&pid)
                        && world.person(pid).is_some_and(|p| {
                            p.alive
                                && (18..=62).contains(&p.age)
                                && !p.occupation_locked
                                && matches!(p.activity, ActivityMode::InTown { .. })
                                && (matches!(
                                    p.role,
                                    crate::types::SocialRole::Burgher {
                                        craft: crate::types::CraftKind::Scholar,
                                        ..
                                    }
                                ) || p.skills.scholarship >= 42)
                        })
                })
                .max_by_key(|&pid| {
                    world.person(pid).map(|p| {
                        (
                            matches!(
                                p.role,
                                crate::types::SocialRole::Burgher {
                                    craft: crate::types::CraftKind::Scholar,
                                    ..
                                }
                            ),
                            p.skills.scholarship,
                        )
                    })
                })
        });
        if let Some(scholar_id) = scholar_opt {
            if let Some(dest_center) = world.town(dest).map(|t| t.center) {
                if crate::travel::start_field_mission(
                    world,
                    scholar_id,
                    crate::types::FieldMissionKind::DiplomaticEnvoy,
                    src,
                    dest_center,
                    None,
                ) {
                    world
                        .economy_ledger
                        .scholar_manuscripts
                        .insert(scholar_id, (tech, dest));
                    if let Some(p) = world.person_mut(scholar_id) {
                        p.carrying = crate::types::CarryKind::Scroll;
                    }
                    let sname = world.full_name(scholar_id);
                    let src_nm = world.town(src).map(|t| t.name.clone()).unwrap_or_default();
                    let dst_nm = world.town(dest).map(|t| t.name.clone()).unwrap_or_default();
                    log_chronicle(
                        world,
                        ChronicleCategory::Tech,
                        false,
                        format!(
                            "Scholar {} departed {} carrying a {} manuscript to {}",
                            sname,
                            src_nm,
                            tech.label(),
                            dst_nm
                        ),
                        "Scholars carry physical manuscripts between Libraries, Monasteries, and Capitals.".to_string(),
                        Some(src),
                        world.town(src).map(|t| t.center),
                        vec![scholar_id],
                        None,
                    );
                }
            }
        }
    } else if let Some(ruler_id) = world
        .town(dest)
        .and_then(|t| world.title(t.barony_title))
        .and_then(|ti| ti.holder)
    {
        // Wandering Bard spreads tales & boosts house prestige.
        let house_id = world.person(ruler_id).map(|p| p.house_id);
        if let Some(p) = world.person_mut(ruler_id) {
            p.prestige += 8;
            p.stress = p.stress.saturating_sub(5);
        }
        if let Some(hid) = house_id {
            if let Some(h) = world.houses.get_mut(hid.index()) {
                h.prestige += 10;
            }
        }
    }
}

fn evaluate_named_age_transition(world: &mut SimWorld) {
    let year = world.clock.year;
    // Sync any pre-existing NamedAges into `world.seen_ages` so no age title ever repeats.
    for age in &world.named_ages {
        world.seen_ages.insert(age.name.clone());
    }
    let last_start = world.named_ages.last().map(|a| a.start_year).unwrap_or(1);
    if year < last_start.saturating_add(18) {
        return;
    }

    let highest_era = world.highest_era();
    let kingdoms = world
        .titles
        .iter()
        .filter(|t| t.dissolved_year.is_none() && t.tier >= TitleTier::Kingdom)
        .count();
    let empires = world
        .titles
        .iter()
        .filter(|t| t.dissolved_year.is_none() && t.tier == TitleTier::Empire)
        .count();
    let communes = world
        .titles
        .iter()
        .filter(|t| {
            t.dissolved_year.is_none()
                && t.de_facto_liege.is_none()
                && t.government == crate::types::GovernmentForm::PeasantCommune
        })
        .count();
    let republics = world
        .titles
        .iter()
        .filter(|t| {
            t.dissolved_year.is_none()
                && t.de_facto_liege.is_none()
                && matches!(
                    t.government,
                    crate::types::GovernmentForm::MaritimeRepublic
                        | crate::types::GovernmentForm::FreeCharteredCity
                )
        })
        .count();
    let theocracies = world
        .titles
        .iter()
        .filter(|t| {
            t.dissolved_year.is_none()
                && t.de_facto_liege.is_none()
                && t.government == crate::types::GovernmentForm::Theocracy
        })
        .count();
    let heavy_plague = world
        .plagues
        .iter()
        .any(|p| p.active && p.total_deaths >= 15);
    let dominant_realm_name: Option<String> = world
        .titles
        .iter()
        .filter(|t| {
            t.dissolved_year.is_none()
                && t.de_facto_liege.is_none()
                && t.tier >= TitleTier::Kingdom
        })
        .max_by_key(|t| {
            (
                crate::titles::realm_towns(world, t.id).len(),
                t.tier,
                std::cmp::Reverse(t.id.0),
            )
        })
        .map(|t| t.name.clone());

    let unseen = |name: &str, seen: &std::collections::BTreeSet<String>| !seen.contains(name);

    let candidate: Option<(String, String)> = if world.climate.cycle == ClimateCycle::LittleIceAge
        && unseen("Age of the Great Frost", &world.seen_ages)
    {
        Some((
            "Age of the Great Frost".to_string(),
            "Bitter winters gripped the world, testing granaries, hearths, and crowns alike."
                .to_string(),
        ))
    } else if world.climate.cycle == ClimateCycle::GreatDrought
        && unseen("Age of Scorching Skies", &world.seen_ages)
    {
        Some((
            "Age of Scorching Skies".to_string(),
            "Relentless summers parched fields and drove bitter contests for fertile valleys."
                .to_string(),
        ))
    } else if heavy_plague && unseen("Age of the Red Shroud", &world.seen_ages) {
        Some((
            "Age of the Red Shroud".to_string(),
            "Carrier-borne pestilence swept trade roads and harbours, reshaping dynasties."
                .to_string(),
        ))
    } else if communes >= 1 && unseen("Age of the People's Communes", &world.seen_ages) {
        Some((
            "Age of the People's Communes".to_string(),
            "Freeholders and tribunes broke noble estates and forged self-governing communes."
                .to_string(),
        ))
    } else if highest_era >= Era::Era6
        && unseen("Age of Enlightenment and Grand Empires", &world.seen_ages)
    {
        Some((
            "Age of Enlightenment and Grand Empires".to_string(),
            "Universities, broadsheets, constitutional charters, and grand canals reshaped the known world."
                .to_string(),
        ))
    } else if highest_era >= Era::Era5
        && unseen("Age of Gunpowder and Absolutism", &world.seen_ages)
    {
        Some((
            "Age of Gunpowder and Absolutism".to_string(),
            "Blackpowder regiments, star fortifications, and ocean-spanning galleons redefined royal power."
                .to_string(),
        ))
    } else if (empires >= 1 || highest_era >= Era::Era4)
        && unseen("Age of Empires", &world.seen_ages)
    {
        Some((
            "Age of Empires".to_string(),
            "Grand sovereign crowns, steel arms, and monumental stone cities dominated the continent."
                .to_string(),
        ))
    } else if world.counters.overseas_colonies_founded >= 2
        && unseen("Age of Sail and Discovery", &world.seen_ages)
    {
        Some((
            "Age of Sail and Discovery".to_string(),
            "Caravels charted distant waters and planted overseas dominions across the sea."
                .to_string(),
        ))
    } else if republics >= 2 && unseen("Age of Merchant Princes", &world.seen_ages) {
        Some((
            "Age of Merchant Princes".to_string(),
            "Chartered republics, guild treasuries, and merchant fleets rivalled the feudal crowns."
                .to_string(),
        ))
    } else if theocracies >= 1
        && world.relics.len() >= 2
        && unseen("Age of Faith and Relics", &world.seen_ages)
    {
        Some((
            "Age of Faith and Relics".to_string(),
            "Sacred shrines, monastic orders, and holy sees commanded devotion across the realm."
                .to_string(),
        ))
    } else if highest_era >= Era::Era3
        && unseen("Age of Guilds and Cathedrals", &world.seen_ages)
    {
        Some((
            "Age of Guilds and Cathedrals".to_string(),
            "Chartered markets, master guilds, and towering cathedrals transformed medieval towns."
                .to_string(),
        ))
    } else if world.active_wars.len() >= 3
        && unseen("Age of Blood and Banners", &world.seen_ages)
    {
        Some((
            "Age of Blood and Banners".to_string(),
            "Rival hosts marched across contested frontiers in a generation of relentless war."
                .to_string(),
        ))
    } else if (highest_era >= Era::Era2 || kingdoms >= 1)
        && unseen("Age of Iron and Crowns", &world.seen_ages)
    {
        Some((
            "Age of Iron and Crowns".to_string(),
            "Forged mail, stone walls, and feudal kingdoms rose from the frontier camps."
                .to_string(),
        ))
    } else if let Some(ref dom) = dominant_realm_name {
        let dyn_name = format!("The {} Ascendancy", dom);
        if unseen(&dyn_name, &world.seen_ages) && year >= last_start.saturating_add(45) {
            Some((
                dyn_name,
                format!(
                    "{} stood pre-eminent among the realms of the known world.",
                    dom
                ),
            ))
        } else {
            None
        }
    } else {
        None
    };

    if let Some((new_name, summary)) = candidate {
        if let Some(prev) = world.named_ages.last_mut() {
            prev.end_year = Some(year);
        }
        world.seen_ages.insert(new_name.clone());
        world.named_ages.push(NamedAge {
            name: new_name.clone(),
            start_year: year,
            end_year: None,
            summary: summary.clone(),
        });
        log_chronicle(
            world,
            ChronicleCategory::Politics,
            true,
            format!("The {} began", new_name),
            summary,
            None,
            None,
            Vec::new(),
            None,
        );
    }
}
