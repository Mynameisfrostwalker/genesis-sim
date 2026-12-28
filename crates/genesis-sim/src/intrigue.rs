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
    });
    world.counters.total_schemes_started = world.counters.total_schemes_started.saturating_add(1);
    Ok(sid)
}

/// Attempts to recruit an adult NPC co-conspirator into `scheme_id`.
pub fn recruit_agent(world: &mut SimWorld, scheme_id: SchemeId, agent_id: PersonId) -> bool {
    let Some(s) = world.schemes.get(scheme_id.index()).cloned() else {
        return false;
    };
    if !s.active || agent_id == s.owner_id || agent_id == s.target_id || s.agents.contains(&agent_id) {
        return false;
    }
    let Some(ap) = world.person(agent_id) else {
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
    let greedy_bribe = ap.mind.generous_vs_greedy < -15 && op_target < 15;
    if has_hook || op_target <= -15 || (op_owner >= 20 && op_target < 5) || greedy_bribe {
        if let Some(ms) = world.schemes.get_mut(scheme_id.index()) {
            ms.agents.insert(agent_id);
            ms.success_chance = ms.success_chance.saturating_add(10).min(95);
        }
        return true;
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

        // Recruit up to 2 NPC co-conspirator agents from target's court
        if s.kind.is_hostile() && s.agents.len() < 2 && world.rng.chance_pct(30) {
            let candidate_agent = world.town(target.home_town).and_then(|tw| {
                tw.residents.iter().copied().find(|&pid| {
                    pid != s.owner_id
                        && pid != s.target_id
                        && !s.agents.contains(&pid)
                        && world.person(pid).is_some_and(|p| p.alive && p.age >= 16)
                })
            });
            if let Some(ag) = candidate_agent {
                recruit_agent(world, sid, ag);
            }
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
                crate::chronicle::log_chronicle(
                    world,
                    ChronicleCategory::Intrigue,
                    crate::titles::is_sitting_ruler(world, s.target_id),
                    format!("{} died under suspicious circumstances", target_name),
                    "Rumours of poison and shadow plots swept the hall.".to_string(),
                    target_town,
                    tile,
                    vec![s.target_id],
                    None,
                );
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
                    crate::chronicle::log_chronicle(
                        world,
                        ChronicleCategory::Intrigue,
                        true,
                        format!("{} seized power from {} in a Palace Coup!", owner_name, target_name),
                        "Conspirators overwhelmed the hall and installed a new ruler.".to_string(),
                        target_town,
                        tile,
                        vec![s.owner_id, s.target_id],
                        None,
                    );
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
                if let Some(tp) = world.person_mut(s.target_id) {
                    tp.artifacts.retain(|&x| x != aid);
                }
                if let Some(op) = world.person_mut(s.owner_id) {
                    if !op.artifacts.contains(&aid) {
                        op.artifacts.push(aid);
                    }
                }
                let art_name = if let Some(art) = world.artifacts.get_mut(aid.index()) {
                    art.owner_id = Some(s.owner_id);
                    art.times_changed_hands = art.times_changed_hands.saturating_add(1);
                    art.name.clone()
                } else {
                    "an heirloom".to_string()
                };
                crate::chronicle::log_chronicle(
                    world,
                    ChronicleCategory::Intrigue,
                    true,
                    format!("{} stole {} from {}!", owner_name, art_name, target_name),
                    "Agents slipped past the vault guards under cover of night.".to_string(),
                    target_town,
                    tile,
                    vec![s.owner_id, s.target_id],
                    None,
                );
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
