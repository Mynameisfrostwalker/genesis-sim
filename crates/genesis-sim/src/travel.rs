//! Self-Sufficient Field Travelers (packed rations, field camps, wilderness foraging, foreign
//! town hospitality, zero walk-home aborts, zero water-walking), Skilled Refugee Brain Drain,
//! and True Exile Banishment.
//! Owned in Wave 2B by `sim-war-mystic`.

use crate::id::{PersonId, TownId};
use crate::types::{ActivityMode, OutcastKind, SocialRole};
use crate::world::SimWorld;

/// Per-phase movement and self-sufficiency tick for all `ActivityMode::InFieldMission`
/// and `ActivityMode::WildernessExile` people.
pub fn step_phase_travelers(world: &mut SimWorld) {
    let _ = world;
}

/// Banishes `person_id` from `from_town`: removes them from residents, properties, and council,
/// relocates them outside the town walls (`WildernessExile`), and records `exiled_from`.
pub fn banish_person(world: &mut SimWorld, person_id: PersonId, from_town: TownId) {
    let town_center = world.town(from_town).map(|t| t.center).unwrap_or((1, 1));
    if let Some(t) = world.town_mut(from_town) {
        t.residents.retain(|&id| id != person_id);
    }
    for prop in &mut world.properties {
        prop.tenants.retain(|&id| id != person_id);
        prop.apprentices.retain(|&id| id != person_id);
    }
    for title in &mut world.titles {
        title.council.remove_person(person_id);
    }
    let camp_x = town_center.0.saturating_add(8).min(world.width.saturating_sub(2));
    let camp_y = town_center.1.saturating_add(8).min(world.height.saturating_sub(2));
    if let Some(p) = world.person_mut(person_id) {
        p.exiled_from = Some(from_town);
        p.role = SocialRole::Outcast {
            kind: OutcastKind::Exile,
        };
        p.tile = (camp_x, camp_y);
        p.activity = ActivityMode::WildernessExile {
            banished_from: from_town,
            camp_tile: (camp_x, camp_y),
        };
    }
}
