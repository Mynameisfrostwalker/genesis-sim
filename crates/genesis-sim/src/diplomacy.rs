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
    if !is_rumor_only {
        let mut new_rumors: u32 = 0;
        for (third_town, rec) in subj_intel {
            if third_town == observer_town || third_town == subject_town || rec.is_rumor_only {
                continue;
            }
            if let Some(obs) = world.town_mut(observer_town) {
                if !obs.known_towns.contains(&third_town) && !obs.intel.contains_key(&third_town) {
                    obs.intel.insert(
                        third_town,
                        IntelRecord {
                            target_town: third_town,
                            last_updated_year: rec.last_updated_year,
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

/// Shares known town maps among all towns belonging to the same sovereign realm.
pub fn sync_shared_realm_maps(world: &mut SimWorld, realm_id: TitleId) {
    let towns = crate::titles::realm_towns(world, realm_id);
    if towns.len() < 2 {
        return;
    }
    let mut union_known: BTreeSet<TownId> = BTreeSet::new();
    for &tid in &towns {
        union_known.insert(tid);
        if let Some(tw) = world.town(tid) {
            for &k in &tw.known_towns {
                if world.town(k).is_some_and(|ot| ot.alive) {
                    union_known.insert(k);
                }
            }
        }
    }
    for &tid in &towns {
        if let Some(tw) = world.town_mut(tid) {
            for &k in &union_known {
                if k != tid {
                    tw.known_towns.insert(k);
                }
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

    let pid = PactId(world.pacts.len() as u32);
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
                        },
                    };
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
        if crate::people::assign_ward(world, child_id, guardian, Some(host_realm)).is_ok() {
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
    let mut broken_pacts: Vec<PactId> = Vec::new();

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
                    broken_pacts.push(pact.id);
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
                    broken_pacts.push(pact.id);
                }
            }
        }
    }

    if !broken_pacts.is_empty() {
        world.pacts.retain(|p| !broken_pacts.contains(&p.id));
        world.counters.personality_macro_events =
            world.counters.personality_macro_events.saturating_add(1);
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
    // Periodic cleanup on bucket 0
    if bucket == 0 {
        prune_invalid_pacts(world);
        mature_betrothals(world);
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

        // 1. Local overland sighting contact on same landmass (within 36 tiles) & trade intel refresh
        refresh_local_intel(world, town_id);

        let Some(top_realm) = crate::titles::town_top_realm(world, town_id) else {
            continue;
        };
        if crate::titles::realm_capital_town(world, top_realm) != Some(town_id) {
            continue;
        }

        // 2. Shared realm maps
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

fn prune_invalid_pacts(world: &mut SimWorld) {
    let valid_ids: Vec<PactId> = world
        .pacts
        .iter()
        .filter(|p| {
            let a_ok = world
                .title(p.realm_a)
                .is_some_and(|t| t.dissolved_year.is_none() && t.de_facto_liege.is_none());
            let b_ok = world
                .title(p.realm_b)
                .is_some_and(|t| t.dissolved_year.is_none() && t.de_facto_liege.is_none());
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
            world
                .town(ca)
                .is_some_and(|t| t.alive && t.known_towns.contains(&cb))
                && world
                    .town(cb)
                    .is_some_and(|t| t.alive && t.known_towns.contains(&ca))
        })
        .map(|p| p.id)
        .collect();
    world.pacts.retain(|p| valid_ids.contains(&p.id));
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
        let warm = world.person(ha).is_some_and(|p| p.mind.generous_vs_greedy > 10 || p.mind.gregarious_vs_shy > 15);
        let wary = world.person(hb).is_some_and(|p| p.mind.brave_vs_cautious < -20 || p.mind.compassionate_vs_cruel < -20);
        if warm && !wary {
            crate::people::add_opinion_modifier(world, ha, hb, "First Contact Gifts".to_string(), 15, Some(15));
            crate::people::add_opinion_modifier(world, hb, ha, "First Contact Gifts".to_string(), 15, Some(15));
            "gifts were exchanged"
        } else if wary {
            crate::people::add_opinion_modifier(world, hb, ha, "Wary First Contact".to_string(), -10, Some(10));
            "envoys were met with stern warnings"
        } else {
            "envoys established first contact"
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

fn refresh_local_intel(world: &mut SimWorld, town_id: TownId) {
    let Some((center, landmass, partners)) = world
        .town(town_id)
        .map(|tw| (tw.center, tw.landmass_id, tw.trade_partners.clone()))
    else {
        return;
    };
    // Immediate visual-sighting contact ONLY when towns are practically touching (<= 7 tiles).
    // Any discovery beyond 7 tiles MUST come from physical explorers, caravans, armies, or ships!
    if landmass != 0 {
        let nearby: Vec<TownId> = world
            .towns
            .iter()
            .filter(|ot| {
                ot.alive
                    && ot.id != town_id
                    && ot.landmass_id == landmass
                    && {
                        let dx = ot.center.0.abs_diff(center.0) as u32;
                        let dy = ot.center.1.abs_diff(center.1) as u32;
                        dx * dx + dy * dy <= 7 * 7
                    }
            })
            .map(|ot| ot.id)
            .collect();
        for other in nearby {
            handle_first_contact(world, town_id, other, None);
        }
    }
    for partner in partners {
        if can_towns_interact(world, town_id, partner, true, false) {
            record_carrier_intel(world, town_id, partner, false);
        }
    }
}

fn mature_betrothals(world: &mut SimWorld) {
    let ready: Vec<(BetrothalId, PersonId, PersonId)> = world
        .betrothals
        .iter()
        .filter(|b| {
            world.person(b.person_a).is_some_and(|p| p.alive && p.age >= 16 && p.spouse.is_none())
                && world
                    .person(b.person_b)
                    .is_some_and(|p| p.alive && p.age >= 16 && p.spouse.is_none())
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
                } else if !b_ruler {
                    (b, a, tb, ta)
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
                                    },
                                };
                            } else {
                                mp.tile = dest_center;
                                mp.prev_tile = dest_center;
                            }
                        }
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

        if let (Some(ra), Some(rb)) = (
            crate::titles::primary_title(world, a).map(|t| crate::titles::top_liege(world, t)),
            crate::titles::primary_title(world, b).map(|t| crate::titles::top_liege(world, t)),
        ) {
            if ra != rb {
                let _ = form_pact(world, ra, rb, PactKind::Alliance);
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

    // Discover known independent neighbor realms strictly via `known_towns`
    let known_towns: Vec<TownId> = world
        .town(my_cap)
        .map(|t| t.known_towns.iter().copied().collect())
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

    for other_realm in neighbor_realms {
        let Some(other_cap) = crate::titles::realm_capital_town(world, other_realm) else {
            continue;
        };
        let Some(other_holder) = world.title(other_realm).and_then(|t| t.holder) else {
            continue;
        };
        if !can_towns_interact(world, my_cap, other_cap, true, false) {
            continue;
        }
        let op = crate::people::compute_opinion_breakdown(world, ruler_id, other_holder).total;
        let other_towns = crate::titles::realm_towns(world, other_realm);
        let other_power: u32 = other_towns
            .iter()
            .filter_map(|&tid| world.town(tid))
            .map(|tw| tw.garrison_strength as u32 + 12)
            .sum();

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

        // Path A: Peaceful Voluntary Fealty / Protective Vassalization (1-town minor -> strong protector)
        if !my_at_war
            && my_towns.len() == 1
            && other_towns.len() >= 3
            && (op >= 28 || ally_score >= 30)
            && ruler.mind.ambitious_vs_content < 20
            && world.clock.year >= 12
            && world.rng.chance_pct(15)
        {
            if offer_voluntary_fealty(
                world,
                my_realm,
                other_realm,
                "Sought protective vassalization beneath a trusted sovereign.",
            )
            .is_ok()
            {
                world.counters.personality_macro_events =
                    world.counters.personality_macro_events.saturating_add(1);
                return;
            }
        }

        // Path B: Trade Charter / Alliance / Defensive Pact
        if op >= 10 && !crate::war::are_realms_at_war(world, my_realm, other_realm) {
            let has_pact = world.pacts.iter().any(|p| {
                (p.realm_a == my_realm && p.realm_b == other_realm)
                    || (p.realm_a == other_realm && p.realm_b == my_realm)
            });
            if !has_pact && (diplo_appetite >= 0 || ally_score >= 10 || op >= 25) && world.rng.chance_pct(22) {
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
                if form_pact(world, my_realm, other_realm, kind).is_ok() {
                    world.counters.personality_macro_events =
                        world.counters.personality_macro_events.saturating_add(1);
                    return;
                }
            }
        }

        // Path C: Dynastic Betrothal / Marriage (organic Personal Union seeds!)
        if op >= 5 && world.rng.chance_pct(10) {
            if let Some(my_cand) = find_unmarried_royal(world, ruler_id) {
                if let Some(their_cand) = find_unmarried_royal(world, other_holder) {
                    let genders_ok = world.person(my_cand).map(|p| p.gender)
                        != world.person(their_cand).map(|p| p.gender);
                    if genders_ok {
                        let bid = BetrothalId(world.betrothals.len() as u32);
                        world.betrothals.push(Betrothal {
                            id: bid,
                            person_a: my_cand,
                            person_b: their_cand,
                            arranged_year: world.clock.year,
                            pact_id: None,
                        });
                        if let Some(pa) = world.person_mut(my_cand) {
                            pa.betrothal = Some(bid);
                        }
                        if let Some(pb) = world.person_mut(their_cand) {
                            pb.betrothal = Some(bid);
                        }
                        let _ = form_pact(world, my_realm, other_realm, PactKind::Alliance);
                        return;
                    }
                }
            }
        }

        // Path D: Personality-Driven Wars (Conquest, De Jure, Holy War, Mythic Site War, Debt War)
        if my_at_war || my_treasury < 35 || world.clock.year < 10 {
            continue;
        }
        let has_pact = world.pacts.iter().any(|p| {
            matches!(p.kind, PactKind::Alliance | PactKind::NonAggression | PactKind::Federation)
                && ((p.realm_a == my_realm && p.realm_b == other_realm)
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

        let war_type_opt = if debtor {
            Some(WarType::DebtWar)
        } else if has_claim {
            Some(WarType::DeJureReunification)
        } else if diff_faith && (ruler.mind.zealous_vs_cynical > 25 || ruler.traits.contains(&Trait::Zealous)) {
            Some(WarType::HolyWar)
        } else if target_has_mythic && (war_appetite >= 20 || war_score >= 22) {
            Some(WarType::MythicSiteWar)
        } else if (war_appetite >= 30 || war_score >= 25) && op <= -15 {
            Some(WarType::Conquest)
        } else {
            None
        };

        if let Some(war_type) = war_type_opt {
            let ratio_needed = if ruler.mind.brave_vs_cautious < -20 { 130 } else { 95 };
            if my_power * 100 >= other_power.max(1) * ratio_needed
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
    if rp.alive && rp.spouse.is_none() && rp.betrothal.is_none() && rp.age >= 14 && rp.age <= 42 {
        return Some(ruler_id);
    }
    rp.children.iter().copied().find(|&cid| {
        world.person(cid).is_some_and(|cp| {
            cp.alive && cp.spouse.is_none() && cp.betrothal.is_none() && cp.age >= 12 && cp.age <= 35
        })
    })
}
