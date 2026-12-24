//! Single-Source-of-Truth War & Truce Ledger, Pooled Multi-Town Levies, 3-Pillar Army Composition,
//! Unified 4 Army Gear Tiers, 2-Phase Clash -> Rout/Pursuit Battle Engine, and Ransom Economy.
//! Owned in Wave 2B by `sim-war-mystic`.

use crate::id::{PersonId, TitleId, TownId, WarId};
use crate::types::{WarOutcome, WarType};
use crate::world::SimWorld;

/// Per-phase army movement, field camp/foraging self-sufficiency, amphibious landings, and battles.
pub fn step_phase_armies(world: &mut SimWorld) {
    let _ = world;
}

/// Seasonal war score reconciliation, war exhaustion, AI peace offers, and truce expiration cleanup.
pub fn step_season_wars(world: &mut SimWorld) {
    let _ = world;
}

/// Returns `true` if `realm_a` and `realm_b` are currently fighting on opposing sides of an active war.
pub fn are_realms_at_war(world: &SimWorld, realm_a: TitleId, realm_b: TitleId) -> bool {
    world
        .active_wars
        .iter()
        .any(|w| w.is_opposing(realm_a, realm_b))
}

/// Returns `true` if `realm_a` and `realm_b` currently share an unexpired truce.
pub fn have_active_truce(world: &SimWorld, realm_a: TitleId, realm_b: TitleId) -> bool {
    let year = world.clock.year;
    world.truces.iter().any(|t| {
        t.expires_year > year
            && ((t.realm_a == realm_a && t.realm_b == realm_b)
                || (t.realm_a == realm_b && t.realm_b == realm_a))
    })
}

/// Canonical gate before starting or joining a war (enforces no truce overlap, no prisoner war
/// starters, no 12-yr rebel lockdown violation, and no self-wars).
pub fn can_start_or_join_war(
    world: &SimWorld,
    attacker: TitleId,
    defender: TitleId,
    war_type: WarType,
) -> Result<(), String> {
    let _ = war_type;
    if attacker == defender {
        return Err("A realm cannot declare war on itself.".to_string());
    }
    if are_realms_at_war(world, attacker, defender) {
        return Err("Realms are already at war.".to_string());
    }
    if have_active_truce(world, attacker, defender) {
        return Err("An active truce forbids war between these realms.".to_string());
    }
    if let Some(t) = world.title(attacker) {
        if let Some(until) = t.crushed_rebellion_until_year {
            if world.clock.year < until {
                return Err("Defeated rebels are locked down under garrison watch.".to_string());
            }
        }
    }
    Ok(())
}

/// Declares a canonical war, snapshots realm names, lifts conflicting truces if any, and raises levies.
pub fn declare_war(
    world: &mut SimWorld,
    attacker: TitleId,
    defender: TitleId,
    war_type: WarType,
    target_town: Option<TownId>,
    claimant_id: Option<PersonId>,
) -> Result<WarId, String> {
    can_start_or_join_war(world, attacker, defender, war_type)?;
    let _ = (target_town, claimant_id);
    Err("War declaration logic implemented in Wave 2B by sim-war-mystic.".to_string())
}

/// Atomically concludes `war_id`, applies peace terms, lifts all active sieges for the war,
/// disbands armies, writes a 12-year truce, and moves the war into `past_wars`.
pub fn end_war(world: &mut SimWorld, war_id: WarId, outcome: WarOutcome) {
    let _ = outcome;
    crate::siege::lift_sieges_for_war(world, war_id);
}
