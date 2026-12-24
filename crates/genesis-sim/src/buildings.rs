//! 3-tier building multiplicity, visible Scaffolds, 6 Great Works, Roads/Bridges,
//! ecological pressure, and urban decay into Historical Ruins.
//! Owned in Wave 2B by `sim-world`.

use crate::id::TownId;
use crate::types::GreatWorkKind;
use crate::world::SimWorld;

pub fn step_day_scaffolds(world: &mut SimWorld) {
    let _ = world;
}

pub fn step_season_buildings_and_works(world: &mut SimWorld) {
    let _ = world;
}

pub fn step_year_ecology_and_ruins(world: &mut SimWorld) {
    let _ = world;
}

pub fn start_great_work(world: &mut SimWorld, town: TownId, kind: GreatWorkKind) -> Result<(), String> {
    let _ = (world, town, kind);
    Ok(())
}
