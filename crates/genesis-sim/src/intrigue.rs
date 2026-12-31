//! Intrigue, 6 Secret Types, Expose vs Blackmail (Weak/Strong Hooks), Spymaster Counter-Intrigue
//! (`MirrorLake` & `VeilOfTheMirror`), and 8 Multi-Stage Schemes with NPC Co-Conspirators
//! (`Murder`, `Abduct`, `FabricateClaim`, `PalaceCoup`, `StealArtifact`, `LongSway`, `Befriend`, `Seduce`).
//! Owned in Wave 2B by `sim-politics`.

use crate::id::{HookId, PersonId, SchemeId, SecretId, TownId};
use crate::types::{
    ArtifactKind, ChronicleCategory, DeathCause, Hook, HookStrength, RelationshipKind, Scheme,
    SchemeKind, Secret, SecretKind, SiteKind, TitleClaim,
};
use crate::world::SimWorld;
use std::collections::BTreeSet;

// ============================================================================
// Secrets, Expose & Blackmail (Weak / Strong Hooks)
// ============================================================================

/// Creates or returns an existing deduplicated `Secret` on `owner_id`.
pub fn ensure_secret(
    world: &mut SimWorld,
    owner_id: PersonId,
    kind: SecretKind,
    related_person: Option<PersonId>,
    summary: String,
) -> SecretId {
    if let Some(existing) = world.secrets.iter().find(|s| {
        s.owner_id == owner_id && s.kind == kind && s.related_person == related_person
    }) {
        return existing.id;
    }
    let id = SecretId(world.secrets.len() as u32);
    let mut known_by = BTreeSet::new();
    known_by.insert(owner_id);
    world.secrets.push(Secret {
        id,
        kind,
        owner_id,
        related_person,
        summary,
        known_by,
        exposed: false,
        created_year: world.clock.year,
    });
    id
}

/// Exposes a known `Secret`, triggering prestige/opinion fallout, House Memory grudges, and
/// `traitor_revocation_cause = true` for treason/murder of liege kin!
pub fn expose_secret(
    world: &mut SimWorld,
    exposer: PersonId,
    secret_id: SecretId,
) -> Result<(), String> {
    let Some(sec) = world.secrets.get(secret_id.index()).cloned() else {
        return Err("Unknown secret.".to_string());
    };
    if sec.exposed {
        return Err("Secret is already exposed.".to_string());
    }
    if !sec.known_by.contains(&exposer) {
        return Err("You do not know this secret.".to_string());
    }
    if let Some(ms) = world.secrets.get_mut(secret_id.index()) {
        ms.exposed = true;
    }

    let owner = sec.owner_id;
    if let Some(op) = world.person_mut(owner) {
        op.prestige -= 60;
        if matches!(
            sec.kind,
            SecretKind::TreasonousConspirator | SecretKind::Murderer | SecretKind::Embezzler
        ) {
            op.traitor_revocation_cause = true;
        }
    }
    crate::people::add_opinion_modifier(
        world,
        owner,
        exposer,
        "Exposed my secret".to_string(),
        -45,
        Some(25),
    );

    if sec.kind == SecretKind::Murderer {
        if let Some(victim) = sec.related_person {
            if let (Some(oh), Some(vh)) = (
                world.person(owner).map(|p| p.house_id),
                world.person(victim).map(|p| p.house_id),
            ) {
                crate::people::record_house_memory(
                    world,
                    vh,
                    oh,
                    true,
                    -40,
                    format!("Exposed murder of {}", world.full_name(victim)),
                    100,
                );
            }
        }
    }

    let town_id = world.person(owner).map(|p| p.home_town);
    let tile = town_id.and_then(|tid| world.town(tid).map(|t| t.center));
    crate::chronicle::log_chronicle(
        world,
        ChronicleCategory::Intrigue,
        crate::titles::is_sitting_ruler(world, owner),
        format!(
            "{} exposed {}'s secret: {}",
            world.full_name(exposer),
            world.full_name(owner),
            sec.summary
        ),
        "Court intrigue brought hidden misdeeds into public light.".to_string(),
        town_id,
        tile,
        vec![exposer, owner],
        None,
    );
    Ok(())
}

/// Blackmails a secret's owner for a `Weak` or `Strong` Hook (upgraded to `Strong` by `LoomOfOaths`).
pub fn blackmail_for_hook(
    world: &mut SimWorld,
    holder: PersonId,
    secret_id: SecretId,
) -> Result<HookId, String> {
    let Some(sec) = world.secrets.get(secret_id.index()).cloned() else {
        return Err("Unknown secret.".to_string());
    };
    if sec.exposed {
        return Err("Cannot blackmail over an already exposed secret.".to_string());
    }
    if !sec.known_by.contains(&holder) || sec.owner_id == holder {
        return Err("Cannot blackmail this target.".to_string());
    }
    if !world.person(sec.owner_id).is_some_and(|p| p.alive) {
        return Err("Target is no longer alive.".to_string());
    }

    // Avoid duplicate unspent hook on the exact same secret
    if let Some(existing) = world.hooks.iter().find(|h| {
        !h.spent && h.holder_id == holder && h.target_id == sec.owner_id && h.secret_id == Some(secret_id)
    }) {
        return Ok(existing.id);
    }

    let has_loom = world.person(holder).is_some_and(|p| {
        p.artifacts.iter().any(|&aid| {
            world
                .artifacts
                .get(aid.index())
                .is_some_and(|a| a.kind == ArtifactKind::LoomOfOaths)
        })
    });
    let strength = if has_loom
        || matches!(
            sec.kind,
            SecretKind::Murderer | SecretKind::TreasonousConspirator | SecretKind::SecretHeretic
        ) {
        HookStrength::Strong
    } else {
        HookStrength::Weak
    };

    let hid = HookId(world.hooks.len() as u32);
    world.hooks.push(Hook {
        id: hid,
        holder_id: holder,
        target_id: sec.owner_id,
        strength,
        reason: sec.summary,
        secret_id: Some(secret_id),
        created_year: world.clock.year,
        expires_year: Some(world.clock.year.saturating_add(15)),
        spent: false,
    });

    crate::people::add_opinion_modifier(
        world,
        sec.owner_id,
        holder,
        "Blackmailed me".to_string(),
        -25,
        Some(15),
    );
    if let Some(hp) = world.person(holder).cloned() {
        let (stress_delta, _) = crate::people::stress_for_action(&hp, "blackmail");
        if stress_delta != 0 {
            crate::people::add_stress(world, holder, stress_delta, "blackmail");
        }
    }
    Ok(hid)
}

// ============================================================================
// Multi-Stage Schemes, Agent Recruitment & Spymaster Counter-Intrigue
// ============================================================================

/// Starts a multi-stage Scheme enforcing child age-gating (`age >= 16` for hostile schemes),
/// prisoner gates, Fog-of-Knowledge, and Mythic site/artifact intrigue modifiers.
pub fn start_scheme(
    world: &mut SimWorld,
    owner_id: PersonId,
    target_id: PersonId,
    kind: SchemeKind,
) -> Result<SchemeId, String> {
    if owner_id == target_id {
        return Err("Cannot scheme against yourself.".to_string());
    }
    let (Some(owner), Some(target)) = (world.person(owner_id).cloned(), world.person(target_id).cloned()) else {
        return Err("Unknown scheme participant.".to_string());
    };
    if !owner.alive || !target.alive {
        return Err("Both scheme participants must be alive.".to_string());
    }
    if owner.age < 16 {
        return Err("Children under 16 cannot start intrigue schemes.".to_string());
    }
    if crate::people::is_imprisoned(world, owner_id) {
        return Err("Imprisoned characters cannot orchestrate schemes.".to_string());
    }
    if kind == SchemeKind::Murder && crate::people::is_town_fragile(world, target.home_town) {
        return Err("Murder plots are disabled in fragile early settlements.".to_string());
    }
    if owner.home_town != target.home_town
        && !crate::diplomacy::can_towns_interact(world, owner.home_town, target.home_town, true, true)
    {
        return Err("Target lies beyond known lands.".to_string());
    }
    // Limit 1 active hostile scheme (or 1 active scheme of same kind) per owner
    let scheme_start = world.first_active_scheme.min(world.schemes.len());
    if world.schemes[scheme_start..].iter().any(|s| {
        s.active && s.owner_id == owner_id && (s.kind == kind || (kind.is_hostile() && s.kind.is_hostile()))
    }) {
        return Err("Already running an active scheme of this category.".to_string());
    }

    let (chance, secrecy) = compute_scheme_odds(world, &owner, &target, kind, 0);
    // Wire `Scheme.origin_chronicle_id` to the most recent causal Chronicle entry involving
    // `owner_id` or `target_id` (so resolution/exposure links cleanly via `sparked_by`!).
    let origin_chronicle_id = world
        .chronicle
        .iter()
        .rev()
        .take(96)
        .find(|e| e.actors.contains(&target_id) || e.actors.contains(&owner_id))
        .map(|e| e.id);
    let sid = SchemeId(world.schemes.len() as u32);
    world.schemes.push(Scheme {
        id: sid,
        kind,
        owner_id,
        target_id,
        agents: BTreeSet::new(),
        progress: 5,
        success_chance: chance,
        secrecy,
        started_year: world.clock.year,
        mid_dilemma_fired: false,
        active: true,
        origin_chronicle_id,
    });
    world.counters.total_schemes_started = world.counters.total_schemes_started.saturating_add(1);

    // For AI plotters, immediately attempt to recruit an initial compatible co-conspirator
    // (paying a conserved 15g bribe directly to the agent's wealth when needed!) so active
    // schemes genuinely operate with real co-conspirators rather than sitting at 0 agents.
    if world.inhabited_person != Some(owner_id) {
        let _ = try_ai_recruit_best_agent(world, sid);
    }
    Ok(sid)
}

/// Attempts to recruit an adult NPC co-conspirator into `scheme_id`, optionally paying a
/// strictly conserved 15g bribe directly from `owner.wealth` to `agent.wealth`.
pub fn recruit_agent(world: &mut SimWorld, scheme_id: SchemeId, agent_id: PersonId) -> bool {
    recruit_agent_inner(world, scheme_id, agent_id, true)
}

fn recruit_agent_inner(
    world: &mut SimWorld,
    scheme_id: SchemeId,
    agent_id: PersonId,
    allow_bribe: bool,
) -> bool {
    let Some(s) = world.schemes.get(scheme_id.index()).cloned() else {
        return false;
    };
    if !s.active || agent_id == s.owner_id || agent_id == s.target_id || s.agents.contains(&agent_id) {
        return false;
    }
    let (Some(ap), Some(op_owner_p), Some(tp)) = (
        world.person(agent_id).cloned(),
        world.person(s.owner_id).cloned(),
        world.person(s.target_id).cloned(),
    ) else {
        return false;
    };
    if !ap.alive || ap.age < 16 || crate::people::is_imprisoned(world, agent_id) {
        return false;
    }
    let op_target = crate::people::compute_opinion_breakdown(world, agent_id, s.target_id).total;
    let op_owner = crate::people::compute_opinion_breakdown(world, agent_id, s.owner_id).total;
    let has_hook = world
        .hooks
        .iter()
        .any(|h| !h.spent && h.holder_id == s.owner_id && h.target_id == agent_id);
    let same_town_as_target = ap.home_town == tp.home_town;
    let proximity_bonus: i16 = if same_town_as_target { 12 } else { 0 };
    let intrigue_pull: i16 = (op_owner_p.skills.intrigue as i16) / 4;
    let willing_free = has_hook
        || op_target <= -12
        || (op_owner + intrigue_pull >= 24 && op_target < 12)
        || (ap.mind.honest_vs_deceitful < -20 && op_target < 15);

    if willing_free {
        if let Some(ms) = world.schemes.get_mut(scheme_id.index()) {
            ms.agents.insert(agent_id);
            ms.success_chance = ms.success_chance.saturating_add(10).min(95);
        }
        return true;
    }

    // Paid recruitment: conserved 15g bribe transferred directly from owner's `wealth` to agent's `wealth`!
    const BRIBE_GOLD: u32 = 15;
    let persuadable_by_gold = allow_bribe
        && op_owner_p.wealth >= BRIBE_GOLD
        && op_target < 30
        && (ap.mind.generous_vs_greedy < 10
            || ap.mind.honest_vs_deceitful < 10
            || op_owner + intrigue_pull + proximity_bonus >= 10);
    if persuadable_by_gold {
        let paid = crate::economy::transfer_person_person_gold(
            world,
            s.owner_id,
            agent_id,
            BRIBE_GOLD,
        );
        if paid >= BRIBE_GOLD {
            if let Some(ms) = world.schemes.get_mut(scheme_id.index()) {
                ms.agents.insert(agent_id);
                ms.success_chance = ms.success_chance.saturating_add(10).min(95);
            }
            return true;
        }
    }
    false
}

/// Scans target's court (highest proximity) and owner's court to recruit the most compatible
/// adult co-conspirator for an AI scheme.
fn try_ai_recruit_best_agent(world: &mut SimWorld, scheme_id: SchemeId) -> bool {
    let Some(s) = world.schemes.get(scheme_id.index()).cloned() else {
        return false;
    };
    if !s.active || s.agents.len() >= 3 {
        return false;
    }
    let (Some(owner_town), Some(target_town), Some(owner_intrigue)) = (
        world.person(s.owner_id).map(|p| p.home_town),
        world.person(s.target_id).map(|p| p.home_town),
        world.person(s.owner_id).map(|p| p.skills.intrigue),
    ) else {
        return false;
    };

    let mut search_towns = vec![target_town];
    if owner_town != target_town {
        search_towns.push(owner_town);
    }

    let mut scored: Vec<(i32, PersonId)> = Vec::new();
    let mut seen: BTreeSet<PersonId> = BTreeSet::new();
    for tid in search_towns {
        let is_target_court = tid == target_town;
        let residents: Vec<PersonId> = world
            .town(tid)
            .map(|tw| tw.residents.clone())
            .unwrap_or_default();
        for pid in residents {
            if pid == s.owner_id
                || pid == s.target_id
                || s.agents.contains(&pid)
                || !seen.insert(pid)
            {
                continue;
            }
            let Some(ap) = world.person(pid) else {
                continue;
            };
            if !ap.alive || ap.age < 16 || crate::people::is_imprisoned(world, pid) {
                continue;
            }
            let op_target = crate::people::compute_opinion_breakdown(world, pid, s.target_id).total as i32;
            let op_owner = crate::people::compute_opinion_breakdown(world, pid, s.owner_id).total as i32;
            let prox = if is_target_court { 20 } else { 5 };
            let greed = -(ap.mind.generous_vs_greedy as i32) / 3;
            let deceit = -(ap.mind.honest_vs_deceitful as i32) / 3;
            let score = prox + op_owner - op_target + greed + deceit + (owner_intrigue as i32) / 4;
            scored.push((score, pid));
        }
    }
    scored.sort_by_key(|&(sc, pid)| (std::cmp::Reverse(sc), pid));

    for (_, cand) in scored.into_iter().take(6) {
        if recruit_agent_inner(world, scheme_id, cand, true) {
            return true;
        }
    }
    false
}

fn compute_scheme_odds(
    world: &SimWorld,
    owner: &crate::types::Person,
    target: &crate::types::Person,
    kind: SchemeKind,
    agent_count: usize,
) -> (u8, u8) {
    let mut chance: i16 = 38
        + (owner.skills.intrigue as i16) / 2
        - (target.skills.intrigue as i16) / 3
        + (agent_count as i16) * 10;
    let mut secrecy: i16 = 58 + (owner.skills.intrigue as i16) / 3 - (agent_count as i16) * 4;

    if !kind.is_hostile() {
        chance += (owner.skills.diplomacy as i16) / 3;
        secrecy = 90;
    }

    // Owner realm's Spymaster council bonus & active SpyNetwork in target's town!
    if let Some(owner_top) = crate::titles::town_top_realm(world, owner.home_town) {
        if let Some(spy_id) = world.title(owner_top).and_then(|t| t.council.spymaster) {
            if let Some(sp) = world.person(spy_id).filter(|p| p.alive) {
                chance += (sp.skills.intrigue as i16) / 6;
                secrecy += (sp.skills.intrigue as i16) / 8;
            }
        }
        let has_spy_net = world.spy_networks.iter().any(|sn| {
            !sn.compromised
                && sn.owner_realm == owner_top
                && sn.target_town == target.home_town
                && sn.strength >= 40
        });
        if has_spy_net {
            chance += 10;
            secrecy += 8;
        }
    }

    // Owner artifacts & sites
    for &aid in &owner.artifacts {
        if let Some(art) = world.artifacts.get(aid.index()) {
            match art.kind {
                ArtifactKind::BladeOfMurmurs if kind == SchemeKind::Murder => chance += 20,
                ArtifactKind::CrownOfTheSunlessKing => chance += 25,
                ArtifactKind::TomeOfUnmaking if kind.is_hostile() => chance += 30,
                ArtifactKind::VeilOfTheMirror => secrecy += 25,
                ArtifactKind::VialOfTheMire if kind == SchemeKind::Murder => chance += 20,
                _ => {}
            }
        }
    }
    if let Some(sid) = world.town(owner.home_town).and_then(|t| t.mythic_site) {
        if let Some(site) = world.mythic_sites.get(sid.index()) {
            match site.kind {
                SiteKind::SunlessBarrow if kind.is_hostile() => chance += 15,
                SiteKind::MirrorLake => secrecy += 25,
                SiteKind::WeepingMonolith if kind == SchemeKind::Murder => chance += 20,
                _ => {}
            }
        }
    }

    // Target realm's Spymaster counter-intrigue defense (+ MirrorLake / VeilOfTheMirror!)
    if kind.is_hostile() {
        if let Some(top) = crate::titles::town_top_realm(world, target.home_town) {
            if let Some(spymaster) = world.title(top).and_then(|t| t.council.spymaster) {
                if spymaster != owner.id {
                    if let Some(sp) = world.person(spymaster) {
                        if sp.alive {
                            let mut def = (sp.skills.intrigue as i16) / 3;
                            let has_veil = sp.artifacts.iter().any(|&aid| {
                                world
                                    .artifacts
                                    .get(aid.index())
                                    .is_some_and(|a| a.kind == ArtifactKind::VeilOfTheMirror)
                            });
                            if has_veil {
                                def += 30;
                            }
                            if let Some(tsid) = world.town(target.home_town).and_then(|t| t.mythic_site) {
                                if world
                                    .mythic_sites
                                    .get(tsid.index())
                                    .is_some_and(|s| s.kind == SiteKind::MirrorLake)
                                {
                                    def += 25;
                                }
                            }
                            chance -= def / 2;
                            secrecy -= def / 2;
                        }
                    }
                }
            }
        }
    }

    (chance.clamp(8, 95) as u8, secrecy.clamp(10, 95) as u8)
}

// ============================================================================
// Amortized Daily Intrigue Bucket (`town_idx % 8 == bucket`)
// ============================================================================

/// Amortized daily intrigue bucket (`town_idx % 8 == bucket`):
/// 1. Spymaster secret discovery & counter-intrigue,
/// 2. Organic secrets & active AI scheme launches (targeting rivals, `[MYTHIC]` artifacts & `Child of Prophecy`),
/// 3. Agent recruitment, scheme progress, and multi-stage resolution!
pub fn step_day_bucket(world: &mut SimWorld, bucket: usize) {
    if bucket == 0 && world.clock.day_in_season == 1 {
        step_spy_networks(world);
    }
    let town_count = world.towns.len();
    for t_idx in (bucket..town_count).step_by(8) {
        if !world.towns[t_idx].alive {
            continue;
        }
        let town_id = world.towns[t_idx].id;

        step_spymaster_and_secrets_in_town(world, town_id);
        step_ai_scheme_starts_in_town(world, town_id);
        step_active_schemes_in_town(world, town_id);
    }
}

/// Seasonal lifecycle for `SpyNetwork`s: builds espionage strength using the realm's Spymaster,
/// executes active covert operations once `strength >= 60` (Steal Tech Insight, Uncover Secret/Scheme,
/// Sabotage Granary/Walls, or Siphon Court Intel), checks fair counter-espionage compromise,
/// and establishes new networks against hostile neighbors.
fn step_spy_networks(world: &mut SimWorld) {
    let year = world.clock.year;
    let mut i = 0;
    while i < world.spy_networks.len() {
        let (owner_realm, target_town, compromised) = {
            let sn = &world.spy_networks[i];
            (sn.owner_realm, sn.target_town, sn.compromised)
        };
        let valid = world.title(owner_realm).is_some_and(|t| t.dissolved_year.is_none())
            && world.town(target_town).is_some_and(|t| t.alive);
        if !valid {
            world.spy_networks.swap_remove(i);
            continue;
        }
        let spy_skill = world
            .title(owner_realm)
            .and_then(|t| t.council.spymaster)
            .and_then(|sid| world.person(sid))
            .filter(|p| p.alive)
            .map(|p| p.skills.intrigue)
            .unwrap_or(25);
        let def_skill = crate::titles::town_top_realm(world, target_town)
            .and_then(|r| world.title(r))
            .and_then(|t| t.council.spymaster)
            .and_then(|sid| world.person(sid))
            .filter(|p| p.alive)
            .map(|p| p.skills.intrigue)
            .unwrap_or(0);
        let gain = (4 + spy_skill / 15).min(12);
        let tname = world
            .town(target_town)
            .map(|t| t.name.clone())
            .unwrap_or_else(|| "target town".to_string());

        if compromised {
            world.spy_networks[i].strength = world.spy_networks[i].strength.saturating_sub(15);
            if world.spy_networks[i].strength == 0 {
                world.spy_networks.swap_remove(i);
                continue;
            }
            // Once heat cools down (strength <= 20), surviving cell goes quiet and resumes rebuilding.
            if world.spy_networks[i].strength <= 20 {
                world.spy_networks[i].compromised = false;
                push_spy_op_log(
                    &mut world.spy_networks[i],
                    format!("Y{}: Surviving agents in {} went dark and began rebuilding", year, tname),
                );
            }
            i += 1;
            continue;
        }

        world.spy_networks[i].strength =
            world.spy_networks[i].strength.saturating_add(gain).min(100);

        let mut executed_op = false;
        if world.spy_networks[i].strength >= 60 {
            let target_realm = crate::titles::town_top_realm(world, target_town);
            let at_war = target_realm
                .is_some_and(|tr| crate::war::are_realms_at_war(world, owner_realm, tr));
            let owner_cap = crate::titles::realm_capital_town(world, owner_realm);
            let owner_ruler = world.title(owner_realm).and_then(|t| t.holder);

            // 1. Wartime Sabotage Granary / Siege Stores (30 strength)
            if at_war {
                let mut food_lost = 0u32;
                let mut stores_cut = 0u16;
                if let Some(tw) = world.town_mut(target_town) {
                    let drop = (tw.granary_food / 7).clamp(6, 35).min(tw.granary_food);
                    tw.granary_food = tw.granary_food.saturating_sub(drop);
                    let cut = tw.siege_stores_days.min(3);
                    tw.siege_stores_days = tw.siege_stores_days.saturating_sub(cut);
                    tw.unrest = tw.unrest.saturating_add(6).min(100);
                    food_lost = drop;
                    stores_cut = cut;
                }
                let summary = format!("Sabotaged {} granaries & stores", tname);
                let log_line = if stores_cut > 0 {
                    format!(
                        "Y{}: Sabotaged {} granaries (-{} food, -{}d siege stores, +6 unrest)",
                        year, tname, food_lost, stores_cut
                    )
                } else {
                    format!(
                        "Y{}: Sabotaged {} granaries (-{} food, +6 unrest)",
                        year, tname, food_lost
                    )
                };
                world.spy_networks[i].strength = world.spy_networks[i].strength.saturating_sub(30);
                world.spy_networks[i].ops_completed =
                    world.spy_networks[i].ops_completed.saturating_add(1);
                world.spy_networks[i].last_operation = Some(summary);
                push_spy_op_log(&mut world.spy_networks[i], log_line);
                executed_op = true;
            }

            // 2. Steal Tech Insight (25 strength) — target_town knows a tech owner_cap lacks
            if !executed_op {
                let stealable_tech = owner_cap.and_then(|ocap| {
                    let o_known = world.town(ocap)?.known_techs.clone();
                    let t_known = world.town(target_town)?.known_techs.clone();
                    t_known.difference(&o_known).next().copied()
                });
                if let (Some(ocap), Some(tech)) = (owner_cap, stealable_tech) {
                    crate::tech::grant_carrier_tech_exposure(world, target_town, ocap, 220);
                    if let Some(otw) = world.town_mut(ocap) {
                        let entry = otw.tech_progress.entry(tech).or_insert(0);
                        *entry = (*entry).saturating_add(160).min(1000);
                    }
                    let summary = format!("Stole {} insight from {}", tech.label(), tname);
                    let log_line =
                        format!("Y{}: Stole {} schematics from {}", year, tech.label(), tname);
                    world.spy_networks[i].strength =
                        world.spy_networks[i].strength.saturating_sub(25);
                    world.spy_networks[i].ops_completed =
                        world.spy_networks[i].ops_completed.saturating_add(1);
                    world.spy_networks[i].last_operation = Some(summary);
                    push_spy_op_log(&mut world.spy_networks[i], log_line);
                    executed_op = true;
                }
            }

            // 3. Uncover Secret / Hostile Scheme (25 strength)
            if !executed_op {
                if let Some(oruler) = owner_ruler {
                    let scheme_start = world.first_active_scheme.min(world.schemes.len());
                    let hostile_plot = world.schemes[scheme_start..]
                        .iter()
                        .find(|s| {
                            s.active
                                && s.kind.is_hostile()
                                && s.target_id == oruler
                                && world
                                    .person(s.owner_id)
                                    .is_some_and(|p| p.alive && p.home_town == target_town)
                        })
                        .map(|s| (s.id, s.owner_id, s.kind));
                    if let Some((sid, plotter, skind)) = hostile_plot {
                        if let Some(ms) = world.schemes.get_mut(sid.index()) {
                            ms.secrecy = ms.secrecy.saturating_sub(25);
                        }
                        let pname = world.full_name(plotter);
                        let sec_id = ensure_secret(
                            world,
                            plotter,
                            SecretKind::TreasonousConspirator,
                            Some(oruler),
                            format!("{} plotted {} against our court.", pname, skind.label()),
                        );
                        if let Some(ms) = world.secrets.get_mut(sec_id.index()) {
                            ms.known_by.insert(oruler);
                        }
                        let summary = format!("Uncovered {} plot in {}", skind.label(), tname);
                        let log_line = format!(
                            "Y{}: Uncovered {}'s {} plot in {}",
                            year, pname, skind.label(), tname
                        );
                        world.spy_networks[i].strength =
                            world.spy_networks[i].strength.saturating_sub(25);
                        world.spy_networks[i].ops_completed =
                            world.spy_networks[i].ops_completed.saturating_add(1);
                        world.spy_networks[i].last_operation = Some(summary);
                        push_spy_op_log(&mut world.spy_networks[i], log_line);
                        executed_op = true;
                    } else {
                        let court_secret = world
                            .secrets
                            .iter()
                            .find(|s| {
                                !s.exposed
                                    && !s.known_by.contains(&oruler)
                                    && world
                                        .person(s.owner_id)
                                        .is_some_and(|p| p.alive && p.home_town == target_town)
                            })
                            .map(|s| (s.id, s.owner_id));
                        if let Some((sec_id, sec_owner)) = court_secret {
                            if let Some(ms) = world.secrets.get_mut(sec_id.index()) {
                                ms.known_by.insert(oruler);
                            }
                            let sname = world.full_name(sec_owner);
                            let summary = format!("Uncovered court secret on {}", sname);
                            let log_line = format!(
                                "Y{}: Uncovered a court secret on {} in {}",
                                year, sname, tname
                            );
                            world.spy_networks[i].strength =
                                world.spy_networks[i].strength.saturating_sub(25);
                            world.spy_networks[i].ops_completed =
                                world.spy_networks[i].ops_completed.saturating_add(1);
                            world.spy_networks[i].last_operation = Some(summary);
                            push_spy_op_log(&mut world.spy_networks[i], log_line);
                            executed_op = true;
                        }
                    }
                }
            }

            // 4. Siphon Court Intel (20 strength) — always available fallback so 100% networks act!
            if !executed_op {
                if let Some(ocap) = owner_cap {
                    crate::diplomacy::record_carrier_intel(world, ocap, target_town, false);
                }
                let (garr, unrest, food) = world
                    .town(target_town)
                    .map(|t| (t.garrison_strength, t.unrest, t.granary_food))
                    .unwrap_or((0, 0, 0));
                let summary = format!("Siphoned court intel from {}", tname);
                let log_line = format!(
                    "Y{}: Siphoned {} intel (garrison {}, unrest {}%, granary {} food)",
                    year, tname, garr, unrest, food
                );
                world.spy_networks[i].strength = world.spy_networks[i].strength.saturating_sub(20);
                world.spy_networks[i].ops_completed =
                    world.spy_networks[i].ops_completed.saturating_add(1);
                world.spy_networks[i].last_operation = Some(summary);
                push_spy_op_log(&mut world.spy_networks[i], log_line);
                executed_op = true;
            }
        }

        // Fair counter-espionage risk (higher after active ops, passive check otherwise)
        let compromise_pct: u32 = if executed_op {
            (10i32 + (def_skill as i32 - spy_skill as i32) / 3).clamp(5, 45) as u32
        } else if def_skill > spy_skill {
            (((def_skill - spy_skill) / 4) as u32).min(15)
        } else {
            0
        };
        if compromise_pct > 0 && world.rng.chance_pct(compromise_pct) {
            world.spy_networks[i].compromised = true;
            world.spy_networks[i].strength = world.spy_networks[i].strength.saturating_sub(10);
            world.spy_networks[i].last_operation =
                Some(format!("Compromised by {} counter-espionage", tname));
            push_spy_op_log(
                &mut world.spy_networks[i],
                format!("Y{}: Cell compromised by {} counter-espionage!", year, tname),
            );
            if let (Some(oh), Some(th)) = (
                world.title(owner_realm).and_then(|t| t.holder),
                crate::titles::town_top_realm(world, target_town)
                    .and_then(|r| world.title(r))
                    .and_then(|t| t.holder),
            ) {
                if oh != th {
                    crate::people::add_opinion_modifier(
                        world,
                        th,
                        oh,
                        "Caught Espionage Cell".to_string(),
                        -15,
                        Some(8),
                    );
                }
            }
        }
        i += 1;
    }

    // Organically plant a new SpyNetwork against a hostile known neighbor (cap <= 6).
    if world.spy_networks.len() < 6 && world.clock.year >= 12 && world.rng.chance_pct(15) {
        let candidate = world.titles.iter().find_map(|t| {
            if t.dissolved_year.is_some() || t.de_facto_liege.is_some() || t.council.spymaster.is_none() {
                return None;
            }
            let holder = t.holder?;
            let cap = crate::titles::realm_capital_town(world, t.id)?;
            let target_town = world.town(cap)?.known_towns.iter().copied().find(|&kt| {
                world.town(kt).is_some_and(|ot| ot.alive)
                    && !world.spy_networks.iter().any(|sn| sn.owner_realm == t.id && sn.target_town == kt)
                    && crate::titles::town_top_realm(world, kt).is_some_and(|or| {
                        or != t.id
                            && world.title(or).and_then(|ot| ot.holder).is_some_and(|oh| {
                                crate::people::compute_opinion_breakdown(world, holder, oh).total <= -15
                            })
                    })
            })?;
            Some((t.id, target_town))
        });
        if let Some((owner_realm, target_town)) = candidate {
            let id = world.spy_networks.len() as u32 + 1;
            let tname = world
                .town(target_town)
                .map(|t| t.name.clone())
                .unwrap_or_else(|| "target town".to_string());
            world.spy_networks.push(crate::types::SpyNetwork {
                id,
                owner_realm,
                target_town,
                strength: 15,
                compromised: false,
                last_operation: None,
                ops_completed: 0,
                operation_log: vec![format!("Y{}: Established covert cell in {}", year, tname)],
            });
        }
    }
}

fn push_spy_op_log(sn: &mut crate::types::SpyNetwork, entry: String) {
    sn.operation_log.push(entry);
    if sn.operation_log.len() > 16 {
        let excess = sn.operation_log.len() - 16;
        sn.operation_log.drain(0..excess);
    }
}

fn step_spymaster_and_secrets_in_town(world: &mut SimWorld, town_id: TownId) {
    let Some(top_realm) = crate::titles::town_top_realm(world, town_id) else {
        return;
    };
    let ruler_opt = world.title(top_realm).and_then(|t| t.holder);
    let spymaster_opt = world.title(top_realm).and_then(|t| t.council.spymaster);

    // 1. Occasionally seed organic court secrets (ForbiddenLover / Embezzler / SecretHeretic)
    if world.clock.year >= 6 && world.rng.chance_bp(160) {
        let candidate = world.town(town_id).and_then(|tw| {
            tw.residents.iter().copied().find(|&pid| {
                world.person(pid).is_some_and(|p| {
                    p.alive
                        && p.age >= 18
                        && p.mind.honest_vs_deceitful < -20
                        && !world.secrets.iter().any(|s| s.owner_id == pid && !s.exposed)
                })
            })
        });
        if let Some(cid) = candidate {
            let cname = world.full_name(cid);
            let kind = match world.rng.gen_range_usize(3) {
                0 => SecretKind::Embezzler,
                1 => SecretKind::ForbiddenLover,
                _ => SecretKind::TreasonousConspirator,
            };
            let summary = match kind {
                SecretKind::Embezzler => format!("{} skimmed guild and hearth taxes.", cname),
                SecretKind::ForbiddenLover => format!("{} kept a forbidden court affair.", cname),
                _ => format!("{} plotted treason in secret councils.", cname),
            };
            ensure_secret(world, cid, kind, None, summary);
        }
    }

    // 2. Spymaster discovers secrets in town (+ MirrorLake / VeilOfTheMirror bonus!)
    if let (Some(ruler_id), Some(spy_id)) = (ruler_opt, spymaster_opt) {
        let spy_skill = world
            .person(spy_id)
            .filter(|p| p.alive)
            .map(|p| p.skills.intrigue)
            .unwrap_or(0);
        let mirror_bonus = world
            .town(town_id)
            .and_then(|t| t.mythic_site)
            .and_then(|sid| world.mythic_sites.get(sid.index()))
            .is_some_and(|s| s.kind == SiteKind::MirrorLake);
        let discover_pct = ((spy_skill as u32) / 5 + if mirror_bonus { 15 } else { 0 }).min(45);

        if discover_pct > 0 && world.rng.chance_pct(discover_pct) {
            let found = world
                .secrets
                .iter()
                .find(|s| {
                    !s.exposed
                        && s.owner_id != ruler_id
                        && !s.known_by.contains(&ruler_id)
                        && world
                            .person(s.owner_id)
                            .is_some_and(|p| p.alive && p.home_town == town_id)
                })
                .map(|s| s.id);
            if let Some(sec_id) = found {
                if let Some(ms) = world.secrets.get_mut(sec_id.index()) {
                    ms.known_by.insert(spy_id);
                    ms.known_by.insert(ruler_id);
                }
                // AI Ruler reacts via 16-axis personality: Deceitful/Ambitious blackmails; Just/Honest exposes!
                if world.inhabited_person != Some(ruler_id) {
                    let sec_owner = world.secrets.get(sec_id.index()).map(|s| s.owner_id);
                    let plot_score = crate::people::personality_decision_score(
                        world,
                        ruler_id,
                        sec_owner,
                        crate::people::DecisionKind::Plot,
                    );
                    let prefers_blackmail = plot_score >= 5
                        || world.person(ruler_id).is_some_and(|p| {
                            p.mind.honest_vs_deceitful < 0 || p.mind.ambitious_vs_content > 20
                        });
                    let acted = if prefers_blackmail {
                        blackmail_for_hook(world, ruler_id, sec_id).is_ok()
                    } else {
                        expose_secret(world, ruler_id, sec_id).is_ok()
                    };
                    if acted {
                        world.counters.personality_macro_events =
                            world.counters.personality_macro_events.saturating_add(1);
                    }
                }
            }
        }
    }
}

fn step_ai_scheme_starts_in_town(world: &mut SimWorld, town_id: TownId) {
    if world.clock.year < 5 {
        return;
    }
    let scheme_start = world.first_active_scheme.min(world.schemes.len());
    let active_total = world.schemes[scheme_start..].iter().filter(|s| s.active).count();
    if active_total >= 14 {
        return;
    }
    let spawn_chance = if active_total < 4 { 32 } else { 10 };
    if !world.rng.chance_pct(spawn_chance) {
        return;
    }

    // Pick an ambitious, deceitful, or notable adult resident in town to launch a scheme
    let schemer = world.town(town_id).and_then(|tw| {
        tw.residents
            .iter()
            .copied()
            .filter(|&pid| {
                world.inhabited_person != Some(pid)
                    && world.person(pid).is_some_and(|p| {
                        p.alive
                            && p.age >= 16
                            && !crate::people::is_imprisoned(world, pid)
                            && (p.mind.ambitious_vs_content > 10
                                || p.mind.honest_vs_deceitful < -10
                                || crate::titles::is_sitting_ruler(world, pid))
                    })
                    && !world.schemes[scheme_start..].iter().any(|s| s.active && s.owner_id == pid)
            })
            .max_by_key(|&pid| {
                let p = world.person(pid).unwrap();
                (
                    p.skills.intrigue as i32 + p.mind.ambitious_vs_content as i32,
                    std::cmp::Reverse(pid.0),
                )
            })
    });
    let Some(owner_id) = schemer else {
        return;
    };
    let Some(owner) = world.person(owner_id).cloned() else {
        return;
    };

    // Priority 1: Target a known `[MYTHIC]` artifact holder with `StealArtifact` (capped so Murder/Claim/Coup schemes stay vibrant!)
    let active_steal_count = world.schemes[scheme_start..]
        .iter()
        .filter(|s| s.active && s.kind == SchemeKind::StealArtifact)
        .count();
    if world.rules.mysticism.allows_mythic()
        && active_steal_count < 3
        && world.rng.chance_pct(30)
    {
        let mythic_target = world
            .artifacts
            .iter()
            .filter(|a| a.is_mythic)
            .filter_map(|a| a.owner_id)
            .find(|&tid| {
                tid != owner_id
                    && !world.schemes[scheme_start..].iter().any(|s| {
                        s.active && s.kind == SchemeKind::StealArtifact && s.target_id == tid
                    })
                    && world.person(tid).is_some_and(|tp| {
                        tp.alive
                            && crate::diplomacy::can_towns_interact(
                                world,
                                owner.home_town,
                                tp.home_town,
                                true,
                                true,
                            )
                    })
            });
        if let Some(target_id) = mythic_target {
            if start_scheme(world, owner_id, target_id, SchemeKind::StealArtifact).is_ok() {
                return;
            }
        }
    }

    // Priority 2: Fearful / ambitious rulers plot against a known `Child of Prophecy`!
    if world.rules.mysticism.allows_mythic()
        && crate::titles::is_sitting_ruler(world, owner_id)
        && (owner.mind.ambitious_vs_content > 20 || owner.mind.compassionate_vs_cruel < -10)
    {
        let p_start = world.first_alive_person.min(world.people.len());
        let prophecy_target = world
            .people[p_start..]
            .iter()
            .find(|p| {
                p.alive
                    && p.child_of_prophecy
                    && p.id != owner_id
                    && p.house_id != owner.house_id
                    && crate::diplomacy::can_towns_interact(
                        world,
                        owner.home_town,
                        p.home_town,
                        true,
                        true,
                    )
            })
            .map(|p| p.id);
        if let Some(pt) = prophecy_target {
            let kind = if owner.mind.compassionate_vs_cruel < -25 {
                SchemeKind::Murder
            } else {
                SchemeKind::Abduct
            };
            if start_scheme(world, owner_id, pt, kind).is_ok() {
                return;
            }
        }
    }

    // Priority 3: Rival/Nemesis/Neighbor ruler FabricateClaim, Murder, Abduct, PalaceCoup, or Sway
    let local_target = world.town(town_id).and_then(|tw| {
        tw.residents
            .iter()
            .copied()
            .filter(|&pid| pid != owner_id && world.person(pid).is_some_and(|p| p.alive && p.age >= 16))
            .min_by_key(|&pid| {
                (
                    crate::people::compute_opinion_breakdown(world, owner_id, pid).total,
                    pid.0,
                )
            })
    });
    if let Some(target_id) = local_target {
        let op = crate::people::compute_opinion_breakdown(world, owner_id, target_id).total;
        let plot_score = crate::people::personality_decision_score(
            world,
            owner_id,
            Some(target_id),
            crate::people::DecisionKind::Plot,
        );
        let mercy_score = crate::people::personality_decision_score(
            world,
            owner_id,
            Some(target_id),
            crate::people::DecisionKind::Mercy,
        );
        let kind = if (op <= -30 || plot_score >= 30) && mercy_score < -10 {
            SchemeKind::Murder
        } else if (op <= -20 || plot_score >= 18) && crate::titles::is_sitting_ruler(world, target_id) {
            if owner.mind.ambitious_vs_content > 20 || plot_score >= 25 {
                SchemeKind::PalaceCoup
            } else {
                SchemeKind::FabricateClaim
            }
        } else if op <= -15 || plot_score >= 15 {
            SchemeKind::Abduct
        } else if owner.mind.gregarious_vs_shy >= 0 {
            SchemeKind::LongSway
        } else {
            SchemeKind::Befriend
        };
        if start_scheme(world, owner_id, target_id, kind).is_ok() {
            world.counters.personality_macro_events =
                world.counters.personality_macro_events.saturating_add(1);
        }
    }
}

fn step_active_schemes_in_town(world: &mut SimWorld, town_id: TownId) {
    let scheme_start = world.first_active_scheme.min(world.schemes.len());
    let scheme_ids: Vec<SchemeId> = world
        .schemes[scheme_start..]
        .iter()
        .filter(|s| {
            s.active
                && world
                    .person(s.owner_id)
                    .is_some_and(|p| p.alive && p.home_town == town_id)
        })
        .map(|s| s.id)
        .collect();

    for sid in scheme_ids {
        let Some(s) = world.schemes.get(sid.index()).cloned() else {
            continue;
        };
        if !s.active {
            continue;
        }
        let (Some(owner), Some(target)) = (
            world.person(s.owner_id).cloned(),
            world.person(s.target_id).cloned(),
        ) else {
            if let Some(ms) = world.schemes.get_mut(sid.index()) {
                ms.active = false;
            }
            continue;
        };
        if !owner.alive || !target.alive || crate::people::is_imprisoned(world, owner.id) {
            if let Some(ms) = world.schemes.get_mut(sid.index()) {
                ms.active = false;
            }
            continue;
        }

        // Actively recruit compatible NPC co-conspirator agents (scaled by intrigue + proximity,
        // with conserved 15g bribes) so AI schemes genuinely run with `agents.len() >= 1`!
        let recruit_pct = (45u32 + (owner.skills.intrigue as u32) / 2).min(90);
        if world.inhabited_person != Some(owner.id)
            && s.agents.len() < 3
            && (s.agents.is_empty() || world.rng.chance_pct(recruit_pct))
        {
            let _ = try_ai_recruit_best_agent(world, sid);
        }

        // Advance progress & update odds
        let agent_cnt = world
            .schemes
            .get(sid.index())
            .map(|x| x.agents.len())
            .unwrap_or(0);
        let (chance, secrecy) = compute_scheme_odds(world, &owner, &target, s.kind, agent_cnt);
        let step = (8 + (owner.skills.intrigue / 12) + (agent_cnt as u8) * 3).min(24);
        let new_progress = s.progress.saturating_add(step).min(100);
        if let Some(ms) = world.schemes.get_mut(sid.index()) {
            ms.success_chance = chance;
            ms.secrecy = secrecy;
            ms.progress = new_progress;
        }

        // Spymaster mid-scheme interception chance if secrecy is low
        if s.kind.is_hostile() && secrecy < 45 && new_progress < 100 && world.rng.chance_pct(10) {
            if let Some(ms) = world.schemes.get_mut(sid.index()) {
                ms.active = false;
            }
            let sec_id = ensure_secret(
                world,
                owner.id,
                SecretKind::TreasonousConspirator,
                Some(target.id),
                format!(
                    "{} was caught plotting {} against {}.",
                    world.full_name(owner.id),
                    s.kind.label(),
                    world.full_name(target.id)
                ),
            );
            if let Some(ms) = world.secrets.get_mut(sec_id.index()) {
                ms.known_by.insert(target.id);
            }
            let _ = expose_secret(world, target.id, sec_id);
            continue;
        }

        if new_progress >= 100 {
            resolve_scheme(world, sid);
        }
    }
}

fn resolve_scheme(world: &mut SimWorld, sid: SchemeId) {
    let Some(s) = world.schemes.get(sid.index()).cloned() else {
        return;
    };
    if let Some(ms) = world.schemes.get_mut(sid.index()) {
        ms.active = false;
    }

    let succeeded = world.rng.chance_pct(s.success_chance as u32);
    let kept_secret = world.rng.chance_pct(s.secrecy as u32);
    let owner_name = world.full_name(s.owner_id);
    let target_name = world.full_name(s.target_id);
    let target_town = world.person(s.target_id).map(|p| p.home_town);
    let tile = target_town.and_then(|tid| world.town(tid).map(|t| t.center));

    if !succeeded {
        if s.kind.is_hostile() && !kept_secret {
            crate::people::add_opinion_modifier(
                world,
                s.target_id,
                s.owner_id,
                "Foiled scheme against me".to_string(),
                -45,
                Some(20),
            );
            crate::people::set_relationship(world, s.target_id, s.owner_id, RelationshipKind::Rival);
            if let Some(op) = world.person_mut(s.owner_id) {
                op.traitor_revocation_cause = true;
            }
        }
        return;
    }

    match s.kind {
        SchemeKind::Murder => {
            // Fragile Early-Town Protection: killings become non-lethal wounds in young hamlets!
            let target_fragile = target_town
                .is_some_and(|tid| crate::people::is_town_fragile(world, tid));
            if target_fragile {
                if let Some(tp) = world.person_mut(s.target_id) {
                    tp.health = tp.health.saturating_sub(24).max(30);
                }
                crate::people::add_stress(world, s.target_id, 20, "a failed assassination wound");
                return;
            }
            crate::people::on_person_died(world, s.target_id, DeathCause::MurderPlot);
            let sec_id = ensure_secret(
                world,
                s.owner_id,
                SecretKind::Murderer,
                Some(s.target_id),
                format!("{} orchestrated the murder of {}.", owner_name, target_name),
            );
            if !kept_secret {
                if let Some(ms) = world.secrets.get_mut(sec_id.index()) {
                    ms.known_by.insert(s.owner_id);
                }
                let _ = expose_secret(world, s.owner_id, sec_id);
            } else {
                let cid = crate::chronicle::log_chronicle(
                    world,
                    ChronicleCategory::Intrigue,
                    crate::titles::is_sitting_ruler(world, s.target_id),
                    format!("{} died under suspicious circumstances", target_name),
                    "Rumours of poison and shadow plots swept the hall.".to_string(),
                    target_town,
                    tile,
                    vec![s.target_id],
                    s.origin_chronicle_id,
                );
                if s.origin_chronicle_id.is_none() {
                    if let Some(ms) = world.schemes.get_mut(sid.index()) {
                        ms.origin_chronicle_id = Some(cid);
                    }
                }
            }
        }
        SchemeKind::Abduct => {
            if let Some(captor_town) = world.person(s.owner_id).map(|p| p.home_town) {
                let captor_realm = crate::titles::town_top_realm(world, captor_town)
                    .unwrap_or_else(|| world.town(captor_town).unwrap().barony_title);
                if crate::people::imprison_person(world, s.target_id, captor_town, captor_realm, 85)
                    .is_ok()
                {
                    crate::people::add_opinion_modifier(
                        world,
                        s.target_id,
                        s.owner_id,
                        "Abducted me".to_string(),
                        -60,
                        Some(25),
                    );
                }
            }
        }
        SchemeKind::FabricateClaim => {
            if let Some(pt) = crate::titles::primary_title(world, s.target_id) {
                let year = world.clock.year;
                if let Some(op) = world.person_mut(s.owner_id) {
                    if !op.claims.iter().any(|c| c.title_id == pt) {
                        op.claims.push(TitleClaim {
                            title_id: pt,
                            strong: false,
                            acquired_year: year,
                        });
                    }
                }
            }
        }
        SchemeKind::PalaceCoup => {
            if let Some(pt) = crate::titles::primary_title(world, s.target_id) {
                if crate::titles::grant_title(world, pt, s.owner_id).is_ok() {
                    crate::people::add_opinion_modifier(
                        world,
                        s.target_id,
                        s.owner_id,
                        "Usurped my throne in a Palace Coup".to_string(),
                        -80,
                        Some(35),
                    );
                    let cid = crate::chronicle::log_chronicle(
                        world,
                        ChronicleCategory::Intrigue,
                        true,
                        format!("{} seized power from {} in a Palace Coup!", owner_name, target_name),
                        "Conspirators overwhelmed the hall and installed a new ruler.".to_string(),
                        target_town,
                        tile,
                        vec![s.owner_id, s.target_id],
                        s.origin_chronicle_id,
                    );
                    if s.origin_chronicle_id.is_none() {
                        if let Some(ms) = world.schemes.get_mut(sid.index()) {
                            ms.origin_chronicle_id = Some(cid);
                        }
                    }
                }
            }
        }
        SchemeKind::StealArtifact => {
            let stolen_id = world.person(s.target_id).and_then(|tp| {
                tp.artifacts
                    .iter()
                    .copied()
                    .find(|&aid| world.artifacts.get(aid.index()).is_some_and(|a| a.is_mythic))
                    .or_else(|| tp.artifacts.first().copied())
            });
            if let Some(aid) = stolen_id {
                crate::mystic::transfer_artifact(
                    world,
                    aid,
                    s.owner_id,
                    "a clandestine theft scheme",
                );
                let art_name = world
                    .artifacts
                    .get(aid.index())
                    .map(|a| a.name.clone())
                    .unwrap_or_else(|| "an heirloom".to_string());
                let cid = crate::chronicle::log_chronicle(
                    world,
                    ChronicleCategory::Intrigue,
                    true,
                    format!("{} stole {} from {}!", owner_name, art_name, target_name),
                    "Agents slipped past the vault guards under cover of night.".to_string(),
                    target_town,
                    tile,
                    vec![s.owner_id, s.target_id],
                    s.origin_chronicle_id,
                );
                if s.origin_chronicle_id.is_none() {
                    if let Some(ms) = world.schemes.get_mut(sid.index()) {
                        ms.origin_chronicle_id = Some(cid);
                    }
                }
            }
        }
        SchemeKind::LongSway => {
            crate::people::add_opinion_modifier(
                world,
                s.target_id,
                s.owner_id,
                "Swayed by charm".to_string(),
                25,
                Some(12),
            );
        }
        SchemeKind::Befriend => {
            crate::people::set_relationship(world, s.owner_id, s.target_id, RelationshipKind::Friend);
            crate::people::add_opinion_modifier(
                world,
                s.target_id,
                s.owner_id,
                "Close Friendship".to_string(),
                25,
                Some(20),
            );
        }
        SchemeKind::Seduce => {
            crate::people::set_relationship(world, s.owner_id, s.target_id, RelationshipKind::Lover);
            let illicit = world.person(s.owner_id).is_some_and(|p| p.spouse.is_some())
                || world.person(s.target_id).is_some_and(|p| p.spouse.is_some());
            if illicit {
                ensure_secret(
                    world,
                    s.owner_id,
                    SecretKind::ForbiddenLover,
                    Some(s.target_id),
                    format!("{} and {} carried on an illicit affair.", owner_name, target_name),
                );
            }
        }
    }
}
