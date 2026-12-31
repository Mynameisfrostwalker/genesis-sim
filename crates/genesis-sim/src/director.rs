//! Wave 6B Historical Director: 4-phase pacing, gated Black Swan shock decks, strict cooldowns,
//! and readable world-scale crises.

use crate::types::{
    ActiveWorldShock, BiomeRegionKind, ChronicleCategory, ClimateCycle, DirectorPacing,
    DirectorPhase, GovernmentForm, HistoricalDirector, MemoryGroup, MilestoneKind, MilestoneRecord,
    NotableMemoryBank, ShockCard, TimedMemory,
};
use crate::world::SimWorld;

/// StU bit indices reserved for Historical Director events.
const STU_BIT_VOLCANIC_WINTER: u8 = 24;
const STU_BIT_RED_DEATH: u8 = 25;
const STU_BIT_STEPPE_HORDE: u8 = 26;
const STU_BIT_SCHISM_COUNCIL: u8 = 27;
const STU_BIT_SHOCK_SURVIVED: u8 = 28;

/// Initializes the Historical Director with a freshly shuffled 4-card Black Swan deck.
pub fn init_director(world: &mut SimWorld) {
    let mut deck = ShockCard::ALL.to_vec();
    world.rng.shuffle(&mut deck);
    world.director = HistoricalDirector {
        phase: DirectorPhase::BuildUp,
        phase_years_elapsed: 0,
        tension: 20,
        deck,
        active_shocks: Vec::new(),
        total_shocks_triggered: 0,
        cooldown_until_year: 0,
    };
}

/// Minimum simulation year before any Black Swan may fire organically.
fn min_shock_year(pacing: DirectorPacing) -> u32 {
    match pacing {
        DirectorPacing::Calm => 65,
        DirectorPacing::Normal => 50,
        DirectorPacing::Dramatic => 35,
    }
}

/// Mandatory cooldown years enforced after a Black Swan concludes.
fn shock_cooldown_years(pacing: DirectorPacing) -> u32 {
    match pacing {
        DirectorPacing::Calm => 75,
        DirectorPacing::Normal => 55,
        DirectorPacing::Dramatic => 35,
    }
}

/// Realistic duration in years for each Black Swan card.
fn shock_duration_years(world: &mut SimWorld, card: ShockCard) -> u32 {
    match card {
        ShockCard::VolcanicWinter => world.rng.gen_range_u32(3, 6),   // 3..=5 yrs
        ShockCard::RedDeath => world.rng.gen_range_u32(4, 7),         // 4..=6 yrs
        ShockCard::GreatSteppeHorde => world.rng.gen_range_u32(5, 9), // 5..=8 yrs
        ShockCard::SchismCouncil => world.rng.gen_range_u32(4, 7),    // 4..=6 yrs
    }
}

/// Checks whether the world meets the demographic threshold for an organic Red Death outbreak.
fn world_eligible_for_red_death(world: &SimWorld) -> bool {
    let living_towns = world.living_town_count();
    let living_pop: usize = world
        .towns
        .iter()
        .filter(|t| t.alive)
        .map(|t| t.residents.len())
        .sum();
    living_pop >= 250 && living_towns >= 6
}

/// Draws the next eligible Black Swan card from the shuffled deck without repeat until empty.
/// If `RedDeath` is drawn before `living_pop >= 250 && living_towns >= 6`, defers it to the
/// bottom of the deck and draws another eligible card instead.
fn draw_next_eligible_shock_card(world: &mut SimWorld) -> ShockCard {
    if world.director.deck.is_empty() {
        let mut fresh = ShockCard::ALL.to_vec();
        world.rng.shuffle(&mut fresh);
        world.director.deck = fresh;
    }
    let allow_red_death = world_eligible_for_red_death(world);
    let attempts = world.director.deck.len().max(1);
    for _ in 0..attempts {
        if let Some(card) = world.director.deck.pop() {
            if card == ShockCard::RedDeath && !allow_red_death {
                world.director.deck.insert(0, card);
                continue;
            }
            return card;
        }
    }
    ShockCard::VolcanicWinter
}

/// Returns `(buildup_yrs, peak_yrs, relax_yrs, recovery_yrs, peak_tension_trigger)` scaled by pacing.
fn pacing_profile(pacing: DirectorPacing) -> (u16, u16, u16, u16, u8) {
    match pacing {
        DirectorPacing::Calm => (18, 6, 12, 10, 88),
        DirectorPacing::Normal => (12, 6, 8, 6, 76),
        DirectorPacing::Dramatic => (7, 7, 5, 4, 64),
    }
}

/// Advances the 4-phase Historical Director (`BuildUp` -> `Peak` -> `Relax` -> `Recovery`),
/// expires completed shocks, enforces post-shock cooldowns, records `MilestoneKind::WorldShockSurvived`,
/// and triggers at most 1 Black Swan at dramatic peaks once the minimum year and cooldown are met.
pub fn step_year_director(world: &mut SimWorld) {
    let year = world.clock.year;

    // Lazily populate deck if worldgen left `HistoricalDirector::default()`.
    if world.director.deck.is_empty() && world.director.total_shocks_triggered == 0 {
        let mut deck = ShockCard::ALL.to_vec();
        world.rng.shuffle(&mut deck);
        world.director.deck = deck;
    }

    // 1. Expire finished shocks cleanly and validate remaining shock references.
    let mut expired: Vec<ActiveWorldShock> = Vec::new();
    let towns_len = world.towns.len();
    let titles_len = world.titles.len();
    let mut kept: Vec<ActiveWorldShock> = Vec::new();
    for mut sh in world.director.active_shocks.drain(..) {
        if sh.target_town.is_some_and(|tid| tid.index() >= towns_len) {
            sh.target_town = None;
        }
        if sh.target_realm.is_some_and(|rid| rid.index() >= titles_len) {
            sh.target_realm = None;
        }
        if sh.ends_year <= year {
            expired.push(sh);
        } else {
            kept.push(sh);
        }
    }
    // Enforce MAX 1 active shock invariant defensively.
    if kept.len() > 1 {
        kept.truncate(1);
    }
    world.director.active_shocks = kept;

    for sh in expired {
        on_shock_expired(world, &sh);
    }

    // Gentle ongoing ash-cover dissipation once no VolcanicWinter is active.
    if !world.director.has_volcanic_winter() && !world.tile_ecology.is_empty() {
        for eco in &mut world.tile_ecology {
            if eco.ash_cover > 0 {
                eco.ash_cover = eco.ash_cover.saturating_sub(14);
            }
        }
    }

    // 2. Compute world pulse and update phase tension.
    let active_wars = world.active_wars.len().min(6) as u8;
    let active_plagues = world.plagues.iter().filter(|p| p.active).count().min(4) as u8;
    let high_unrest_towns = world
        .towns
        .iter()
        .filter(|t| t.alive && t.unrest >= 45)
        .count()
        .min(6) as u8;
    let pulse = active_wars.saturating_mul(2) + active_plagues.saturating_mul(3) + high_unrest_towns;

    let pacing = world.rules.director_pacing;
    let (buildup_yrs, peak_yrs, relax_yrs, recovery_yrs, peak_trigger) = pacing_profile(pacing);
    let tension_step: u8 = match pacing {
        DirectorPacing::Calm => 4,
        DirectorPacing::Normal => 6,
        DirectorPacing::Dramatic => 10,
    };

    world.director.phase_years_elapsed = world.director.phase_years_elapsed.saturating_add(1);

    match world.director.phase {
        DirectorPhase::BuildUp => {
            let delta = tension_step.saturating_add(pulse / 2);
            world.director.tension = world.director.tension.saturating_add(delta).min(100);
            if world.director.phase_years_elapsed >= buildup_yrs
                || world.director.tension >= peak_trigger
            {
                world.director.phase = DirectorPhase::Peak;
                world.director.phase_years_elapsed = 0;
            }
        }
        DirectorPhase::Peak => {
            world.director.tension = world
                .director
                .tension
                .saturating_add(tension_step / 2)
                .min(100);

            // Organic Black Swan trigger: strictly respects minimum year, cooldown, and MAX 1 active shock.
            if world.director.active_shocks.is_empty()
                && year >= min_shock_year(pacing)
                && year >= world.director.cooldown_until_year
                && world.living_town_count() > 0
                && world.director.phase_years_elapsed >= 1
            {
                let card = draw_next_eligible_shock_card(world);
                trigger_shock(world, card);
            }

            if world.director.phase_years_elapsed >= peak_yrs {
                world.director.phase = DirectorPhase::Relax;
                world.director.phase_years_elapsed = 0;
            }
        }
        DirectorPhase::Relax => {
            let cool = tension_step.saturating_add(4);
            world.director.tension = world.director.tension.saturating_sub(cool);
            if world.director.phase_years_elapsed >= relax_yrs {
                world.director.phase = DirectorPhase::Recovery;
                world.director.phase_years_elapsed = 0;
            }
        }
        DirectorPhase::Recovery => {
            let cool = tension_step;
            world.director.tension = world.director.tension.saturating_sub(cool).max(12);
            if world.director.phase_years_elapsed >= recovery_yrs {
                world.director.phase = DirectorPhase::BuildUp;
                world.director.phase_years_elapsed = 0;
            }
        }
    }
}

fn on_shock_expired(world: &mut SimWorld, shock: &ActiveWorldShock) {
    let year = world.clock.year;
    let cooldown = shock_cooldown_years(world.rules.director_pacing);
    let next_eligible = shock.ends_year.max(year).saturating_add(cooldown);
    world.director.cooldown_until_year = world.director.cooldown_until_year.max(next_eligible);

    let base_why = format!(
        "After {} years of upheaval, the realms weathered {} and began rebuilding.",
        year.saturating_sub(shock.started_year).max(1),
        shock.card.label()
    );
    let why = crate::narrative_db::format_apophenia_why(
        world,
        ChronicleCategory::Climate,
        base_why,
    );
    crate::chronicle::log_chronicle(
        world,
        ChronicleCategory::Climate,
        true,
        format!("{} Subsided", shock.card.label()),
        why,
        shock.target_town,
        shock
            .target_town
            .and_then(|tid| world.town(tid).map(|t| t.center)),
        Vec::new(),
        None,
    );

    crate::narrative_db::record_stu_bit(world, STU_BIT_SHOCK_SURVIVED);

    if !world
        .milestone_records
        .iter()
        .any(|m| m.kind == MilestoneKind::WorldShockSurvived)
    {
        world.milestone_records.push(MilestoneRecord {
            kind: MilestoneKind::WorldShockSurvived,
            unlocked_year: year,
            description: format!(
                "Civilisation endured {} (Years {}–{}).",
                shock.card.label(),
                shock.started_year,
                year
            ),
        });
    }
}

/// Triggers a Black Swan `ShockCard` with concrete, readable world effects, chronicle logging,
/// StU bit tracking, cooldown stamping, and human-labeled ruler world memories. Never invents gold.
pub fn trigger_shock(world: &mut SimWorld, card: ShockCard) {
    let year = world.clock.year;
    world.director.total_shocks_triggered =
        world.director.total_shocks_triggered.saturating_add(1);

    let duration = shock_duration_years(world, card);
    let ends_year = year.saturating_add(duration);
    let cooldown = shock_cooldown_years(world.rules.director_pacing);
    world.director.cooldown_until_year = world
        .director
        .cooldown_until_year
        .max(ends_year.saturating_add(cooldown));

    // Enforce MAX 1 active Black Swan at a time (never stack overlapping shocks).
    world.director.active_shocks.clear();

    let (target_town, target_realm, category, summary, raw_why, stu_bit) = match card {
        ShockCard::VolcanicWinter => apply_volcanic_winter(world, year),
        ShockCard::RedDeath => apply_red_death(world, year),
        ShockCard::GreatSteppeHorde => apply_great_steppe_horde(world, year),
        ShockCard::SchismCouncil => apply_schism_council(world, year),
    };

    crate::narrative_db::record_stu_bit(world, stu_bit);

    let formatted_why = crate::narrative_db::format_apophenia_why(world, category, raw_why);
    let tile = target_town.and_then(|tid| world.town(tid).map(|t| t.center));

    crate::chronicle::log_chronicle(
        world,
        category,
        true,
        format!("Black Swan: {}", card.label()),
        formatted_why,
        target_town,
        tile,
        Vec::new(),
        None,
    );

    // Record a notable world memory with a crisp human-readable label on living top-level rulers.
    let human_tag = card.label().to_string();
    let ruler_ids: Vec<_> = world
        .titles
        .iter()
        .filter(|t| t.dissolved_year.is_none() && t.de_facto_liege.is_none())
        .filter_map(|t| t.holder)
        .collect();
    for rid in ruler_ids {
        if let Some(p) = world.person_mut(rid) {
            if p.alive {
                let bank = p
                    .memory_bank
                    .get_or_insert_with(NotableMemoryBank::default);
                crate::narrative_db::push_notable_memory(
                    bank,
                    TimedMemory {
                        year,
                        group: MemoryGroup::World,
                        weight: 85,
                        tag: human_tag.clone(),
                        text: summary.clone(),
                    },
                );
            }
        }
    }

    world.director.active_shocks.push(ActiveWorldShock {
        card,
        started_year: year,
        ends_year,
        target_town,
        target_realm,
        summary,
    });
}

fn apply_volcanic_winter(
    world: &mut SimWorld,
    year: u32,
) -> (
    Option<crate::id::TownId>,
    Option<crate::id::TitleId>,
    ChronicleCategory,
    String,
    String,
    u8,
) {
    // Deposit volcanic ash across tile_ecology (bounded 0..=100).
    let ash_boost: u8 = 42;
    for eco in &mut world.tile_ecology {
        eco.ash_cover = eco.ash_cover.saturating_add(ash_boost).min(100);
    }

    // Shift climate toward LittleIceAge if currently mild or bountiful.
    if matches!(
        world.climate.cycle,
        ClimateCycle::Mild | ClimateCycle::BountifulEra
    ) {
        world.climate.cycle = ClimateCycle::LittleIceAge;
    }

    // Drop granary reserves & raise food prices across living towns (no gold created).
    let mut hardest_hit: Option<crate::id::TownId> = None;
    let mut max_pop: usize = 0;
    for t in &mut world.towns {
        if !t.alive {
            continue;
        }
        let loss = (t.granary_food * 3) / 10;
        t.granary_food = t.granary_food.saturating_sub(loss);
        t.food_price_bp = t.food_price_bp.saturating_add(65).min(500);
        t.unrest = t.unrest.saturating_add(9).min(100);
        if t.residents.len() >= max_pop {
            max_pop = t.residents.len();
            hardest_hit = Some(t.id);
        }
    }

    let target_realm = hardest_hit.and_then(|tid| crate::titles::town_top_realm(world, tid));
    let summary = format!(
        "A distant caldera veiled the skies in ash during Year {}, chilling harvests and thinning granaries.",
        year
    );
    let why = "Ash-darkened skies blighted crops across the realm, driving up grain prices and winter unrest.".to_string();
    (
        hardest_hit,
        target_realm,
        ChronicleCategory::Climate,
        summary,
        why,
        STU_BIT_VOLCANIC_WINTER,
    )
}

fn apply_red_death(
    world: &mut SimWorld,
    year: u32,
) -> (
    Option<crate::id::TownId>,
    Option<crate::id::TitleId>,
    ChronicleCategory,
    String,
    String,
    u8,
) {
    // Pick the busiest major trade hub (highest trade partner count + population) without an active plague.
    let target_town = world
        .towns
        .iter()
        .filter(|t| t.alive && t.plague_id.is_none())
        .max_by_key(|t| {
            (
                t.trade_partners.len() * 16 + t.residents.len(),
                std::cmp::Reverse(t.id.0),
            )
        })
        .or_else(|| {
            world
                .towns
                .iter()
                .filter(|t| t.alive)
                .max_by_key(|t| (t.residents.len(), std::cmp::Reverse(t.id.0)))
        })
        .map(|t| t.id);

    let mut town_name = String::from("the heartlands");
    let mut spread_names: Vec<String> = Vec::new();
    if let Some(tid) = target_town {
        if let Some(t) = world.town(tid) {
            town_name = t.name.clone();
        }
        let spawned = crate::plague::spawn_plague_at_town(
            world,
            tid,
            Some("The Red Death".to_string()),
            64,
            "A virulent hemorrhagic pestilence arrived at a major trade hub along crowded caravan and harbour lanes.",
        );
        if let Some(pid) = spawned {
            if let Some(wave) = world.plagues.get_mut(pid.index()) {
                wave.infectivity = wave.infectivity.max(68);
            }
            if let Some(t) = world.town_mut(tid) {
                t.plague_severity = t.plague_severity.saturating_add(20).min(95);
                t.unrest = t.unrest.saturating_add(10).min(100);
            }
            // Seed the virulent multi-town wave into up to 2 direct trade partners so it spreads realistically.
            let partners: Vec<_> = world
                .town(tid)
                .map(|t| t.trade_partners.iter().copied().collect())
                .unwrap_or_default();
            for partner_id in partners.into_iter().take(2) {
                if let Some(pt) = world.town(partner_id) {
                    if pt.alive {
                        spread_names.push(pt.name.clone());
                        crate::plague::expose_town_to_plague(
                            world,
                            partner_id,
                            pid,
                            "infected merchant caravan",
                        );
                    }
                }
                if let Some(pt) = world.town_mut(partner_id) {
                    if pt.alive {
                        pt.unrest = pt.unrest.saturating_add(6).min(100);
                    }
                }
            }
        }
    }

    let target_realm = target_town.and_then(|tid| crate::titles::town_top_realm(world, tid));
    let summary = if spread_names.is_empty() {
        format!(
            "The Red Death struck the trade hub of {} in Year {}, terrifying ports and market towns.",
            town_name, year
        )
    } else {
        format!(
            "The Red Death erupted in {} in Year {} and raced along trade lanes toward {}.",
            town_name,
            year,
            spread_names.join(" and ")
        )
    };
    let why = format!(
        "A virulent fever broke out in the trade hub of {}, overwhelming apothecaries and spreading along busy merchant routes.",
        town_name
    );
    (
        target_town,
        target_realm,
        ChronicleCategory::Climate,
        summary,
        why,
        STU_BIT_RED_DEATH,
    )
}

fn apply_great_steppe_horde(
    world: &mut SimWorld,
    year: u32,
) -> (
    Option<crate::id::TownId>,
    Option<crate::id::TitleId>,
    ChronicleCategory,
    String,
    String,
    u8,
) {
    // Prefer an active SteppeKhanate realm; otherwise any active independent realm near Steppe/frontier.
    let steppe_realm = world
        .titles
        .iter()
        .find(|t| {
            t.dissolved_year.is_none()
                && t.de_facto_liege.is_none()
                && t.government == GovernmentForm::SteppeKhanate
        })
        .map(|t| t.id)
        .or_else(|| {
            world
                .towns
                .iter()
                .filter(|t| {
                    t.alive && {
                        let rid = world.tile(t.center.0, t.center.1).region_id;
                        world
                            .regions
                            .get(rid.index())
                            .is_some_and(|r| r.kind == BiomeRegionKind::Steppe)
                    }
                })
                .filter_map(|t| crate::titles::town_top_realm(world, t.id))
                .next()
        })
        .or_else(|| {
            world
                .titles
                .iter()
                .find(|t| t.dissolved_year.is_none() && t.de_facto_liege.is_none())
                .map(|t| t.id)
        });

    let mut horde_name = String::from("the steppe clans");
    if let Some(rid) = steppe_realm {
        if let Some(title) = world.title_mut(rid) {
            title.herd_strength = title.herd_strength.saturating_add(350);
            title.threat = title.threat.saturating_add(22).min(100);
            horde_name = title.name.clone();
        }
    }

    // Boost herd_strength on all steppe khanates and raise frontier unrest on border towns.
    for title in &mut world.titles {
        if title.dissolved_year.is_none() && title.government == GovernmentForm::SteppeKhanate {
            title.herd_strength = title.herd_strength.saturating_add(200);
        }
    }

    let mut frontier_town: Option<crate::id::TownId> = None;
    for t in &mut world.towns {
        if !t.alive {
            continue;
        }
        if t.is_border_fortress || t.wall_tier <= 1 {
            t.unrest = t.unrest.saturating_add(14).min(100);
            t.war_exhaustion = t.war_exhaustion.saturating_add(10).min(100);
            if frontier_town.is_none() {
                frontier_town = Some(t.id);
            }
        }
    }
    if frontier_town.is_none() {
        frontier_town = steppe_realm.and_then(|rid| crate::titles::realm_capital_town(world, rid));
    }

    let summary = format!(
        "Horse banners rallied around {} in Year {}, sending shockwaves along every frontier.",
        horde_name, year
    );
    let why = format!(
        "United steppe riders swelled the war-herds of {}, unsettling border garrisons and trade roads.",
        horde_name
    );
    (
        frontier_town,
        steppe_realm,
        ChronicleCategory::War,
        summary,
        why,
        STU_BIT_STEPPE_HORDE,
    )
}

fn apply_schism_council(
    world: &mut SimWorld,
    year: u32,
) -> (
    Option<crate::id::TownId>,
    Option<crate::id::TitleId>,
    ChronicleCategory,
    String,
    String,
    u8,
) {
    // Find the faith with the most living towns (or the first faith).
    let mut faith_counts: std::collections::BTreeMap<crate::id::FaithId, usize> =
        std::collections::BTreeMap::new();
    for t in &world.towns {
        if t.alive {
            if let Some(fid) = t.faith_id {
                *faith_counts.entry(fid).or_insert(0) += 1;
            }
        }
    }
    let target_faith = faith_counts
        .into_iter()
        .max_by_key(|&(fid, cnt)| (cnt, std::cmp::Reverse(fid.0)))
        .map(|(fid, _)| fid)
        .or_else(|| world.faiths.first().map(|f| f.id));

    let mut faith_name = String::from("the High Church");
    let mut holy_town: Option<crate::id::TownId> = None;
    let mut head_person: Option<crate::id::PersonId> = None;

    if let Some(fid) = target_faith {
        if let Some(f) = world.faiths.get_mut(fid.index()) {
            faith_name = f.name.clone();
            f.clerical_decadence = f.clerical_decadence.saturating_add(24).min(100);
            f.fervor = f.fervor.saturating_sub(18).max(15);
            holy_town = f.holy_site_town;
            head_person = f.head_of_faith;
        }
    }

    // Add minor clerical decadence to other faiths too to reflect continent-wide theological dispute.
    for f in &mut world.faiths {
        if Some(f.id) != target_faith {
            f.clerical_decadence = f.clerical_decadence.saturating_add(10).min(100);
            f.fervor = f.fervor.saturating_sub(8).max(15);
        }
    }

    if let Some(hid) = head_person {
        if let Some(p) = world.person_mut(hid) {
            if p.alive {
                p.stress = p.stress.saturating_add(14).min(100);
            }
        }
    }

    let mut fallback_town: Option<crate::id::TownId> = None;
    for t in &mut world.towns {
        if !t.alive {
            continue;
        }
        if t.faith_id == target_faith {
            t.unrest = t.unrest.saturating_add(11).min(100);
            if fallback_town.is_none() {
                fallback_town = Some(t.id);
            }
        }
    }

    let target_town = holy_town
        .filter(|&tid| world.town(tid).is_some_and(|t| t.alive))
        .or(fallback_town);
    let target_realm = target_town.and_then(|tid| crate::titles::town_top_realm(world, tid));

    let summary = format!(
        "A fractious council split {} in Year {}, eroding clerical fervor and sowing doctrinal unrest.",
        faith_name, year
    );
    let why = format!(
        "Rival prelates denounced corruption within {}, deepening clerical decadence and fracturing pious obedience.",
        faith_name
    );
    (
        target_town,
        target_realm,
        ChronicleCategory::Faith,
        summary,
        why,
        STU_BIT_SCHISM_COUNCIL,
    )
}
