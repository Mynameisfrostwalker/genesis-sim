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

/// Annual Named Age transitions, millennial recurring global crises, and epitaph backfill.
pub fn step_year_history(world: &mut SimWorld) {
    update_milestones(world);
    evaluate_named_age_transition(world);
    maybe_trigger_millennial_crisis(world);
    backfill_notable_epitaphs(world);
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
        return; // O(1) fast path once all 7 milestones are unlocked!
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

    // Strip any accidental baked-in "Why: " prefix so the UI never prints "Why: Why: ...".
    let clean_why = why
        .strip_prefix("Why: ")
        .or_else(|| why.strip_prefix("why: "))
        .unwrap_or(&why)
        .to_string();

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
        sparked_by,
        led_to: Vec::new(),
    };
    world.chronicle.push(entry);
    if let Some(parent_id) = sparked_by {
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

fn backfill_notable_epitaphs(world: &mut SimWorld) {
    let mut to_fill: Vec<(PersonId, DeathCause)> = Vec::new();
    for p in &world.people {
        if !p.alive && p.epitaph.is_none() && (p.age >= 16 || p.prestige >= 25) {
            if let ActivityMode::Dead { cause, .. } = p.activity {
                to_fill.push((p.id, cause));
            }
        }
    }
    for (pid, cause) in to_fill {
        let ep = generate_epitaph(world, pid, cause);
        if let Some(p) = world.person_mut(pid) {
            p.epitaph = Some(ep);
        }
    }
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

                // Dispatch up to 2 real walking pilgrims from neighboring known same-landmass towns!
                let host_lm = world.town(host_town).map(|t| t.landmass_id).unwrap_or(0);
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
                    .take(2)
                    .collect();
                for n_tid in neighbor_towns {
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
    log_chronicle(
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
    let last_start = world.named_ages.last().map(|a| a.start_year).unwrap_or(1);
    if year < last_start.saturating_add(18) {
        return;
    }

    let current_name = world
        .named_ages
        .last()
        .map(|a| a.name.as_str())
        .unwrap_or("");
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
    let heavy_plague = world
        .plagues
        .iter()
        .any(|p| p.active && p.total_deaths >= 15);

    let candidate: Option<(&str, &str)> = if world.climate.cycle == ClimateCycle::LittleIceAge
        && current_name != "Age of the Great Frost"
    {
        Some((
            "Age of the Great Frost",
            "Bitter winters gripped the world, testing granaries, hearths, and crowns alike.",
        ))
    } else if world.climate.cycle == ClimateCycle::GreatDrought
        && current_name != "Age of Scorching Skies"
    {
        Some((
            "Age of Scorching Skies",
            "Relentless summers parched fields and drove bitter contests for fertile valleys.",
        ))
    } else if heavy_plague && current_name != "Age of the Red Shroud" {
        Some((
            "Age of the Red Shroud",
            "Carrier-borne pestilence swept trade roads and harbours, reshaping dynasties.",
        ))
    } else if highest_era >= Era::Era6
        && current_name != "Age of Enlightenment and Grand Empires"
    {
        Some((
            "Age of Enlightenment and Grand Empires",
            "Universities, broadsheets, constitutional charters, and grand canals reshaped the known world.",
        ))
    } else if highest_era >= Era::Era5
        && current_name != "Age of Gunpowder and Absolutism"
    {
        Some((
            "Age of Gunpowder and Absolutism",
            "Blackpowder regiments, star fortifications, and ocean-spanning galleons redefined royal power.",
        ))
    } else if (empires >= 1 || highest_era >= Era::Era4)
        && current_name != "Age of Empires"
    {
        Some((
            "Age of Empires",
            "Grand sovereign crowns, steel arms, and monumental stone cities dominated the continent.",
        ))
    } else if world.counters.overseas_colonies_founded >= 2
        && !world.named_ages.iter().any(|a| a.name == "Age of Sail and Discovery")
    {
        Some((
            "Age of Sail and Discovery",
            "Caravels charted distant waters and planted overseas dominions across the sea.",
        ))
    } else if highest_era >= Era::Era3
        && !world.named_ages.iter().any(|a| a.name == "Age of Guilds and Cathedrals")
    {
        Some((
            "Age of Guilds and Cathedrals",
            "Chartered markets, master guilds, and towering cathedrals transformed medieval towns.",
        ))
    } else if world.active_wars.len() >= 3 && current_name != "Age of Blood and Banners" {
        Some((
            "Age of Blood and Banners",
            "Rival hosts marched across contested frontiers in a generation of relentless war.",
        ))
    } else if (highest_era >= Era::Era2 || kingdoms >= 1)
        && !world.named_ages.iter().any(|a| a.name == "Age of Iron and Crowns")
    {
        Some((
            "Age of Iron and Crowns",
            "Forged mail, stone walls, and feudal kingdoms rose from the frontier camps.",
        ))
    } else {
        None
    };

    if let Some((new_name, summary)) = candidate {
        if let Some(prev) = world.named_ages.last_mut() {
            prev.end_year = Some(year);
        }
        world.named_ages.push(NamedAge {
            name: new_name.to_string(),
            start_year: year,
            end_year: None,
            summary: summary.to_string(),
        });
        log_chronicle(
            world,
            ChronicleCategory::Politics,
            true,
            format!("The {} began", new_name),
            summary.to_string(),
            None,
            None,
            Vec::new(),
            None,
        );
    }
}

/// Recurring multi-century Global Crises across Y1..=Y1000+ (Great Pestilence, Little Ice Age,
/// Great Schism, Revolutionary / Coalition Wave) on multi-decade cooldowns!
fn maybe_trigger_millennial_crisis(world: &mut SimWorld) {
    let year = world.clock.year;
    if year < 60 || !year.is_multiple_of(15) || !world.rng.chance_pct(35) {
        return;
    }
    // Enforce >= 45-year cooldown between major recurring global crises.
    let recent_crisis = world.chronicle.iter().rev().take(120).any(|e| {
        e.major
            && year < e.year.saturating_add(45)
            && e.headline.starts_with("Global Crisis:")
    });
    if recent_crisis {
        return;
    }

    let living_towns: Vec<TownId> = world
        .towns
        .iter()
        .filter(|t| t.alive && t.residents.len() >= 12)
        .map(|t| t.id)
        .collect();
    if living_towns.is_empty() {
        return;
    }

    match world.rng.gen_range_u32(0, 4) {
        0 => {
            // Great Pestilence (only on thriving towns >= 20 pop so crises scar without extinguishing small camps).
            let big_towns: Vec<TownId> = living_towns
                .iter()
                .copied()
                .filter(|&tid| world.town(tid).is_some_and(|t| t.residents.len() >= 20))
                .collect();
            if world.plagues.iter().all(|p| !p.active) && !big_towns.is_empty() {
                let epicenter = big_towns[world.rng.gen_range_usize(big_towns.len())];
                crate::plague::spawn_plague_at_town(
                    world,
                    epicenter,
                    Some(format!("The Great Pestilence of Year {}", year)),
                    28,
                    "Global trade traffic carried a virulent new strain across crowded ports.",
                );
                log_chronicle(
                    world,
                    ChronicleCategory::Climate,
                    true,
                    format!("Global Crisis: The Great Pestilence of Year {}", year),
                    "A generation-defining epidemic tested quarantines, apothecaries, and crowns."
                        .to_string(),
                    Some(epicenter),
                    None,
                    Vec::new(),
                    None,
                );
            }
        }
        1 => {
            // Little Ice Age climate shift!
            world.climate.cycle = ClimateCycle::LittleIceAge;
            world.climate.cycle_years_remaining = 12;
            log_chronicle(
                world,
                ChronicleCategory::Climate,
                true,
                format!("Global Crisis: The Frost of Year {}", year),
                "A bitter Little Ice Age chilled harvests and drove desperate winter migrations."
                    .to_string(),
                None,
                None,
                Vec::new(),
                None,
            );
        }
        2 => {
            // Great Schism / Religious Upheaval!
            for f in &mut world.faiths {
                f.fervor = f.fervor.saturating_sub(15).max(20);
            }
            for &tid in living_towns.iter().take(4) {
                if let Some(t) = world.town_mut(tid) {
                    t.unrest = t.unrest.saturating_add(15).min(100);
                }
            }
            log_chronicle(
                world,
                ChronicleCategory::Faith,
                true,
                format!("Global Crisis: The Great Schism of Year {}", year),
                "Bitter doctrinal disputes shook temples and fueled reformist movements.".to_string(),
                None,
                None,
                Vec::new(),
                None,
            );
        }
        _ => {
            // Revolutionary / Constitutional Wave (especially in Era IV-VI)!
            for &tid in living_towns.iter().take(5) {
                if let Some(t) = world.town_mut(tid) {
                    t.unrest = t.unrest.saturating_add(18).min(100);
                    t.colonial_autonomy_desire =
                        t.colonial_autonomy_desire.saturating_add(20).min(100);
                }
            }
            log_chronicle(
                world,
                ChronicleCategory::Politics,
                true,
                format!("Global Crisis: The Charter Wave of Year {}", year),
                "Broadsheets, guilds, and restless dominions demanded charters and liberty."
                    .to_string(),
                None,
                None,
                Vec::new(),
                None,
            );
        }
    }
}
