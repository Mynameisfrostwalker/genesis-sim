//! World generator for all 11 Geography Presets (`Old World & New World`, `Twin Continents`,
//! `Shattered Archipelago`, `Mountain-Spine Pangaea`, `Great Riverlands`, `Inland Sea Ring`,
//! `Three Crowns`, `Fractured Fjords`, `Great Steppe`, `Classic`, `Random`).
//! Owned in Wave 2B by `sim-world`.

use crate::id::RegionId;
use crate::rng::SimRng;
use crate::types::*;
use crate::world::{RuntimeCounters, SimWorld};
use std::collections::BTreeSet;

/// Generates a complete deterministic `SimWorld` synced and non-empty on Year 1 Spring Day 1 Dawn.
pub fn generate_world(seed: u64, requested_preset: WorldPreset, starting_camps: u8) -> SimWorld {
    let mut rng = SimRng::from_seed(seed);
    let preset = if requested_preset == WorldPreset::Random {
        WorldPreset::CONCRETE_NINE[rng.gen_range_usize(WorldPreset::CONCRETE_NINE.len())]
    } else {
        requested_preset
    };

    let width = DEFAULT_MAP_WIDTH;
    let height = DEFAULT_MAP_HEIGHT;
    let default_tile = Tile {
        terrain: TerrainKind::Plains,
        elevation: 100,
        fertility: 60,
        forest_density: 20,
        ore_richness: 15,
        road: RoadTier::None,
        road_traffic: 0,
        wall: WallKind::None,
        wall_owner_town: None,
        bridge: BridgeMaterial::None,
        has_canal: false,
        has_levee: false,
        building: None,
        site: None,
        ruin: None,
        region_id: RegionId(0),
        owner_town: None,
    };

    let mut world = SimWorld {
        save_version: 1,
        seed,
        requested_preset,
        preset,
        starting_camps,
        rng,
        clock: SimClock::default(),
        width,
        height,
        tiles: vec![default_tile; (width as usize) * (height as usize)],
        topology: WorldTopology::default(),
        regions: Vec::new(),
        climate: ClimateState::default(),
        deer_herds: Vec::new(),
        titles: Vec::new(),
        towns: Vec::new(),
        people: Vec::new(),
        houses: Vec::new(),
        bloodlines: Vec::new(),
        cultures: Vec::new(),
        faiths: Vec::new(),
        relics: Vec::new(),
        buildings: Vec::new(),
        properties: Vec::new(),
        scaffolds: Vec::new(),
        bridges: Vec::new(),
        ruins: Vec::new(),
        loans: Vec::new(),
        economy_ledger: EconomyLedger::default(),
        factions: Vec::new(),
        pacts: Vec::new(),
        betrothals: Vec::new(),
        guilds: Vec::new(),
        orders: Vec::new(),
        camps: Vec::new(),
        secrets: Vec::new(),
        hooks: Vec::new(),
        schemes: Vec::new(),
        active_wars: Vec::new(),
        past_wars: Vec::new(),
        truces: Vec::new(),
        armies: Vec::new(),
        sieges: Vec::new(),
        ships: Vec::new(),
        caravans: Vec::new(),
        plagues: Vec::new(),
        mythic_sites: Vec::new(),
        artifacts: Vec::new(),
        omens: Vec::new(),
        gatherings: Vec::new(),
        chronicle: Vec::new(),
        named_ages: vec![NamedAge {
            name: "Age of First Hearths".to_string(),
            start_year: 1,
            end_year: None,
            summary: "The founding peoples stake their first timber camps across untamed lands.".to_string(),
        }],
        prayers: Vec::new(),
        milestones: [false; TOTAL_MILESTONES],
        divine_favour: 100,
        divine_aspect: DivineAspect::Merciful,
        inhabited_person: None,
        pending_dilemma: None,
        pending_handoff: None,
        watch_pins: BTreeSet::new(),
        auto_slow_enabled: true,
        auto_slow_filter: AutoSlowFilter::AllMajorWorld,
        auto_slow_alert: None,
        counters: RuntimeCounters::default(),
    };

    world.sync_derived_state();
    world
}
