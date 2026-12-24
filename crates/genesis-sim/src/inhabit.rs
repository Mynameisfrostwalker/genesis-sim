//! Inhabit Mode: Role Bar Classification, All 39 Targeted Click-Any-NPC Interactions with
//! Transparent Acceptance Math, Locked Commoner Career & Property Ladder, 5-Step Life Paths,
//! Dilemma Cards, Child Age-Gating (<16), Succession Handoff, and Unified `PlayerCommand` Dispatch.
//! Owned in Wave 2B by `sim-war-mystic`.

use crate::id::PersonId;
use crate::types::{
    CommandResult, InteractionOption, PlayerCommand, RoleBarKind, SocialRole,
};
use crate::world::SimWorld;

/// Daily inhabit checks: dilemma triggers, life-path step progression, and succession handoff checks.
pub fn step_day_inhabit(world: &mut SimWorld) {
    let _ = world;
}

/// Authoritative classifier for the Inhabit bottom action bar.
/// Strictly derived from `TitleGraph` & `SocialRole` so Archons, Mayors, High Priests,
/// and Vassal Kings ALWAYS receive `RoleBarKind::Ruler`, and children `< 16` receive `ChildLocked`.
pub fn classify_role_bar(world: &SimWorld, person_id: PersonId) -> RoleBarKind {
    let Some(p) = world.person(person_id) else {
        return RoleBarKind::CommonerBurgher;
    };
    if p.age < 16 {
        return RoleBarKind::ChildLocked;
    }
    if crate::titles::is_sitting_ruler(world, person_id)
        || matches!(p.role, SocialRole::Ruler { .. })
    {
        return RoleBarKind::Ruler;
    }
    match p.role {
        SocialRole::Child => RoleBarKind::ChildLocked,
        SocialRole::Ruler { .. } => RoleBarKind::Ruler,
        SocialRole::Clergy { .. } => RoleBarKind::Clergy,
        SocialRole::LandedNoble { .. } => RoleBarKind::Noble,
        SocialRole::Outcast { .. } => RoleBarKind::LandlessCamp,
        SocialRole::Burgher { .. }
        | SocialRole::Commoner { .. }
        | SocialRole::ImpoverishedGentry { .. } => RoleBarKind::CommonerBurgher,
    }
}

/// Returns all applicable targeted click-any-NPC interactions between `actor` and `target`
/// with explicit acceptance math, stress impact, hook availability, and child/prisoner gates.
pub fn get_targeted_interactions(
    world: &SimWorld,
    actor: PersonId,
    target: PersonId,
) -> Vec<InteractionOption> {
    let _ = (world, actor, target);
    Vec::new()
}

/// Unified command dispatcher for all player actions (God Mode, Inhabit Mode, Ruler Diplomacy/Laws,
/// World Creation, Watchlist Pins, and Auto-Slow settings).
pub fn execute_command(world: &mut SimWorld, cmd: PlayerCommand) -> CommandResult {
    match cmd {
        PlayerCommand::NewWorld {
            seed,
            preset,
            starting_camps,
        } => {
            *world = SimWorld::new(seed, preset, starting_camps);
            CommandResult::ok("Generated new world.")
        }
        PlayerCommand::SetAutoSlow { enabled, filter } => {
            world.auto_slow_enabled = enabled;
            world.auto_slow_filter = filter;
            CommandResult::ok("Updated Auto-Slow settings.")
        }
        PlayerCommand::DismissAutoSlowAlert => {
            world.auto_slow_alert = None;
            CommandResult::ok("Dismissed alert.")
        }
        PlayerCommand::AscendToGodMode => {
            if let Some(prev) = world.inhabited_person.take() {
                if let Some(p) = world.person_mut(prev) {
                    p.occupation_locked = false;
                }
            }
            CommandResult::ok("Ascended to God Mode.")
        }
        PlayerCommand::Inhabit(person_id) => {
            if !world.person(person_id).is_some_and(|p| p.alive) {
                return CommandResult::err("Cannot inhabit a deceased or unknown person.");
            }
            if let Some(prev) = world.inhabited_person {
                if let Some(p) = world.person_mut(prev) {
                    p.occupation_locked = false;
                }
            }
            world.inhabited_person = Some(person_id);
            if let Some(p) = world.person_mut(person_id) {
                p.occupation_locked = true;
            }
            CommandResult::ok(format!("Now inhabiting {}.", world.full_name(person_id)))
        }
        PlayerCommand::ToggleWatchPin(pin) => {
            if !world.watch_pins.remove(&pin) {
                world.watch_pins.insert(pin);
            }
            CommandResult::ok("Updated Watchlist pin.")
        }
        PlayerCommand::CastGodPower {
            power,
            tile,
            target_person,
            target_town,
        } => crate::god_mode::cast_god_power(world, power, tile, target_person, target_town),
        PlayerCommand::AnswerPrayer { prayer_id, accept } => {
            crate::god_mode::answer_prayer(world, prayer_id, accept)
        }
        _ => CommandResult::err("Command handler implemented in Wave 2B by sim-war-mystic."),
    }
}
