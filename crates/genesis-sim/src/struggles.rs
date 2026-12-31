//! Wave 6C Regional Struggles: multi-phase frontier & religious contest state machines
//! with Year 20 gating, dated `event_log` beats, diplomacy/war phase query hooks,
//! and concrete mechanical resolution outcomes (Hostility, Conciliation, Exhaustion).

use crate::id::{PersonId, RegionId, TitleId, TownId, TruceId};
use crate::types::{
    ChronicleCategory, CoreMemory, MilestoneKind, MilestoneRecord, NotableMemoryBank,
    OpinionModifier, RegionalStruggle, StruggleCatalyst, StrugglePhase, TitleClaim, Truce,
};
use crate::world::SimWorld;
use std::collections::{BTreeMap, BTreeSet};

/// Minimum simulation year before organic Regional Struggles can ignite.
const MIN_STRUGGLE_SEED_YEAR: u32 = 20;
/// Maximum concurrent active struggles for clarity and 500yr+ performance.
const MAX_ACTIVE_STRUGGLES: usize = 4;
/// Maximum dated beats stored per struggle in `event_log`.
const MAX_STRUGGLE_EVENT_LOG: usize = 24;
/// StU bits reserved for Regional Struggles.
const STU_BIT_STRUGGLE_STARTED: u8 = 40;
const STU_BIT_STRUGGLE_RESOLVED: u8 = 41;

#[derive(Copy, Clone, Eq, PartialEq)]
enum StruggleEndingKind {
    Hostility,
    Conciliation,
    Exhaustion,
}

/// Returns the active `StrugglePhase` for `region_id`, if an ongoing Regional Struggle exists there.
/// Locked `#contract-v2` cross-module query (consumed by `diplomacy.rs` / `war.rs`).
pub fn active_struggle_phase_for_region(
    world: &SimWorld,
    region_id: RegionId,
) -> Option<StrugglePhase> {
    world
        .struggles
        .iter()
        .find(|s| s.region_id == region_id && s.phase != StrugglePhase::Ended)
        .map(|s| s.phase)
}

fn push_struggle_log(s: &mut RegionalStruggle, entry: String) {
    s.event_log.push(entry);
    if s.event_log.len() > MAX_STRUGGLE_EVENT_LOG {
        let excess = s.event_log.len() - MAX_STRUGGLE_EVENT_LOG;
        s.event_log.drain(0..excess);
    }
}

fn phase_label(phase: StrugglePhase) -> &'static str {
    match phase {
        StrugglePhase::Opportunity => "Opportunity",
        StrugglePhase::Hostility => "Hostility",
        StrugglePhase::Conciliation => "Conciliation",
        StrugglePhase::Ended => "Ended",
    }
}

fn join_realm_names(world: &SimWorld, realms: &[TitleId]) -> String {
    let names: Vec<String> = realms
        .iter()
        .filter_map(|&rid| world.title(rid).map(|t| t.name.clone()))
        .take(4)
        .collect();
    if names.is_empty() {
        "rival realms".to_string()
    } else {
        names.join(", ")
    }
}

/// Annual Regional Struggle step: validates references, evaluates organic catalysts/decay,
/// appends dated `event_log` beats, advances phases (`Opportunity` -> `Hostility`/`Conciliation`
/// -> `Ended`), applies concrete resolution outcomes, and seeds new contests after Year 20.
pub fn step_year_struggles(world: &mut SimWorld) {
    let regions_len = world.regions.len();
    let titles_len = world.titles.len();

    // Remove any corrupted out-of-bounds region references defensively.
    world
        .struggles
        .retain(|s| s.region_id.index() < regions_len);

    // Map each region -> set of active top-level realms holding living towns there.
    let region_realms = collect_region_realms(world);

    let mut newly_ended: Vec<(usize, StruggleEndingKind, String)> = Vec::new();
    let year = world.clock.year;

    for idx in 0..world.struggles.len() {
        // Always prune invalid/out-of-bounds realm IDs.
        world.struggles[idx]
            .participating_realms
            .retain(|rid| rid.index() < titles_len);

        if world.struggles[idx].phase == StrugglePhase::Ended {
            continue;
        }

        let region_id = world.struggles[idx].region_id;
        let current_realms: Vec<TitleId> = region_realms
            .get(&region_id)
            .map(|set| set.iter().copied().collect())
            .unwrap_or_default();

        if current_realms.len() < 2 {
            // Preserve prior participating realms if unification left 1 realm so outcome logic
            // can still credit the hegemony victor cleanly.
            if !current_realms.is_empty() {
                for &rid in &current_realms {
                    if !world.struggles[idx].participating_realms.contains(&rid) {
                        world.struggles[idx].participating_realms.push(rid);
                    }
                }
            }
            let kind = if world.struggles[idx].hostility_pts >= world.struggles[idx].conciliation_pts
            {
                StruggleEndingKind::Hostility
            } else {
                StruggleEndingKind::Conciliation
            };
            newly_ended.push((
                idx,
                kind,
                "A single power unified or secured primacy over the contested region.".to_string(),
            ));
            continue;
        }

        world.struggles[idx].participating_realms = current_realms.clone();

        // Organic annual pressure from wars, unrest, and trade/pacts between participating realms.
        let (hostility_delta, conciliation_delta, pressure_note) =
            compute_annual_region_pressure(world, region_id, &current_realms);

        let old_phase = world.struggles[idx].phase;
        let s = &mut world.struggles[idx];
        s.hostility_pts = s.hostility_pts.saturating_add(hostility_delta);
        s.conciliation_pts = s.conciliation_pts.saturating_add(conciliation_delta);

        // Gentle decay on the lagging axis so contests converge cleanly.
        if s.hostility_pts > s.conciliation_pts && s.conciliation_pts > 5 {
            s.conciliation_pts = s.conciliation_pts.saturating_sub(2);
        } else if s.conciliation_pts > s.hostility_pts && s.hostility_pts > 5 {
            s.hostility_pts = s.hostility_pts.saturating_sub(2);
        }

        if let Some(note) = pressure_note {
            push_struggle_log(
                s,
                format!(
                    "Year {}: {} (H:{}/100, C:{}/100).",
                    year, note, s.hostility_pts, s.conciliation_pts
                ),
            );
        }

        if let Some((kind, reason)) = evaluate_phase_and_end_condition(s, year) {
            newly_ended.push((idx, kind, reason));
        } else if s.phase != old_phase {
            push_struggle_log(
                s,
                format!(
                    "Year {}: Struggle phase shifted from {} to {} (H:{}/100, C:{}/100).",
                    year,
                    phase_label(old_phase),
                    phase_label(s.phase),
                    s.hostility_pts,
                    s.conciliation_pts
                ),
            );
        }
    }

    for (idx, kind, reason) in newly_ended {
        finalize_struggle(world, idx, kind, &reason);
    }

    seed_organic_struggles(world, &region_realms);
}

/// Records a struggle catalyst (`BorderSkirmish`, `SiegeFall`, `Embargo`, `TradePact`,
/// `RoyalMarriage`, `FaithConversion`) for any active struggle in `region_id`, logging a dated
/// beat into `s.event_log` and immediately evaluating phase transitions and concrete resolution.
pub fn record_catalyst(
    world: &mut SimWorld,
    region_id: RegionId,
    catalyst: StruggleCatalyst,
    magnitude: u16,
) {
    let year = world.clock.year;
    let region_name = world
        .regions
        .get(region_id.index())
        .map(|r| r.name.clone())
        .unwrap_or_else(|| "the borderlands".to_string());
    let mut newly_ended: Vec<(usize, StruggleEndingKind, String)> = Vec::new();

    for idx in 0..world.struggles.len() {
        let active_match = {
            let s = &world.struggles[idx];
            s.region_id == region_id && s.phase != StrugglePhase::Ended
        };
        if !active_match {
            continue;
        }
        let realm_names = join_realm_names(world, &world.struggles[idx].participating_realms);
        let s = &mut world.struggles[idx];
        let old_phase = s.phase;

        let (catalyst_desc, axis_label) = match catalyst {
            StruggleCatalyst::BorderSkirmish => {
                s.hostility_pts = s.hostility_pts.saturating_add(magnitude);
                ("Border skirmishes", "Hostility")
            }
            StruggleCatalyst::SiegeFall => {
                s.hostility_pts = s.hostility_pts.saturating_add(magnitude);
                ("A siege fall", "Hostility")
            }
            StruggleCatalyst::Embargo => {
                s.hostility_pts = s.hostility_pts.saturating_add(magnitude);
                ("A trade embargo", "Hostility")
            }
            StruggleCatalyst::TradePact => {
                s.conciliation_pts = s.conciliation_pts.saturating_add(magnitude);
                ("A trade pact", "Conciliation")
            }
            StruggleCatalyst::RoyalMarriage => {
                s.conciliation_pts = s.conciliation_pts.saturating_add(magnitude);
                ("A royal marriage", "Conciliation")
            }
            StruggleCatalyst::FaithConversion => {
                s.conciliation_pts = s.conciliation_pts.saturating_add(magnitude);
                ("Faith conversions", "Conciliation")
            }
        };

        push_struggle_log(
            s,
            format!(
                "Year {}: {} in {} ({}) added +{} {} (H:{}/100, C:{}/100).",
                year,
                catalyst_desc,
                region_name,
                realm_names,
                magnitude,
                axis_label,
                s.hostility_pts,
                s.conciliation_pts
            ),
        );

        if let Some((kind, reason)) = evaluate_phase_and_end_condition(s, year) {
            newly_ended.push((idx, kind, reason));
        } else if s.phase != old_phase {
            push_struggle_log(
                s,
                format!(
                    "Year {}: Struggle phase shifted from {} to {} (H:{}/100, C:{}/100).",
                    year,
                    phase_label(old_phase),
                    phase_label(s.phase),
                    s.hostility_pts,
                    s.conciliation_pts
                ),
            );
        }
    }

    for (idx, kind, reason) in newly_ended {
        finalize_struggle(world, idx, kind, &reason);
    }
}

fn evaluate_phase_and_end_condition(
    s: &mut RegionalStruggle,
    year: u32,
) -> Option<(StruggleEndingKind, String)> {
    if s.hostility_pts >= 100 {
        return Some((
            StruggleEndingKind::Hostility,
            "Hostility reached 100 — decided by martial dominance.".to_string(),
        ));
    }
    if s.conciliation_pts >= 100 {
        return Some((
            StruggleEndingKind::Conciliation,
            "Conciliation reached 100 — sealed by a lasting detente.".to_string(),
        ));
    }
    if year >= s.started_year.saturating_add(80) {
        return Some((
            StruggleEndingKind::Exhaustion,
            "Generations of exhaustion forced a weary regional truce.".to_string(),
        ));
    }

    match s.phase {
        StrugglePhase::Opportunity => {
            if s.hostility_pts >= 45 && s.hostility_pts >= s.conciliation_pts {
                s.phase = StrugglePhase::Hostility;
            } else if s.conciliation_pts >= 45 && s.conciliation_pts > s.hostility_pts {
                s.phase = StrugglePhase::Conciliation;
            }
        }
        StrugglePhase::Hostility => {
            if s.conciliation_pts >= s.hostility_pts.saturating_add(25) {
                s.phase = StrugglePhase::Conciliation;
            }
        }
        StrugglePhase::Conciliation => {
            if s.hostility_pts >= s.conciliation_pts.saturating_add(25) {
                s.phase = StrugglePhase::Hostility;
            }
        }
        StrugglePhase::Ended => return None,
    }

    s.ends_when = format_ends_when_text(s);
    None
}

/// Formats the resolution criteria WITHOUT any `"Ends when: "` prefix so UI headers never double-print it.
fn format_ends_when_text(s: &RegionalStruggle) -> String {
    match s.phase {
        StrugglePhase::Opportunity => format!(
            "Hostility ({}/100) or Conciliation ({}/100) reaches 100, or one realm unites the region (phase shifts at 45).",
            s.hostility_pts, s.conciliation_pts
        ),
        StrugglePhase::Hostility => format!(
            "Hostility ({}/100) reaches 100 for Martial Dominance, Conciliation ({}/100) reaches 100, or one realm unites the region.",
            s.hostility_pts, s.conciliation_pts
        ),
        StrugglePhase::Conciliation => format!(
            "Conciliation ({}/100) reaches 100 for Regional Detente, Hostility ({}/100) reaches 100, or one realm unites the region.",
            s.conciliation_pts, s.hostility_pts
        ),
        StrugglePhase::Ended => "Regional struggle resolved.".to_string(),
    }
}

fn living_towns_in_region(world: &SimWorld, region_id: RegionId) -> Vec<TownId> {
    world
        .towns
        .iter()
        .filter(|t| {
            t.alive
                && world.in_bounds(t.center.0 as i32, t.center.1 as i32)
                && world.tile(t.center.0, t.center.1).region_id == region_id
        })
        .map(|t| t.id)
        .collect()
}

fn add_opinion_modifier_dedup(
    world: &mut SimWorld,
    from: PersonId,
    to: PersonId,
    label: String,
    value: i16,
    expires_year: Option<u32>,
) {
    if from == to {
        return;
    }
    if let Some(p) = world.person_mut(from) {
        if !p.alive {
            return;
        }
        let mods = p.opinion_modifiers.entry(to).or_default();
        if let Some(existing) = mods.iter_mut().find(|m| m.label == label) {
            existing.value = existing.value.max(value);
            existing.expires_year = expires_year;
        } else {
            mods.push(OpinionModifier {
                label,
                value,
                expires_year,
            });
        }
    }
}

/// Applies concrete, readable mechanical outcomes for Hostility, Conciliation, or Exhaustion
/// endings, logs a detailed beat into `struggle.event_log`, and records a causal Chronicle entry.
fn finalize_struggle(
    world: &mut SimWorld,
    idx: usize,
    ending: StruggleEndingKind,
    reason: &str,
) {
    let year = world.clock.year;
    let (name, region_id, participating_realms) = {
        let Some(s) = world.struggles.get_mut(idx) else {
            return;
        };
        if s.phase == StrugglePhase::Ended {
            return;
        }
        s.phase = StrugglePhase::Ended;
        s.ended_year = Some(year);
        s.ends_when = format!("Resolved in Year {} — {}", year, reason);
        (s.name.clone(), s.region_id, s.participating_realms.clone())
    };

    let region_name = world
        .regions
        .get(region_id.index())
        .map(|r| r.name.clone())
        .unwrap_or_else(|| "the contested borderlands".to_string());
    let region_towns = living_towns_in_region(world, region_id);

    // Collect living participant rulers (deduplicated, deterministic order).
    let mut participant_rulers: Vec<(TitleId, PersonId)> = Vec::new();
    for &rid in &participating_realms {
        if let Some(title) = world.title(rid) {
            if title.dissolved_year.is_none() {
                if let Some(hid) = title.holder {
                    if world.person(hid).is_some_and(|p| p.alive) {
                        participant_rulers.push((rid, hid));
                    }
                }
            }
        }
    }

    let (headline, raw_why, detail_log, core_memory_targets): (
        String,
        String,
        String,
        Vec<(PersonId, String, String)>,
    ) = match ending {
        StruggleEndingKind::Hostility => {
            // Pick Crown Hegemony winner: participating realm holding most living towns in region.
            let mut town_counts: BTreeMap<TitleId, usize> = BTreeMap::new();
            for &tid in &region_towns {
                if let Some(realm) = crate::titles::town_top_realm(world, tid) {
                    *town_counts.entry(realm).or_insert(0) += 1;
                }
            }
            let winner_realm = participating_realms
                .iter()
                .copied()
                .filter(|&rid| world.title(rid).is_some_and(|t| t.dissolved_year.is_none()))
                .max_by_key(|&rid| {
                    let count = town_counts.get(&rid).copied().unwrap_or(0);
                    let tier = world.title(rid).map(|t| t.tier);
                    (count, tier, std::cmp::Reverse(rid.0))
                })
                .or_else(|| participating_realms.first().copied());

            let winner_name = winner_realm
                .and_then(|rid| world.title(rid).map(|t| t.name.clone()))
                .unwrap_or_else(|| "the ascendant crown".to_string());
            let winner_holder = winner_realm.and_then(|rid| world.title(rid).and_then(|t| t.holder));

            if let Some(wrid) = winner_realm {
                if let Some(title) = world.title_mut(wrid) {
                    title.legitimacy = title.legitimacy.saturating_add(15).min(100);
                }
            }
            if let Some(whid) = winner_holder {
                if let Some(p) = world.person_mut(whid) {
                    if p.alive {
                        p.prestige = p.prestige.saturating_add(60);
                    }
                }
            }

            // Grant border barony claims on rival towns & raise pacification_dread (+15) on held border towns.
            let mut claims_granted: usize = 0;
            let mut pacified_towns: usize = 0;
            for &tid in &region_towns {
                let top_realm = crate::titles::town_top_realm(world, tid);
                if top_realm == winner_realm {
                    if let Some(t) = world.town_mut(tid) {
                        t.pacification_dread = t.pacification_dread.saturating_add(15).min(100);
                        pacified_towns += 1;
                    }
                } else {
                    let barony = world.town(tid).map(|t| t.barony_title);
                    if let (Some(whid), Some(bid)) = (winner_holder, barony) {
                        if let Some(p) = world.person_mut(whid) {
                            if p.alive && !p.claims.iter().any(|c| c.title_id == bid) {
                                p.claims.push(TitleClaim {
                                    title_id: bid,
                                    strong: false,
                                    acquired_year: year,
                                });
                                claims_granted += 1;
                            }
                        }
                    }
                    if let Some(t) = world.town_mut(tid) {
                        t.unrest = t.unrest.saturating_add(8).min(100);
                    }
                }
            }

            // Stamp CoreMemory on surviving participant rulers once chronicle ID is logged.
            let mut mems: Vec<(PersonId, String, String)> = Vec::new();
            for &(rid, hid) in &participant_rulers {
                if Some(rid) == winner_realm {
                    mems.push((
                        hid,
                        "Regional Hegemony".to_string(),
                        format!(
                            "Claimed martial hegemony in the {} ({}), securing prestige and border claims.",
                            name, region_name
                        ),
                    ));
                } else {
                    mems.push((
                        hid,
                        "Hegemonic Defeat".to_string(),
                        format!(
                            "Endured the dominance of {} at the close of the {} in {}.",
                            winner_name, name, region_name
                        ),
                    ));
                }
            }

            let detail = format!(
                "Year {}: Hostility Ending — {} asserted regional hegemony in {} (+60 prestige, +15 legitimacy, {} rival border claims, +15 pacification dread across {} held border towns).",
                year, winner_name, region_name, claims_granted, pacified_towns
            );
            let why = format!(
                "{} {} asserted martial hegemony in {}, gaining +15 legitimacy, +60 prestige, {} border claims, and +15 pacification dread in held border towns.",
                reason, winner_name, region_name, claims_granted
            );
            (
                format!("Struggle Ended by Hegemony: {}", name),
                why,
                detail,
                mems,
            )
        }
        StruggleEndingKind::Conciliation => {
            // Establish +20 diplomatic goodwill opinion boost between surviving participant rulers.
            let label = format!("{} Detente", name);
            let mut ruler_ids: Vec<PersonId> = participant_rulers.iter().map(|&(_, h)| h).collect();
            ruler_ids.sort_by_key(|p| p.0);
            ruler_ids.dedup();
            for i in 0..ruler_ids.len() {
                for j in (i + 1)..ruler_ids.len() {
                    let a = ruler_ids[i];
                    let b = ruler_ids[j];
                    add_opinion_modifier_dedup(world, a, b, label.clone(), 20, Some(year + 25));
                    add_opinion_modifier_dedup(world, b, a, label.clone(), 20, Some(year + 25));
                }
            }

            // Strengthen mutual trade goodwill, lower unrest (-15), and trim war_exhaustion (-20) in border towns.
            for i in 0..region_towns.len() {
                for j in (i + 1)..region_towns.len() {
                    let ta = region_towns[i];
                    let tb = region_towns[j];
                    let mutually_known = world
                        .town(ta)
                        .is_some_and(|t| t.known_towns.contains(&tb));
                    if mutually_known {
                        if let Some(t) = world.town_mut(ta) {
                            t.trade_partners.insert(tb);
                        }
                        if let Some(t) = world.town_mut(tb) {
                            t.trade_partners.insert(ta);
                        }
                    }
                }
            }
            for &tid in &region_towns {
                if let Some(t) = world.town_mut(tid) {
                    t.unrest = t.unrest.saturating_sub(15);
                    t.war_exhaustion = t.war_exhaustion.saturating_sub(20);
                }
            }

            let realm_names = join_realm_names(world, &participating_realms);
            let detail = format!(
                "Year {}: Conciliation Ending — {} sealed a regional detente in {} (+20 diplomatic goodwill for 25 yrs, -15 unrest and -20 war exhaustion across {} border towns).",
                year,
                realm_names,
                region_name,
                region_towns.len()
            );
            let why = format!(
                "{} {} forged a lasting concord in {}, granting +20 diplomatic goodwill, mutual trade ties, -15 border unrest, and -20 war exhaustion.",
                reason, realm_names, region_name
            );
            (
                format!("Struggle Ended in Conciliation: {}", name),
                why,
                detail,
                Vec::new(),
            )
        }
        StruggleEndingKind::Exhaustion => {
            // Enforce a 15-year truce between primary struggling realms.
            let mut active_realms: Vec<TitleId> = participating_realms
                .iter()
                .copied()
                .filter(|&rid| world.title(rid).is_some_and(|t| t.dissolved_year.is_none()))
                .collect();
            active_realms.sort_by_key(|r| r.0);
            active_realms.dedup();
            let truce_until = year.saturating_add(15);
            let truce_reason = format!("Exhaustion Peace of {}", name);
            let mut truces_signed: usize = 0;

            for i in 0..active_realms.len() {
                for j in (i + 1)..active_realms.len() {
                    let ra = active_realms[i];
                    let rb = active_realms[j];
                    if let Some(existing) = world.truces.iter_mut().find(|tr| {
                        (tr.realm_a == ra && tr.realm_b == rb)
                            || (tr.realm_a == rb && tr.realm_b == ra)
                    }) {
                        existing.expires_year = existing.expires_year.max(truce_until);
                        existing.reason = truce_reason.clone();
                    } else {
                        let tid = TruceId(world.truces.len() as u32);
                        world.truces.push(Truce {
                            id: tid,
                            realm_a: ra,
                            realm_b: rb,
                            start_year: year,
                            expires_year: truce_until,
                            reason: truce_reason.clone(),
                        });
                    }
                    truces_signed += 1;
                }
            }

            // Reduce war_exhaustion (-40), grant customary liberties (-3% estate concentration), and lower unrest (-12).
            for &tid in &region_towns {
                if let Some(t) = world.town_mut(tid) {
                    t.war_exhaustion = t.war_exhaustion.saturating_sub(40);
                    t.unrest = t.unrest.saturating_sub(12);
                    t.estate_share_bp = t.estate_share_bp.saturating_sub(300);
                }
            }

            let realm_names = join_realm_names(world, &active_realms);
            let detail = format!(
                "Year {}: Exhaustion Ending — {} signed a 15-year truce ({} pacts) in {}, cutting war exhaustion by -40 and granting customary liberties (-12 unrest across {} border towns).",
                year,
                realm_names,
                truces_signed,
                region_name,
                region_towns.len()
            );
            let why = format!(
                "{} {} agreed to a 15-year truce in {}, reducing war exhaustion by -40 and granting customary liberties (-12 unrest) in exhausted border towns.",
                reason, realm_names, region_name
            );
            (
                format!("Struggle Ended by Exhaustion: {}", name),
                why,
                detail,
                Vec::new(),
            )
        }
    };

    if let Some(s) = world.struggles.get_mut(idx) {
        push_struggle_log(s, detail_log);
    }

    crate::narrative_db::record_stu_bit(world, STU_BIT_STRUGGLE_RESOLVED);

    if !world
        .milestone_records
        .iter()
        .any(|m| m.kind == MilestoneKind::StruggleResolved)
    {
        world.milestone_records.push(MilestoneRecord {
            kind: MilestoneKind::StruggleResolved,
            unlocked_year: year,
            description: format!("{} concluded in Year {}.", name, year),
        });
    }

    let tile = world.regions.get(region_id.index()).map(|r| r.center);
    let actors: Vec<PersonId> = participant_rulers.iter().map(|&(_, h)| h).collect();
    let formatted_why =
        crate::narrative_db::format_apophenia_why(world, ChronicleCategory::Politics, raw_why);
    let cid = crate::chronicle::log_chronicle(
        world,
        ChronicleCategory::Politics,
        true,
        headline,
        formatted_why,
        None,
        tile,
        actors,
        None,
    );

    // Stamp CoreMemory entries (Hostility ending) with origin_chronicle_id linked to the Chronicle.
    for (pid, tag, text) in core_memory_targets {
        if let Some(p) = world.person_mut(pid) {
            if p.alive {
                let bank = p
                    .memory_bank
                    .get_or_insert_with(NotableMemoryBank::default);
                bank.core = Some(CoreMemory {
                    year,
                    tag,
                    text,
                    origin_chronicle_id: Some(cid),
                });
            }
        }
    }
}

fn collect_region_realms(world: &SimWorld) -> BTreeMap<RegionId, BTreeSet<TitleId>> {
    let mut map: BTreeMap<RegionId, BTreeSet<TitleId>> = BTreeMap::new();
    for t in &world.towns {
        if !t.alive || !world.in_bounds(t.center.0 as i32, t.center.1 as i32) {
            continue;
        }
        let region_id = world.tile(t.center.0, t.center.1).region_id;
        if region_id.index() >= world.regions.len() {
            continue;
        }
        if let Some(realm_id) = crate::titles::town_top_realm(world, t.id) {
            if realm_id.index() < world.titles.len()
                && world
                    .title(realm_id)
                    .is_some_and(|ti| ti.dissolved_year.is_none())
            {
                map.entry(region_id).or_default().insert(realm_id);
            }
        }
    }
    map
}

fn compute_annual_region_pressure(
    world: &SimWorld,
    region_id: RegionId,
    realms: &[TitleId],
) -> (u16, u16, Option<String>) {
    let realm_set: BTreeSet<TitleId> = realms.iter().copied().collect();
    let mut hostility: u16 = 0;
    let mut conciliation: u16 = 0;
    let mut war_pair: Option<(String, String)> = None;
    let mut pact_pair: Option<(String, String)> = None;

    // Active wars between participating realms drive hostility sharply.
    for w in &world.active_wars {
        let atk_match = w.attackers.iter().copied().find(|r| realm_set.contains(r));
        let def_match = w.defenders.iter().copied().find(|r| realm_set.contains(r));
        if let (Some(a), Some(d)) = (atk_match, def_match) {
            hostility = hostility.saturating_add(12);
            if war_pair.is_none() {
                let an = world
                    .title(a)
                    .map(|t| t.name.clone())
                    .unwrap_or_else(|| "a rival realm".to_string());
                let dn = world
                    .title(d)
                    .map(|t| t.name.clone())
                    .unwrap_or_else(|| "its neighbour".to_string());
                war_pair = Some((an, dn));
            }
        }
    }

    // Active diplomatic pacts between participating realms drive conciliation.
    for p in &world.pacts {
        if realm_set.contains(&p.realm_a) && realm_set.contains(&p.realm_b) {
            conciliation = conciliation.saturating_add(8);
            if pact_pair.is_none() {
                let an = world
                    .title(p.realm_a)
                    .map(|t| t.name.clone())
                    .unwrap_or_else(|| "a realm".to_string());
                let bn = world
                    .title(p.realm_b)
                    .map(|t| t.name.clone())
                    .unwrap_or_else(|| "its partner".to_string());
                pact_pair = Some((an, bn));
            }
        }
    }

    // Regional town unrest vs cross-realm trade links.
    let regional_towns = living_towns_in_region(world, region_id);
    for &tid in &regional_towns {
        if let Some(t) = world.town(tid) {
            if t.unrest >= 30 || t.under_siege.is_some() {
                hostility = hostility.saturating_add(3);
            }
            if t.trade_trips_this_year > 0 {
                conciliation = conciliation.saturating_add(2);
            }
        }
    }

    // Baseline drift so struggles never freeze completely.
    if hostility == 0 && conciliation == 0 {
        hostility = 3;
        conciliation = 3;
    }

    let h = hostility.min(20);
    let c = conciliation.min(20);

    // Emit a concrete dated beat only when meaningful war/pact activity occurred.
    let note = if let Some((a, d)) = war_pair {
        Some(format!(
            "Open war between {} and {} drove +{} Hostility",
            a, d, h
        ))
    } else if let Some((a, b)) = pact_pair {
        Some(format!(
            "Diplomatic pacts between {} and {} added +{} Conciliation",
            a, b, c
        ))
    } else if h >= 6 && h > c {
        Some(format!(
            "Border unrest among {} pushed +{} Hostility",
            join_realm_names(world, realms),
            h
        ))
    } else if c >= 6 && c > h {
        Some(format!(
            "Steady regional trade among {} added +{} Conciliation",
            join_realm_names(world, realms),
            c
        ))
    } else {
        None
    };

    (h, c, note)
}

fn seed_organic_struggles(
    world: &mut SimWorld,
    region_realms: &BTreeMap<RegionId, BTreeSet<TitleId>>,
) {
    let year = world.clock.year;
    if year < MIN_STRUGGLE_SEED_YEAR {
        return;
    }

    let active_count = world
        .struggles
        .iter()
        .filter(|s| s.phase != StrugglePhase::Ended)
        .count();
    if active_count >= MAX_ACTIVE_STRUGGLES {
        return;
    }

    for (&region_id, realms) in region_realms {
        if realms.len() < 2 {
            continue;
        }
        // Skip if region already has an active struggle or one that ended within 25 years.
        let recently_active = world.struggles.iter().any(|s| {
            s.region_id == region_id
                && (s.phase != StrugglePhase::Ended
                    || s.ended_year
                        .is_some_and(|ey| year < ey.saturating_add(25)))
        });
        if recently_active {
            continue;
        }

        // Measure regional tension: wars, religious split, or high threat/unrest.
        let realm_vec: Vec<TitleId> = realms.iter().copied().collect();
        let (hostility_signal, conciliation_signal, _) =
            compute_annual_region_pressure(world, region_id, &realm_vec);

        let mut distinct_faiths: BTreeSet<crate::id::FaithId> = BTreeSet::new();
        let mut high_tension_town = false;
        for t in &world.towns {
            if t.alive
                && world.in_bounds(t.center.0 as i32, t.center.1 as i32)
                && world.tile(t.center.0, t.center.1).region_id == region_id
            {
                if let Some(fid) = t.faith_id {
                    distinct_faiths.insert(fid);
                }
                if t.unrest >= 22 || t.war_exhaustion >= 10 || t.under_siege.is_some() {
                    high_tension_town = true;
                }
            }
        }
        let religious_split = distinct_faiths.len() >= 2;
        let high_threat = realm_vec.iter().any(|&rid| {
            world
                .title(rid)
                .is_some_and(|ti| ti.threat >= 25 || ti.administrative_decadence >= 30)
        });

        let tense = hostility_signal >= 6
            || religious_split
            || high_tension_town
            || high_threat
            || world.rng.gen_range_u32(0, 100) < 18;
        if !tense {
            continue;
        }

        let region_name = world
            .regions
            .get(region_id.index())
            .map(|r| r.name.clone())
            .unwrap_or_else(|| "the Borderlands".to_string());
        let name = if religious_split {
            format!("Faith Contest of {}", region_name)
        } else if conciliation_signal > hostility_signal {
            format!("Trade Rivalry of {}", region_name)
        } else {
            format!("Frontier Struggle of {}", region_name)
        };

        let realm_names = join_realm_names(world, &realm_vec);
        let init_h = 15u16.saturating_add(hostility_signal);
        let init_c = 10u16.saturating_add(conciliation_signal);
        let init_beat = format!(
            "Year {}: Contest ignited in {} between {} (H:{}/100, C:{}/100).",
            year, region_name, realm_names, init_h, init_c
        );

        let mut struggle = RegionalStruggle {
            id: world.struggles.len() as u32 + 1,
            name: name.clone(),
            region_id,
            phase: StrugglePhase::Opportunity,
            hostility_pts: init_h,
            conciliation_pts: init_c,
            participating_realms: realm_vec,
            started_year: year,
            ended_year: None,
            ends_when: String::new(),
            event_log: vec![init_beat],
        };
        struggle.ends_when = format_ends_when_text(&struggle);
        world.struggles.push(struggle);

        crate::narrative_db::record_stu_bit(world, STU_BIT_STRUGGLE_STARTED);

        let tile = world.regions.get(region_id.index()).map(|r| r.center);
        let raw_why = format!(
            "Rival realms ({}) sharing {} entered a generational contest for regional primacy.",
            realm_names, region_name
        );
        let formatted_why = crate::narrative_db::format_apophenia_why(
            world,
            ChronicleCategory::Politics,
            raw_why,
        );
        crate::chronicle::log_chronicle(
            world,
            ChronicleCategory::Politics,
            true,
            format!("Struggle Begun: {}", name),
            formatted_why,
            None,
            tile,
            Vec::new(),
            None,
        );
        break; // Seed at most 1 new struggle per year.
    }
}
