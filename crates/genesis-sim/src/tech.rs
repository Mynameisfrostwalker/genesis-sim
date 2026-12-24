//! 27 Technologies across Eras I-IV, experiential discovery, trade-route diffusion,
//! Dark Age regression, single-source-of-truth EraRequirementCheck, and 4 Power Blocs / Ways of Life.
//! Owned in Wave 2B by `sim-world`.

use crate::id::TownId;
use crate::types::{Era, EraRequirementCheck};
use crate::world::SimWorld;

pub fn step_season_tech_and_blocs(world: &mut SimWorld) {
    let _ = world;
}

pub fn evaluate_era_requirements(world: &SimWorld, town_id: TownId) -> EraRequirementCheck {
    let era = world.town(town_id).map(|t| t.era).unwrap_or(Era::Era1);
    EraRequirementCheck {
        current_era: era,
        next_era: match era {
            Era::Era1 => Some(Era::Era2),
            Era::Era2 => Some(Era::Era3),
            Era::Era3 => Some(Era::Era4),
            Era::Era4 => None,
        },
        met_count: 0,
        total_count: 3,
        missing_clauses: if era == Era::Era4 {
            Vec::new()
        } else {
            vec!["era prerequisites".to_string()]
        },
    }
}
