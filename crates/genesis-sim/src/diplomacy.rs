//! Delayed Carrier-Driven Information & Fog-of-Knowledge (`can_towns_interact`),
//! Shared Realm Maps, Working Call-to-Arms Alliances (`alliance_calls_honoured`),
//! Unified Foreign Policy, Betrothals/Marriages, 4 Peaceful Expansion Paths (stamping 10y fealty lock),
//! and 16-Axis Personality-Driven Macro AI.
//! Owned in Wave 2B by `sim-politics`.

use crate::id::{BetrothalId, PactId, PersonId, TitleId, TownId, WarId};
use crate::types::{
    ActivityMode, Betrothal, CarryKind, ChronicleCategory, DiplomaticPact, FieldMission,
    FieldMissionKind, IntelRecord, PactKind, TechId, TitleTier, Trait, WarType,
    TOWN_FEALTY_LOCK_YEARS,
};
use crate::world::SimWorld;
use std::collections::BTreeSet;

// ============================================================================
// Single Authoritative Fog-of-Knowledge Gate & Known World Counts
// ============================================================================

/// Single-source-of-truth interaction gate enforcing Fog-of-Knowledge & physical reachability:
/// two towns cannot trade, ally, marry, raid, spread faith, or declare war unless they actually
/// know of each other (via physical scout/ship/envoy contact or war) and share land or sea connectivity.
pub fn can_towns_interact(
    world: &SimWorld,
    town_a: TownId,
    town_b: TownId,
    is_sea_enabled: bool,
    is_war_diplomacy: bool,
) -> bool {
    if town_a == town_b {
        return true;
    }
    let (Some(a), Some(b)) = (world.town(town_a), world.town(town_b)) else {
        return false;
    };
    if !a.alive || !b.alive {
        return false;
    }
    let mutually_known = a.known_towns.contains(&town_b)
        && (is_war_diplomacy || b.known_towns.contains(&town_a));
    if !mutually_known {
        return false;
    }
    let same_landmass = a.landmass_id != 0 && a.landmass_id == b.landmass_id;
    if same_landmass {
        return true;
    }
    let sea_capable = a.dock_tier > 0
        || b.dock_tier > 0
        || a.known_techs.contains(&TechId::Sailing)
        || b.known_techs.contains(&TechId::Sailing);
    is_sea_enabled && a.has_ocean_access && b.has_ocean_access && sea_capable
}

/// Exact Known World count returning `(known_living_other, total_living_other)`
/// (`wrong_known_world_denominator == 0`).
pub fn known_world_counts(world: &SimWorld, town_id: TownId) -> (usize, usize) {
    world.known_world_counts(town_id)
}

/// Computes effective diplomatic & military travel distance from `from_town` to `to_town`:
/// - Horse-rich realms project 35% farther overland,
/// - Naval realms with upgraded ports/shipbuilding project 30-45% farther by sea,
/// - Contiguous neighbors / enclaves (raw distance <= 32) receive a strong priority bonus.
pub fn effective_travel_distance(world: &SimWorld, from_town: TownId, to_town: TownId) -> u32 {
    let (Some(a), Some(b)) = (world.town(from_town), world.town(to_town)) else {
        return 999;
    };
    let raw = crate::travel::chebyshev_dist(a.center, b.center) as u32;
    let same_lm = a.landmass_id != 0 && a.landmass_id == b.landmass_id;

    let mut eff = if same_lm {
        let has_horses = a.stockpiles[crate::types::GoodKind::Horses as usize] >= 2
            || a.regional_goods.contains(&crate::types::GoodKind::Horses);
        if has_horses {
            (raw * 65) / 100
        } else {
            raw
        }
    } else if a.has_ocean_access && b.has_ocean_access && a.dock_tier > 0 {
        let sea_power = a.dock_tier >= 2
            || a.known_techs.contains(&TechId::Shipbuilding)
            || a.known_techs.contains(&TechId::OceanNavigation);
        if sea_power {
            (raw * 58) / 100
        } else {
            (raw * 75) / 100
        }
    } else {
        raw.saturating_add(160)
    };

    if same_lm && raw <= 32 {
        eff = eff.saturating_sub(16).max(4);
    }
    eff
}

// ============================================================================
// Delayed Carrier-Driven Intel, Rumor Chains & Shared Realm Maps
// ============================================================================

/// Records carrier-delivered intelligence on `subject_town` inside `observer_town`.
/// Direct physical contact (`is_rumor_only == false`) unlocks `known_towns` and propagates
/// second-hand rumors (marked `is_rumor_only = true`, NEVER leaking into `known_towns`!).
pub fn record_carrier_intel(
    world: &mut SimWorld,
    observer_town: TownId,
    subject_town: TownId,
    is_rumor_only: bool,
) {
    if observer_town == subject_town {
        return;
    }
    let Some((subj_alive, subj_lm, subj_realm, subj_ruler, subj_at_war, subj_plague, subj_intel)) =
        world.town(subject_town).map(|st| {
            let top = crate::titles::top_liege(world, st.barony_title);
            let ruler = world.title(top).and_then(|t| t.holder);
            let at_war = world.active_wars.iter().any(|w| w.involves(top));
            (
                st.alive,
                st.landmass_id,
                Some(top),
                ruler,
                at_war,
                st.plague_id.is_some(),
                st.intel.clone(),
            )
        })
    else {
        return;
    };
    if !subj_alive {
        return;
    }

    let obs_lm = world.town(observer_town).map(|t| t.landmass_id).unwrap_or(0);
    let is_overseas = !is_rumor_only && obs_lm != 0 && subj_lm != 0 && obs_lm != subj_lm;

    let year = world.clock.year;
    let mut new_direct_rumor = false;
    if let Some(obs) = world.town_mut(observer_town) {
        if !is_rumor_only {
            obs.known_towns.insert(subject_town);
        }
        let existing_direct = obs
            .intel
            .get(&subject_town)
            .is_some_and(|rec| !rec.is_rumor_only);
        let existed = obs.intel.contains_key(&subject_town);
        if !is_rumor_only || !existing_direct {
            if is_rumor_only && !existed {
                new_direct_rumor = true;
            }
            obs.intel.insert(
                subject_town,
                IntelRecord {
                    target_town: subject_town,
                    last_updated_year: year,
                    last_known_ruler: subj_ruler,
                    last_known_realm: subj_realm,
                    last_known_at_war: subj_at_war,
                    last_known_plague: subj_plague,
                    is_rumor_only,
                },
            );
        }
    }
    if is_overseas {
        world.counters.delayed_overseas_news_delivered =
            world.counters.delayed_overseas_news_delivered.saturating_add(1);
    }
    if new_direct_rumor {
        world.counters.rumor_leads_generated =
            world.counters.rumor_leads_generated.saturating_add(1);
    }

    // Rumor Chain: on direct contact, learn second-hand rumors about C known to B (never unlocks diplomacy!)
    // `TechId::Broadsheets` accelerates rumor circulation, allowing wider second-hand relay!
    if !is_rumor_only {
        let has_broadsheets = world
            .town(observer_town)
            .is_some_and(|t| t.known_techs.contains(&TechId::Broadsheets))
            || world
                .town(subject_town)
                .is_some_and(|t| t.known_techs.contains(&TechId::Broadsheets));
        let mut new_rumors: u32 = 0;
        for (third_town, rec) in subj_intel {
            if third_town == observer_town || third_town == subject_town {
                continue;
            }
            if rec.is_rumor_only && !has_broadsheets {
                continue;
            }
            if let Some(obs) = world.town_mut(observer_town) {
                if !obs.known_towns.contains(&third_town) && !obs.intel.contains_key(&third_town) {
                    obs.intel.insert(
                        third_town,
                        IntelRecord {
                            target_town: third_town,
                            last_updated_year: if has_broadsheets { year } else { rec.last_updated_year },
                            last_known_ruler: rec.last_known_ruler,
                            last_known_realm: rec.last_known_realm,
                            last_known_at_war: rec.last_known_at_war,
                            last_known_plague: rec.last_known_plague,
                            is_rumor_only: true,
                        },
                    );
                    new_rumors = new_rumors.saturating_add(1);
                }
            }
        }
        if new_rumors > 0 {
            world.counters.rumor_leads_generated =
                world.counters.rumor_leads_generated.saturating_add(new_rumors);
        }
    }
}

/// Shares known town maps ONLY among towns belonging to the same sovereign realm
/// that lie on the **same landmass** (no overseas map teleports!).
/// `Town::intel` is NEVER overwritten here — it is updated only when physical carriers arrive.
pub fn sync_shared_realm_maps(world: &mut SimWorld, realm_id: TitleId) {
    let towns = crate::titles::realm_towns(world, realm_id);
    if towns.len() < 2 {
        return;
    }
    // Group realm towns by landmass_id so maps never teleport across oceans.
    let mut by_landmass: std::collections::BTreeMap<u16, Vec<TownId>> =
        std::collections::BTreeMap::new();
    for &tid in &towns {
        if let Some(tw) = world.town(tid) {
            if tw.alive && tw.landmass_id != 0 {
                by_landmass.entry(tw.landmass_id).or_default().push(tid);
            }
        }
    }
    for (_lm, lm_towns) in by_landmass {
        if lm_towns.len() < 2 {
            continue;
        }
        let mut union_known: BTreeSet<TownId> = BTreeSet::new();
        for &tid in &lm_towns {
            union_known.insert(tid);
            if let Some(tw) = world.town(tid) {
                for &k in &tw.known_towns {
                    if world.town(k).is_some_and(|ot| ot.alive) {
                        union_known.insert(k);
                    }
                }
            }
        }
        for &tid in &lm_towns {
            if let Some(tw) = world.town_mut(tid) {
                for &k in &union_known {
                    if k != tid {
                        tw.known_towns.insert(k);
                    }
                }
            }
        }
    }
}

/// Picks the nearest `is_rumor_only` intelligence lead on the same landmass for `town_id`,
/// biasing land explorers toward unverified rumor leads rather than blind wandering.
pub fn pick_rumor_lead_target(world: &SimWorld, town_id: TownId) -> Option<(u16, u16)> {
    let tw = world.town(town_id)?;
    let my_lm = tw.landmass_id;
    let my_center = tw.center;
    tw.intel
        .iter()
        .filter(|(_, rec)| rec.is_rumor_only)
        .filter_map(|(&target_tid, _)| {
            let ot = world.town(target_tid)?;
            if !ot.alive {
                return None;
            }
            if my_lm != 0 && ot.landmass_id != 0 && ot.landmass_id != my_lm {
                return None;
            }
            let dist = crate::travel::chebyshev_dist(my_center, ot.center);
            Some((dist, target_tid.0, ot.center))
        })
        .min_by_key(|&(d, tid, _)| (d, tid))
        .map(|(_, _, center)| center)
}

/// Transparent pact acceptance evaluation shared by AI envoys and `PlayerCommand::SendEnvoy`.
/// Returns `(score, reasons)` where `score >= 0` accepts the proposal on envoy arrival.
pub fn evaluate_pact_acceptance(
    world: &SimWorld,
    sender_realm: TitleId,
    target_realm: TitleId,
    kind: PactKind,
) -> (i16, Vec<(String, i16)>) {
    let mut reasons: Vec<(String, i16)> = Vec::new();
    let mut score: i16 = match kind {
        PactKind::TradeCharter | PactKind::NonAggression => 10,
        PactKind::DefensivePact => 5,
        PactKind::Alliance => -5,
        PactKind::Federation => -5,
    };
    let sender_holder = world.title(sender_realm).and_then(|t| t.holder);
    let target_holder = world.title(target_realm).and_then(|t| t.holder);

    if let (Some(sh), Some(th)) = (sender_holder, target_holder) {
        let op = crate::people::compute_opinion_breakdown(world, th, sh).total;
        let op_term = op / 2;
        score += op_term;
        reasons.push(("Ruler Opinion".to_string(), op_term));

        let dip_bonus = world
            .person(sh)
            .map(|p| (p.skills.diplomacy as i16) / 4)
            .unwrap_or(0);
        score += dip_bonus;
        reasons.push(("Sender Diplomacy".to_string(), dip_bonus));

        // Chancellor council bonus
        let chan_bonus = world
            .title(sender_realm)
            .and_then(|t| t.council.chancellor)
            .and_then(|cid| world.person(cid))
            .filter(|p| p.alive)
            .map(|p| (p.skills.diplomacy as i16) / 6)
            .unwrap_or(0);
        if chan_bonus > 0 {
            score += chan_bonus;
            reasons.push(("Chancellor Envoy Skill".to_string(), chan_bonus));
        }

        let ally_score = crate::people::personality_decision_score(
            world,
            th,
            Some(sh),
            crate::people::DecisionKind::Alliance,
        ) / 3;
        score += ally_score;
        reasons.push(("Personality Fit".to_string(), ally_score));

        let is_oathbreaker = world.person(th).is_some_and(|p| {
            p.opinion_modifiers
                .get(&sh)
                .is_some_and(|mods| mods.iter().any(|m| m.label.contains("Oathbreaker")))
        });
        if is_oathbreaker {
            score -= 20;
            reasons.push(("Oathbreaker Reputation".to_string(), -20));
        }

        let same_faith = world
            .person(sh)
            .zip(world.person(th))
            .is_some_and(|(a, b)| a.faith_id.is_some() && a.faith_id == b.faith_id);
        if same_faith {
            score += 8;
            reasons.push(("Shared Faith".to_string(), 8));
        }
    }

    // Shared threat bonus for DefensivePact and Federation!
    if matches!(kind, PactKind::DefensivePact | PactKind::Federation) {
        let shared_threat = world.titles.iter().any(|t| {
            t.dissolved_year.is_none()
                && t.de_facto_liege.is_none()
                && t.id != sender_realm
                && t.id != target_realm
                && t.threat >= 50
        });
        if shared_threat {
            let bonus = if kind == PactKind::Federation { 30 } else { 18 };
            score += bonus;
            reasons.push(("Common Threat".to_string(), bonus));
        }
    }

    // Regional Struggle phase modifier (`#contract-v2`): +20 in Conciliation, -25 in Hostility!
    let struggle_phase = crate::titles::realm_capital_town(world, sender_realm)
        .and_then(|tid| world.town(tid))
        .and_then(|tw| {
            let rid = world.tile(tw.center.0, tw.center.1).region_id;
            crate::struggles::active_struggle_phase_for_region(world, rid)
        })
        .or_else(|| {
            crate::titles::realm_capital_town(world, target_realm)
                .and_then(|tid| world.town(tid))
                .and_then(|tw| {
                    let rid = world.tile(tw.center.0, tw.center.1).region_id;
                    crate::struggles::active_struggle_phase_for_region(world, rid)
                })
        });
    match struggle_phase {
        Some(crate::types::StrugglePhase::Conciliation) => {
            score += 20;
            reasons.push(("Regional Conciliation".to_string(), 20));
        }
        Some(crate::types::StrugglePhase::Hostility) => {
            score -= 25;
            reasons.push(("Regional Hostility".to_string(), -25));
        }
        _ => {}
    }

    (score, reasons)
}

/// Dispatches a physical `DiplomaticEnvoy` carrying a `PendingProposal` (`pending_proposal` +
/// `target_realm`) from `sender_realm` to `target_realm`. Shared by AI and `PlayerCommand::SendEnvoy`.
pub fn dispatch_pact_envoy(
    world: &mut SimWorld,
    sender_realm: TitleId,
    target_realm: TitleId,
    kind: PactKind,
) -> Result<Option<PersonId>, String> {
    let top_a = crate::titles::top_liege(world, sender_realm);
    let top_b = crate::titles::top_liege(world, target_realm);
    if top_a == top_b {
        return Err("Cannot send a diplomatic envoy to your own realm.".to_string());
    }
    if crate::war::are_realms_at_war(world, top_a, top_b) {
        return Err("Cannot propose a diplomatic pact while at war.".to_string());
    }
    let (Some(cap_a), Some(cap_b)) = (
        crate::titles::realm_capital_town(world, top_a),
        crate::titles::realm_capital_town(world, top_b),
    ) else {
        return Err("Both realms must control a living capital.".to_string());
    };
    if !can_towns_interact(world, cap_a, cap_b, true, false) {
        return Err("Target realm is not yet known or reachable.".to_string());
    }
    let (ra, rb) = if top_a <= top_b {
        (top_a, top_b)
    } else {
        (top_b, top_a)
    };
    if world
        .pacts
        .iter()
        .any(|p| p.kind == kind && p.realm_a == ra && p.realm_b == rb)
    {
        return Err("That diplomatic pact is already in force.".to_string());
    }

    // Avoid spamming duplicate in-flight envoys for the same proposal.
    let already_in_flight = world.field_traveler_cache.iter().any(|&idx| {
        world.people.get(idx).is_some_and(|p| {
            p.alive
                && matches!(
                    &p.activity,
                    ActivityMode::InFieldMission { mission }
                    if mission.kind == FieldMissionKind::DiplomaticEnvoy
                        && mission.origin_town == cap_a
                        && mission.pending_proposal == Some(kind)
                        && mission.target_realm == Some(top_b)
                )
        })
    });
    if already_in_flight {
        return Err("An envoy with that proposal is already en route.".to_string());
    }

    let same_landmass = world
        .town(cap_a)
        .zip(world.town(cap_b))
        .is_some_and(|(a, b)| a.landmass_id != 0 && a.landmass_id == b.landmass_id);

    // If overseas (no walkable land route), resolve via acceptance check directly across sea contact.
    if !same_landmass {
        let (acc_score, _) = evaluate_pact_acceptance(world, top_a, top_b, kind);
        if acc_score >= 0 {
            form_pact_inner(world, top_a, top_b, kind, false)?;
            return Ok(None);
        } else {
            return Err(format!(
                "{} declined the overseas {} proposal (score {}).",
                world.title(top_b).map(|t| t.name.as_str()).unwrap_or("Target realm"),
                kind.label(),
                acc_score
            ));
        }
    }

    let sender_holder = world.title(top_a).and_then(|t| t.holder);
    let envoy_id = world
        .title(top_a)
        .and_then(|t| t.council.chancellor)
        .filter(|&cid| {
            Some(cid) != sender_holder
                && Some(cid) != world.inhabited_person
                && world
                    .person(cid)
                    .is_some_and(|p| p.alive && matches!(p.activity, ActivityMode::InTown { .. }))
        })
        .or_else(|| {
            world.town(cap_a).and_then(|tw| {
                tw.residents.iter().copied().find(|&rid| {
                    Some(rid) != sender_holder
                        && Some(rid) != world.inhabited_person
                        && !crate::titles::is_sitting_ruler(world, rid)
                        && world.person(rid).is_some_and(|p| {
                            p.alive
                                && p.age >= 16
                                && matches!(p.activity, ActivityMode::InTown { .. })
                        })
                })
            })
        });

    let Some(eid) = envoy_id else {
        return Err("No available chancellor or courier in your capital to send as envoy.".to_string());
    };
    let dest_tile = world.town(cap_b).map(|t| t.center).unwrap_or((1, 1));
    let start_tile = world.person(eid).map(|p| p.tile).unwrap_or_else(|| {
        world.town(cap_a).map(|t| t.center).unwrap_or(dest_tile)
    });
    let path = crate::topology::find_land_route(world, start_tile, dest_tile).unwrap_or_default();
    if let Some(ep) = world.person_mut(eid) {
        ep.carrying = CarryKind::Scroll;
        ep.activity = ActivityMode::InFieldMission {
            mission: FieldMission {
                kind: FieldMissionKind::DiplomaticEnvoy,
                origin_town: cap_a,
                target_tile: dest_tile,
                rations_days: 35,
                camped_tonight: false,
                sponsor_id: sender_holder,
                returning_home: false,
                path,
                discovered_towns: Vec::new(),
                pending_proposal: Some(kind),
                target_realm: Some(top_b),
            },
        };
    }
    crate::travel::register_field_traveler(world, eid);
    Ok(Some(eid))
}

/// Resolves a physical `DiplomaticEnvoy`'s `PendingProposal` upon reaching `dest_town`.
/// Called both by `travel.rs` on arrival and as a proximity safeguard in `diplomacy::step_day_bucket`.
pub fn resolve_envoy_proposal(
    world: &mut SimWorld,
    envoy_id: PersonId,
    origin_town: TownId,
    dest_town: TownId,
    proposal: PactKind,
    target_realm: TitleId,
) -> bool {
    record_carrier_intel(world, origin_town, dest_town, false);
    record_carrier_intel(world, dest_town, origin_town, false);

    // Clear pending_proposal on the envoy so it never resolves twice.
    if let Some(ep) = world.person_mut(envoy_id) {
        if let ActivityMode::InFieldMission { ref mut mission } = ep.activity {
            mission.pending_proposal = None;
            mission.target_realm = None;
        }
    }

    let Some(sender_realm) = crate::titles::town_top_realm(world, origin_town) else {
        return false;
    };
    let target_top = crate::titles::top_liege(world, target_realm);
    let realms_valid = world
        .title(sender_realm)
        .is_some_and(|t| t.dissolved_year.is_none() && t.de_facto_liege.is_none())
        && world
            .title(target_top)
            .is_some_and(|t| t.dissolved_year.is_none() && t.de_facto_liege.is_none());
    if !realms_valid
        || sender_realm == target_top
        || crate::war::are_realms_at_war(world, sender_realm, target_top)
    {
        return false;
    }

    let (acc_score, _) = evaluate_pact_acceptance(world, sender_realm, target_top, proposal);
    let s_name = world
        .title(sender_realm)
        .map(|t| t.name.clone())
        .unwrap_or_default();
    let t_name = world
        .title(target_top)
        .map(|t| t.name.clone())
        .unwrap_or_default();
    let tile = world.town(dest_town).map(|t| t.center);

    if acc_score >= 0 && form_pact_inner(world, sender_realm, target_top, proposal, false).is_ok() {
        world.counters.personality_macro_events =
            world.counters.personality_macro_events.saturating_add(1);
        crate::chronicle::log_chronicle(
            world,
            ChronicleCategory::Politics,
            matches!(proposal, PactKind::Alliance | PactKind::Federation),
            format!(
                "Envoy sealed {} between {} and {}",
                proposal.label(),
                s_name,
                t_name
            ),
            format!(
                "{} delivered terms accepted at {}'s court (acceptance score {:+}).",
                world.full_name(envoy_id),
                t_name,
                acc_score
            ),
            Some(dest_town),
            tile,
            vec![envoy_id],
            None,
        );
        true
    } else {
        if let (Some(sh), Some(th)) = (
            world.title(sender_realm).and_then(|t| t.holder),
            world.title(target_top).and_then(|t| t.holder),
        ) {
            crate::people::add_opinion_modifier(
                world,
                sh,
                th,
                "Rejected Envoy Proposal".to_string(),
                -8,
                Some(6),
            );
        }
        false
    }
}

/// Applies the 15-year `Oathbreaker` penalty (-25 opinion across known rulers) and triggers
/// diplomatic hostage retaliation when a realm breaks a pact or dishonours a Call-to-Arms.
pub fn apply_oathbreaker_penalty(
    world: &mut SimWorld,
    breaker_realm: TitleId,
    wronged_realm: TitleId,
    reason: &str,
) {
    let breaker_top = crate::titles::top_liege(world, breaker_realm);
    let wronged_top = crate::titles::top_liege(world, wronged_realm);
    let Some(breaker_holder) = world.title(breaker_top).and_then(|t| t.holder) else {
        return;
    };
    let wronged_holder = world.title(wronged_top).and_then(|t| t.holder);

    // 1. Apply 15-year -25 Oathbreaker penalty from wronged ruler and all known sovereigns!
    let breaker_cap = crate::titles::realm_capital_town(world, breaker_top);
    let mut observers: BTreeSet<PersonId> = BTreeSet::new();
    if let Some(wh) = wronged_holder {
        observers.insert(wh);
    }
    if let Some(bcap) = breaker_cap {
        let known: Vec<TownId> = world
            .town(bcap)
            .map(|t| t.known_towns.iter().copied().collect())
            .unwrap_or_default();
        for kt in known {
            if let Some(r) = crate::titles::town_top_realm(world, kt) {
                if r != breaker_top {
                    if let Some(h) = world.title(r).and_then(|t| t.holder) {
                        observers.insert(h);
                    }
                }
            }
        }
    }
    for obs in observers {
        if obs != breaker_holder {
            crate::people::add_opinion_modifier(
                world,
                obs,
                breaker_holder,
                "Oathbreaker".to_string(),
                -25,
                Some(15),
            );
        }
    }
    if let Some(bt) = world.title_mut(breaker_top) {
        bt.legitimacy = bt.legitimacy.saturating_sub(10);
        bt.threat = bt.threat.saturating_add(10).min(100);
    }

    let b_name = world.title(breaker_top).map(|t| t.name.clone()).unwrap_or_default();
    let w_name = world.title(wronged_top).map(|t| t.name.clone()).unwrap_or_default();
    let cap_tile = breaker_cap.and_then(|tid| world.town(tid).map(|t| t.center));
    crate::chronicle::log_chronicle(
        world,
        ChronicleCategory::Politics,
        true,
        format!("{} branded an Oathbreaker after betraying {}", b_name, w_name),
        reason.to_string(),
        breaker_cap,
        cap_tile,
        vec![breaker_holder],
        None,
    );

    // 2. Hostage Retaliation: if wronged_realm holds a hostage from breaker_holder's house!
    let breaker_house = world.person(breaker_holder).map(|p| p.house_id);
    let p_start = world.first_alive_person.min(world.people.len());
    let hostage_opt = world.people[p_start..].iter().find_map(|p| {
        if p.alive
            && p.is_diplomatic_hostage_of == Some(wronged_top)
            && (Some(p.house_id) == breaker_house
                || p.father == Some(breaker_holder)
                || p.mother == Some(breaker_holder))
        {
            Some(p.id)
        } else {
            None
        }
    });
    if let Some(hostage_id) = hostage_opt {
        let wronged_cruel = wronged_holder.is_some_and(|wh| {
            world.person(wh).is_some_and(|p| {
                p.traits.contains(&Trait::Cruel)
                    || p.traits.contains(&Trait::Wrathful)
                    || p.mind.compassionate_vs_cruel < -25
            })
        });
        let h_name = world.full_name(hostage_id);
        let w_cap = crate::titles::realm_capital_town(world, wronged_top);
        let w_tile = w_cap.and_then(|tid| world.town(tid).map(|t| t.center));
        if wronged_cruel {
            crate::people::on_person_died(world, hostage_id, crate::types::DeathCause::Execution);
            crate::chronicle::log_chronicle(
                world,
                ChronicleCategory::Politics,
                true,
                format!("Hostage retaliation: {} executed {} over broken oath", w_name, h_name),
                "Betrayal of a sworn treaty doomed the royal ward held as surety.".to_string(),
                w_cap,
                w_tile,
                wronged_holder.into_iter().chain(Some(hostage_id)).collect(),
                None,
            );
        } else if let Some(wc) = w_cap {
            let _ = crate::people::imprison_person(world, hostage_id, wc, wronged_top, 120);
            crate::chronicle::log_chronicle(
                world,
                ChronicleCategory::Politics,
                false,
                format!("Hostage retaliation: {} cast {} into the dungeon", w_name, h_name),
                "The diplomatic ward was seized as ransom after treaty betrayal.".to_string(),
                Some(wc),
                w_tile,
                wronged_holder.into_iter().chain(Some(hostage_id)).collect(),
                None,
            );
        }
        if let (Some(bh), Some(wh_house)) = (
            breaker_house,
            wronged_holder.and_then(|wh| world.person(wh)).map(|p| p.house_id),
        ) {
            if bh != wh_house {
                crate::people::record_house_memory(
                    world,
                    bh,
                    wh_house,
                    true,
                    -35,
                    format!("Hostage retaliation against {} after broken oath", h_name),
                    60,
                );
            }
        }
    }
}

// ============================================================================
// Pacts, Working Call-to-Arms Alliances & Peaceful Expansion (10y Fealty Lock)
// ============================================================================

/// Creates a deduplicated DiplomaticPact between two independent realms that can interact.
pub fn form_pact(
    world: &mut SimWorld,
    realm_a: TitleId,
    realm_b: TitleId,
    kind: PactKind,
) -> Result<PactId, String> {
    form_pact_inner(world, realm_a, realm_b, kind, true)
}

fn form_pact_inner(
    world: &mut SimWorld,
    realm_a: TitleId,
    realm_b: TitleId,
    kind: PactKind,
    dispatch_ceremonial_envoy: bool,
) -> Result<PactId, String> {
    let top_a = crate::titles::top_liege(world, realm_a);
    let top_b = crate::titles::top_liege(world, realm_b);
    if top_a == top_b {
        return Err("Cannot form a foreign pact with yourself.".to_string());
    }
    if crate::war::are_realms_at_war(world, top_a, top_b) {
        return Err("Realms at war cannot sign a pact.".to_string());
    }
    let (Some(cap_a), Some(cap_b)) = (
        crate::titles::realm_capital_town(world, top_a),
        crate::titles::realm_capital_town(world, top_b),
    ) else {
        return Err("Both realms must control a living capital.".to_string());
    };
    if !can_towns_interact(world, cap_a, cap_b, true, false) {
        return Err("Realms have no known diplomatic contact.".to_string());
    }

    // Royal Alliances strictly require living adult non-Commoner sovereign holders on both sides (`commoner_royal_alliances == 0`)
    if kind == PactKind::Alliance {
        let holder_ok = |rid: TitleId| -> bool {
            world
                .title(rid)
                .filter(|t| t.dissolved_year.is_none())
                .and_then(|t| t.holder)
                .and_then(|h| world.person(h))
                .is_some_and(|p| {
                    p.alive
                        && !matches!(
                            p.role,
                            crate::types::SocialRole::Commoner { .. }
                                | crate::types::SocialRole::Child
                        )
                })
        };
        if !holder_ok(top_a) || !holder_ok(top_b) {
            return Err("Royal alliances require living adult sovereign rulers.".to_string());
        }
    }

    let (ra, rb) = if top_a <= top_b {
        (top_a, top_b)
    } else {
        (top_b, top_a)
    };
    if let Some(existing) = world
        .pacts
        .iter()
        .find(|p| p.kind == kind && p.realm_a == ra && p.realm_b == rb)
    {
        return Ok(existing.id);
    }

    let pid = world.alloc_pact_id();
    world.pacts.push(DiplomaticPact {
        id: pid,
        kind,
        realm_a: ra,
        realm_b: rb,
        created_year: world.clock.year,
    });

    if kind == PactKind::TradeCharter {
        if let Some(ta) = world.town_mut(cap_a) {
            ta.trade_partners.insert(cap_b);
        }
        if let Some(tb) = world.town_mut(cap_b) {
            tb.trade_partners.insert(cap_a);
        }
    }
    if let (Some(ha), Some(hb)) = (
        world.title(ra).and_then(|t| t.holder),
        world.title(rb).and_then(|t| t.holder),
    ) {
        crate::people::add_opinion_modifier(world, ha, hb, "Diplomatic Pact".to_string(), 20, Some(15));
        crate::people::add_opinion_modifier(world, hb, ha, "Diplomatic Pact".to_string(), 20, Some(15));
    }
    if matches!(
        kind,
        PactKind::Alliance | PactKind::DefensivePact | PactKind::NonAggression
    ) {
        exchange_diplomatic_hostage(world, ra, rb);
    }
    // Dispatch a physical Travelling Envoy carrying a Scroll if Chancellor is free in capital
    if dispatch_ceremonial_envoy {
        if let Some(chancellor) = world.title(ra).and_then(|t| t.council.chancellor) {
            let free = world
                .person(chancellor)
                .is_some_and(|p| p.alive && matches!(p.activity, ActivityMode::InTown { .. }));
            if free {
                if let Some(dest) = world.town(cap_b).map(|t| t.center) {
                    if let Some(cp) = world.person_mut(chancellor) {
                        cp.carrying = CarryKind::Scroll;
                        cp.activity = ActivityMode::InFieldMission {
                            mission: FieldMission {
                                kind: FieldMissionKind::DiplomaticEnvoy,
                                origin_town: cap_a,
                                target_tile: dest,
                                rations_days: 20,
                                camped_tonight: false,
                                sponsor_id: None,
                                returning_home: false,
                                path: Vec::new(),
                                discovered_towns: Vec::new(),
                                pending_proposal: None,
                                target_realm: None,
                            },
                        };
                    }
                    crate::travel::register_field_traveler(world, chancellor);
                }
            }
        }
    }
    Ok(pid)
}

/// Exchanges an eligible noble child (`age 8..=15`) as a diplomatic hostage / ward
/// upon signing a major treaty or peace pact, forging cross-house bonds & `HouseMemory`.
pub fn exchange_diplomatic_hostage(world: &mut SimWorld, realm_a: TitleId, realm_b: TitleId) {
    let (Some(ha), Some(hb)) = (
        world.title(realm_a).and_then(|t| t.holder),
        world.title(realm_b).and_then(|t| t.holder),
    ) else {
        return;
    };
    let find_child = |parent: PersonId| -> Option<PersonId> {
        let p = world.person(parent)?;
        p.children.iter().copied().find(|&cid| {
            world.person(cid).is_some_and(|cp| {
                cp.alive
                    && (8..=15).contains(&cp.age)
                    && cp.guardian.is_none()
                    && !crate::titles::is_sitting_ruler(world, cid)
            })
        })
    };
    let (child_opt, guardian, host_realm, from_house, to_house) =
        if let Some(ca) = find_child(ha) {
            (
                Some(ca),
                hb,
                realm_b,
                world.person(ha).map(|p| p.house_id),
                world.person(hb).map(|p| p.house_id),
            )
        } else if let Some(cb) = find_child(hb) {
            (
                Some(cb),
                ha,
                realm_a,
                world.person(hb).map(|p| p.house_id),
                world.person(ha).map(|p| p.house_id),
            )
        } else {
            (None, ha, realm_a, None, None)
        };

    if let Some(child_id) = child_opt {
        let captor_cap_opt = crate::titles::realm_capital_town(world, host_realm).or_else(|| {
            world
                .towns
                .iter()
                .find(|tw| tw.alive && crate::titles::town_top_realm(world, tw.id) == Some(host_realm))
                .map(|tw| tw.id)
        });
        let Some(captor_cap) = captor_cap_opt else {
            return;
        };
        if crate::people::assign_ward(world, child_id, guardian, Some(host_realm)).is_ok() {
            // Physically relocate diplomatic hostage into captor realm's capital (`hostage_outside_captor_realm == 0`)!
            crate::people::relocate_person_to_town(world, child_id, captor_cap);
            if let Some(cp) = world.person_mut(child_id) {
                cp.is_diplomatic_hostage_of = Some(host_realm);
                cp.activity = ActivityMode::InTown {
                    task: crate::types::TownTask::Studying,
                };
            }
            if let (Some(fh), Some(th)) = (from_house, to_house) {
                if fh != th {
                    crate::people::record_house_memory(
                        world,
                        fh,
                        th,
                        false,
                        12,
                        format!(
                            "Entrusted {} as a diplomatic ward to seal treaty",
                            world.full_name(child_id)
                        ),
                        30,
                    );
                }
            }
        }
    }
}

/// Calls independent `Alliance` / `DefensivePact` partners into `war_id` (`alliance_calls_honoured`).
/// Strictly excludes vassals (`vassal_foreign_war_drift == 0`), respects active truces and Fog-of-Knowledge!
pub fn call_allies_to_war(world: &mut SimWorld, war_id: WarId) {
    let Some((atk_lead, def_lead, war_type, existing_all)) = world
        .active_wars
        .iter()
        .find(|w| w.id == war_id)
        .map(|w| {
            let mut all = BTreeSet::new();
            for &r in w
                .attackers
                .iter()
                .chain(w.defenders.iter())
                .chain(w.allies_atk.iter())
                .chain(w.allies_def.iter())
            {
                all.insert(r);
            }
            (w.attackers.first().copied(), w.defenders.first().copied(), w.war_type, all)
        })
    else {
        return;
    };
    let (Some(atk_primary), Some(def_primary)) = (atk_lead, def_lead) else {
        return;
    };
    // Internal civil/rebellion wars don't pull foreign allies by default unless sovereign calls defensive allies
    let is_foreign = !matches!(
        war_type,
        WarType::Independence | WarType::Claimant | WarType::LibertyCharter | WarType::RegencyCoup | WarType::BorderRaid
    );

    let pacts = world.pacts.clone();
    let mut joined_atk: Vec<TitleId> = Vec::new();
    let mut joined_def: Vec<TitleId> = Vec::new();
    let mut broken_pacts: Vec<(PactId, TitleId, TitleId)> = Vec::new();

    for pact in pacts {
        if !matches!(
            pact.kind,
            PactKind::Alliance | PactKind::DefensivePact | PactKind::Federation
        ) {
            continue;
        }
        let check_call = |ally: TitleId, caller: TitleId, enemy: TitleId, is_defensive_call: bool| -> Option<bool> {
            if !is_defensive_call && pact.kind == PactKind::DefensivePact {
                return None;
            }
            if !is_defensive_call && !is_foreign {
                return None;
            }
            if existing_all.contains(&ally) || ally == enemy {
                return None;
            }
            // Only independent sovereign realms may join foreign wars (`vassal_foreign_war_drift == 0`)
            let at = world.title(ally)?;
            if at.dissolved_year.is_some() || at.de_facto_liege.is_some() {
                return None;
            }
            let ally_holder = at.holder?;
            if !world.person(ally_holder).is_some_and(|p| {
                p.alive && p.age >= 16 && !crate::people::is_imprisoned(world, ally_holder)
            }) {
                return None;
            }
            if crate::war::have_active_truce(world, ally, enemy) {
                return None;
            }
            let (cap_ally, cap_enemy) = (
                crate::titles::realm_capital_town(world, ally)?,
                crate::titles::realm_capital_town(world, enemy)?,
            );
            if !can_towns_interact(world, cap_ally, cap_enemy, true, true) {
                return None;
            }
            let caller_holder = world.title(caller).and_then(|t| t.holder);
            let alliance_score = crate::people::personality_decision_score(
                world,
                ally_holder,
                caller_holder,
                crate::people::DecisionKind::Alliance,
            );
            let betrayal_score = crate::people::personality_decision_score(
                world,
                ally_holder,
                caller_holder,
                crate::people::DecisionKind::Betrayal,
            );
            let honor_score = 40 + alliance_score - betrayal_score / 2
                + if is_defensive_call { 22 } else { 0 };
            Some(honor_score >= 20)
        };

        if pact.realm_a == def_primary || pact.realm_b == def_primary {
            let ally = if pact.realm_a == def_primary {
                pact.realm_b
            } else {
                pact.realm_a
            };
            if let Some(honored) = check_call(ally, def_primary, atk_primary, true) {
                if honored {
                    joined_def.push(ally);
                } else {
                    broken_pacts.push((pact.id, ally, def_primary));
                }
            }
        } else if pact.realm_a == atk_primary || pact.realm_b == atk_primary {
            let ally = if pact.realm_a == atk_primary {
                pact.realm_b
            } else {
                pact.realm_a
            };
            if let Some(honored) = check_call(ally, atk_primary, def_primary, false) {
                if honored {
                    joined_atk.push(ally);
                } else {
                    broken_pacts.push((pact.id, ally, atk_primary));
                }
            }
        }
    }

    if !broken_pacts.is_empty() {
        world
            .pacts
            .retain(|p| !broken_pacts.iter().any(|(bid, _, _)| *bid == p.id));
        world.counters.personality_macro_events =
            world.counters.personality_macro_events.saturating_add(1);
        for (_, breaker, wronged) in broken_pacts {
            apply_oathbreaker_penalty(
                world,
                breaker,
                wronged,
                "Dishonoured a sworn alliance Call-to-Arms in time of war.",
            );
        }
    }

    for ally in joined_def {
        let mut added = false;
        if let Some(war) = world.active_wars.iter_mut().find(|w| w.id == war_id) {
            if !war.allies_def.contains(&ally) && !war.defenders.contains(&ally) {
                war.allies_def.push(ally);
                added = true;
            }
        }
        if added {
            world.counters.alliance_calls_honoured =
                world.counters.alliance_calls_honoured.saturating_add(1);
            log_alliance_honoured(world, ally, def_primary);
        }
    }
    for ally in joined_atk {
        let mut added = false;
        if let Some(war) = world.active_wars.iter_mut().find(|w| w.id == war_id) {
            if !war.allies_atk.contains(&ally) && !war.attackers.contains(&ally) {
                war.allies_atk.push(ally);
                added = true;
            }
        }
        if added {
            world.counters.alliance_calls_honoured =
                world.counters.alliance_calls_honoured.saturating_add(1);
            log_alliance_honoured(world, ally, atk_primary);
        }
    }
}

fn log_alliance_honoured(world: &mut SimWorld, ally: TitleId, caller: TitleId) {
    let a_name = world.title(ally).map(|t| t.name.clone()).unwrap_or_default();
    let c_name = world.title(caller).map(|t| t.name.clone()).unwrap_or_default();
    if let (Some(ah), Some(ch)) = (
        world.title(ally).and_then(|t| t.holder),
        world.title(caller).and_then(|t| t.holder),
    ) {
        crate::people::add_opinion_modifier(
            world,
            ch,
            ah,
            "Honoured Call to Arms".to_string(),
            25,
            Some(15),
        );
    }
    let cap = crate::titles::realm_capital_town(world, ally);
    let tile = cap.and_then(|tid| world.town(tid).map(|t| t.center));
    crate::chronicle::log_chronicle(
        world,
        ChronicleCategory::War,
        false,
        format!("{} honoured its alliance and joined {}'s war", a_name, c_name),
        "Active alliance Call-to-Arms brought allied hosts into the field.".to_string(),
        cap,
        tile,
        world.title(ally).and_then(|t| t.holder).into_iter().collect(),
        None,
    );
}

/// Peaceful Voluntary Fealty / Protective Vassalization: stamps the 10-year `TownLockLedger`
/// fealty lock (`TOWN_FEALTY_LOCK_YEARS`) on every town joining the liege realm!
pub fn offer_voluntary_fealty(
    world: &mut SimWorld,
    vassal_realm: TitleId,
    liege_realm: TitleId,
    reason: &str,
) -> Result<(), String> {
    let v_top = crate::titles::top_liege(world, vassal_realm);
    let mut l_top = crate::titles::top_liege(world, liege_realm);
    if v_top == l_top {
        return Err("Already part of this realm.".to_string());
    }
    if crate::war::are_realms_at_war(world, v_top, l_top) {
        return Err("Cannot swear fealty while at war with that realm.".to_string());
    }
    let (Some(v_cap), Some(l_cap)) = (
        crate::titles::realm_capital_town(world, v_top),
        crate::titles::realm_capital_town(world, l_top),
    ) else {
        return Err("Both realms must have living capitals.".to_string());
    };
    if !can_towns_interact(world, v_cap, l_cap, true, false) {
        return Err("Realms cannot interact across fog of knowledge.".to_string());
    }

    let v_tier = world.title(v_top).map(|t| t.tier).unwrap_or(TitleTier::Barony);
    let l_tier = world.title(l_top).map(|t| t.tier).unwrap_or(TitleTier::Barony);
    if l_tier <= v_tier {
        let next_tier = match v_tier {
            TitleTier::Barony => TitleTier::Duchy,
            TitleTier::Duchy => TitleTier::Kingdom,
            _ => return Err("Liege realm cannot outrank this sovereign crown.".to_string()),
        };
        l_top = crate::titles::promote_realm_to_tier(world, l_top, next_tier)?;
    }

    crate::titles::set_liege(world, v_top, Some(l_top))?;
    let year = world.clock.year;
    if let Some(vt) = world.title_mut(v_top) {
        vt.fealty_sworn_year = Some(year);
    }
    let vassal_towns = crate::titles::subordinate_towns(world, v_top);
    for tid in vassal_towns {
        world
            .town_locks
            .stamp_fealty_lock(tid, l_top, year, TOWN_FEALTY_LOCK_YEARS);
    }
    // Unified foreign policy: clear independent foreign pacts held by the newly vassalized realm
    world
        .pacts
        .retain(|p| p.realm_a != v_top && p.realm_b != v_top);
    sync_shared_realm_maps(world, l_top);
    crate::titles::reconcile_all_titles(world);

    let v_name = world.title(v_top).map(|t| t.name.clone()).unwrap_or_default();
    let l_name = world.title(l_top).map(|t| t.name.clone()).unwrap_or_default();
    let tile = world.town(v_cap).map(|t| t.center);
    crate::chronicle::log_chronicle(
        world,
        ChronicleCategory::Politics,
        true,
        format!("{} peacefully swore fealty to {}", v_name, l_name),
        reason.to_string(),
        Some(v_cap),
        tile,
        world
            .title(v_top)
            .and_then(|t| t.holder)
            .into_iter()
            .chain(world.title(l_top).and_then(|t| t.holder))
            .collect(),
        None,
    );
    Ok(())
}

// ============================================================================
// Amortized Daily Diplomacy Bucket (`town_idx % 8 == bucket`)
// ============================================================================

/// Amortized daily diplomacy bucket (`town_idx % 8 == bucket`):
/// - Prunes broken/vassal foreign pacts,
/// - Shares realm maps & updates carrier intel,
/// - Calls allies into active wars,
/// - Matures dynastic betrothals/marriages,
/// - Executes 4 peaceful expansion paths & 16-Axis personality-driven Macro AI diplomacy/war!
pub fn step_day_bucket(world: &mut SimWorld, bucket: usize) {
    // Periodic cleanup & safeguard arrival resolution on bucket 0
    if bucket == 0 {
        prune_invalid_pacts(world);
        mature_betrothals(world);
        resolve_arrived_pending_envoys(world);
        if world.clock.day_in_season == 1 {
            update_realm_threat_levels(world);
            step_diplomatic_plays(world);
            step_foreign_trade_posts(world);
            step_personal_unions_and_succession_crises(world);
        }
        let active_war_ids: Vec<WarId> = world.active_wars.iter().map(|w| w.id).collect();
        for wid in active_war_ids {
            call_allies_to_war(world, wid);
        }
    }

    let town_count = world.towns.len();
    for t_idx in (bucket..town_count).step_by(8) {
        if !world.towns[t_idx].alive {
            continue;
        }
        let town_id = world.towns[t_idx].id;

        // 1. Bias explorers toward `is_rumor_only` intelligence leads on the same landmass!
        //    (Invisible 8-day `refresh_local_intel` teleport removed: `Town::intel` updates
        //    strictly when physical carriers arrive!)
        if world.rng.chance_pct(14) {
            maybe_dispatch_rumor_lead_explorer(world, town_id);
        }

        let Some(top_realm) = crate::titles::town_top_realm(world, town_id) else {
            continue;
        };
        if crate::titles::realm_capital_town(world, top_realm) != Some(town_id) {
            continue;
        }

        // 2. Same-landmass shared realm maps (never teleports across oceans!)
        sync_shared_realm_maps(world, top_realm);

        // 3. Macro AI diplomacy & war (strictly independent non-player adult realms!)
        let Some(ruler_id) = world.title(top_realm).and_then(|t| t.holder) else {
            continue;
        };
        if world.inhabited_person == Some(ruler_id)
            || !world.person(ruler_id).is_some_and(|p| {
                p.alive && p.age >= 16 && !crate::people::is_imprisoned(world, ruler_id)
            })
        {
            continue;
        }
        // Only act once in a while per bucket to avoid spam while keeping history lively
        if !world.rng.chance_pct(18) {
            continue;
        }

        evaluate_macro_ai_diplomacy(world, top_realm, ruler_id, town_id);
    }
}

/// Proximity safeguard for `PendingProposal` envoys: if an envoy is within 4 tiles of its
/// target capital and still carries `pending_proposal`, resolve the proposal on arrival.
fn resolve_arrived_pending_envoys(world: &mut SimWorld) {
    let mut ready: Vec<(PersonId, TownId, TownId, PactKind, TitleId)> = Vec::new();
    for &idx in &world.field_traveler_cache {
        let Some(p) = world.people.get(idx) else {
            continue;
        };
        if !p.alive {
            continue;
        }
        if let ActivityMode::InFieldMission { mission } = &p.activity {
            if mission.kind == FieldMissionKind::DiplomaticEnvoy && !mission.returning_home {
                if let (Some(proposal), Some(target_realm)) =
                    (mission.pending_proposal, mission.target_realm)
                {
                    if crate::travel::chebyshev_dist(p.tile, mission.target_tile) <= 4 {
                        if let Some(dest_town) =
                            crate::titles::realm_capital_town(world, target_realm)
                        {
                            ready.push((p.id, mission.origin_town, dest_town, proposal, target_realm));
                        }
                    }
                }
            }
        }
    }
    for (eid, origin, dest, proposal, target_realm) in ready {
        resolve_envoy_proposal(world, eid, origin, dest, proposal, target_realm);
    }
}

/// Dispatches a physical `LandExplore` scout from `town_id` toward an unverified `is_rumor_only`
/// intelligence lead on the same landmass.
fn maybe_dispatch_rumor_lead_explorer(world: &mut SimWorld, town_id: TownId) {
    let Some(target_tile) = pick_rumor_lead_target(world, town_id) else {
        return;
    };
    if world.town(town_id).is_some_and(|t| t.under_siege.is_some()) {
        return;
    }
    // Skip if an explorer from this town is already out on a LandExplore mission.
    let already_exploring = world.field_traveler_cache.iter().any(|&idx| {
        world.people.get(idx).is_some_and(|p| {
            p.alive
                && matches!(
                    &p.activity,
                    ActivityMode::InFieldMission { mission }
                    if mission.origin_town == town_id && mission.kind == FieldMissionKind::LandExplore
                )
        })
    });
    if already_exploring {
        return;
    }
    let scout = world.town(town_id).and_then(|tw| {
        tw.residents.iter().copied().find(|&pid| {
            Some(pid) != world.inhabited_person
                && !crate::titles::is_sitting_ruler(world, pid)
                && world.person(pid).is_some_and(|p| {
                    p.alive
                        && (16..=50).contains(&p.age)
                        && matches!(p.activity, ActivityMode::InTown { .. })
                })
        })
    });
    if let Some(sid) = scout {
        let _ = crate::travel::start_field_mission(
            world,
            sid,
            FieldMissionKind::LandExplore,
            town_id,
            target_tile,
            None,
        );
    }
}

/// Seasonal update of `Title.threat` (0..=100) for independent realms based on regional town
/// hegemony (`>= 25%` of regional living towns) and offensive wars, decaying in peace.
fn update_realm_threat_levels(world: &mut SimWorld) {
    let mut towns_by_lm: std::collections::BTreeMap<u16, usize> = std::collections::BTreeMap::new();
    let mut total_living = 0usize;
    for tw in &world.towns {
        if tw.alive {
            total_living += 1;
            if tw.landmass_id != 0 {
                *towns_by_lm.entry(tw.landmass_id).or_insert(0) += 1;
            }
        }
    }
    if total_living < 4 {
        return;
    }
    let indep_ids: Vec<TitleId> = world
        .titles
        .iter()
        .filter(|t| t.dissolved_year.is_none() && t.de_facto_liege.is_none() && t.holder.is_some())
        .map(|t| t.id)
        .collect();

    for rid in indep_ids {
        let r_towns = crate::titles::realm_towns(world, rid);
        let Some(cap) = crate::titles::realm_capital_town(world, rid) else {
            continue;
        };
        let cap_lm = world.town(cap).map(|t| t.landmass_id).unwrap_or(0);
        let reg_total = towns_by_lm.get(&cap_lm).copied().unwrap_or(total_living).max(1);
        let offensive_war = world
            .active_wars
            .iter()
            .any(|w| w.attackers.contains(&rid) && crate::war::is_external_war_type(w.war_type));
        let dominates_region = r_towns.len() >= 3 && r_towns.len() * 4 >= reg_total;
        let recent_conquest = r_towns.iter().any(|&tid| {
            world
                .town_locks
                .conquest_locks
                .get(&tid)
                .is_some_and(|&(lock_realm, exp)| lock_realm == rid && world.clock.year < exp)
        });

        if let Some(t) = world.title_mut(rid) {
            if offensive_war {
                let bump = if dominates_region { 10 } else { 5 };
                t.threat = t.threat.saturating_add(bump).min(100);
            } else if dominates_region && recent_conquest {
                t.threat = t.threat.saturating_add(4).min(100);
            } else if dominates_region {
                // Large hegemon retains baseline regional anxiety (~40..55) if huge
                let floor = if r_towns.len() * 3 >= reg_total { 45 } else { 20 };
                if t.threat > floor {
                    t.threat = t.threat.saturating_sub(1);
                } else {
                    t.threat = t.threat.saturating_add(2).min(floor);
                }
            } else {
                t.threat = t.threat.saturating_sub(2);
            }
        }
    }
}

/// Seasonal lifecycle for `DiplomaticPlay`s: escalates active plays, gathers supporters,
/// resolves into peaceful concession or war on deadline, and seeds new territorial plays.
fn step_diplomatic_plays(world: &mut SimWorld) {
    let year = world.clock.year;
    let play_len = world.diplomatic_plays.len();
    for i in 0..play_len {
        if world.diplomatic_plays[i].resolved {
            continue;
        }
        let (init_r, tgt_r, tgt_town, resolves_yr) = {
            let dp = &world.diplomatic_plays[i];
            (dp.initiator_realm, dp.target_realm, dp.target_town, dp.resolves_year)
        };
        let target_town_ok = tgt_town.is_none_or(|tid| {
            world.town(tid).is_some_and(|t| t.alive)
                && crate::titles::town_top_realm(world, tid) == Some(tgt_r)
        });
        let valid = init_r != tgt_r
            && target_town_ok
            && world.title(init_r).is_some_and(|t| t.dissolved_year.is_none() && t.de_facto_liege.is_none())
            && world.title(tgt_r).is_some_and(|t| t.dissolved_year.is_none() && t.de_facto_liege.is_none())
            && !crate::war::are_realms_at_war(world, init_r, tgt_r);
        if !valid {
            world.diplomatic_plays[i].resolved = true;
            continue;
        }
        world.diplomatic_plays[i].escalation =
            world.diplomatic_plays[i].escalation.saturating_add(25).min(100);
        let esc = world.diplomatic_plays[i].escalation;
        if year >= resolves_yr || esc >= 100 {
            world.diplomatic_plays[i].resolved = true;
            if crate::war::can_start_or_join_war(world, init_r, tgt_r, WarType::Conquest).is_ok() {
                if let Ok(wid) = crate::war::declare_war(
                    world,
                    init_r,
                    tgt_r,
                    WarType::Conquest,
                    tgt_town,
                    None,
                ) {
                    call_allies_to_war(world, wid);
                }
            }
        }
    }

    // Seed an organic DiplomaticPlay when fewer than 3 unresolved plays exist.
    let active_plays = world.diplomatic_plays.iter().filter(|p| !p.resolved).count();
    if active_plays < 3 && year >= 25 && world.rng.chance_pct(12) {
        let candidate = world.titles.iter().find_map(|t| {
            if t.dissolved_year.is_some() || t.de_facto_liege.is_some() {
                return None;
            }
            let holder = t.holder?;
            if world.inhabited_person == Some(holder) {
                return None;
            }
            let cap = crate::titles::realm_capital_town(world, t.id)?;
            let target_town = world.town(cap)?.known_towns.iter().copied().find(|&kt| {
                world.town(kt).is_some_and(|ot| ot.alive)
                    && crate::titles::town_top_realm(world, kt).is_some_and(|or| {
                        or != t.id
                            && !crate::war::are_realms_at_war(world, t.id, or)
                            && world.title(or).and_then(|ot| ot.holder).is_some_and(|oh| {
                                crate::people::compute_opinion_breakdown(world, holder, oh).total <= -20
                            })
                    })
            })?;
            let target_realm = crate::titles::town_top_realm(world, target_town)?;
            Some((t.id, target_realm, target_town))
        });
        if let Some((init_r, tgt_r, tgt_town)) = candidate {
            let id = world.diplomatic_plays.len() as u32 + 1;
            let tname = world.town(tgt_town).map(|t| t.name.clone()).unwrap_or_default();
            world.diplomatic_plays.push(crate::types::DiplomaticPlay {
                id,
                initiator_realm: init_r,
                target_realm: tgt_r,
                target_town: Some(tgt_town),
                demand_label: format!("Border Claim on {}", tname),
                escalation: 20,
                supporters_atk: vec![init_r],
                supporters_def: vec![tgt_r],
                started_year: year,
                resolves_year: year.saturating_add(2),
                resolved: false,
            });
        }
    }
}

/// Seasonal lifecycle for `ForeignTradePost`s: strictly enforces active ONLY on living coastal
/// towns (`trade_post_landlocked_or_ruined == 0`) with conserved gold revenue!
fn step_foreign_trade_posts(world: &mut SimWorld) {
    let year = world.clock.year;
    let post_len = world.trade_posts.len();
    for i in 0..post_len {
        if !world.trade_posts[i].active {
            continue;
        }
        let (owner_realm, host_town, rev) = {
            let tp = &world.trade_posts[i];
            (tp.owner_realm, tp.host_town, tp.seasonal_revenue)
        };
        let host_ok = world
            .town(host_town)
            .is_some_and(|t| t.alive && t.has_ocean_access);
        let owner_ok = world
            .title(owner_realm)
            .is_some_and(|t| t.dissolved_year.is_none() && t.de_facto_liege.is_none());
        let host_realm = crate::titles::town_top_realm(world, host_town);
        let at_war = host_realm.is_some_and(|hr| crate::war::are_realms_at_war(world, owner_realm, hr));
        if !host_ok || !owner_ok || at_war || host_realm == Some(owner_realm) {
            world.trade_posts[i].active = false;
            continue;
        }
        if let Some(owner_cap) = crate::titles::realm_capital_town(world, owner_realm) {
            let avail = world.town(host_town).map(|t| t.treasury / 12).unwrap_or(0);
            let payout = rev.min(avail);
            if payout > 0 {
                let _ = crate::economy::transfer_town_gold(world, host_town, owner_cap, payout);
            }
        }
    }

    // Organically charter new ForeignTradePosts from TradeCharter pacts on living coastal towns.
    let active_posts = world.trade_posts.iter().filter(|p| p.active).count();
    if active_posts < 8 && year >= 15 && world.rng.chance_pct(15) {
        let charter = world
            .pacts
            .iter()
            .find(|p| p.kind == PactKind::TradeCharter)
            .map(|p| (p.realm_a, p.realm_b));
        if let Some((ra, rb)) = charter {
            let host_opt = crate::titles::realm_towns(world, rb).into_iter().find(|&tid| {
                world.town(tid).is_some_and(|t| t.alive && t.has_ocean_access)
                    && !world
                        .trade_posts
                        .iter()
                        .any(|tp| tp.active && tp.owner_realm == ra && tp.host_town == tid)
            });
            if let Some(host_town) = host_opt {
                let id = world.trade_posts.len() as u32 + 1;
                world.trade_posts.push(crate::types::ForeignTradePost {
                    id,
                    owner_realm: ra,
                    host_town,
                    built_year: year,
                    active: true,
                    seasonal_revenue: 6,
                });
            }
        }
    }
}

fn prune_invalid_pacts(world: &mut SimWorld) {
    let mut downgrade_to_nap: Vec<PactId> = Vec::new();
    let valid_ids: Vec<PactId> = world
        .pacts
        .iter()
        .filter(|p| {
            let a_ok = world
                .title(p.realm_a)
                .is_some_and(|t| t.dissolved_year.is_none() && t.de_facto_liege.is_none() && t.holder.is_some());
            let b_ok = world
                .title(p.realm_b)
                .is_some_and(|t| t.dissolved_year.is_none() && t.de_facto_liege.is_none() && t.holder.is_some());
            if !a_ok || !b_ok || crate::war::are_realms_at_war(world, p.realm_a, p.realm_b) {
                return false;
            }
            // Enforce zero unknown pact leaks
            let (Some(ca), Some(cb)) = (
                crate::titles::realm_capital_town(world, p.realm_a),
                crate::titles::realm_capital_town(world, p.realm_b),
            ) else {
                return false;
            };
            let known = world
                .town(ca)
                .is_some_and(|t| t.alive && t.known_towns.contains(&cb))
                && world
                    .town(cb)
                    .is_some_and(|t| t.alive && t.known_towns.contains(&ca));
            if !known {
                return false;
            }
            if p.kind == PactKind::Alliance {
                let holder_ok = |rid: TitleId| -> bool {
                    world
                        .title(rid)
                        .and_then(|t| t.holder)
                        .and_then(|h| world.person(h))
                        .is_some_and(|hp| {
                            hp.alive
                                && !matches!(
                                    hp.role,
                                    crate::types::SocialRole::Commoner { .. }
                                        | crate::types::SocialRole::Child
                                )
                        })
                };
                if !holder_ok(p.realm_a) || !holder_ok(p.realm_b) {
                    downgrade_to_nap.push(p.id);
                }
            }
            true
        })
        .map(|p| p.id)
        .collect();
    world.pacts.retain(|p| valid_ids.contains(&p.id));
    for pid in downgrade_to_nap {
        if let Some(p) = world.pacts.iter_mut().find(|p| p.id == pid) {
            p.kind = PactKind::NonAggression;
        }
    }

    reconcile_diplomatic_hostages(world);
}

/// Authoritative diplomatic hostage reconciliation (`hostage_outside_captor_realm == 0`):
/// releases any living hostage whose captor realm dissolved/lost all living towns, and
/// relocates any living hostage whose `home_town` left `captor_realm` (e.g. conquest,
/// secession, personal union, or marriage) into `captor_realm`'s living capital.
pub(crate) fn reconcile_diplomatic_hostages(world: &mut SimWorld) {
    let p_start = world.first_alive_person.min(world.people.len());
    let mut hostages: Vec<(PersonId, TitleId, TownId)> = Vec::new();
    for p in &world.people[p_start..] {
        if p.alive {
            if let Some(cap_r) = p.is_diplomatic_hostage_of {
                hostages.push((p.id, cap_r, p.home_town));
            }
        }
    }
    if !hostages.is_empty() {
        reconcile_diplomatic_hostage_list(world, hostages);
    }
}

pub(crate) fn reconcile_diplomatic_hostage_list(
    world: &mut SimWorld,
    hostages: Vec<(PersonId, TitleId, TownId)>,
) {
    for (hid, captor_realm, cur_town) in hostages {
        let captor_cap = world
            .title(captor_realm)
            .filter(|t| t.dissolved_year.is_none())
            .and_then(|_| {
                crate::titles::realm_capital_town(world, captor_realm).or_else(|| {
                    world
                        .towns
                        .iter()
                        .find(|tw| {
                            tw.alive
                                && crate::titles::town_top_realm(world, tw.id)
                                    == Some(captor_realm)
                        })
                        .map(|tw| tw.id)
                })
            });
        match captor_cap {
            None => crate::people::release_diplomatic_hostage(world, hid),
            Some(cap_id) => {
                let in_captor =
                    crate::titles::town_top_realm(world, cur_town) == Some(captor_realm);
                let in_res = world
                    .town(cur_town)
                    .is_some_and(|tw| tw.alive && tw.residents.contains(&hid));
                if !in_captor || !in_res {
                    crate::people::relocate_person_to_town(world, hid, cap_id);
                }
            }
        }
    }
}

/// Handles First Contact when two settlements discover each other for the first time,
/// exchanging gifts or warnings based on 16-axis ruler personalities.
pub fn handle_first_contact(
    world: &mut SimWorld,
    town_a: TownId,
    town_b: TownId,
    explorer_id: Option<PersonId>,
) {
    if town_a == town_b {
        return;
    }
    let already_known = world
        .town(town_a)
        .is_some_and(|t| t.known_towns.contains(&town_b));
    record_carrier_intel(world, town_a, town_b, false);
    record_carrier_intel(world, town_b, town_a, false);
    if already_known {
        return;
    }

    // Track any non-physical contact beyond immediate visual-sighting range (> 7 tiles)
    if explorer_id.is_none() {
        if let (Some(ca), Some(cb)) = (
            world.town(town_a).map(|t| t.center),
            world.town(town_b).map(|t| t.center),
        ) {
            let dx = ca.0.abs_diff(cb.0) as u32;
            let dy = ca.1.abs_diff(cb.1) as u32;
            if dx * dx + dy * dy > 7 * 7 {
                world.counters.fake_teleported_contacts =
                    world.counters.fake_teleported_contacts.saturating_add(1);
            }
        }
    }

    let (Some(name_a), Some(name_b), Some(tile_a)) = (
        world.town(town_a).map(|t| t.name.clone()),
        world.town(town_b).map(|t| t.name.clone()),
        world.town(town_a).map(|t| t.center),
    ) else {
        return;
    };
    let ra = crate::titles::town_top_realm(world, town_a).and_then(|r| world.title(r)).and_then(|t| t.holder);
    let rb = crate::titles::town_top_realm(world, town_b).and_then(|r| world.title(r)).and_then(|t| t.holder);
    let reception = if let (Some(ha), Some(hb)) = (ra, rb) {
        let warm = world.person(ha).is_some_and(|p| {
            p.mind.generous_vs_greedy > 10
                || p.mind.gregarious_vs_shy > 15
                || p.mind.compassionate_vs_cruel > 20
        });
        let hostile = world.person(hb).is_some_and(|p| {
            p.traits.contains(&Trait::Cruel)
                || p.traits.contains(&Trait::Wrathful)
                || p.mind.compassionate_vs_cruel < -45
                || (p.mind.brave_vs_cautious < -45 && p.mind.compassionate_vs_cruel < -15)
        });
        let cautious = world
            .person(hb)
            .is_some_and(|p| p.mind.brave_vs_cautious < -20);
        if warm && !hostile {
            crate::people::add_opinion_modifier(world, ha, hb, "First Contact Gifts".to_string(), 15, Some(15));
            crate::people::add_opinion_modifier(world, hb, ha, "First Contact Gifts".to_string(), 15, Some(15));
            "gifts were exchanged"
        } else if hostile {
            crate::people::add_opinion_modifier(world, hb, ha, "Hostile First Contact".to_string(), -10, Some(10));
            "envoys were met with stern warnings"
        } else if cautious {
            crate::people::add_opinion_modifier(world, hb, ha, "Formal First Contact".to_string(), 4, Some(10));
            "envoys exchanged formal greetings"
        } else {
            crate::people::add_opinion_modifier(world, ha, hb, "Peaceful First Contact".to_string(), 6, Some(10));
            crate::people::add_opinion_modifier(world, hb, ha, "Peaceful First Contact".to_string(), 6, Some(10));
            "envoys established peaceful first contact"
        }
    } else {
        "scouts established first contact"
    };

    if world.clock.year <= 40 || explorer_id.is_some() {
        crate::chronicle::log_chronicle(
            world,
            ChronicleCategory::Politics,
            false,
            format!("First Contact between {} and {}: {}", name_a, name_b, reception),
            "Physical overland or sea contact lifted the fog between two settlements.".to_string(),
            Some(town_a),
            Some(tile_a),
            explorer_id.into_iter().collect(),
            None,
        );
    }
}

// Removed invisible 8-day `refresh_local_intel` teleport: `Town::intel` is now strictly
// carrier-driven (`exchange_carrier_intel` / `record_carrier_intel` on physical arrival).

/// Returns the sovereign top realm represented by `pid` for royal marriage diplomacy ONLY if
/// `pid` holds noble/royal standing (a title holder, LandedNoble, or direct royal kin of a sitting
/// non-Commoner sovereign) — never for commoners (`commoner_royal_alliances == 0`)!
fn royal_marriage_realm(world: &SimWorld, pid: PersonId) -> Option<TitleId> {
    if let Some(pt) = crate::titles::primary_title(world, pid) {
        let top = crate::titles::top_liege(world, pt);
        if world
            .title(top)
            .is_some_and(|t| t.dissolved_year.is_none() && t.de_facto_liege.is_none())
        {
            return Some(top);
        }
    }
    let p = world.person(pid)?;
    if !p.alive
        || matches!(
            p.role,
            crate::types::SocialRole::Commoner { .. }
                | crate::types::SocialRole::Outcast { .. }
                | crate::types::SocialRole::Burgher { .. }
                | crate::types::SocialRole::Child
        )
    {
        return None;
    }
    let top_realm = crate::titles::town_top_realm(world, p.home_town)?;
    let holder_id = world
        .title(top_realm)
        .filter(|t| t.dissolved_year.is_none() && t.de_facto_liege.is_none())
        .and_then(|t| t.holder)?;
    let holder = world.person(holder_id)?;
    if !holder.alive
        || matches!(
            holder.role,
            crate::types::SocialRole::Commoner { .. } | crate::types::SocialRole::Child
        )
    {
        return None;
    }
    let is_royal_or_noble = matches!(
        p.role,
        crate::types::SocialRole::Ruler { .. } | crate::types::SocialRole::LandedNoble { .. }
    ) || p.house_id == holder.house_id
        || holder.children.contains(&pid)
        || p.father == Some(holder_id)
        || p.mother == Some(holder_id);
    if is_royal_or_noble {
        Some(top_realm)
    } else {
        None
    }
}

fn mature_betrothals(world: &mut SimWorld) {
    // 1. Prune zombie / dead / broken / mismatched betrothals (`commoner_royal_alliances == 0`)
    let mut zombie_ids: Vec<(BetrothalId, PersonId, PersonId)> = Vec::new();
    for b in &world.betrothals {
        let a_ok = world
            .person(b.person_a)
            .is_some_and(|p| p.alive && p.spouse.is_none() && p.betrothal == Some(b.id));
        let b_ok = world
            .person(b.person_b)
            .is_some_and(|p| p.alive && p.spouse.is_none() && p.betrothal == Some(b.id));
        if !a_ok || !b_ok {
            zombie_ids.push((b.id, b.person_a, b.person_b));
        }
    }
    if !zombie_ids.is_empty() {
        for (bid, pa, pb) in &zombie_ids {
            if let Some(p) = world.person_mut(*pa) {
                if p.betrothal == Some(*bid) {
                    p.betrothal = None;
                }
            }
            if let Some(p) = world.person_mut(*pb) {
                if p.betrothal == Some(*bid) {
                    p.betrothal = None;
                }
            }
        }
        world
            .betrothals
            .retain(|b| !zombie_ids.iter().any(|(zid, _, _)| *zid == b.id));
    }

    // 2. Mature valid betrothals guarded strictly by `p.betrothal == Some(b.id)` on both parties!
    let ready: Vec<(BetrothalId, PersonId, PersonId)> = world
        .betrothals
        .iter()
        .filter(|b| {
            world.person(b.person_a).is_some_and(|p| {
                p.alive && p.age >= 16 && p.spouse.is_none() && p.betrothal == Some(b.id)
            }) && world.person(b.person_b).is_some_and(|p| {
                p.alive && p.age >= 16 && p.spouse.is_none() && p.betrothal == Some(b.id)
            })
        })
        .map(|b| (b.id, b.person_a, b.person_b))
        .collect();

    for (bid, a, b) in ready {
        let town_a = world.person(a).map(|p| p.home_town);
        let town_b = world.person(b).map(|p| p.home_town);
        if let Some(pa) = world.person_mut(a) {
            pa.spouse = Some(b);
            pa.betrothal = None;
        }
        if let Some(pb) = world.person_mut(b) {
            pb.spouse = Some(a);
            pb.betrothal = None;
        }
        world.betrothals.retain(|x| x.id != bid);

        // Personal inter-town marriage journey Chronicle & relocation for non-ruling spouse!
        if let (Some(ta), Some(tb)) = (town_a, town_b) {
            if ta != tb && world.town(ta).is_some_and(|t| t.alive) && world.town(tb).is_some_and(|t| t.alive) {
                let a_ruler = crate::titles::is_sitting_ruler(world, a);
                let b_ruler = crate::titles::is_sitting_ruler(world, b);
                let (mover, stayer, from_t, to_t) = if b_ruler && !a_ruler {
                    (a, b, ta, tb)
                } else {
                    (b, a, tb, ta)
                };
                if !crate::titles::is_sitting_ruler(world, mover)
                    && world.person(mover).is_some_and(|p| p.exiled_from != Some(to_t))
                {
                    if let Some(ft) = world.town_mut(from_t) {
                        ft.residents.retain(|&pid| pid != mover);
                    }
                    let dest_center = world.town(to_t).map(|t| t.center).unwrap_or((1, 1));
                    let start_tile = world
                        .person(mover)
                        .map(|p| p.tile)
                        .unwrap_or_else(|| world.town(from_t).map(|t| t.center).unwrap_or(dest_center));
                    let same_landmass = world
                        .town(from_t)
                        .zip(world.town(to_t))
                        .is_some_and(|(a, b)| a.landmass_id != 0 && a.landmass_id == b.landmass_id);
                    if let Some(tt) = world.town_mut(to_t) {
                        if !tt.residents.contains(&mover) {
                            tt.residents.push(mover);
                        }
                    }
                    let walk_path = if same_landmass {
                        crate::topology::find_land_route(world, start_tile, dest_center)
                            .unwrap_or_default()
                    } else {
                        Vec::new()
                    };
                    let mut started_walk = false;
                    if let Some(mp) = world.person_mut(mover) {
                        mp.home_town = to_t;
                        if matches!(mp.activity, ActivityMode::InTown { .. }) {
                            if same_landmass {
                                mp.carrying = CarryKind::None;
                                mp.activity = ActivityMode::InFieldMission {
                                    mission: FieldMission {
                                        kind: FieldMissionKind::DiplomaticEnvoy,
                                        origin_town: to_t,
                                        target_tile: dest_center,
                                        rations_days: 30,
                                        camped_tonight: false,
                                        sponsor_id: None,
                                        returning_home: true,
                                        path: walk_path,
                                        discovered_towns: Vec::new(),
        pending_proposal: None,
        target_realm: None,
                                    },
                                };
                                started_walk = true;
                            } else {
                                mp.tile = dest_center;
                                mp.prev_tile = dest_center;
                            }
                        }
                    }
                    if started_walk {
                        crate::travel::register_field_traveler(world, mover);
                    }
                }
                let from_name = world.town(from_t).map(|t| t.name.clone()).unwrap_or_default();
                let to_name = world.town(to_t).map(|t| t.name.clone()).unwrap_or_default();
                let tile = world.town(to_t).map(|t| t.center);
                crate::chronicle::log_chronicle(
                    world,
                    ChronicleCategory::Dynasty,
                    false,
                    format!(
                        "{} left {} to marry {} of {}",
                        world.full_name(mover),
                        from_name,
                        world.full_name(stayer),
                        to_name
                    ),
                    "Dynastic betrothal matured into a cross-town marriage.".to_string(),
                    Some(to_t),
                    tile,
                    vec![mover, stayer],
                    None,
                );
            }
        }

        // Royal Marriage Diplomacy (`E-5`): strictly gated on noble/royal rank (`commoner_royal_alliances == 0`)!
        let ra_opt = royal_marriage_realm(world, a);
        let rb_opt = royal_marriage_realm(world, b);
        if let (Some(ra), Some(rb)) = (ra_opt, rb_opt) {
            if ra != rb {
                // Conserved dowry transfer between sovereign capitals (up to 30g, bounded by treasury / 6)
                if let (Some(ca), Some(cb)) = (
                    crate::titles::realm_capital_town(world, ra),
                    crate::titles::realm_capital_town(world, rb),
                ) {
                    let dowry = world
                        .town(ca)
                        .map(|t| 30u32.min(t.treasury / 6))
                        .unwrap_or(0);
                    if dowry >= 8 {
                        let _ = crate::economy::transfer_town_gold(world, ca, cb, dowry);
                    }
                }
                let _ = form_pact(world, ra, rb, PactKind::Alliance);
                if let (Some(ha), Some(hb)) = (
                    world.person(a).map(|p| p.house_id),
                    world.person(b).map(|p| p.house_id),
                ) {
                    if ha != hb {
                        crate::people::record_house_memory(
                            world,
                            ha,
                            hb,
                            false,
                            18,
                            "Royal marriage and dowry alliance".to_string(),
                            35,
                        );
                        crate::people::record_house_memory(
                            world,
                            hb,
                            ha,
                            false,
                            18,
                            "Royal marriage and dowry alliance".to_string(),
                            35,
                        );
                    }
                }
                // Grant a weak dynastic claim on the partner's Duchy+ crown to enable peaceful Personal Unions
                let year = world.clock.year;
                if world.title(rb).is_some_and(|t| t.tier >= TitleTier::Duchy) {
                    if let Some(pa) = world.person_mut(a) {
                        if !pa.claims.iter().any(|c| c.title_id == rb) {
                            pa.claims.push(crate::types::TitleClaim {
                                title_id: rb,
                                strong: false,
                                acquired_year: year,
                            });
                        }
                    }
                }
            }
        }
    }
}

/// 16-Axis Personality-Driven Macro AI: distinct strategies for Aggressive/Zealous vs
/// Greedy/Cautious vs Compassionate/Generous vs Paranoid rulers!
fn evaluate_macro_ai_diplomacy(
    world: &mut SimWorld,
    my_realm: TitleId,
    ruler_id: PersonId,
    my_cap: TownId,
) {
    let Some(ruler) = world.person(ruler_id).cloned() else {
        return;
    };
    let my_towns = crate::titles::realm_towns(world, my_realm);
    let my_power: u32 = my_towns
        .iter()
        .filter_map(|&tid| world.town(tid))
        .map(|tw| tw.garrison_strength as u32 + 12)
        .sum();
    let my_treasury = world.town(my_cap).map(|t| t.treasury).unwrap_or(0);
    let my_at_war = world.active_wars.iter().any(|w| w.involves(my_realm));
    let my_lm = world.town(my_cap).map(|t| t.landmass_id).unwrap_or(0);
    let year_now = world.clock.year;

    // Discover known independent neighbor realms strictly via `known_towns`
    let known_towns: Vec<TownId> = world
        .town(my_cap)
        .map(|t| t.known_towns.iter().copied().collect())
        .unwrap_or_default();
    let my_intel = world
        .town(my_cap)
        .map(|t| t.intel.clone())
        .unwrap_or_default();

    let mut neighbor_realms: BTreeSet<TitleId> = BTreeSet::new();
    for kt in known_towns {
        if let Some(top) = crate::titles::town_top_realm(world, kt) {
            if top != my_realm
                && world
                    .title(top)
                    .is_some_and(|t| t.dissolved_year.is_none() && t.de_facto_liege.is_none())
            {
                neighbor_realms.insert(top);
            }
        }
    }
    if neighbor_realms.is_empty() {
        return;
    }
    let mut ranked_neighbors: Vec<(u32, TitleId)> = neighbor_realms
        .into_iter()
        .filter_map(|other| {
            let ocap = crate::titles::realm_capital_town(world, other)?;
            Some((effective_travel_distance(world, my_cap, ocap), other))
        })
        .collect();
    ranked_neighbors.sort_by_key(|&(dist, tid)| (dist, tid));

    // Regional living town count on our landmass for Coalition / Hegemon checks (`>= 25%` regional towns)
    let regional_town_count = world
        .towns
        .iter()
        .filter(|t| t.alive && (my_lm == 0 || t.landmass_id == my_lm))
        .count()
        .max(1);

    // Detect if a same-landmass hegemon threatens us (`threat >= 50` & `>= 25%` regional towns)
    let mut hegemon_opt: Option<TitleId> = None;
    let mut under_local_threat = false;
    for &(_, nr) in &ranked_neighbors {
        let nr_cap = crate::titles::realm_capital_town(world, nr);
        let nr_lm = nr_cap.and_then(|c| world.town(c)).map(|t| t.landmass_id).unwrap_or(0);
        let nr_threat = world.title(nr).map(|t| t.threat).unwrap_or(0);
        let nr_towns = crate::titles::realm_towns(world, nr);
        let nr_power: u32 = nr_towns
            .iter()
            .filter_map(|&tid| world.town(tid))
            .map(|tw| tw.garrison_strength as u32 + 12)
            .sum();
        let nr_holder = world.title(nr).and_then(|t| t.holder);
        let nr_hostile = nr_holder.is_some_and(|nh| {
            crate::people::compute_opinion_breakdown(world, nh, ruler_id).total <= -15
        });
        if my_lm != 0 && nr_lm == my_lm && (nr_threat >= 35 || (nr_hostile && nr_power >= my_power * 2)) {
            under_local_threat = true;
        }
        if nr_threat >= 50
            && nr_towns.len() >= 3
            && nr_towns.len() * 4 >= regional_town_count
            && hegemon_opt.is_none()
        {
            hegemon_opt = Some(nr);
        }
    }

    // Threat-Driven Federation & Coalition War against an aggressive hegemon (`threat >= 50` & >= 25% regional towns)!
    if let Some(hegemon) = hegemon_opt {
        let allied_to_hegemon = world.pacts.iter().any(|p| {
            matches!(p.kind, PactKind::Alliance | PactKind::Federation)
                && ((p.realm_a == my_realm && p.realm_b == hegemon)
                    || (p.realm_a == hegemon && p.realm_b == my_realm))
        });
        if !allied_to_hegemon {
            // 1. Form `PactKind::Federation` with other threatened neighbors
            for &(_, partner) in &ranked_neighbors {
                if partner == hegemon {
                    continue;
                }
                let has_fed = world.pacts.iter().any(|p| {
                    p.kind == PactKind::Federation
                        && ((p.realm_a == my_realm && p.realm_b == partner)
                            || (p.realm_a == partner && p.realm_b == my_realm))
                });
                if !has_fed
                    && !crate::war::are_realms_at_war(world, my_realm, partner)
                    && world.rng.chance_pct(35)
                    && dispatch_pact_envoy(world, my_realm, partner, PactKind::Federation).is_ok()
                {
                    world.counters.personality_macro_events =
                        world.counters.personality_macro_events.saturating_add(1);
                    return;
                }
            }
            // 2. Launch `WarType::Coalition` when backed by Federation/DefensivePact partners!
            let my_coalition_partners = world
                .pacts
                .iter()
                .filter(|p| {
                    matches!(p.kind, PactKind::Federation | PactKind::Alliance | PactKind::DefensivePact)
                        && (p.realm_a == my_realm || p.realm_b == my_realm)
                })
                .count();
            if !my_at_war
                && my_coalition_partners >= 1
                && my_treasury >= 35
                && crate::war::can_start_or_join_war(world, my_realm, hegemon, WarType::Coalition).is_ok()
                && world.rng.chance_pct(22)
            {
                let h_cap = crate::titles::realm_capital_town(world, hegemon);
                if let Ok(wid) = crate::war::declare_war(
                    world,
                    my_realm,
                    hegemon,
                    WarType::Coalition,
                    h_cap,
                    None,
                ) {
                    world.counters.personality_macro_events =
                        world.counters.personality_macro_events.saturating_add(1);
                    call_allies_to_war(world, wid);
                    return;
                }
            }
        }
    }

    // 16-Axis personality weights
    let war_appetite: i32 = (ruler.mind.brave_vs_cautious as i32)
        + (ruler.mind.ambitious_vs_content as i32)
        - (ruler.mind.compassionate_vs_cruel as i32) / 2
        + if ruler.traits.contains(&Trait::Wrathful) { 25 } else { 0 }
        + if ruler.traits.contains(&Trait::Zealous) { 15 } else { 0 };
    let diplo_appetite: i32 = (ruler.mind.compassionate_vs_cruel as i32) / 2
        + (ruler.mind.generous_vs_greedy as i32) / 2
        + (ruler.mind.gregarious_vs_shy as i32)
        + if ruler.traits.contains(&Trait::Just) { 20 } else { 0 };

    for (eff_dist, other_realm) in ranked_neighbors {
        let Some(other_cap) = crate::titles::realm_capital_town(world, other_realm) else {
            continue;
        };
        let Some(other_holder) = world.title(other_realm).and_then(|t| t.holder) else {
            continue;
        };
        if !can_towns_interact(world, my_cap, other_cap, true, false) {
            continue;
        }
        // Read `Town::intel` for `other_cap` — apply staleness noise if intel is > 5 years old!
        let intel_rec = my_intel.get(&other_cap);
        let intel_age = intel_rec
            .map(|r| year_now.saturating_sub(r.last_updated_year))
            .unwrap_or(10);
        let intel_is_stale = intel_age > 5;
        let perceived_other_at_war = intel_rec.is_some_and(|r| r.last_known_at_war);

        let op = crate::people::compute_opinion_breakdown(world, ruler_id, other_holder).total;
        let other_towns = crate::titles::realm_towns(world, other_realm);
        let actual_other_power: u32 = other_towns
            .iter()
            .filter_map(|&tid| world.town(tid))
            .map(|tw| tw.garrison_strength as u32 + 12)
            .sum();
        let other_power: u32 = if intel_is_stale {
            // Deterministic staleness noise (±30%) when intel is > 5 years old!
            let noise_pct = 70u32 + world.rng.gen_range_u32(0, 61);
            (actual_other_power.saturating_mul(noise_pct)) / 100
        } else {
            actual_other_power
        };
        let other_lm = world.town(other_cap).map(|t| t.landmass_id).unwrap_or(0);

        // 16-Axis Personality Decision Engine scores against this neighbor
        let war_score = crate::people::personality_decision_score(
            world,
            ruler_id,
            Some(other_holder),
            crate::people::DecisionKind::War,
        );
        let ally_score = crate::people::personality_decision_score(
            world,
            ruler_id,
            Some(other_holder),
            crate::people::DecisionKind::Alliance,
        );

        // Path A: Threat-Driven Same-Landmass Voluntary Fealty (no unthreatened islands!)
        let same_landmass = my_lm != 0 && my_lm == other_lm;
        if !my_at_war
            && same_landmass
            && under_local_threat
            && my_towns.len() == 1
            && other_towns.len() >= 3
            && (op >= 28 || ally_score >= 30)
            && ruler.mind.ambitious_vs_content < 20
            && year_now >= 12
            && world.rng.chance_pct(15)
            && offer_voluntary_fealty(
                world,
                my_realm,
                other_realm,
                "Sought protective vassalization beneath a trusted same-landmass sovereign.",
            )
            .is_ok()
        {
            world.counters.personality_macro_events =
                world.counters.personality_macro_events.saturating_add(1);
            return;
        }

        // Path B: Physical `PendingProposal` Envoy for Trade Charter / Alliance / Defensive Pact
        if op >= 10 && !crate::war::are_realms_at_war(world, my_realm, other_realm) {
            let has_pact = world.pacts.iter().any(|p| {
                (p.realm_a == my_realm && p.realm_b == other_realm)
                    || (p.realm_a == other_realm && p.realm_b == my_realm)
            });
            if !has_pact
                && (diplo_appetite >= 0 || ally_score >= 10 || op >= 25)
                && world.rng.chance_pct(22)
            {
                let kind = if ruler.mind.generous_vs_greedy < -15
                    || world
                        .title(my_realm)
                        .is_some_and(|t| t.government == crate::types::GovernmentForm::MaritimeRepublic)
                {
                    PactKind::TradeCharter
                } else if op >= 30 || ally_score >= 25 {
                    PactKind::Alliance
                } else {
                    PactKind::DefensivePact
                };
                if dispatch_pact_envoy(world, my_realm, other_realm, kind).is_ok() {
                    world.counters.personality_macro_events =
                        world.counters.personality_macro_events.saturating_add(1);
                    return;
                }
            }
        }

        // Path C: Noble Marriage Bias — rulers & noble heirs strongly prefer cross-realm royal matches!
        // Regional Struggle phase modulates marriage acceptance (+20% in Conciliation, -25% in Hostility).
        let marriage_pct: u32 = {
            let phase = world
                .town(my_cap)
                .and_then(|tw| {
                    let rid = world.tile(tw.center.0, tw.center.1).region_id;
                    crate::struggles::active_struggle_phase_for_region(world, rid)
                })
                .or_else(|| {
                    world.town(other_cap).and_then(|tw| {
                        let rid = world.tile(tw.center.0, tw.center.1).region_id;
                        crate::struggles::active_struggle_phase_for_region(world, rid)
                    })
                });
            match phase {
                Some(crate::types::StrugglePhase::Conciliation) => 48,
                Some(crate::types::StrugglePhase::Hostility) => 3,
                _ => 28,
            }
        };
        if op >= -5 && world.rng.chance_pct(marriage_pct) {
            if let Some(my_cand) = find_unmarried_royal(world, ruler_id) {
                if let Some(their_cand) = find_unmarried_royal(world, other_holder) {
                    let genders_ok = world.person(my_cand).map(|p| p.gender)
                        != world.person(their_cand).map(|p| p.gender);
                    if genders_ok {
                        let pact_opt = form_pact_inner(world, my_realm, other_realm, PactKind::NonAggression, false).ok();
                        let bid = world.alloc_betrothal_id();
                        world.betrothals.push(Betrothal {
                            id: bid,
                            person_a: my_cand,
                            person_b: their_cand,
                            arranged_year: year_now,
                            pact_id: pact_opt,
                        });
                        if let Some(pa) = world.person_mut(my_cand) {
                            pa.betrothal = Some(bid);
                        }
                        if let Some(pb) = world.person_mut(their_cand) {
                            pb.betrothal = Some(bid);
                        }
                        let earnest = 15u32.min(my_treasury / 8);
                        if earnest >= 5 {
                            let _ = crate::economy::transfer_town_gold(world, my_cap, other_cap, earnest);
                        }
                        return;
                    }
                }
            }
        }

        // Path C2: Route-Verified Chokepoint Trade Embargo!
        // Only allow embargo when one of our chokepoint towns (Bridge, MountainPass, or Sea Port)
        // actually lies along a land/sea trade corridor used by `other_realm`.
        let my_chokepoints: Vec<(TownId, (u16, u16), bool)> = my_towns
            .iter()
            .filter_map(|&tid| {
                let tw = world.town(tid)?;
                let is_port = tw.has_ocean_access && tw.dock_tier >= 1;
                let is_land_choke = !tw.bridges.is_empty()
                    || world.tile(tw.center.0, tw.center.1).terrain
                        == crate::types::TerrainKind::MountainPass;
                if is_port || is_land_choke {
                    Some((tid, tw.center, is_port))
                } else {
                    None
                }
            })
            .collect();
        let route_verified_chokepoint = !my_chokepoints.is_empty() && {
            let other_center = world.town(other_cap).map(|t| t.center).unwrap_or((0, 0));
            let other_partners: Vec<TownId> = world
                .town(other_cap)
                .map(|t| {
                    if !t.trade_partners.is_empty() {
                        t.trade_partners.iter().copied().collect()
                    } else {
                        t.known_towns.iter().copied().take(4).collect()
                    }
                })
                .unwrap_or_default();
            other_partners.iter().any(|&partner_tid| {
                if partner_tid == my_cap || my_towns.contains(&partner_tid) {
                    return true;
                }
                let Some(ptw) = world.town(partner_tid) else {
                    return false;
                };
                if other_lm != 0 && ptw.landmass_id == other_lm {
                    if let Some(route) =
                        crate::topology::find_land_route(world, other_center, ptw.center)
                    {
                        return my_chokepoints.iter().any(|&(_, choke_tile, _)| {
                            route
                                .iter()
                                .any(|&step| crate::travel::chebyshev_dist(step, choke_tile) <= 6)
                        });
                    }
                }
                // Sea chokepoint: both other_cap and our port share ocean access
                world.town(other_cap).is_some_and(|ot| ot.has_ocean_access)
                    && my_chokepoints.iter().any(|&(_, _, is_port)| is_port)
            })
        };
        let already_embargoing = world
            .town_locks
            .is_embargoed(my_realm, other_realm, year_now);
        let being_embargoed = world
            .town_locks
            .is_embargoed(other_realm, my_realm, year_now);

        if route_verified_chokepoint
            && !already_embargoing
            && op <= -12
            && year_now >= 15
            && !crate::war::are_realms_at_war(world, my_realm, other_realm)
            && world.rng.chance_pct(18)
        {
            world
                .town_locks
                .set_embargo(my_realm, other_realm, year_now, 10);
            let my_nm = world.title(my_realm).map(|t| t.name.clone()).unwrap_or_default();
            let oth_nm = world.title(other_realm).map(|t| t.name.clone()).unwrap_or_default();
            let cap_tile = world.town(my_cap).map(|t| t.center);
            crate::chronicle::log_chronicle(
                world,
                ChronicleCategory::Economy,
                false,
                format!("{} imposed a chokepoint trade embargo on {}", my_nm, oth_nm),
                "Bridges, passes, and harbours along rival trade routes were closed (smugglers may still slip past).".to_string(),
                Some(my_cap),
                cap_tile,
                vec![ruler_id, other_holder],
                None,
            );
            crate::people::add_opinion_modifier(
                world,
                other_holder,
                ruler_id,
                "Trade Embargo".to_string(),
                -22,
                Some(year_now + 10),
            );
            return;
        }

        // Path D: Personality-Driven Wars (using intel-perceived strength & war status!)
        if my_at_war || my_treasury < 35 || year_now < 10 {
            continue;
        }
        let has_pact = world.pacts.iter().any(|p| {
            matches!(
                p.kind,
                PactKind::Alliance
                    | PactKind::NonAggression
                    | PactKind::DefensivePact
                    | PactKind::Federation
            ) && ((p.realm_a == my_realm && p.realm_b == other_realm)
                || (p.realm_a == other_realm && p.realm_b == my_realm))
        });
        if has_pact {
            continue;
        }
        if !can_towns_interact(world, my_cap, other_cap, true, true) {
            continue;
        }

        let has_claim = other_towns.iter().any(|&tid| {
            world.town(tid).is_some_and(|tw| {
                ruler.claims.iter().any(|c| c.title_id == tw.barony_title)
            })
        });
        let diff_faith = ruler.faith_id.is_some()
            && world
                .person(other_holder)
                .is_some_and(|oh| oh.faith_id.is_some() && oh.faith_id != ruler.faith_id);
        let target_has_mythic = world.rules.mysticism.allows_mythic()
            && other_towns
                .iter()
                .any(|&tid| world.town(tid).is_some_and(|tw| tw.mythic_site.is_some()));
        let debtor = world.loans.iter().any(|l| {
            l.defaulted
                && l.creditor_town == Some(my_cap)
                && other_towns.contains(&l.borrower_town)
        });

        // Intel-perceived opportunism: if our intel says target is distracted at war or weaker, boost appetite!
        let intel_bonus = if perceived_other_at_war { 12 } else { 0 }
            + if my_power > other_power { 8 } else { -8 };
        let neighbor_bonus = if eff_dist <= 32 { 15 } else if eff_dist > 95 { -35 } else { 0 };
        let war_type_opt = if being_embargoed && eff_dist <= 110 {
            Some(WarType::ResourceChokepoint)
        } else if debtor {
            Some(WarType::DebtWar)
        } else if has_claim && eff_dist <= 130 {
            Some(WarType::DeJureReunification)
        } else if diff_faith
            && eff_dist <= 115
            && (ruler.mind.zealous_vs_cynical > 25 || ruler.traits.contains(&Trait::Zealous))
        {
            Some(WarType::HolyWar)
        } else if target_has_mythic
            && eff_dist <= 110
            && (war_appetite + neighbor_bonus + intel_bonus >= 20 || war_score >= 22)
        {
            Some(WarType::MythicSiteWar)
        } else if eff_dist <= 95
            && (war_appetite + neighbor_bonus + intel_bonus >= 30
                || (war_score as i32) + neighbor_bonus + intel_bonus >= 25)
            && op <= -15
        {
            Some(WarType::Conquest)
        } else {
            None
        };

        if let Some(war_type) = war_type_opt {
            if crate::war::is_war_profitable_for_ai(world, my_realm, other_realm, war_type)
                && crate::war::can_start_or_join_war(world, my_realm, other_realm, war_type).is_ok()
                && world.rng.chance_pct(14)
            {
                if let Ok(wid) = crate::war::declare_war(
                    world,
                    my_realm,
                    other_realm,
                    war_type,
                    Some(other_cap),
                    None,
                ) {
                    world.counters.personality_macro_events =
                        world.counters.personality_macro_events.saturating_add(1);
                    call_allies_to_war(world, wid);
                    return;
                }
            }
        }
    }
}

fn find_unmarried_royal(world: &SimWorld, ruler_id: PersonId) -> Option<PersonId> {
    let rp = world.person(ruler_id)?;
    if rp.alive && rp.spouse.is_none() && rp.betrothal.is_none() && rp.age >= 14 && rp.age <= 45 {
        return Some(ruler_id);
    }
    rp.children.iter().copied().find(|&cid| {
        world.person(cid).is_some_and(|cp| {
            cp.alive && cp.spouse.is_none() && cp.betrothal.is_none() && cp.age >= 12 && cp.age <= 38
        })
    })
}

/// Evaluates organic Personal Unions (when royal marriages or shared dynasties unite two crowns,
/// strictly maintaining `dual_capital_rulers == 0`) and Succession Crises (when a child or
/// foreign-culture ruler inherits a crown).
fn step_personal_unions_and_succession_crises(world: &mut SimWorld) {
    let year = world.clock.year;
    if year < 18 {
        return;
    }

    let indep_crowns: Vec<(TitleId, PersonId, TownId, TitleTier)> = world
        .titles
        .iter()
        .filter_map(|t| {
            if t.dissolved_year.is_some() || t.de_facto_liege.is_some() {
                return None;
            }
            let h = t.holder?;
            if !world.person(h).is_some_and(|p| p.alive) {
                return None;
            }
            let cap = crate::titles::realm_capital_town(world, t.id)?;
            Some((t.id, h, cap, t.tier))
        })
        .collect();

    // 1. Organic Personal Unions via royal marriage / dynastic inheritance!
    if indep_crowns.len() >= 2 && world.rng.chance_pct(18) {
        let mut union_pair: Option<(TitleId, TitleId, PersonId, TownId)> = None;
        'pu_scan: for &(jun_tid, jun_holder, jun_cap, jun_tier) in &indep_crowns {
            if Some(jun_holder) == world.inhabited_person
                || world.active_wars.iter().any(|w| w.involves(jun_tid))
            {
                continue;
            }
            let Some(jp) = world.person(jun_holder) else {
                continue;
            };
            let living_kids = jp
                .children
                .iter()
                .filter(|&&c| world.person(c).is_some_and(|cp| cp.alive))
                .count();
            // Junior crown eligible for Personal Union when ruler is elderly/childless or married to a stronger sovereign!
            let vulnerable_succession = (jp.age >= 50 && living_kids == 0) || jp.age < 16;
            for &(sen_tid, sen_holder, sen_cap, sen_tier) in &indep_crowns {
                if sen_tid == jun_tid
                    || sen_holder == jun_holder
                    || world.active_wars.iter().any(|w| w.involves(sen_tid))
                    || !can_towns_interact(world, sen_cap, jun_cap, true, false)
                {
                    continue;
                }
                let Some(sp) = world.person(sen_holder) else {
                    continue;
                };
                if sp.age < 18 || crate::people::is_imprisoned(world, sen_holder) {
                    continue;
                }
                let royal_tie = jp.spouse == Some(sen_holder)
                    || jp.house_id == sp.house_id
                    || jp.children.iter().any(|&c| {
                        world.person(c).and_then(|cp| cp.spouse) == Some(sen_holder)
                    })
                    || sp.children.iter().any(|&c| {
                        world.person(c).and_then(|cp| cp.spouse) == Some(jun_holder)
                    });
                if !royal_tie || !vulnerable_succession || sen_tier < jun_tier {
                    continue;
                }
                let op = crate::people::compute_opinion_breakdown(world, jun_holder, sen_holder).total;
                if op >= 10 {
                    union_pair = Some((sen_tid, jun_tid, sen_holder, sen_cap));
                    break 'pu_scan;
                }
            }
        }

        if let Some((mut sen_tid, jun_tid, sen_holder, sen_cap)) = union_pair {
            let sen_tier = world.title(sen_tid).map(|t| t.tier).unwrap_or(TitleTier::Barony);
            let jun_tier = world.title(jun_tid).map(|t| t.tier).unwrap_or(TitleTier::Barony);
            if sen_tier <= jun_tier && jun_tier < TitleTier::Empire {
                let next_tier = match jun_tier {
                    TitleTier::Barony => TitleTier::Duchy,
                    TitleTier::Duchy => TitleTier::Kingdom,
                    _ => TitleTier::Empire,
                };
                if let Ok(promoted) = crate::titles::promote_realm_to_tier(world, sen_tid, next_tier) {
                    sen_tid = promoted;
                }
            }
            let new_sen_tier = world.title(sen_tid).map(|t| t.tier).unwrap_or(TitleTier::Barony);
            if new_sen_tier > jun_tier && crate::titles::set_liege(world, jun_tid, Some(sen_tid)).is_ok() {
                // Seat senior sovereign directly on the junior crown with NO self-vassal contract!
                let _ = crate::titles::grant_title(world, jun_tid, sen_holder);
                if let Some(jt) = world.title_mut(jun_tid) {
                    jt.vassal_contract = None;
                    jt.capital_town = Some(sen_cap);
                    jt.fealty_sworn_year = Some(year);
                }
                let sub_towns = crate::titles::subordinate_towns(world, jun_tid);
                for st in sub_towns {
                    world
                        .town_locks
                        .stamp_fealty_lock(st, sen_tid, year, TOWN_FEALTY_LOCK_YEARS);
                }
                world.pacts.retain(|p| p.realm_a != jun_tid && p.realm_b != jun_tid);
                sync_shared_realm_maps(world, sen_tid);
                crate::titles::reconcile_all_titles(world);
                world.counters.personal_unions_formed =
                    world.counters.personal_unions_formed.saturating_add(1);

                let s_name = world.title(sen_tid).map(|t| t.name.clone()).unwrap_or_default();
                let j_name = world.title(jun_tid).map(|t| t.name.clone()).unwrap_or_default();
                let ruler_nm = world.full_name(sen_holder);
                let tile = world.town(sen_cap).map(|t| t.center);
                crate::chronicle::log_chronicle(
                    world,
                    ChronicleCategory::Dynasty,
                    true,
                    format!("Personal Union: {} united {} and {}", ruler_nm, s_name, j_name),
                    "Royal marriage and dynastic inheritance joined two crowns beneath one sovereign.".to_string(),
                    Some(sen_cap),
                    tile,
                    vec![sen_holder],
                    None,
                );
            }
        }
    }

    // 2. Succession Crises when a child (< 16) or foreign-culture ruler holds a Duchy+ crown!
    if world.rng.chance_pct(10) {
        for &(realm_id, holder_id, cap_id, tier) in &indep_crowns {
            if tier < TitleTier::Duchy {
                continue;
            }
            let Some((h_age, h_cult)) = world.person(holder_id).map(|p| (p.age, p.culture_id)) else {
                continue;
            };
            let cap_cult = world.town(cap_id).map(|t| t.culture_id).unwrap_or(h_cult);
            let leg = world.title(realm_id).map(|t| t.legitimacy).unwrap_or(70);
            let crisis_risk = h_age < 16 || (h_cult != cap_cult && leg < 68);
            if !crisis_risk {
                continue;
            }
            // Find an ambitious adult rival noble in the realm to press a Strong Claim
            let rival_claimant = world.town(cap_id).and_then(|t| {
                t.residents.iter().copied().find(|&pid| {
                    pid != holder_id
                        && world.person(pid).is_some_and(|p| {
                            p.alive
                                && p.age >= 20
                                && !p.claims.iter().any(|c| c.title_id == realm_id)
                                && (matches!(
                                    p.role,
                                    crate::types::SocialRole::LandedNoble { .. }
                                        | crate::types::SocialRole::ImpoverishedGentry { .. }
                                ) || p.mind.ambitious_vs_content >= 25)
                        })
                })
            });
            if let Some(cid) = rival_claimant {
                if let Some(cp) = world.person_mut(cid) {
                    cp.claims.push(crate::types::TitleClaim {
                        title_id: realm_id,
                        strong: true,
                        acquired_year: year,
                    });
                }
                if let Some(rt) = world.title_mut(realm_id) {
                    rt.legitimacy = rt.legitimacy.saturating_sub(10);
                }
                for fac in &mut world.factions {
                    if fac.active && fac.target_realm == realm_id {
                        fac.discontent = fac.discontent.saturating_add(16).min(100);
                    }
                }
                let r_name = world.title(realm_id).map(|t| t.name.clone()).unwrap_or_default();
                let c_name = world.full_name(cid);
                let h_name = world.full_name(holder_id);
                let tile = world.town(cap_id).map(|t| t.center);
                crate::chronicle::log_chronicle(
                    world,
                    ChronicleCategory::Politics,
                    true,
                    format!("Succession Crisis in {}: {} contested {}'s crown", r_name, c_name, h_name),
                    if h_age < 16 {
                        "Ambitious lords challenged a child monarch's vulnerable regency.".to_string()
                    } else {
                        "Local nobles rallied behind a domestic claimant against a foreign heir.".to_string()
                    },
                    Some(cap_id),
                    tile,
                    vec![cid, holder_id],
                    None,
                );
                break;
            }
        }
    }
}
