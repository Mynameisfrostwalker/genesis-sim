//! Carrier-Driven Plagues (spreading strictly along physical caravans, ships, armies, and refugees),
//! Apothecary/Quarantine/Mythic mitigation, Acquired Immunity memory, Siege Sickness,
//! and Skilled Refugee Brain Drain.
//! Owned in Wave 2B by `sim-war-mystic`.

use crate::id::{PlagueId, TownId};
use crate::types::{
    ActivityMode, ArtifactKind, BuildingKind, ChronicleCategory, CraftKind, DeathCause,
    FieldMissionKind, GoodKind, OrderKind, Person, PlagueWave, SiteKind, SocialRole, TechId,
    TerrainKind, Town,
};
use crate::world::SimWorld;
use std::collections::BTreeSet;

/// Density-dependent plague exposure probability in basis points (`0..=10_000`) with
/// 64-strain bitmask herd immunity (`Person.immune_strains_mask`), settlement density firebreaks
/// (`< 12` pop = 0.35x, packed capitals = 1.50x), and `QuarantineLazarettos` mitigation (0.40x).
pub fn seasonal_plague_exposure_bp(
    person: &Person,
    town: &Town,
    strain_id: u16,
    base_virulence_bp: u16,
    has_lazaretto: bool,
) -> u16 {
    let bit = 1u64 << (strain_id % 64);
    if (person.immune_strains_mask & bit) != 0 {
        return 0;
    }
    let pop = town.residents.len();
    let density_mult_pct: u32 = if pop < 12 {
        35 // Sparse hamlet density firebreak
    } else if pop < 25 {
        70
    } else if pop < 50 {
        100
    } else if pop < 90 {
        125
    } else {
        150 // Packed capital accelerates contagion
    };
    let mut bp = ((base_virulence_bp as u32) * density_mult_pct) / 100;
    if has_lazaretto || town.known_techs.contains(&TechId::QuarantineLazarettos) {
        bp = (bp * 40) / 100;
    }
    if town.gates_quarantined {
        bp = (bp * 65) / 100;
    }
    bp.min(10_000) as u16
}

const PLAGUE_NAMES: [&str; 8] = [
    "The Pale Sweat",
    "The Red Flux",
    "The Ash Fever",
    "The Grey Rot",
    "The Winter Pox",
    "The Black Cough",
    "The Mire Ague",
    "The Weeping Blight",
];

/// Spawns a new carrier-driven epidemic at `origin_town`.
pub fn spawn_plague_at_town(
    world: &mut SimWorld,
    origin_town: TownId,
    custom_name: Option<String>,
    lethality: u8,
    why: &str,
) -> Option<PlagueId> {
    let (town_name, tile, already_plagued) = {
        let t = world.town(origin_town)?;
        if !t.alive {
            return None;
        }
        (t.name.clone(), t.center, t.plague_id.is_some())
    };
    if already_plagued {
        return world.town(origin_town).and_then(|t| t.plague_id);
    }

    let id = PlagueId(world.plagues.len() as u32);
    let base_name = custom_name.unwrap_or_else(|| {
        PLAGUE_NAMES[world.rng.gen_range_usize(PLAGUE_NAMES.len())].to_string()
    });
    let mut active_towns = BTreeSet::new();
    active_towns.insert(origin_town);

    let is_major_wave = lethality >= 32
        || base_name.contains("Red Death")
        || base_name.contains("Great Pestilence");
    world.plagues.push(PlagueWave {
        id,
        name: base_name.clone(),
        origin_town,
        started_year: world.clock.year,
        lethality: lethality.clamp(10, 85),
        infectivity: if is_major_wave { 58 } else { 45 },
        active_towns,
        total_deaths: 0,
        active: true,
        origin_chronicle_id: None,
    });

    if let Some(t) = world.town_mut(origin_town) {
        t.plague_id = Some(id);
        t.plague_severity = if is_major_wave { 76 } else { 48 };
    }

    let cid = crate::chronicle::log_chronicle(
        world,
        ChronicleCategory::Climate,
        true,
        format!("{} broke out in {}", base_name, town_name),
        why.to_string(),
        Some(origin_town),
        Some(tile),
        Vec::new(),
        None,
    );
    if let Some(w) = world.plagues.get_mut(id.index()) {
        w.origin_chronicle_id = Some(cid);
    }
    Some(id)
}

/// Exposes `target_town` to `plague_id` via a physical carrier (caravan, ship, army, or refugee).
/// Quarantine, Hollow Oak, Lantern of the Dawn, and Bough of the World-Tree strongly block infection!
pub fn expose_town_to_plague(
    world: &mut SimWorld,
    target_town: TownId,
    plague_id: PlagueId,
    carrier_label: &str,
) {
    let Some(wave) = world.plagues.get(plague_id.index()) else {
        return;
    };
    if !wave.active {
        return;
    }
    let wave_name = wave.name.clone();
    let base_infectivity = wave.infectivity as u32;
    let origin_cid = wave.origin_chronicle_id;

    let (town_name, tile, gates_quarantined, has_quarantine_tech, has_lazaretto, pop_len) = {
        let Some(t) = world.town(target_town) else {
            return;
        };
        if !t.alive || t.plague_id.is_some() {
            return;
        }
        (
            t.name.clone(),
            t.center,
            t.gates_quarantined,
            t.known_techs.contains(&TechId::Quarantine),
            t.known_techs.contains(&TechId::QuarantineLazarettos),
            t.residents.len(),
        )
    };

    // Density firebreak + Hollow Oak + QuarantineLazarettos + Quarantine + Artifacts!
    let mut chance = base_infectivity;
    if pop_len < 12 {
        chance = (chance * 35) / 100;
    } else if pop_len >= 90 {
        chance = (chance * 135) / 100;
    }
    if has_lazaretto && (carrier_label.contains("ship") || carrier_label.contains("cog")) {
        chance = (chance * 25) / 100; // QuarantineLazarettos cuts maritime entry by 75%!
    } else if has_lazaretto {
        chance = (chance * 55) / 100;
    }
    if crate::mystic::town_has_site_kind(world, target_town, SiteKind::HollowOak) {
        chance = chance.saturating_mul(25) / 100;
    }
    if gates_quarantined {
        let reduction = if has_quarantine_tech { 30 } else { 50 };
        chance = (chance * reduction) / 100;
    }
    if town_holds_artifact(world, target_town, ArtifactKind::BoughOfTheWorldTree)
        || town_holds_artifact(world, target_town, ArtifactKind::LanternOfTheDawn)
    {
        chance = (chance * 55) / 100;
    }

    if !world.rng.chance_pct(chance.clamp(3, 85)) {
        return;
    }
    let is_major_wave = world
        .plagues
        .get(plague_id.index())
        .is_some_and(|w| w.lethality >= 32 || w.name.contains("Red Death"));
    if let Some(tm) = world.town_mut(target_town) {
        tm.plague_id = Some(plague_id);
        tm.plague_severity = if is_major_wave { 68 } else { 40 };
    }
    if let Some(wm) = world.plagues.get_mut(plague_id.index()) {
        wm.active_towns.insert(target_town);
    }

    let why_line = if carrier_label.contains("caravan") {
        "It came up the road with a caravan.".to_string()
    } else if carrier_label.contains("ship") || carrier_label.contains("cog") {
        "It arrived by merchant ship.".to_string()
    } else if carrier_label.contains("arm") || carrier_label.contains("soldier") {
        "It arrived with returning soldiers.".to_string()
    } else if carrier_label.contains("refugee") {
        "It arrived with fleeing refugees.".to_string()
    } else {
        format!("Physical {} carried contagion into {}.", carrier_label, town_name)
    };
    crate::chronicle::log_chronicle(
        world,
        ChronicleCategory::Climate,
        false,
        format!("{} spread to {} via {}", wave_name, town_name, carrier_label),
        why_line,
        Some(target_town),
        Some(tile),
        Vec::new(),
        origin_cid,
    );
}

/// Daily plague progression, strict carrier transmission, AI quarantine decisions,
/// Apothecary/Mythic mitigation, mortality/acquired immunity, and Skilled Refugee Brain Drain.
pub fn step_day_plagues(world: &mut SimWorld) {
    // 1. Rare organic emergence in overcrowded / famished towns (max 1 active wave, >= 20y gap;
    // small settlements < 28 pop are shielded from organic major outbreaks).
    let active_waves = world.plagues.iter().filter(|p| p.active).count();
    let last_plague_year = world.plagues.last().map(|p| p.started_year).unwrap_or(0);
    if active_waves == 0
        && world.clock.year >= 24
        && world.clock.year >= last_plague_year.saturating_add(20)
        && world.rng.chance_bp(8)
    {
        let candidate = world
            .towns
            .iter()
            .find_map(|t| {
                if !t.alive || t.plague_id.is_some() || t.residents.len() < 24 {
                    return None;
                }
                let is_jungle = world.tile(t.center.0, t.center.1).terrain == TerrainKind::Jungle;
                let has_herbalism = t.known_techs.contains(&TechId::Herbalism);
                let has_apoth = t.buildings.iter().any(|bid| {
                    world
                        .buildings
                        .get(bid.index())
                        .is_some_and(|b| b.kind == BuildingKind::Apothecary)
                });
                if is_jungle
                    && world.clock.year >= 35
                    && !has_herbalism
                    && !has_apoth
                    && t.residents.len() >= 28
                {
                    return Some((
                        t.id,
                        28u8,
                        "Humid jungle miasma without herbal remedies sparked a tropical fever.",
                    ));
                }
                if (t.residents.len() >= 34 && t.granary_food < 20)
                    || (t.under_siege.is_some() && t.siege_stores_days <= 6)
                {
                    return Some((
                        t.id,
                        26u8,
                        "Overcrowding, squalor, and depleted granaries sparked an epidemic.",
                    ));
                }
                None
            });
        if let Some((tid, leth, why)) = candidate {
            spawn_plague_at_town(world, tid, None, leth, why);
        }
    }

    // 1b. Proactive AI Quarantines driven by `Town::intel` (`last_known_plague`)!
    // Towns that hear via physical carriers of a plague in a known neighbor proactively seal gates,
    // and reopen gates once intel clears and the town itself is healthy.
    let cur_year = world.clock.year;
    let healthy_town_ids: Vec<TownId> = world
        .towns
        .iter()
        .filter(|t| t.alive && t.plague_id.is_none())
        .map(|t| t.id)
        .collect();
    for tid in healthy_town_ids {
        let ruler_id = world
            .town(tid)
            .and_then(|t| world.title(t.barony_title))
            .and_then(|ti| ti.holder);
        if ruler_id.is_some() && world.inhabited_person == ruler_id {
            continue;
        }
        let (has_plague_intel, has_q_tech, already_q) = world
            .town(tid)
            .map(|t| {
                let intel_alarm = t.intel.values().any(|rec| {
                    rec.last_known_plague
                        && cur_year <= rec.last_updated_year.saturating_add(2)
                        && (t.known_towns.contains(&rec.target_town)
                            || t.trade_partners.contains(&rec.target_town))
                });
                (
                    intel_alarm,
                    t.known_techs.contains(&TechId::Quarantine),
                    t.gates_quarantined,
                )
            })
            .unwrap_or((false, false, false));
        if has_plague_intel && !already_q {
            let cautious_or_tech = has_q_tech
                || ruler_id
                    .and_then(|r| world.person(r))
                    .map(|p| p.mind.generous_vs_greedy >= -15)
                    .unwrap_or(true);
            if cautious_or_tech {
                if let Some(t) = world.town_mut(tid) {
                    t.gates_quarantined = true;
                }
            }
        } else if !has_plague_intel && already_q {
            if let Some(t) = world.town_mut(tid) {
                t.gates_quarantined = false;
            }
        }
    }

    if world.plagues.iter().all(|p| !p.active) {
        return;
    }

    // 2. Strictly physical carrier transmission along active caravans, ships, and armies!
    let caravan_links: Vec<(TownId, TownId, PlagueId)> = world
        .caravans
        .iter()
        .filter(|c| c.active)
        .filter_map(|c| {
            let src = if c.returning { c.target_town } else { c.origin_town };
            let dst = if c.returning { c.origin_town } else { c.target_town };
            let pid = world.town(src).and_then(|t| t.plague_id)?;
            let dst_tile = world.town(dst)?.center;
            if crate::travel::chebyshev_dist(c.tile, dst_tile) <= 3 {
                Some((src, dst, pid))
            } else {
                None
            }
        })
        .collect();
    for (_src, dst, pid) in caravan_links {
        expose_town_to_plague(world, dst, pid, "merchant caravans");
    }

    let ship_links: Vec<(TownId, PlagueId)> = world
        .ships
        .iter()
        .filter(|s| s.active)
        .filter_map(|s| {
            let src = s.owner_town?;
            let dst = s.target_town?;
            let pid = world.town(src).and_then(|t| t.plague_id)?;
            let dst_tile = world.town(dst)?.center;
            if crate::travel::chebyshev_dist(s.tile, dst_tile) <= 4 {
                Some((dst, pid))
            } else {
                None
            }
        })
        .collect();
    for (dst, pid) in ship_links {
        expose_town_to_plague(world, dst, pid, "visiting ships");
    }

    let army_links: Vec<(TownId, PlagueId)> = world
        .armies
        .iter()
        .filter(|a| a.active && a.embarked_ship.is_none())
        .filter_map(|a| {
            let plagued_src = a
                .source_towns
                .iter()
                .find_map(|&st| world.town(st).and_then(|t| t.plague_id))?;
            let near_town = world
                .towns
                .iter()
                .find(|t| {
                    t.alive
                        && t.plague_id.is_none()
                        && crate::travel::chebyshev_dist(t.center, a.tile) <= 3
                })?
                .id;
            Some((near_town, plagued_src))
        })
        .collect();
    for (dst, pid) in army_links {
        expose_town_to_plague(world, dst, pid, "marching armies");
    }

    // 3. Process each currently plagued town.
    let plagued_towns: Vec<(TownId, PlagueId)> = world
        .towns
        .iter()
        .filter_map(|t| {
            if t.alive {
                t.plague_id.map(|pid| (t.id, pid))
            } else {
                None
            }
        })
        .collect();

    for (town_id, plague_id) in plagued_towns {
        let Some(lethality) = world.plagues.get(plague_id.index()).map(|w| w.lethality) else {
            continue;
        };

        // AI rulers decide whether to Close Gates & Ports (Quarantine vs Keep Trade Open).
        let ruler_id = world
            .town(town_id)
            .and_then(|t| world.title(t.barony_title))
            .and_then(|ti| ti.holder);
        let is_player_controlled = ruler_id.is_some() && world.inhabited_person == ruler_id;
        if !is_player_controlled {
            let (sev, has_q_tech, already_q) = world
                .town(town_id)
                .map(|t| {
                    (
                        t.plague_severity,
                        t.known_techs.contains(&TechId::Quarantine),
                        t.gates_quarantined,
                    )
                })
                .unwrap_or((0, false, false));
            if !already_q && sev >= 28 {
                let greedy_bias = ruler_id
                    .and_then(|r| world.person(r))
                    .map(|p| p.mind.generous_vs_greedy < -25)
                    .unwrap_or(false);
                let threshold = if has_q_tech {
                    28
                } else if greedy_bias {
                    52
                } else {
                    38
                };
                if sev >= threshold {
                    if let Some(t) = world.town_mut(town_id) {
                        t.gates_quarantined = true;
                    }
                }
            }
        }

        // Compute mortality mitigation from living active Apothecary workers, Buildings, Herbs,
        // Quarantine, Holy Orders, Mythic Sites & Artifacts, plus Jungle tropical risk!
        let mut lethality_mult: u32 = 100;
        let (has_apothecary_bldg, is_jungle_unprotected, active_apoth_eff) = world
            .town(town_id)
            .map(|t| {
                let bldg = t.buildings.iter().any(|bid| {
                    world
                        .buildings
                        .get(bid.index())
                        .is_some_and(|b| b.kind == BuildingKind::Apothecary)
                });
                let is_jungle = world.tile(t.center.0, t.center.1).terrain == TerrainKind::Jungle;
                let has_herb = t.known_techs.contains(&TechId::Herbalism);
                let mut eff = 0u32;
                for &pid in &t.residents {
                    if let Some(p) = world.person(pid) {
                        if p.alive
                            && p.age >= 16
                            && matches!(p.activity, ActivityMode::InTown { .. })
                            && matches!(
                                p.role,
                                SocialRole::Burgher {
                                    craft: CraftKind::Apothecary,
                                    ..
                                }
                            )
                        {
                            let skill_f = 70 + ((p.skills.scholarship as u32) * 60) / 100;
                            let mood_f = (((100u32.saturating_sub((p.stress / 2) as u32))
                                * (60 + ((p.health as u32) * 40) / 100))
                                / 100)
                                .clamp(55, 115);
                            eff = eff.saturating_add((skill_f * mood_f) / 100);
                        }
                    }
                }
                (bldg, is_jungle && !has_herb && !bldg && eff == 0, eff)
            })
            .unwrap_or((false, false, 0));

        if is_jungle_unprotected {
            lethality_mult = lethality_mult.saturating_add(20);
        }
        if has_apothecary_bldg {
            lethality_mult = lethality_mult.saturating_sub(15);
        }
        if active_apoth_eff > 0 {
            let worker_cut = ((active_apoth_eff * 15) / 100).clamp(8, 35);
            lethality_mult = lethality_mult.saturating_sub(worker_cut);
            // Active Apothecaries actively tend & heal sick residents each day!
            let heal_quota = (1 + active_apoth_eff / 110).min(3) as usize;
            let sick_list: Vec<crate::id::PersonId> = world
                .town(town_id)
                .map(|t| {
                    t.residents
                        .iter()
                        .copied()
                        .filter(|&pid| {
                            world
                                .person(pid)
                                .is_some_and(|p| p.alive && p.health < 80)
                        })
                        .take(heal_quota)
                        .collect()
                })
                .unwrap_or_default();
            for spid in sick_list {
                if let Some(p) = world.person_mut(spid) {
                    p.health = p.health.saturating_add(6).min(100);
                }
            }
        }
        let has_apothecary = has_apothecary_bldg || active_apoth_eff > 0;
        if world
            .town(town_id)
            .is_some_and(|t| t.known_techs.contains(&TechId::PublicHospitals))
        {
            lethality_mult = lethality_mult.saturating_sub(25);
        }
        let has_herbs = world
            .town(town_id)
            .is_some_and(|t| t.stockpiles[GoodKind::Herbs as usize] > 0);
        if has_herbs {
            lethality_mult = lethality_mult.saturating_sub(15);
            if world.rng.chance_pct(25) {
                if let Some(t) = world.town_mut(town_id) {
                    t.stockpiles[GoodKind::Herbs as usize] =
                        t.stockpiles[GoodKind::Herbs as usize].saturating_sub(1);
                }
            }
        }
        if world.town(town_id).is_some_and(|t| t.gates_quarantined) {
            lethality_mult = lethality_mult.saturating_sub(15);
        }
        if crate::mystic::town_has_site_kind(world, town_id, SiteKind::HollowOak) {
            lethality_mult = lethality_mult.saturating_sub(35);
        }
        if crate::mystic::town_has_site_kind(world, town_id, SiteKind::WeepingMonolith) {
            lethality_mult = lethality_mult.saturating_sub(20);
        }
        if town_holds_artifact(world, town_id, ArtifactKind::LanternOfTheDawn)
            || town_holds_artifact(world, town_id, ArtifactKind::VialOfTheMire)
            || town_holds_artifact(world, town_id, ArtifactKind::BoughOfTheWorldTree)
        {
            lethality_mult = lethality_mult.saturating_sub(25);
        }
        if world
            .orders
            .iter()
            .any(|o| o.commandery_town == town_id && o.kind == OrderKind::MonasticScholars)
        {
            lethality_mult = lethality_mult.saturating_sub(15);
        }
        lethality_mult = lethality_mult.max(15);

        // Sample up to 2 susceptible residents per day (checked against BOTH `plague_immune` and 64-strain `immune_strains_mask`).
        let strain_id = plague_id.0 as u16;
        let strain_bit = 1u64 << (strain_id % 64);
        let has_lazaretto = world
            .town(town_id)
            .is_some_and(|t| t.known_techs.contains(&TechId::QuarantineLazarettos));
        let susceptible: Vec<crate::id::PersonId> = world
            .town(town_id)
            .map(|t| {
                t.residents
                    .iter()
                    .copied()
                    .filter(|&pid| {
                        world.person(pid).is_some_and(|p| {
                            p.alive
                                && !p.plague_immune.contains(&plague_id)
                                && (p.immune_strains_mask & strain_bit) == 0
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();

        let severity = world.town(town_id).map(|t| t.plague_severity).unwrap_or(0);
        let is_red_death = world
            .plagues
            .get(plague_id.index())
            .is_some_and(|w| w.name.contains("Red Death") || w.lethality >= 45);
        let samples = if is_red_death {
            (susceptible.len() / 14).clamp(1, 3)
        } else if susceptible.len() > 24 && severity >= 35 {
            2
        } else {
            1
        };

        let town_pop = world.town(town_id).map(|t| t.residents.len()).unwrap_or(0);
        let density_risk: u32 = if town_pop >= 70 {
            10
        } else if town_pop >= 35 {
            5
        } else {
            0
        };

        for _ in 0..samples {
            if susceptible.is_empty() {
                break;
            }
            let pid = susceptible[world.rng.gen_range_usize(susceptible.len())];
            let exposure_bp = match (world.person(pid), world.town(town_id)) {
                (Some(p), Some(t)) if p.alive => seasonal_plague_exposure_bp(
                    p,
                    t,
                    strain_id,
                    (severity as u16).saturating_mul(60).clamp(900, 5_500),
                    has_lazaretto,
                ),
                _ => continue,
            };
            if exposure_bp == 0 || !world.rng.chance_bp(exposure_bp as u32) {
                continue;
            }
            let age_risk: u32 = world
                .person(pid)
                .map(|p| {
                    let mut r = 0u32;
                    if p.age >= 55 {
                        r += 14;
                    } else if p.age < 12 {
                        r += 8;
                    }
                    if p.health < 50 {
                        r += 10;
                    }
                    r
                })
                .unwrap_or(0);
            // Balanced historical case-fatality once exposed: ~10–30% wave loss (never 0, never 90% wipe!)
            let base_virulence: u32 = if is_red_death {
                (lethality as u32).clamp(32, 46)
            } else {
                (lethality as u32).clamp(18, 30)
            };
            let death_chance =
                (((base_virulence * lethality_mult) / 100) + age_risk + density_risk).clamp(8, 46);

            // Protect small settlements (<= 10 residents) from plague extinction; survivors gain immunity!
            let cur_pop = world.town(town_id).map(|t| t.residents.len()).unwrap_or(0);
            if cur_pop > 10 && world.rng.chance_pct(death_chance) {
                crate::people::on_person_died(world, pid, DeathCause::Plague);
                if let Some(w) = world.plagues.get_mut(plague_id.index()) {
                    w.total_deaths = w.total_deaths.saturating_add(1);
                }
            } else if let Some(p) = world.person_mut(pid) {
                // Survived exposure -> acquires lasting 64-strain bitmask + wave immunity!
                p.plague_immune.insert(plague_id);
                p.immune_strains_mask |= strain_bit;
                p.health = p.health.saturating_sub(10).max(25);
            }
        }

        // Trigger Skilled Refugee Brain Drain on severe epidemics!
        if severity >= 45 && world.rng.chance_pct(10) {
            trigger_refugee_brain_drain(world, town_id, "a severe plague outbreak");
        }

        // Natural epidemic burnout as herd immunity rises and active Apothecaries/quarantine act.
        // Major waves (Red Death / Great Pestilence) persist realistically across 4–12 seasons while susceptibles remain!
        let is_major_wave = world
            .plagues
            .get(plague_id.index())
            .is_some_and(|w| w.lethality >= 32 || w.name.contains("Red Death"));
        let apoth_decay: u8 = if active_apoth_eff > 0 {
            (1 + (active_apoth_eff / 100)).min(4) as u8
        } else {
            0
        };
        let mut decay: u8 = if susceptible.len() <= 3 {
            6
        } else if is_major_wave && !has_apothecary {
            1
        } else if has_apothecary || world.town(town_id).is_some_and(|t| t.gates_quarantined) {
            (if is_major_wave { 2u8 } else { 3u8 }).saturating_add(apoth_decay)
        } else if is_jungle_unprotected {
            1
        } else {
            2
        };
        decay = decay.clamp(1, 9);

        let mut cleared = false;
        if let Some(t) = world.town_mut(town_id) {
            t.plague_severity = t.plague_severity.saturating_sub(decay);
            if t.plague_severity == 0 {
                t.plague_id = None;
                t.gates_quarantined = false;
                cleared = true;
            }
        }
        if cleared {
            // Black Death Wage Surge: >= 20% adult labor loss boosts `dynamic_wage_bp` & breaks up unworked noble estates!
            let started_year = world
                .plagues
                .get(plague_id.index())
                .map(|w| w.started_year)
                .unwrap_or(0);
            let origin_cid = world
                .plagues
                .get(plague_id.index())
                .and_then(|w| w.origin_chronicle_id);
            apply_black_death_labor_shock(world, town_id, started_year, origin_cid);

            if let Some(w) = world.plagues.get_mut(plague_id.index()) {
                w.active_towns.remove(&town_id);
                if w.active_towns.is_empty() {
                    w.active = false;
                    let wname = w.name.clone();
                    let deaths = w.total_deaths;
                    let ocid = w.origin_chronicle_id;
                    crate::chronicle::log_chronicle(
                        world,
                        ChronicleCategory::Climate,
                        deaths >= 10,
                        format!("{} finally subsided", wname),
                        format!(
                            "Survivors gained hard-won immunity after {} claimed lives across the realm.",
                            crate::types::text::plural(deaths as usize, "death", "deaths")
                        ),
                        Some(town_id),
                        None,
                        Vec::new(),
                        ocid,
                    );
                }
            }
        }
    }
}

/// Applies the Black Death labor shock when a town loses >= 20% of its adult labor force to plague:
/// surges `dynamic_wage_bp` and breaks up unworked noble estates back into freeholdings/commons.
fn apply_black_death_labor_shock(
    world: &mut SimWorld,
    town_id: TownId,
    started_year: u32,
    origin_cid: Option<crate::id::ChronicleId>,
) {
    let living_adults = world
        .town(town_id)
        .map(|t| {
            t.residents
                .iter()
                .filter(|&&pid| world.person(pid).is_some_and(|p| p.alive && p.age >= 16))
                .count()
        })
        .unwrap_or(0);
    let plague_adult_deaths = world
        .people
        .iter()
        .filter(|p| {
            !p.alive
                && p.home_town == town_id
                && p.age >= 16
                && matches!(
                    p.activity,
                    ActivityMode::Dead {
                        year,
                        cause: DeathCause::Plague,
                        ..
                    } if year >= started_year
                )
        })
        .count();
    let initial_adults = living_adults + plague_adult_deaths;
    if plague_adult_deaths < 3
        || initial_adults == 0
        || plague_adult_deaths.saturating_mul(100) < initial_adults.saturating_mul(20)
    {
        return;
    }

    if let Some(t) = world.town_mut(town_id) {
        t.dynamic_wage_bp = t.dynamic_wage_bp.saturating_add(50).clamp(145, 240);
    }

    // Break up unworked noble estates (no living adult tenants, exempt noble owner)
    let prop_ids: Vec<crate::id::PropertyId> = world
        .town(town_id)
        .map(|t| t.properties.clone())
        .unwrap_or_default();
    let mut broken_estates = 0u32;
    for prid in prop_ids {
        let Some((is_estate, owner_opt, has_living_tenant)) =
            world.properties.get(prid.index()).map(|pr| {
                let any_tenant = pr
                    .tenants
                    .iter()
                    .any(|&tid| world.person(tid).is_some_and(|p| p.alive && p.age >= 16));
                (pr.is_noble_estate, pr.owner_id, any_tenant)
            })
        else {
            continue;
        };
        if !is_estate || has_living_tenant {
            continue;
        }
        let owner_exempt_or_dead = owner_opt.is_none_or(|oid| {
            world
                .person(oid)
                .is_none_or(|p| !p.alive || p.role.is_exempt_from_menial_labor())
        });
        if !owner_exempt_or_dead {
            continue;
        }
        if let Some(old_owner) = owner_opt {
            if let Some(op) = world.person_mut(old_owner) {
                op.owned_properties.retain(|&id| id != prid);
            }
        }
        // Reassign to a surviving landless commoner if available, else Town Commons (None)
        let new_freeholder = world.town(town_id).and_then(|t| {
            t.residents.iter().copied().find(|&pid| {
                world.person(pid).is_some_and(|p| {
                    p.alive
                        && p.age >= 16
                        && matches!(p.role, SocialRole::Commoner { .. })
                        && p.owned_properties.is_empty()
                })
            })
        });
        if let Some(pr) = world.properties.get_mut(prid.index()) {
            pr.is_noble_estate = false;
            pr.tenants.clear();
            pr.owner_id = new_freeholder;
        }
        if let Some(nf) = new_freeholder {
            if let Some(p) = world.person_mut(nf) {
                p.owned_properties.push(prid);
                if matches!(p.role, SocialRole::Commoner { .. }) {
                    p.role = SocialRole::Commoner {
                        work: crate::types::CommonerWork::FreeholderFarmer,
                    };
                }
            }
        }
        broken_estates += 1;
    }

    let tname = world
        .town(town_id)
        .map(|t| t.name.clone())
        .unwrap_or_default();
    let center = world.town(town_id).map(|t| t.center);
    crate::chronicle::log_chronicle(
        world,
        ChronicleCategory::Economy,
        broken_estates > 0,
        format!("Post-plague labor shortage surged wages in {}", tname),
        if broken_estates > 0 {
            format!(
                "Heavy pestilence mortality drove wages sharply higher and broke up {} unworked noble estates.",
                broken_estates
            )
        } else {
            "Heavy pestilence mortality left surviving hands scarce and drove seasonal wages sharply higher."
                .to_string()
        },
        Some(town_id),
        center,
        Vec::new(),
        origin_cid,
    );
}

/// Dispatches 1–2 surviving skilled artisans/scholars from a sacked, plagued, or persecuted town
/// to a welcoming known reachable town on the same landmass (Skilled Refugee Brain Drain).
pub fn trigger_refugee_brain_drain(world: &mut SimWorld, from_town: TownId, reason: &str) {
    let from_lm = world.town(from_town).map(|t| t.landmass_id).unwrap_or(0);
    let dest_town = world
        .town(from_town)
        .and_then(|ft| {
            ft.known_towns
                .iter()
                .copied()
                .filter(|&other| {
                    other != from_town
                        && world.town(other).is_some_and(|ot| {
                            ot.alive
                                && ot.under_siege.is_none()
                                && ot.plague_id.is_none()
                                && !ot.gates_quarantined
                                && (from_lm == 0 || ot.landmass_id == from_lm)
                        })
                })
                .max_by_key(|&other| world.town(other).map(|t| t.development).unwrap_or(0))
        });

    let Some(dest_id) = dest_town else {
        return;
    };
    let dest_center = world.town(dest_id).map(|t| t.center).unwrap_or((4, 4));

    let skilled_candidates: Vec<crate::id::PersonId> = world
        .town(from_town)
        .map(|t| {
            t.residents
                .iter()
                .copied()
                .filter(|&pid| {
                    Some(pid) != world.inhabited_person
                        && !crate::titles::is_sitting_ruler(world, pid)
                        && world.person(pid).is_some_and(|p| {
                            p.alive
                                && p.age >= 18
                                && matches!(p.activity, ActivityMode::InTown { .. })
                                && (matches!(p.role, SocialRole::Burgher { .. })
                                    || p.skills.crafting >= 35
                                    || p.skills.scholarship >= 35)
                        })
                })
                .take(2)
                .collect()
        })
        .unwrap_or_default();

    if skilled_candidates.is_empty() {
        return;
    }

    let mut dispatched = 0usize;
    for pid in skilled_candidates {
        if crate::travel::start_field_mission(
            world,
            pid,
            FieldMissionKind::RefugeeFlight(dest_id),
            from_town,
            dest_center,
            None,
        ) {
            dispatched += 1;
        }
    }

    if dispatched > 0 {
        let from_name = world
            .town(from_town)
            .map(|t| t.name.clone())
            .unwrap_or_else(|| "a stricken town".to_string());
        let dest_name = world
            .town(dest_id)
            .map(|t| t.name.clone())
            .unwrap_or_else(|| "a safe haven".to_string());
        crate::chronicle::log_chronicle(
            world,
            ChronicleCategory::Economy,
            false,
            format!(
                "Skilled refugees fled {} toward {}",
                from_name, dest_name
            ),
            format!(
                "Master craftsmen and scholars departed {} following {}.",
                from_name, reason
            ),
            Some(from_town),
            None,
            Vec::new(),
            None,
        );
    }
}

fn town_holds_artifact(world: &SimWorld, town_id: TownId, kind: ArtifactKind) -> bool {
    let Some(t) = world.town(town_id) else {
        return false;
    };
    t.residents.iter().any(|&pid| {
        world.person(pid).is_some_and(|p| {
            p.alive
                && p.artifacts.iter().any(|&aid| {
                    world
                        .artifacts
                        .get(aid.index())
                        .is_some_and(|a| a.kind == kind)
                })
        })
    })
}
