//! Closed-loop 15-commodity economy, conserved coin transfers, Sovereign Debt, Land Tenure,
//! and 6-tier Economy Breakdown with hard crisis ceilings.
//! Owned in Wave 2B by `sim-world`.

use crate::id::{PersonId, TownId};
use crate::world::SimWorld;

pub fn step_day_economy(world: &mut SimWorld) {
    let _ = world;
}

pub fn step_season_economy(world: &mut SimWorld) {
    let _ = world;
}

pub fn recompute_all_town_economies(world: &mut SimWorld) {
    let _ = world;
}

/// Transfers conserved coin between a person and a town treasury (`to_treasury = true` means person -> town).
pub fn transfer_person_town_gold(
    world: &mut SimWorld,
    person: PersonId,
    town: TownId,
    amount: u32,
    to_treasury: bool,
) -> u32 {
    let _ = (world, person, town, amount, to_treasury);
    0
}

/// Transfers conserved coin between two towns.
pub fn transfer_town_gold(world: &mut SimWorld, from: TownId, to: TownId, amount: u32) -> u32 {
    let _ = (world, from, to, amount);
    0
}
