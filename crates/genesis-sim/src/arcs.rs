//! Wave 6B Story Arcs: 8 emergent multi-stage character/realm story arcs with organic pacing,
//! actor-specific narratives, dated `event_log` beats, and clean death/ruin reconciliation.

use crate::id::{PersonId, TownId};
use crate::types::{
    ArcStage, BurgherRank, ChronicleCategory, CraftKind, MemoryGroup, NotableMemoryBank,
    RelationshipKind, SocialRole, StoryArc, StoryArcKind, TimedMemory,
};
use crate::world::SimWorld;

/// Minimum year before organic story arcs begin seeding (avoids early-game clutter).
const MIN_ARC_SEED_YEAR: u32 = 8;
/// Maximum concurrent active story arcs early (< Year 40) vs late (>= Year 40).
const MAX_ACTIVE_ARCS_EARLY: usize = 5;
const MAX_ACTIVE_ARCS_LATE: usize = 10;
/// Maximum total archived arcs retained in `world.story_arcs` to prevent unbounded growth.
const MAX_ARCHIVED_ARCS: usize = 96;
/// Maximum dated beats stored in `arc.event_log`.
const MAX_ARC_EVENT_LOG: usize = 16;
/// StU base bit for the 8 `StoryArcKind`s (bits 32..=39).
const STU_BIT_ARC_BASE: u8 = 32;

fn is_active_stage(stage: ArcStage) -> bool {
    !matches!(stage, ArcStage::Resolved | ArcStage::Failed)
}

fn kind_index(kind: StoryArcKind) -> u8 {
    match kind {
        StoryArcKind::ExiledPretender => 0,
        StoryArcKind::MasterDefection => 1,
        StoryArcKind::BloodFeud => 2,
        StoryArcKind::ProphetSchism => 3,
        StoryArcKind::MerchantMonopolist => 4,
        StoryArcKind::BorderWarden => 5,
        StoryArcKind::PeasantTribune => 6,
        StoryArcKind::LostHeirloomQuest => 7,
    }
}

fn human_memory_tag_for_kind(kind: StoryArcKind) -> &'static str {
    match kind {
        StoryArcKind::ExiledPretender => "Exiled Claim",
        StoryArcKind::MasterDefection => "Master's Departure",
        StoryArcKind::BloodFeud => "Blood Feud",
        StoryArcKind::ProphetSchism => "Prophet's Reform",
        StoryArcKind::MerchantMonopolist => "Trade Syndicate",
        StoryArcKind::BorderWarden => "Border Heroism",
        StoryArcKind::PeasantTribune => "Peasant Charter",
        StoryArcKind::LostHeirloomQuest => "Lost Heirloom",
    }
}

fn stage_for_progress(progress: u8) -> ArcStage {
    if progress >= 100 {
        ArcStage::Resolved
    } else if progress >= 70 {
        ArcStage::Climax
    } else if progress >= 30 {
        ArcStage::Rising
    } else {
        ArcStage::Seeded
    }
}

fn push_arc_log(arc: &mut StoryArc, entry: String) {
    arc.event_log.push(entry);
    if arc.event_log.len() > MAX_ARC_EVENT_LOG {
        let excess = arc.event_log.len() - MAX_ARC_EVENT_LOG;
        arc.event_log.drain(0..excess);
    }
}

fn person_full_name(world: &SimWorld, pid: PersonId) -> String {
    let Some(p) = world.person(pid) else {
        return "an unknown figure".to_string();
    };
    if let Some(h) = world.house(p.house_id) {
        format!("{} {}", p.first_name, h.name)
    } else {
        p.first_name.clone()
    }
}

/// Annual Story Arc step: reconciles dead actors/ruined towns, advances active arcs gradually,
/// seeds new organic arcs after Year 8 within bounded caps, and trims ancient archives.
pub fn step_year_arcs(world: &mut SimWorld) {
    reconcile_on_death_or_ruin(world);
    advance_active_arcs(world);
    seed_organic_arcs(world);
    prune_old_archived_arcs(world);
    // Final safety guarantee: zero dangling active arcs.
    reconcile_on_death_or_ruin(world);
}

/// Nudges any active story arc involving `actor` and `kind` forward by `delta` progress points,
/// recording a concrete dated beat in `arc.event_log`.
pub fn arc_action_nudge(
    world: &mut SimWorld,
    actor: PersonId,
    kind: StoryArcKind,
    delta: u8,
) {
    if delta == 0 {
        return;
    }
    let year = world.clock.year;
    let actor_name = person_full_name(world, actor);
    let mut resolved_indices: Vec<usize> = Vec::new();

    for idx in 0..world.story_arcs.len() {
        let matches_arc = {
            let arc = &world.story_arcs[idx];
            is_active_stage(arc.stage)
                && arc.kind == kind
                && (arc.primary_actor == actor || arc.secondary_actor == Some(actor))
        };
        if !matches_arc {
            continue;
        }
        let (old_stage, new_stage, new_progress, town_id, secondary_actor, target_town) = {
            let arc = &mut world.story_arcs[idx];
            let old_stage = arc.stage;
            arc.progress = arc.progress.saturating_add(delta).min(100);
            let new_stage = stage_for_progress(arc.progress);
            arc.stage = new_stage;
            push_arc_log(
                arc,
                format!(
                    "Year {}: {}'s actions advanced the {} (+{} progress, now {}/100).",
                    year,
                    actor_name,
                    kind.label(),
                    delta,
                    arc.progress
                ),
            );
            (
                old_stage,
                new_stage,
                arc.progress,
                arc.town_id,
                arc.secondary_actor,
                arc.target_town,
            )
        };
        if new_stage != old_stage {
            if new_stage == ArcStage::Resolved {
                resolved_indices.push(idx);
            } else {
                let beat = concrete_stage_narrative(
                    world,
                    kind,
                    new_stage,
                    actor,
                    secondary_actor,
                    town_id,
                    target_town,
                );
                if let Some(arc) = world.story_arcs.get_mut(idx) {
                    arc.summary = beat.clone();
                    push_arc_log(
                        arc,
                        format!("Year {} ({}/100): {}", year, new_progress, beat),
                    );
                }
            }
        }
    }
    for idx in resolved_indices {
        apply_arc_resolution(world, idx);
    }
}

/// Reconciles active story arcs when their primary actor dies or their anchor town falls to ruin.
/// Cleanly transitions orphaned arcs to `ArcStage::Failed` so `dangling_arc_actor_or_town == 0`.
pub fn reconcile_on_death_or_ruin(world: &mut SimWorld) {
    let year = world.clock.year;
    for idx in 0..world.story_arcs.len() {
        if !is_active_stage(world.story_arcs[idx].stage) {
            continue;
        }
        let town_id = world.story_arcs[idx].town_id;
        let primary_actor = world.story_arcs[idx].primary_actor;

        let town_alive = world.towns.get(town_id.index()).is_some_and(|t| t.alive);
        if !town_alive {
            let town_name = world
                .town(town_id)
                .map(|t| t.name.clone())
                .unwrap_or_else(|| "the settlement".to_string());
            let actor_name = person_full_name(world, primary_actor);
            let arc = &mut world.story_arcs[idx];
            arc.stage = ArcStage::Failed;
            arc.summary = format!(
                "{}'s struggle collapsed when {} fell to ruin in Year {}.",
                actor_name, town_name, year
            );
            push_arc_log(
                arc,
                format!(
                    "Year {}: Arc failed — {} fell to ruin, ending {}'s cause.",
                    year, town_name, actor_name
                ),
            );
            continue;
        }

        // Clear dead target_town or dead secondary_actor cleanly.
        if let Some(tt) = world.story_arcs[idx].target_town {
            if !world.towns.get(tt.index()).is_some_and(|t| t.alive) {
                world.story_arcs[idx].target_town = None;
            }
        }
        if let Some(sec) = world.story_arcs[idx].secondary_actor {
            if !world.people.get(sec.index()).is_some_and(|p| p.alive) {
                world.story_arcs[idx].secondary_actor = None;
            }
        }

        let primary_alive = world
            .people
            .get(primary_actor.index())
            .is_some_and(|p| p.alive);
        if !primary_alive {
            let actor_name = person_full_name(world, primary_actor);
            let town_name = world
                .town(town_id)
                .map(|t| t.name.clone())
                .unwrap_or_else(|| "the realm".to_string());
            let arc = &mut world.story_arcs[idx];
            arc.stage = ArcStage::Failed;
            arc.summary = format!(
                "Ended unresolved in Year {} when {} died in {}.",
                year, actor_name, town_name
            );
            push_arc_log(
                arc,
                format!(
                    "Year {}: Arc failed — protagonist {} perished in {}.",
                    year, actor_name, town_name
                ),
            );
        }
    }
}

pub fn active_arc_count_for_town(world: &SimWorld, town_id: TownId) -> usize {
    world
        .story_arcs
        .iter()
        .filter(|a| a.town_id == town_id && is_active_stage(a.stage))
        .count()
}

fn advance_active_arcs(world: &mut SimWorld) {
    let year = world.clock.year;
    let mut resolved_indices: Vec<usize> = Vec::new();

    for idx in 0..world.story_arcs.len() {
        if !is_active_stage(world.story_arcs[idx].stage) {
            continue;
        }
        let kind = world.story_arcs[idx].kind;
        let town_id = world.story_arcs[idx].town_id;
        let primary_actor = world.story_arcs[idx].primary_actor;
        let secondary_actor = world.story_arcs[idx].secondary_actor;
        let target_town = world.story_arcs[idx].target_town;
        let started_year = world.story_arcs[idx].started_year;
        let cur_stage = world.story_arcs[idx].stage;

        // Fail arcs that linger unfulfilled for over 45 years.
        if year > started_year.saturating_add(45) {
            let actor_name = person_full_name(world, primary_actor);
            let arc = &mut world.story_arcs[idx];
            arc.stage = ArcStage::Failed;
            arc.summary = format!(
                "After decades without resolution, {}'s {} faded into memory in Year {}.",
                actor_name,
                kind.label(),
                year
            );
            push_arc_log(
                arc,
                format!(
                    "Year {}: Arc faded after {} years without reaching climax.",
                    year,
                    year.saturating_sub(started_year)
                ),
            );
            continue;
        }

        // Slow, organic progression (4..=9 per year) so stories span 10-20 years unless nudged by deeds.
        let organic_bonus = organic_arc_yearly_delta(world, kind, town_id);
        let jitter = world.rng.gen_range_u32(0, 3) as u8;
        let delta = organic_bonus.saturating_add(jitter);

        let (new_stage, new_progress) = {
            let arc = &mut world.story_arcs[idx];
            arc.progress = arc.progress.saturating_add(delta).min(100);
            let new_stage = stage_for_progress(arc.progress);
            arc.stage = new_stage;
            (new_stage, arc.progress)
        };

        if new_stage != cur_stage {
            if new_stage == ArcStage::Resolved {
                resolved_indices.push(idx);
            } else {
                let beat = concrete_stage_narrative(
                    world,
                    kind,
                    new_stage,
                    primary_actor,
                    secondary_actor,
                    town_id,
                    target_town,
                );
                if let Some(arc) = world.story_arcs.get_mut(idx) {
                    arc.summary = beat.clone();
                    push_arc_log(
                        arc,
                        format!("Year {} ({}/100): {}", year, new_progress, beat),
                    );
                }
            }
        }
    }

    for idx in resolved_indices {
        apply_arc_resolution(world, idx);
    }
}

fn organic_arc_yearly_delta(world: &SimWorld, kind: StoryArcKind, town_id: TownId) -> u8 {
    let Some(t) = world.town(town_id) else {
        return 4;
    };
    let at_war = !world.active_wars.is_empty();
    let faith_decadent = t
        .faith_id
        .and_then(|fid| world.faith(fid))
        .is_some_and(|f| f.clerical_decadence >= 30 || f.fervor <= 45);

    match kind {
        StoryArcKind::ExiledPretender => {
            if t.unrest >= 25 || at_war { 7 } else { 4 }
        }
        StoryArcKind::MasterDefection => {
            if t.unrest >= 20 || t.guild_strike_active { 7 } else { 5 }
        }
        StoryArcKind::BloodFeud => {
            if t.unrest >= 15 || at_war { 7 } else { 5 }
        }
        StoryArcKind::ProphetSchism => {
            if faith_decadent { 8 } else { 4 }
        }
        StoryArcKind::MerchantMonopolist => {
            if t.trade_trips_this_year > 0 || !t.trade_partners.is_empty() {
                7
            } else {
                4
            }
        }
        StoryArcKind::BorderWarden => {
            if at_war || t.is_border_fortress { 7 } else { 5 }
        }
        StoryArcKind::PeasantTribune => {
            if t.unrest >= 25 || t.food_price_bp >= 140 { 8 } else { 4 }
        }
        StoryArcKind::LostHeirloomQuest => 5,
    }
}

fn concrete_stage_narrative(
    world: &SimWorld,
    kind: StoryArcKind,
    stage: ArcStage,
    primary_actor: PersonId,
    secondary_actor: Option<PersonId>,
    town_id: TownId,
    target_town: Option<TownId>,
) -> String {
    let actor = person_full_name(world, primary_actor);
    let town = world
        .town(town_id)
        .map(|t| t.name.clone())
        .unwrap_or_else(|| "the settlement".to_string());
    let dest = target_town
        .and_then(|tt| world.town(tt).map(|t| t.name.clone()))
        .unwrap_or_else(|| "neighbouring courts".to_string());
    let rival = secondary_actor
        .map(|sid| person_full_name(world, sid))
        .unwrap_or_else(|| "a rival house".to_string());

    match (kind, stage) {
        (StoryArcKind::ExiledPretender, ArcStage::Seeded) => {
            format!(
                "{} began quietly pressing an ancestral claim on {} from sympathisers in {}.",
                actor, town, dest
            )
        }
        (StoryArcKind::ExiledPretender, ArcStage::Rising) => {
            format!(
                "{} won over disaffected notables in {}, openly challenging the standing rule.",
                actor, town
            )
        }
        (StoryArcKind::ExiledPretender, ArcStage::Climax) => {
            format!(
                "{}'s pretender faction reached a breaking point in {}, forcing the court to answer.",
                actor, town
            )
        }
        (StoryArcKind::MasterDefection, ArcStage::Seeded) => {
            format!(
                "Master artisan {} grew disillusioned with guild terms in {} and corresponded with {}.",
                actor, town, dest
            )
        }
        (StoryArcKind::MasterDefection, ArcStage::Rising) => {
            format!(
                "{} packed blueprints and apprentices in {}, weighing a formal defection to {}.",
                actor, town, dest
            )
        }
        (StoryArcKind::MasterDefection, ArcStage::Climax) => {
            format!(
                "Rival guildmasters in {} scrambled to retain {} before workshop secrets crossed to {}.",
                town, actor, dest
            )
        }
        (StoryArcKind::BloodFeud, ArcStage::Seeded) => {
            format!(
                "A bitter slight between {} and {} ignited a blood feud in {}.",
                actor, rival, town
            )
        }
        (StoryArcKind::BloodFeud, ArcStage::Rising) => {
            format!(
                "Retainers of {} and {} clashed in the streets of {}, drawing kin into the vendetta.",
                actor, rival, town
            )
        }
        (StoryArcKind::BloodFeud, ArcStage::Climax) => {
            format!(
                "The feud between {} and {} reached open confrontation in {}, demanding a final settlement.",
                actor, rival, town
            )
        }
        (StoryArcKind::ProphetSchism, ArcStage::Seeded) => {
            format!(
                "{} began preaching against clerical laxity in the squares of {}.",
                actor, town
            )
        }
        (StoryArcKind::ProphetSchism, ArcStage::Rising) => {
            format!(
                "Crowds from {} and {} gathered to hear {} demand a purer priesthood.",
                town, dest, actor
            )
        }
        (StoryArcKind::ProphetSchism, ArcStage::Climax) => {
            format!(
                "{}'s reformist sermons divided {}'s temple, forcing clergy to confront the movement.",
                actor, town
            )
        }
        (StoryArcKind::MerchantMonopolist, ArcStage::Seeded) => {
            format!(
                "Merchant {} started buying up staple contracts between {} and {}.",
                actor, town, dest
            )
        }
        (StoryArcKind::MerchantMonopolist, ArcStage::Rising) => {
            format!(
                "{}'s syndicate tightened its grip on warehouse tariffs and caravans out of {}.",
                actor, town
            )
        }
        (StoryArcKind::MerchantMonopolist, ArcStage::Climax) => {
            format!(
                "Rival traders in {} appealed to the council as {} moved to lock in a regional monopoly.",
                town, actor
            )
        }
        (StoryArcKind::BorderWarden, ArcStage::Seeded) => {
            format!(
                "{} took charge of scouting the approaches to {} against raiders from {}.",
                actor, town, dest
            )
        }
        (StoryArcKind::BorderWarden, ArcStage::Rising) => {
            format!(
                "{} drilled local levies and strengthened watch-posts guarding {}'s marches.",
                actor, town
            )
        }
        (StoryArcKind::BorderWarden, ArcStage::Climax) => {
            format!(
                "{} stood at the head of {}'s frontier defence as tensions peaked along the border.",
                actor, town
            )
        }
        (StoryArcKind::PeasantTribune, ArcStage::Seeded) => {
            format!(
                "{} voiced commoner grievances over rents and grain prices in {}.",
                actor, town
            )
        }
        (StoryArcKind::PeasantTribune, ArcStage::Rising) => {
            format!(
                "Farmers and labourers rallied behind {} in {}, demanding written customary rights.",
                actor, town
            )
        }
        (StoryArcKind::PeasantTribune, ArcStage::Climax) => {
            format!(
                "Tribune {} presented a formal charter of grievances to {}'s lords amid mounting unrest.",
                actor, town
            )
        }
        (StoryArcKind::LostHeirloomQuest, ArcStage::Seeded) => {
            format!(
                "{} uncovered old ledgers in {} pointing to a lost family heirloom near {}.",
                actor, town, dest
            )
        }
        (StoryArcKind::LostHeirloomQuest, ArcStage::Rising) => {
            format!(
                "{} followed rumoured witnesses from {} toward {} in pursuit of the heirloom.",
                actor, town, dest
            )
        }
        (StoryArcKind::LostHeirloomQuest, ArcStage::Climax) => {
            format!(
                "{} closed in on the missing heirloom tied to {}'s lineage.",
                actor, town
            )
        }
        (_, ArcStage::Resolved) => {
            format!("{} brought the {} in {} to a decisive conclusion.", actor, kind.label(), town)
        }
        (_, ArcStage::Failed) => {
            format!("{}'s {} in {} ended unfulfilled.", actor, kind.label(), town)
        }
    }
}

fn apply_arc_resolution(world: &mut SimWorld, idx: usize) {
    let (kind, title, actor, town_id, year) = {
        let Some(arc) = world.story_arcs.get(idx) else {
            return;
        };
        (
            arc.kind,
            arc.title.clone(),
            arc.primary_actor,
            arc.town_id,
            world.clock.year,
        )
    };

    let actor_name = person_full_name(world, actor);
    let town_name = world
        .town(town_id)
        .map(|t| t.name.clone())
        .unwrap_or_else(|| "the realm".to_string());

    // Apply concrete, non-gold-inventing world consequences and craft exact outcome text.
    let (category, outcome_text, raw_why) = match kind {
        StoryArcKind::ExiledPretender => {
            if let Some(p) = world.person_mut(actor) {
                if p.alive {
                    p.prestige = p.prestige.saturating_add(45);
                }
            }
            if let Some(t) = world.town_mut(town_id) {
                t.unrest = t.unrest.saturating_add(6).min(100);
            }
            (
                ChronicleCategory::Politics,
                format!(
                    "{} rallied loyalists behind the claim on {} (+45 prestige, +6 town unrest).",
                    actor_name, town_name
                ),
                format!(
                    "{} rallied loyalists behind the claim on {}, shaking the ruling court.",
                    actor_name, town_name
                ),
            )
        }
        StoryArcKind::MasterDefection => {
            if let Some(p) = world.person_mut(actor) {
                if p.alive {
                    p.prestige = p.prestige.saturating_add(35);
                }
            }
            if let Some(t) = world.town_mut(town_id) {
                t.development = t.development.saturating_add(2);
            }
            (
                ChronicleCategory::Economy,
                format!(
                    "Master {} negotiated improved guild privileges in {} (+35 prestige, +2 development).",
                    actor_name, town_name
                ),
                format!(
                    "Master artisan {} reshaped workshop loyalties around {}, advancing local craft mastery.",
                    actor_name, town_name
                ),
            )
        }
        StoryArcKind::BloodFeud => {
            if let Some(p) = world.person_mut(actor) {
                if p.alive {
                    p.prestige = p.prestige.saturating_add(30);
                }
            }
            if let Some(t) = world.town_mut(town_id) {
                t.unrest = t.unrest.saturating_sub(8);
            }
            (
                ChronicleCategory::Dynasty,
                format!(
                    "{} settled the blood feud in {} (+30 prestige, -8 town unrest).",
                    actor_name, town_name
                ),
                format!(
                    "The bitter feud led by {} in {} finally reached a reckoning, calming the streets.",
                    actor_name, town_name
                ),
            )
        }
        StoryArcKind::ProphetSchism => {
            if let Some(fid) = world.town(town_id).and_then(|t| t.faith_id) {
                if let Some(f) = world.faiths.get_mut(fid.index()) {
                    f.fervor = f.fervor.saturating_add(10).min(100);
                    f.clerical_decadence = f.clerical_decadence.saturating_sub(12);
                }
            }
            if let Some(p) = world.person_mut(actor) {
                if p.alive {
                    p.prestige = p.prestige.saturating_add(40);
                }
            }
            (
                ChronicleCategory::Faith,
                format!(
                    "{}'s reformist preaching renewed {}'s faith (+10 fervor, -12 decadence, +40 prestige).",
                    actor_name, town_name
                ),
                format!(
                    "{}'s fiery preaching in {} forced the priesthood to answer calls for reform.",
                    actor_name, town_name
                ),
            )
        }
        StoryArcKind::MerchantMonopolist => {
            if let Some(p) = world.person_mut(actor) {
                if p.alive {
                    p.prestige = p.prestige.saturating_add(35);
                }
            }
            if let Some(t) = world.town_mut(town_id) {
                t.development = t.development.saturating_add(2);
            }
            (
                ChronicleCategory::Economy,
                format!(
                    "{} consolidated staple trade contracts in {} (+35 prestige, +2 development).",
                    actor_name, town_name
                ),
                format!(
                    "{} cornered key staple contracts in {}, cementing a formidable guild syndicate.",
                    actor_name, town_name
                ),
            )
        }
        StoryArcKind::BorderWarden => {
            if let Some(p) = world.person_mut(actor) {
                if p.alive {
                    p.prestige = p.prestige.saturating_add(40);
                }
            }
            if let Some(t) = world.town_mut(town_id) {
                t.garrison_strength = t.garrison_strength.saturating_add(12);
                t.unrest = t.unrest.saturating_sub(6);
            }
            (
                ChronicleCategory::War,
                format!(
                    "{} fortified {}'s marches (+12 garrison, -6 unrest, +40 prestige).",
                    actor_name, town_name
                ),
                format!(
                    "{} fortified the marches around {}, earning renown as a steadfast warden.",
                    actor_name, town_name
                ),
            )
        }
        StoryArcKind::PeasantTribune => {
            if let Some(p) = world.person_mut(actor) {
                if p.alive {
                    p.prestige = p.prestige.saturating_add(30);
                }
            }
            if let Some(t) = world.town_mut(town_id) {
                t.unrest = t.unrest.saturating_sub(14);
                t.estate_share_bp = t.estate_share_bp.saturating_sub(400);
            }
            (
                ChronicleCategory::Politics,
                format!(
                    "Tribune {} won customary rights in {} (-14 unrest, -4% noble estate share, +30 prestige).",
                    actor_name, town_name
                ),
                format!(
                    "Tribune {} won customary concessions for the commoners of {}, easing rural grievances.",
                    actor_name, town_name
                ),
            )
        }
        StoryArcKind::LostHeirloomQuest => {
            if let Some(p) = world.person_mut(actor) {
                if p.alive {
                    p.prestige = p.prestige.saturating_add(45);
                }
            }
            (
                ChronicleCategory::Dynasty,
                format!(
                    "{} recovered a storied family heirloom tied to {} (+45 prestige).",
                    actor_name, town_name
                ),
                format!(
                    "{} recovered a storied family heirloom linked to {}, restoring ancestral honour.",
                    actor_name, town_name
                ),
            )
        }
    };

    if let Some(arc) = world.story_arcs.get_mut(idx) {
        arc.stage = ArcStage::Resolved;
        arc.progress = 100;
        arc.summary = outcome_text.clone();
        push_arc_log(arc, format!("Year {} (Resolved): {}", year, outcome_text));
    }

    // Push a notable personal memory with a crisp human-readable label (strictly capped <= 6).
    if let Some(p) = world.person_mut(actor) {
        if p.alive {
            let bank = p
                .memory_bank
                .get_or_insert_with(NotableMemoryBank::default);
            crate::narrative_db::push_notable_memory(
                bank,
                TimedMemory {
                    year,
                    group: MemoryGroup::Personal,
                    weight: 80,
                    tag: human_memory_tag_for_kind(kind).to_string(),
                    text: outcome_text,
                },
            );
        }
    }

    let formatted_why = crate::narrative_db::format_apophenia_why(world, category, raw_why);
    crate::chronicle::log_chronicle(
        world,
        category,
        true,
        format!("Story Concluded: {}", title),
        formatted_why,
        Some(town_id),
        world.town(town_id).map(|t| t.center),
        vec![actor],
        None,
    );
}

fn seed_organic_arcs(world: &mut SimWorld) {
    let year = world.clock.year;
    if year < MIN_ARC_SEED_YEAR || world.living_town_count() == 0 {
        return;
    }

    let cap = if year < 40 {
        MAX_ACTIVE_ARCS_EARLY
    } else {
        MAX_ACTIVE_ARCS_LATE
    };
    let active_count = world
        .story_arcs
        .iter()
        .filter(|a| is_active_stage(a.stage))
        .count();
    if active_count >= cap {
        return;
    }

    // Organic cadence: seed at most 1 new arc per year (~50% chance when below cap)
    // so stories unfold gradually across decades instead of flooding early years.
    if active_count > 0 && world.rng.gen_range_u32(0, 100) >= 50 {
        return;
    }

    // Rotate starting kind deterministically by year + RNG so all 8 kinds get fair representation.
    let start_offset = (year as usize + world.rng.gen_range_usize(8)) % 8;
    for step in 0..8 {
        let kind = StoryArcKind::ALL[(start_offset + step) % 8];
        if try_seed_kind(world, kind) {
            break;
        }
    }
}

fn try_seed_kind(world: &mut SimWorld, kind: StoryArcKind) -> bool {
    // Avoid stacking more than 2 concurrent arcs of the exact same kind.
    let same_kind_active = world
        .story_arcs
        .iter()
        .filter(|a| is_active_stage(a.stage) && a.kind == kind)
        .count();
    if same_kind_active >= 2 {
        return false;
    }

    let candidate = find_candidate_for_kind(world, kind);
    let Some((primary_actor, secondary_actor, town_id, target_town)) = candidate else {
        return false;
    };

    // Ensure actor is not already leading an active arc of the same kind.
    if world.story_arcs.iter().any(|a| {
        is_active_stage(a.stage)
            && a.kind == kind
            && (a.primary_actor == primary_actor || a.town_id == town_id)
    }) {
        return false;
    }

    let actor_name = person_full_name(world, primary_actor);
    let first_name = world
        .person(primary_actor)
        .map(|p| p.first_name.clone())
        .unwrap_or_else(|| "A Wanderer".to_string());
    let town_name = world
        .town(town_id)
        .map(|t| t.name.clone())
        .unwrap_or_else(|| "the frontier".to_string());

    let title = match kind {
        StoryArcKind::ExiledPretender => format!("The Pretender of {}", town_name),
        StoryArcKind::MasterDefection => format!("The Master's Departure from {}", town_name),
        StoryArcKind::BloodFeud => format!("The Blood Feud of {}", town_name),
        StoryArcKind::ProphetSchism => format!("The Prophet of {}", town_name),
        StoryArcKind::MerchantMonopolist => format!("The Syndicate of {}", town_name),
        StoryArcKind::BorderWarden => format!("The Warden of {}", town_name),
        StoryArcKind::PeasantTribune => format!("The Tribune of {}", town_name),
        StoryArcKind::LostHeirloomQuest => format!("{}'s Heirloom Quest", first_name),
    };

    let summary = concrete_stage_narrative(
        world,
        kind,
        ArcStage::Seeded,
        primary_actor,
        secondary_actor,
        town_id,
        target_town,
    );
    let id = world.story_arcs.len() as u32 + 1;
    let year = world.clock.year;
    let seed_beat = format!("Year {}: {}", year, summary);

    world.story_arcs.push(StoryArc {
        id,
        kind,
        stage: ArcStage::Seeded,
        title: title.clone(),
        primary_actor,
        secondary_actor,
        town_id,
        target_town,
        started_year: year,
        progress: 10,
        summary: summary.clone(),
        event_log: vec![seed_beat],
    });

    crate::narrative_db::record_stu_bit(world, STU_BIT_ARC_BASE + kind_index(kind));

    let raw_why = format!(
        "{} emerged at the center of a {} in {}: {}",
        actor_name,
        kind.label(),
        town_name,
        summary
    );
    let formatted_why =
        crate::narrative_db::format_apophenia_why(world, ChronicleCategory::Politics, raw_why);
    crate::chronicle::log_chronicle(
        world,
        ChronicleCategory::Politics,
        false,
        format!("New Story: {}", title),
        formatted_why,
        Some(town_id),
        world.town(town_id).map(|t| t.center),
        vec![primary_actor],
        None,
    );

    true
}

fn find_candidate_for_kind(
    world: &SimWorld,
    kind: StoryArcKind,
) -> Option<(PersonId, Option<PersonId>, TownId, Option<TownId>)> {
    // Scan living towns in deterministic order.
    let living_towns: Vec<TownId> = world
        .towns
        .iter()
        .filter(|t| t.alive && !t.residents.is_empty() && active_arc_count_for_town(world, t.id) < 2)
        .map(|t| t.id)
        .collect();
    if living_towns.is_empty() {
        return None;
    }

    for &tid in &living_towns {
        let Some(town) = world.town(tid) else {
            continue;
        };
        let partner = town
            .trade_partners
            .iter()
            .copied()
            .find(|&pt| world.town(pt).is_some_and(|t| t.alive))
            .or_else(|| {
                town.known_towns
                    .iter()
                    .copied()
                    .find(|&kt| kt != tid && world.town(kt).is_some_and(|t| t.alive))
            });

        match kind {
            StoryArcKind::ExiledPretender => {
                if let Some(&pid) = town.residents.iter().find(|&&rid| {
                    world.person(rid).is_some_and(|p| {
                        p.alive
                            && p.age >= 16
                            && (!p.claims.is_empty()
                                || p.exiled_from.is_some()
                                || matches!(
                                    p.role,
                                    SocialRole::LandedNoble { .. }
                                        | SocialRole::ImpoverishedGentry { .. }
                                ))
                    })
                }) {
                    return Some((pid, None, tid, partner));
                }
            }
            StoryArcKind::MasterDefection => {
                if let Some(&pid) = town.residents.iter().find(|&&rid| {
                    world.person(rid).is_some_and(|p| {
                        p.alive
                            && p.age >= 18
                            && matches!(
                                p.role,
                                SocialRole::Burgher {
                                    rank: BurgherRank::Master
                                        | BurgherRank::Guildmaster
                                        | BurgherRank::Patrician,
                                    ..
                                }
                            )
                    })
                }) {
                    return Some((pid, None, tid, partner));
                }
            }
            StoryArcKind::BloodFeud => {
                let mut primary: Option<PersonId> = None;
                let mut rival: Option<PersonId> = None;
                for &rid in &town.residents {
                    let Some(p) = world.person(rid) else {
                        continue;
                    };
                    if !p.alive || p.age < 16 {
                        continue;
                    }
                    if let Some((&other, _)) = p.relations.iter().find(|(&oid, &rk)| {
                        matches!(
                            rk,
                            RelationshipKind::Rival
                                | RelationshipKind::Nemesis
                                | RelationshipKind::SwornVengeance
                        ) && world.person(oid).is_some_and(|op| op.alive && op.age >= 16)
                    }) {
                        primary = Some(rid);
                        rival = Some(other);
                        break;
                    }
                }
                // Fallback: two adults from different houses in the same town.
                if primary.is_none() {
                    let adults: Vec<(PersonId, crate::id::HouseId)> = town
                        .residents
                        .iter()
                        .filter_map(|&rid| {
                            let p = world.person(rid)?;
                            if p.alive && p.age >= 18 {
                                Some((rid, p.house_id))
                            } else {
                                None
                            }
                        })
                        .take(12)
                        .collect();
                    if let Some(&(p1, h1)) = adults.first() {
                        if let Some(&(p2, _)) = adults.iter().find(|&&(_, h2)| h2 != h1) {
                            primary = Some(p1);
                            rival = Some(p2);
                        }
                    }
                }
                if let Some(p1) = primary {
                    return Some((p1, rival, tid, None));
                }
            }
            StoryArcKind::ProphetSchism => {
                if let Some(&pid) = town.residents.iter().find(|&&rid| {
                    world.person(rid).is_some_and(|p| {
                        p.alive && p.age >= 18 && matches!(p.role, SocialRole::Clergy { .. })
                    })
                }) {
                    return Some((pid, None, tid, partner));
                }
            }
            StoryArcKind::MerchantMonopolist => {
                if let Some(&pid) = town.residents.iter().find(|&&rid| {
                    world.person(rid).is_some_and(|p| {
                        p.alive
                            && p.age >= 18
                            && matches!(
                                p.role,
                                SocialRole::Burgher {
                                    craft: CraftKind::Merchant,
                                    ..
                                }
                            )
                    })
                }) {
                    return Some((pid, None, tid, partner));
                }
            }
            StoryArcKind::BorderWarden => {
                if let Some(&pid) = town.residents.iter().find(|&&rid| {
                    world.person(rid).is_some_and(|p| {
                        p.alive
                            && p.age >= 18
                            && (p.is_knight
                                || matches!(
                                    p.role,
                                    SocialRole::Ruler { .. } | SocialRole::LandedNoble { .. }
                                ))
                    })
                }) {
                    return Some((pid, None, tid, partner));
                }
            }
            StoryArcKind::PeasantTribune => {
                if let Some(&pid) = town.residents.iter().find(|&&rid| {
                    world.person(rid).is_some_and(|p| {
                        p.alive && p.age >= 18 && matches!(p.role, SocialRole::Commoner { .. })
                    })
                }) {
                    return Some((pid, None, tid, None));
                }
            }
            StoryArcKind::LostHeirloomQuest => {
                if let Some(&pid) = town.residents.iter().find(|&&rid| {
                    world.person(rid).is_some_and(|p| {
                        p.alive
                            && p.age >= 16
                            && (p.is_knight
                                || matches!(
                                    p.role,
                                    SocialRole::LandedNoble { .. }
                                        | SocialRole::Burgher { .. }
                                        | SocialRole::ImpoverishedGentry { .. }
                                ))
                    })
                }) {
                    return Some((pid, None, tid, partner));
                }
            }
        }
    }

    None
}

fn prune_old_archived_arcs(world: &mut SimWorld) {
    let archived = world
        .story_arcs
        .iter()
        .filter(|a| !is_active_stage(a.stage))
        .count();
    if archived <= MAX_ARCHIVED_ARCS {
        return;
    }
    let mut to_drop = archived - MAX_ARCHIVED_ARCS;
    world.story_arcs.retain(|a| {
        if !is_active_stage(a.stage) && to_drop > 0 {
            to_drop -= 1;
            false
        } else {
            true
        }
    });
}
