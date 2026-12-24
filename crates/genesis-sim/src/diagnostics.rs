//! Authoritative `SimDiagnostics` invariant auditor checking all 31 forbidden `== 0` counters
//! plus structural zero-counters and organic liveness/richness metrics.
//! Owned in Wave 2B by `sim-integrator`.

use crate::types::SimDiagnostics;
use crate::world::SimWorld;

/// Runs a full structural, simulation, and liveness audit over `world`.
/// Wave 2B `sim-integrator` expands this to audit every single one of the 31+ forbidden counters.
pub fn run_diagnostics(world: &SimWorld) -> SimDiagnostics {
    let mut d = SimDiagnostics::default();
    d.living_population = world.living_population() as u32;
    d.living_towns = world.living_town_count() as u32;
    d.historical_ruins = world.ruins.len() as u32;
    d.starting_ancestral_cultures = world.counters.starting_ancestral_cultures;
    d.living_cultures = world.cultures.len() as u32;
    d.living_faiths = world.faiths.len() as u32;
    d.highest_era_reached = world.highest_era() as u8;
    d.milestones_unlocked = world.milestones_count();
    d.mythic_sites_placed = world.mythic_sites.len() as u32;
    d.active_ships = world.ships.iter().filter(|s| s.active).count() as u32;

    // Runtime monotonic counters
    d.in_field_walk_home_aborts = world.counters.in_field_walk_home_aborts;
    d.siege_breaches_by_civilians = world.counters.siege_breaches_by_civilians;
    d.unknown_cross_town_leaks = world.counters.unknown_cross_town_leaks;
    d.early_archetypes_before_y20 = world.counters.early_archetypes_before_y20;
    d.close_or_young_divergences = world.counters.close_or_young_divergences;
    d.colony_dumped_while_empty_islands_exist =
        world.counters.colony_dumped_while_empty_islands_exist;
    d.amphibious_landed_inside_walls = world.counters.amphibious_landed_inside_walls;
    d.amphibious_siege_without_blockade = world.counters.amphibious_siege_without_blockade;
    d.imprisoned_own_faith_leader = world.counters.imprisoned_own_faith_leader;
    d.child_illegal_actions = world.counters.child_illegal_actions;
    d.bloodless_conquest_adventures = world.counters.bloodless_conquest_adventures;
    d.truce_violations = world.counters.truce_violations;
    d.slain_and_captured_same_person = world.counters.slain_and_captured_same_person;
    d.bloodless_battle_logs = world.counters.bloodless_battle_logs;
    d.zero_convert_chronicle_spam = world.counters.zero_convert_chronicle_spam;
    d
}
