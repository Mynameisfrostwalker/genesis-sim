//! Carrier-Driven Plagues (spreading strictly along physical caravans, ships, armies, and refugees),
//! Apothecary/Quarantine/Mythic mitigation, Acquired Immunity memory, Siege Sickness,
//! and Skilled Refugee Brain Drain.
//! Owned in Wave 2B by `sim-war-mystic`.

use crate::id::{PlagueId, TownId};
use crate::types::{
    ActivityMode, ArtifactKind, BuildingKind, ChronicleCategory, DeathCause, FieldMissionKind,
    GoodKind, OrderKind, PlagueWave, SiteKind, SocialRole, TechId,
};
use crate::world::SimWorld;
use std::collections::BTreeSet;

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

    world.plagues.push(PlagueWave {
        id,
        name: base_name.clone(),
        origin_town,
        started_year: world.clock.year,
        lethality: lethality.clamp(10, 85),
        infectivity: 45,
        active_towns,
        total_deaths: 0,
        active: true,
    });

    if let Some(t) = world.town_mut(origin_town) {
        t.plague_id = Some(id);
        t.plague_severity = 42;
    }

    crate::chronicle::log_chronicle(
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

    let (town_name, tile, gates_quarantined, has_quarantine_tech) = {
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
        )
    };

    // Hollow Oak acts as a potent plague firewall!
    let mut chance = base_infectivity;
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
    if let Some(tm) = world.town_mut(target_town) {
        tm.plague_id = Some(plague_id);
        tm.plague_severity = 36;
    }
    if let Some(wm) = world.plagues.get_mut(plague_id.index()) {
        wm.active_towns.insert(target_town);
    }

    let why_line = if carrier_label.contains("caravan") {
        "Why: It came up the road with a caravan.".to_string()
    } else if carrier_label.contains("ship") || carrier_label.contains("cog") {
        "Why: It arrived by merchant ship.".to_string()
    } else if carrier_label.contains("arm") || carrier_label.contains("soldier") {
        "Why: It arrived with returning soldiers.".to_string()
    } else if carrier_label.contains("refugee") {
        "Why: It arrived with fleeing refugees.".to_string()
    } else {
        format!("Why: Physical {} carried contagion into {}.", carrier_label, town_name)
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
        None,
    );
}

/// Daily plague progression, strict carrier transmission, AI quarantine decisions,
/// Apothecary/Mythic mitigation, mortality/acquired immunity, and Skilled Refugee Brain Drain.
pub fn step_day_plagues(world: &mut SimWorld) {
    // 1. Rare organic emergence in overcrowded / famished towns (max 1 active wave, >= 12y gap).
    let active_waves = world.plagues.iter().filter(|p| p.active).count();
    let last_plague_year = world.plagues.last().map(|p| p.started_year).unwrap_or(0);
    if active_waves == 0
        && world.clock.year >= 16
        && world.clock.year >= last_plague_year.saturating_add(12)
        && world.rng.chance_bp(8)
    {
        let candidate = world
            .towns
            .iter()
            .find(|t| {
                t.alive
                    && t.plague_id.is_none()
                    && t.residents.len() >= 22
                    && ((t.residents.len() >= 32 && t.granary_food < 20)
                        || (t.under_siege.is_some() && t.siege_stores_days <= 6))
            })
            .map(|t| t.id);
        if let Some(tid) = candidate {
            spawn_plague_at_town(
                world,
                tid,
                None,
                26,
                "Overcrowding, squalor, and depleted granaries sparked an epidemic.",
            );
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

        // Compute mortality mitigation from Apothecary, Herbs, Quarantine, Holy Orders, Mythic Sites & Artifacts.
        let mut lethality_mult: u32 = 100;
        let has_apothecary = world
            .buildings
            .iter()
            .any(|b| b.town_id == town_id && b.kind == BuildingKind::Apothecary);
        if has_apothecary {
            lethality_mult = lethality_mult.saturating_sub(25);
        }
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

        // Sample up to 2 susceptible residents per day.
        let susceptible: Vec<crate::id::PersonId> = world
            .town(town_id)
            .map(|t| {
                t.residents
                    .iter()
                    .copied()
                    .filter(|&pid| {
                        world.person(pid).is_some_and(|p| {
                            p.alive && !p.plague_immune.contains(&plague_id)
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();

        let severity = world.town(town_id).map(|t| t.plague_severity).unwrap_or(0);
        let samples = if susceptible.len() > 20 && severity >= 35 {
            2
        } else {
            1
        };

        for _ in 0..samples {
            if susceptible.is_empty() {
                break;
            }
            let pid = susceptible[world.rng.gen_range_usize(susceptible.len())];
            if !world
                .person(pid)
                .is_some_and(|p| p.alive && !p.plague_immune.contains(&plague_id))
            {
                continue;
            }
            let age_risk = world
                .person(pid)
                .map(|p| if p.age >= 55 || p.health < 45 { 12 } else { 0 })
                .unwrap_or(0);
            let death_chance = (((lethality as u32) * lethality_mult) / 100 + age_risk)
                .min(60)
                / 3; // Per-exposure daily mortality rate

            // Protect small towns (<= 12 residents) from plague extinction — residents recover with immunity!
            let town_pop = world.town(town_id).map(|t| t.residents.len()).unwrap_or(0);
            if town_pop > 12 && world.rng.chance_pct(death_chance.max(2)) {
                crate::people::on_person_died(world, pid, DeathCause::Plague);
                if let Some(w) = world.plagues.get_mut(plague_id.index()) {
                    w.total_deaths = w.total_deaths.saturating_add(1);
                }
            } else if let Some(p) = world.person_mut(pid) {
                // Survived exposure -> acquires lasting immunity to this wave!
                p.plague_immune.insert(plague_id);
                p.health = p.health.saturating_sub(10).max(25);
            }
        }

        // Trigger Skilled Refugee Brain Drain on severe epidemics!
        if severity >= 45 && world.rng.chance_pct(10) {
            trigger_refugee_brain_drain(world, town_id, "a severe plague outbreak");
        }

        // Natural epidemic burnout as herd immunity rises and quarantine/remedies act.
        let decay: u8 = if susceptible.len() <= 3 {
            6
        } else if has_apothecary || world.town(town_id).is_some_and(|t| t.gates_quarantined) {
            3
        } else {
            2
        };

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
            if let Some(w) = world.plagues.get_mut(plague_id.index()) {
                w.active_towns.remove(&town_id);
                if w.active_towns.is_empty() {
                    w.active = false;
                    let wname = w.name.clone();
                    let deaths = w.total_deaths;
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
                        None,
                    );
                }
            }
        }
    }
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
