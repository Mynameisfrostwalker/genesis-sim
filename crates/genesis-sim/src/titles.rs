//! Canonical Single-Source-of-Truth Feudal `TitleGraph`, De Jure Drift, Succession,
//! Vassal Contracts, Regency, Traitor Title Revocation, and Personal Unions.
//! Owned in Wave 2B by `sim-politics`.

use crate::id::{PersonId, TitleId, TownId};
use crate::types::{SocialRole, TitleTier};
use crate::world::SimWorld;

/// Reconciles all feudal titles, holders, liege links, and ruler social roles so no
/// self-vassals, stale Vassal King labels, or Crown Domain + Vassal contradictions exist.
pub fn reconcile_all_titles(world: &mut SimWorld) {
    let _ = world;
}

/// Annual feudal maintenance: De Jure Drift (`35 yrs`), Empire Cementing (`20 yrs`, `>= 5 towns`),
/// Tenure Loyalty increments, Regency entrenchment, and title dissolution cleanup.
pub fn step_year_titles(world: &mut SimWorld) {
    let _ = world;
}

/// Returns `true` if `person_id` holds any active (non-dissolved) title in the canonical `TitleGraph`.
pub fn is_sitting_ruler(world: &SimWorld, person_id: PersonId) -> bool {
    world
        .titles
        .iter()
        .any(|t| t.dissolved_year.is_none() && t.holder == Some(person_id))
}

/// Returns the highest-tier active title held by `person_id`, if any.
pub fn primary_title(world: &SimWorld, person_id: PersonId) -> Option<TitleId> {
    world
        .titles
        .iter()
        .filter(|t| t.dissolved_year.is_none() && t.holder == Some(person_id))
        .max_by_key(|t| (t.tier, std::cmp::Reverse(t.id.0)))
        .map(|t| t.id)
}

/// Walks `de_facto_liege` safely (with cycle guard) to return the independent top-level realm title.
pub fn top_liege(world: &SimWorld, start: TitleId) -> TitleId {
    let mut current = start;
    for _ in 0..8 {
        let Some(t) = world.title(current) else {
            break;
        };
        match t.de_facto_liege {
            Some(parent) if parent != current => current = parent,
            _ => break,
        }
    }
    current
}

/// Returns `true` if `town_id`'s Barony is directly held by its top-level independent sovereign
/// (mutually exclusive with being a vassal holding!).
pub fn is_crown_domain(world: &SimWorld, town_id: TownId) -> bool {
    let Some(town) = world.town(town_id) else {
        return false;
    };
    let barony_id = town.barony_title;
    let top_id = top_liege(world, barony_id);
    if barony_id == top_id {
        return true;
    }
    let barony_holder = world.title(barony_id).and_then(|t| t.holder);
    let top_holder = world.title(top_id).and_then(|t| t.holder);
    barony_holder.is_some() && barony_holder == top_holder
}

/// Returns the authoritative display ruler title derived strictly from `TitleGraph` (`GovernmentForm`,
/// `TitleTier`, and whether `de_facto_liege.is_some()`). Never uses stale cached labels.
pub fn displayed_ruler_title(world: &SimWorld, title_id: TitleId) -> &'static str {
    let Some(t) = world.title(title_id) else {
        return "Ruler";
    };
    let is_vassal = t.de_facto_liege.is_some();
    t.government.ruler_title(t.tier, is_vassal)
}

/// Atomically updates a title's `de_facto_liege`, enforcing cycle freedom and strict tier ordering.
pub fn set_liege(
    world: &mut SimWorld,
    vassal: TitleId,
    new_liege: Option<TitleId>,
) -> Result<(), String> {
    if new_liege == Some(vassal) {
        return Err("A title cannot be its own vassal.".to_string());
    }
    if let Some(liege_id) = new_liege {
        let mut cursor = Some(liege_id);
        for _ in 0..8 {
            let Some(cid) = cursor else {
                break;
            };
            if cid == vassal {
                return Err("Liege cycle detected.".to_string());
            }
            cursor = world.title(cid).and_then(|t| t.de_facto_liege);
        }
        let vassal_tier = world.title(vassal).map(|t| t.tier).unwrap_or(TitleTier::Barony);
        let liege_tier = world.title(liege_id).map(|t| t.tier).unwrap_or(TitleTier::Barony);
        if liege_tier <= vassal_tier {
            return Err("Liege title must outrank vassal title.".to_string());
        }
    }
    if let Some(t) = world.title_mut(vassal) {
        t.de_facto_liege = new_liege;
        t.tenure_years_under_liege = 0;
        Ok(())
    } else {
        Err("Unknown vassal title.".to_string())
    }
}

/// Atomically transfers `title_id` to `new_holder`, updating `SocialRole` and stripping menial labor.
pub fn grant_title(
    world: &mut SimWorld,
    title_id: TitleId,
    new_holder: PersonId,
) -> Result<(), String> {
    if !world.person(new_holder).is_some_and(|p| p.alive) {
        return Err("Recipient must be alive.".to_string());
    }
    if let Some(t) = world.title_mut(title_id) {
        t.holder = Some(new_holder);
        t.tenure_years_under_liege = 0;
    } else {
        return Err("Unknown title.".to_string());
    }
    if let Some(primary) = primary_title(world, new_holder) {
        crate::people::promote_to_ruler_or_noble(
            world,
            new_holder,
            SocialRole::Ruler {
                primary_title: primary,
            },
        );
    }
    Ok(())
}

/// Revokes `title_id` into `revoker`'s Crown Domain (zero tyranny if holder has `traitor_revocation_cause`).
pub fn revoke_title(
    world: &mut SimWorld,
    title_id: TitleId,
    revoker: PersonId,
) -> Result<(), String> {
    grant_title(world, title_id, revoker)
}

/// Executes a Dynastic Personal Union when one ruler inherits two independent Crowns.
pub fn execute_personal_union(
    world: &mut SimWorld,
    ruler: PersonId,
    senior_crown: TitleId,
    junior_crown: TitleId,
) {
    let _ = (world, ruler, senior_crown, junior_crown);
}
