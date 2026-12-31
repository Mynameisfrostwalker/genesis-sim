//! `genesis-sim`: 100% Pure, Deterministic, Headless Medieval Civilization & Villager Life Engine.
//!
//! Zero GPU, zero OS/windowing, zero `HashMap` iteration — WASM-viable and bit-exact across saves.

pub mod id;
pub mod rng;
pub mod types;
pub mod world;

// Wave 2B — sim-world modules
pub mod buildings;
pub mod climate;
pub mod demography;
pub mod economy;
pub mod tech;
pub mod topology;
pub mod trade;
pub mod worldgen;

// Wave 2B — sim-politics modules
pub mod culture_faith;
pub mod diplomacy;
pub mod intrigue;
pub mod people;
pub mod politics;
pub mod titles;

// Wave 2B — sim-war-mystic modules
pub mod chronicle;
pub mod god_mode;
pub mod inhabit;
pub mod maritime;
pub mod mystic;
pub mod plague;
pub mod siege;
pub mod travel;
pub mod war;

// Wave 2B — sim-integrator modules
pub mod diagnostics;
pub mod save;

// Wave 6 — Story Engine modules
pub mod arcs;
pub mod director;
pub mod narrative_db;
pub mod struggles;

pub use id::*;
pub use rng::SimRng;
pub use types::{
    CarryKind, MysticismMode, TownLockLedger, VisualScene, VisualSceneKind, WorldRules, WorldSize,
    *,
};
pub use world::{RuntimeCounters, SimWorld};
