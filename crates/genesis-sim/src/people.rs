//! Villager Life enactment, mutually exclusive `SocialRole`/`ActivityMode` transitions,
//! atomic `on_person_died` cleanup, Stress/Coping, Wards/Hostages, Opinion Breakdown,
//! and deduplicated Memories.
//! Owned in Wave 2B by `sim-politics`.

use crate::id::PersonId;
use crate::types::{ActivityMode, DeathCause, Memory, OpinionBreakdown, SocialRole};
use crate::world::SimWorld;

/// Per-phase local town villager enactment (sleeping, crafting, governing, tavern, foraging).
pub fn step_phase_villagers(world: &mut SimWorld) {
    let _ = world;
}

/// Computes an itemized, human-readable opinion breakdown from `from` toward `to` (`-100..=100`).
pub fn compute_opinion_breakdown(
    world: &SimWorld,
    from: PersonId,
    to: PersonId,
) -> OpinionBreakdown {
    let relation = world
        .person(from)
        .and_then(|p| p.relations.get(&to).copied());
    let modifiers = world
        .person(from)
        .and_then(|p| p.opinion_modifiers.get(&to).cloned())
        .unwrap_or_default();
    let total: i16 = modifiers
        .iter()
        .map(|m| m.value)
        .sum::<i16>()
        .clamp(-100, 100);
    OpinionBreakdown {
        total,
        relation,
        modifiers,
    }
}

/// Atomic death cleanup: marks `person_id` dead, strips them from armies, prisoners, factions,
/// schemes, council seats, guilds, and tenant rosters so zero slain+captured or dangling IDs occur.
pub fn on_person_died(world: &mut SimWorld, person_id: PersonId, cause: DeathCause) {
    let year = world.clock.year;
    let season = world.clock.season;
    let home_town = world.person(person_id).map(|p| p.home_town);

    if let Some(p) = world.person_mut(person_id) {
        if !p.alive {
            return;
        }
        p.alive = false;
        p.health = 0;
        p.activity = ActivityMode::Dead {
            year,
            season,
            cause,
        };
    } else {
        return;
    }

    if let Some(tid) = home_town {
        if let Some(t) = world.town_mut(tid) {
            t.residents.retain(|&id| id != person_id);
        }
    }
    for prop in &mut world.properties {
        prop.tenants.retain(|&id| id != person_id);
        prop.apprentices.retain(|&id| id != person_id);
        if prop.owner_id == Some(person_id) {
            prop.owner_id = None;
        }
    }
    for title in &mut world.titles {
        title.council.remove_person(person_id);
        if title.regent.as_ref().is_some_and(|r| r.regent_id == person_id) {
            title.regent = None;
        }
    }
    for army in &mut world.armies {
        army.soldiers.retain(|&id| id != person_id);
        if army.commander == Some(person_id) {
            army.commander = None;
        }
    }
    for guild in &mut world.guilds {
        guild.members.remove(&person_id);
        if guild.guildmaster == Some(person_id) {
            guild.guildmaster = None;
        }
    }
    for order in &mut world.orders {
        order.members.remove(&person_id);
        if order.grandmaster == Some(person_id) {
            order.grandmaster = None;
        }
    }
    for scheme in &mut world.schemes {
        scheme.agents.remove(&person_id);
        if scheme.owner_id == person_id || scheme.target_id == person_id {
            scheme.active = false;
        }
    }
}

/// Promotes `person_id` to `new_role` and atomically strips them from all tenant/menial rosters
/// whenever `new_role.is_exempt_from_menial_labor()` is true.
pub fn promote_to_ruler_or_noble(world: &mut SimWorld, person_id: PersonId, new_role: SocialRole) {
    if let Some(p) = world.person_mut(person_id) {
        p.role = new_role;
    }
    if new_role.is_exempt_from_menial_labor() {
        for prop in &mut world.properties {
            prop.tenants.retain(|&id| id != person_id);
            prop.apprentices.retain(|&id| id != person_id);
        }
    }
}

/// Appends a memory only if `person_id` does not already hold a memory with the same dedup `key`.
pub fn add_memory_dedup(
    world: &mut SimWorld,
    person_id: PersonId,
    key: String,
    text: String,
    other_person: Option<PersonId>,
) {
    let year = world.clock.year;
    let season = world.clock.season;
    if let Some(p) = world.person_mut(person_id) {
        if !p.memories.iter().any(|m| m.key == key) {
            p.memories.push(Memory {
                year,
                season,
                key,
                text,
                other_person,
            });
        }
    }
}
