//! World generator for all 11 Geography Presets (`Old World & New World`, `Twin Continents`,
//! `Shattered Archipelago`, `Mountain-Spine Pangaea`, `Great Riverlands`, `Inland Sea Ring`,
//! `Three Crowns`, `Fractured Fjords`, `Great Steppe`, `Classic`, `Random`),
//! parameterized across `WorldSize` (`Small 128x96`, `Standard 160x112`, `Grand 224x160`)
//! and `MysticismMode` (`Historical`, `Grounded`, `HighMythic`).
//! Owned in Wave 2B by `sim-world`.

use crate::id::*;
use crate::rng::SimRng;
use crate::types::*;
use crate::world::{RuntimeCounters, SimWorld};
use std::collections::{BTreeMap, BTreeSet};

const MALE_NAMES: &[&str] = &[
    "Aldric", "Bram", "Caelum", "Dorian", "Edric", "Fenris", "Garrick", "Halvor", "Ivar", "Jorik",
    "Kaelen", "Leoric", "Magnus", "Nolan", "Osric", "Perrin", "Quentin", "Rowan", "Soren",
    "Torvald", "Ulric", "Vance", "Wulfric", "Yorick", "Alaric", "Bastian", "Cedric", "Davin",
    "Eamon", "Faelan", "Gideon", "Harlan", "Isen", "Jareth", "Korin", "Lucan", "Marek", "Orin",
    "Ronan", "Tavin",
];

const FEMALE_NAMES: &[&str] = &[
    "Aeloria", "Brynna", "Celine", "Dahlia", "Elara", "Freya", "Gwendolyn", "Helena", "Isolde",
    "Jorunn", "Kira", "Lyra", "Maren", "Nadia", "Orla", "Petra", "Rhea", "Sigrid", "Talia",
    "Valeria", "Wren", "Ysolda", "Astrid", "Beatrix", "Clara", "Delia", "Evelyn", "Fiona",
    "Giselle", "Hilda", "Ingrid", "Linnea", "Maeve", "Nora", "Rowena", "Sylvia", "Thora", "Vera",
    "Wynne", "Zara",
];

const HOUSE_PREFIXES: &[&str] = &[
    "Ash", "Black", "Briar", "Cold", "Crow", "Dawn", "Deep", "Elder", "Fair", "Frost", "Gold",
    "Grey", "Hart", "Hawk", "High", "Iron", "Oak", "Red", "River", "Sea", "Silver", "Star",
    "Stone", "Storm", "Sun", "Thorn", "Vale", "West", "White", "Wolf",
];

const HOUSE_SUFFIXES: &[&str] = &[
    "borne", "brook", "crest", "croft", "fell", "field", "ford", "guard", "hall", "haven", "helm",
    "hold", "keep", "mark", "mere", "mont", "ridge", "shield", "spire", "stead", "vale", "ward",
    "watch", "water", "well", "wick", "wood", "worth",
];

const TOWN_PREFIXES: &[&str] = &[
    "Aehal", "Alder", "Amber", "Ash", "Barrow", "Black", "Brine", "Cald", "Cinder", "Cold",
    "Crag", "Crow", "Dawn", "Dra", "Dun", "East", "Elder", "Elms", "Ever", "Fair", "Falk",
    "Frost", "Gale", "Gold", "Gray", "Green", "Grim", "Hallow", "Hart", "High", "Iron", "Keld",
    "Lark", "Loch", "Mire", "Mist", "North", "Oak", "Oar", "Pine", "Red", "Rime", "River", "Salt",
    "Sea", "Silver", "Skye", "Sol", "South", "Star", "Stone", "Storm", "Sun", "Thorn", "Val",
    "Wave", "West", "White", "Wind", "Wolf",
];

const TOWN_SUFFIXES: &[&str] = &[
    "bay", "borough", "bridge", "brook", "burg", "cliff", "cove", "crest", "croft", "dale",
    "deep", "fell", "fen", "field", "fjord", "ford", "gate", "glen", "hall", "harbour", "haven",
    "heath", "hold", "holm", "keep", "landing", "mark", "mere", "moor", "mouth", "pass", "peak",
    "port", "reach", "ridge", "rock", "run", "shore", "spire", "stead", "ton", "vale", "watch",
    "water", "well", "wick", "wood",
];

const CULTURE_NAMES: &[&str] = &[
    "Valenfolk",
    "Keldari",
    "Oakhaven",
    "Solvani",
    "Thornish",
    "Mariner",
    "Steppekin",
    "Frostborn",
    "Riverkin",
    "Highborn",
    "Cragfolk",
    "Dawnlanders",
    "Ironblood",
    "Sunwalkers",
    "Mirefolk",
    "Waveborn",
];

/// Generates a complete deterministic `SimWorld` with default Grand Empire rules and explicit camp count.
pub fn generate_world(seed: u64, requested_preset: WorldPreset, starting_camps: u8) -> SimWorld {
    let rules = WorldRules {
        starting_camps: Some(starting_camps.clamp(1, 12)),
        ..WorldRules::default()
    };
    generate_world_with_rules(seed, requested_preset, rules)
}

/// Generates a complete deterministic `SimWorld` parameterized by `WorldRules`
/// (`WorldSize`, `MysticismMode`, optional `starting_camps`), synced on Year 1 Spring Day 1 Dawn.
pub fn generate_world_with_rules(
    seed: u64,
    requested_preset: WorldPreset,
    rules: WorldRules,
) -> SimWorld {
    let mut rng = SimRng::from_seed(seed);
    let preset = if requested_preset == WorldPreset::Random {
        WorldPreset::CONCRETE_NINE[rng.gen_range_usize(WorldPreset::CONCRETE_NINE.len())]
    } else {
        requested_preset
    };

    let (width, height) = rules.map_size.dimensions();
    let starting_camps = rules.resolved_starting_camps();
    let default_tile = Tile {
        terrain: TerrainKind::DeepOcean,
        elevation: 20,
        fertility: 0,
        forest_density: 0,
        ore_richness: 0,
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
        save_version: crate::save::SAVE_VERSION,
        seen_ages: BTreeSet::new(),
        first_alive_person: 0,
        first_active_ship: 0,
        first_active_army: 0,
        first_active_camp: 0,
        first_active_scheme: 0,
        first_active_faction: 0,
        town_anchors_cache: Vec::new(),
        field_traveler_cache: Vec::new(),
        field_cache_synced_day: None,
        seed,
        requested_preset,
        preset,
        rules,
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
        territory_owner: vec![None; (width as usize) * (height as usize)],
        discovered_terrains: BTreeSet::new(),
        road_wear: vec![0u8; (width as usize) * (height as usize)],
        active_scenes: Vec::new(),
        ambient_life: AmbientWorldLife::default(),
        wanderer_bands: Vec::new(),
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
        town_locks: TownLockLedger::default(),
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
            summary: "The founding peoples kindle their first hearths across untamed lands."
                .to_string(),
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
        landmarks: Vec::new(),
        seed_quirks: Vec::new(),
        tile_ecology: Vec::new(),
        town_edges: Vec::new(),
        director: HistoricalDirector::default(),
        story_arcs: Vec::new(),
        struggles: Vec::new(),
        historic_sites: Vec::new(),
        stu_tracker: StUSurpriseTracker::default(),
        diplomatic_plays: Vec::new(),
        trade_posts: Vec::new(),
        spy_networks: Vec::new(),
        domiciles: Vec::new(),
        milestone_records: Vec::new(),
        pinned_entities: BTreeSet::new(),
        timelapse_frames: Vec::new(),
        initial_year0_population: 0,
        total_births: 0,
        total_deaths: 0,
        external_spawns_after_y0: 0,
    };

    // 0. Roll 1-2 deterministic WorldSeedQuirks before terrain/resource polishing.
    roll_world_seed_quirks(&mut world);

    // 1. Sculpt terrain according to resolved preset scaled cleanly to (width, height).
    generate_terrain(&mut world, preset);

    // 2. Clean stray tiny puddles, paint beaches & coastal shallows, compute tile attributes & ecology.
    polish_coast_and_attributes(&mut world);

    // 3. Precompute topology before placing regions, sites, and starting towns.
    crate::topology::rebuild_topology(&mut world);

    // 4. Generate named geography-bound BiomeRegions covering the map.
    generate_biome_regions(&mut world);

    // 5. Place starting towns (>= 23 spacing, >= 2 ancestral cultures, Y1 D1 synced pop).
    spawn_starting_civilizations(&mut world);

    // 6. Place biome-matched Mythic Sites strictly gated by `rules.mysticism`
    //    (Historical spawns 0 supernatural sites; Grounded 6..8; HighMythic 9..12).
    if world.rules.mysticism.allows_mythic() {
        place_mythic_sites(&mut world);
    }

    // 6b. Place 6-10 WorldLandmarks (strictly never overlapping MythicSites, buildings, or walls).
    place_world_landmarks(&mut world);

    // 7. Spawn roaming Deer herds scaled to map area.
    spawn_deer_herds(&mut world);

    // 8. Initialize HistoricalDirector pacing & shuffled Black Swan shock deck.
    crate::director::init_director(&mut world);

    // 8b. Lock closed-population Year-0 conservation baseline (zero post-Y0 external spawns).
    world.initial_year0_population = world.people.iter().filter(|p| p.alive).count() as u32;
    world.total_births = 0;
    world.total_deaths = 0;
    world.external_spawns_after_y0 = 0;

    // 9. Final Tick-0 sync (topology, Gabriel town_edges, beachheads, titles, economy, milestones).
    world.sync_derived_state();

    // 9b. Guarantee exact Year-0 gold conservation baseline (circulating == net_minted, 0g drift).
    let (y0_circ, _) = crate::diagnostics::compute_world_gold_totals(&world);
    world.economy_ledger.total_minted_gold = y0_circ;
    world.economy_ledger.total_destroyed_gold = 0;
    world
}

// ============================================================================
// Deterministic 2D Gradient Noise + Quintic Fade + Ridged Multifractal
// ============================================================================

const GRADS_2D: [(f32, f32); 16] = [
    (1.0, 0.0),
    (0.9238795, 0.38268343),
    (0.70710677, 0.70710677),
    (0.38268343, 0.9238795),
    (0.0, 1.0),
    (-0.38268343, 0.9238795),
    (-0.70710677, 0.70710677),
    (-0.9238795, 0.38268343),
    (-1.0, 0.0),
    (-0.9238795, -0.38268343),
    (-0.70710677, -0.70710677),
    (-0.38268343, -0.9238795),
    (0.0, -1.0),
    (0.38268343, -0.9238795),
    (0.70710677, -0.70710677),
    (0.9238795, -0.38268343),
];

#[inline(always)]
fn hash_u64(mut x: u64) -> u64 {
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^ (x >> 31)
}

#[inline(always)]
fn quintic_fade(t: f32) -> f32 {
    t * t * t * (t * (t * 6.0 - 15.0) + 10.0)
}

#[inline(always)]
fn grad_dot(ix: i32, iy: i32, fx: f32, fy: f32, seed: u64) -> f32 {
    let key = (ix as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
        ^ (iy as u64).wrapping_mul(0xBF58_476D_1CE4_E5B9)
        ^ seed;
    let idx = (hash_u64(key) >> 60) as usize;
    let (gx, gy) = GRADS_2D[idx & 15];
    gx * fx + gy * fy
}

/// 2D Perlin-style gradient noise with C2-continuous quintic fade (`6t^5 - 15t^4 + 10t^3`),
/// returning values cleanly in `[-1.0, 1.0]`.
#[inline]
fn grad_noise(x: f32, y: f32, seed: u64) -> f32 {
    let ix = x.floor() as i32;
    let iy = y.floor() as i32;
    let fx = x - (ix as f32);
    let fy = y - (iy as f32);
    let u = quintic_fade(fx);
    let v = quintic_fade(fy);

    let n00 = grad_dot(ix, iy, fx, fy, seed);
    let n10 = grad_dot(ix + 1, iy, fx - 1.0, fy, seed);
    let n01 = grad_dot(ix, iy + 1, fx, fy - 1.0, seed);
    let n11 = grad_dot(ix + 1, iy + 1, fx - 1.0, fy - 1.0, seed);

    let top = n00 + (n10 - n00) * u;
    let bot = n01 + (n11 - n01) * u;
    ((top + (bot - top) * v) * std::f32::consts::SQRT_2).clamp(-1.0, 1.0)
}

#[inline]
fn grad_noise_01(x: f32, y: f32, seed: u64) -> f32 {
    (grad_noise(x, y, seed) * 0.5 + 0.5).clamp(0.0, 1.0)
}

#[inline]
fn size_octaves(size: WorldSize) -> u8 {
    match size {
        WorldSize::Small | WorldSize::Standard | WorldSize::Grand => 4,
        WorldSize::Vast => 5,
        WorldSize::Colossal | WorldSize::Titanic => 6,
    }
}

/// Multi-octave 2D gradient fBm over normalized `(0..1)` coordinates, automatically adding
/// 1-2 extra fine octaves on `Vast`/`Colossal`/`Titanic` maps.
fn fbm_octaves(nx: f32, ny: f32, seed: u64, octaves: u8) -> f32 {
    let mut fx = nx * 7.2;
    let mut fy = ny * 5.04;
    let mut amp = 0.52f32;
    let mut sum = 0.0f32;
    let mut norm = 0.0f32;
    let mut s = seed;
    for _ in 0..octaves {
        sum += grad_noise_01(fx, fy, s) * amp;
        norm += amp;
        fx *= 2.04;
        fy *= 2.04;
        amp *= 0.50;
        s = s.wrapping_add(0x9E37_79B9_7F4A_7C15);
    }
    (sum / norm.max(0.0001)).clamp(0.0, 1.0)
}

/// Ridged multifractal gradient noise (`1 - |grad_noise|`, squared/sharpened and weighted
/// across octaves) for continuous tectonic mountain chains instead of polka-dot blobs.
fn ridged_fbm(nx: f32, ny: f32, seed: u64, octaves: u8) -> f32 {
    let mut fx = nx * 8.4;
    let mut fy = ny * 5.88;
    let mut amp = 0.55f32;
    let mut weight = 1.0f32;
    let mut sum = 0.0f32;
    let mut norm = 0.0f32;
    let mut s = seed;
    for _ in 0..octaves {
        let mut sig = 1.0 - grad_noise(fx, fy, s).abs();
        sig = sig * sig * weight;
        weight = (sig * 1.65).clamp(0.18, 1.0);
        sum += sig * amp;
        norm += amp;
        fx *= 2.07;
        fy *= 2.07;
        amp *= 0.48;
        s = s.wrapping_add(0xBF58_476D_1CE4_E5B9);
    }
    (sum / norm.max(0.0001)).clamp(0.0, 1.0)
}

#[inline]
fn fbm(nx: f32, ny: f32, seed: u64) -> f32 {
    fbm_octaves(nx, ny, seed, 4)
}

// ============================================================================
// 5-Stage Realistic Worldgen: Tectonic Plates, Wind Climate, Whittaker Biomes,
// Priority-Flood Watershed Rivers, and Natural Mountain Passes
// ============================================================================

fn generate_terrain(world: &mut SimWorld, preset: WorldPreset) {
    let w_u = world.width as usize;
    let h_u = world.height as usize;
    let total = w_u * h_u;
    if total == 0 {
        return;
    }
    let w = world.width as f32;
    let h = world.height as f32;
    let octaves = size_octaves(world.rules.map_size);
    let seed_h = world.seed ^ 0x51A7_9001;
    let seed_m = world.seed ^ 0xA3C1_7743;
    let seed_t = world.seed ^ 0xF00D_CAFE;
    let seed_c = world.seed ^ 0x71CE_B103;
    let seed_p = world.seed ^ 0xC01A_55E5;

    // Seed-rotated macro-plate tectonic angles (varied per seed so mountain chains run along
    // sweeping natural arcs rather than fixed horizontal/vertical bands).
    let angle_a = ((hash_u64(world.seed ^ 0x1A2B_3C4D) & 0xFFFF) as f32 / 65535.0)
        * std::f32::consts::PI;
    let angle_b = angle_a + 1.05 + (((hash_u64(world.seed ^ 0x5E6F_7A8B) & 0xFF) as f32) / 255.0) * 0.85;
    let (cos_a, sin_a) = (angle_a.cos(), angle_a.sin());
    let (cos_b, sin_b) = (angle_b.cos(), angle_b.sin());
    let belt_off_a = (((hash_u64(world.seed ^ 0x3333_9999) & 0xFF) as f32) / 255.0 - 0.5) * 0.34;
    let belt_off_b = (((hash_u64(world.seed ^ 0x7777_1111) & 0xFF) as f32) / 255.0 - 0.5) * 0.42;

    #[inline]
    fn sample_continent_warp(
        nx: f32,
        ny: f32,
        vx: f32,
        vy: f32,
        n: f32,
        seed_h: u64,
        octaves: u8,
    ) -> (f32, f32, f32, f32, f32) {
        let fine_oct = octaves.min(4);
        let c_warp_x = (fbm_octaves(nx * 1.15 + 0.13, ny * 1.15 + 0.41, seed_h ^ 0x1111, fine_oct) - 0.5) * 26.0
            + (grad_noise_01(nx * 16.5 + 3.2, ny * 12.0 + 1.7, seed_h ^ 0x4444) - 0.5) * 9.0;
        let c_warp_y = (fbm_octaves(nx * 1.15 + 0.67, ny * 1.15 + 0.23, seed_h ^ 0x2222, fine_oct) - 0.5) * 20.0
            + (grad_noise_01(nx * 16.5 + 7.9, ny * 12.0 + 5.3, seed_h ^ 0x5555) - 0.5) * 7.5;
        let coast_rough = (n - 0.5) * 0.66
            + (fbm_octaves(nx * 2.1 + 0.09, ny * 2.1 + 0.61, seed_h ^ 0x3333, octaves) - 0.5) * 0.34;
        (vx + c_warp_x, vy + c_warp_y, c_warp_x, c_warp_y, coast_rough)
    }

    // Tectonic stress belt + ridged multifractal uplift (continuous Hills -> Mountain -> SnowPeak chains).
    let sample_tectonic_uplift = |nx: f32, ny: f32, inland_mask: f32| -> f32 {
        let w_x = grad_noise(nx * 3.4 + 1.3, ny * 2.6 + 2.7, seed_t ^ 0x1357) * 0.14;
        let w_y = grad_noise(nx * 3.4 + 6.1, ny * 2.6 + 0.9, seed_t ^ 0x2468) * 0.14;
        let px = (nx + w_x) - 0.5;
        let py = (ny + w_y) - 0.5;
        let u1 = px * cos_a - py * sin_a - belt_off_a;
        let u2 = px * cos_b - py * sin_b - belt_off_b;
        let belt1 = (-((u1 / 0.145) * (u1 / 0.145))).exp();
        let belt2 = (-((u2 / 0.125) * (u2 / 0.125))).exp() * 0.82;
        let stress = belt1.max(belt2);
        let ridge = ridged_fbm(nx + w_x * 0.65, ny + w_y * 0.65, seed_t ^ 0x9973, octaves);
        let secondary = ridged_fbm(nx * 1.65 + 0.41, ny * 1.65 + 0.29, seed_t ^ 0x5521, octaves.min(5));
        let chain = ridge * 0.72 + secondary * 0.28;
        let coastal_taper = ((inland_mask - 0.14) / 0.28).clamp(0.15, 1.0);
        // Strong continuous chains along stress belts, gentle rolling hills elsewhere
        (stress * chain * 0.64 + chain * chain * 0.14) * coastal_taper
    };

    // Pre-roll island centers for ShatteredArchipelago scaled cleanly from Small through Titanic
    // so every preset & map size retains substantial playable landmasses and viable inland cores!
    // Tuple: (ix, iy, inv_rad_sq, reach_sq, reach, rocky)
    let mut archipelago_islands: Vec<(f32, f32, f32, f32, f32, bool)> = Vec::new();
    if preset == WorldPreset::ShatteredArchipelago {
        let (min_isl, max_isl, isl_scale) = match world.rules.map_size {
            WorldSize::Small => (22u32, 28u32, 0.88f32),
            WorldSize::Standard => (27u32, 36u32, 1.05f32),
            WorldSize::Grand => (34u32, 47u32, 1.38f32),
            WorldSize::Vast => (48u32, 64u32, 2.45f32),
            WorldSize::Colossal => (64u32, 86u32, 4.35f32),
            WorldSize::Titanic => (76u32, 102u32, 7.60f32),
        };
        let target_count = world.rng.gen_range_u32(min_isl, max_isl) as usize;
        let anchor_zones_8: &[(f32, f32, f32, f32)] = &[
            (0.11, 0.25, 0.14, 0.34),
            (0.36, 0.50, 0.14, 0.34),
            (0.60, 0.74, 0.14, 0.34),
            (0.80, 0.90, 0.16, 0.36),
            (0.11, 0.25, 0.62, 0.84),
            (0.36, 0.50, 0.62, 0.84),
            (0.60, 0.74, 0.62, 0.84),
            (0.80, 0.90, 0.62, 0.84),
        ];
        let anchor_zones_12: &[(f32, f32, f32, f32)] = &[
            (0.10, 0.22, 0.12, 0.26),
            (0.34, 0.46, 0.12, 0.26),
            (0.56, 0.68, 0.12, 0.26),
            (0.78, 0.90, 0.12, 0.26),
            (0.12, 0.24, 0.43, 0.57),
            (0.35, 0.47, 0.43, 0.57),
            (0.55, 0.67, 0.43, 0.57),
            (0.76, 0.88, 0.43, 0.57),
            (0.10, 0.22, 0.74, 0.88),
            (0.34, 0.46, 0.74, 0.88),
            (0.56, 0.68, 0.74, 0.88),
            (0.78, 0.90, 0.74, 0.88),
        ];
        let zones = if matches!(
            world.rules.map_size,
            WorldSize::Vast | WorldSize::Colossal | WorldSize::Titanic
        ) {
            anchor_zones_12
        } else {
            anchor_zones_8
        };
        let mut raw_islands: Vec<(f32, f32, f32, bool)> = Vec::with_capacity(target_count);
        for &(x0, x1, y0, y1) in zones {
            let ix = (x0 + world.rng.gen_f32() * (x1 - x0)) * w;
            let iy = (y0 + world.rng.gen_f32() * (y1 - y0)) * h;
            let rad = (7.2 + world.rng.gen_f32() * 2.4) * isl_scale;
            raw_islands.push((ix, iy, rad, false));
        }
        let margin = (8.0 * isl_scale.sqrt()).round().clamp(8.0, 32.0) as u32;
        let sea_gap = 3.8 * isl_scale.sqrt();
        let max_x_rng = (world.width as u32).saturating_sub(margin).max(margin + 1);
        let max_y_rng = (world.height as u32).saturating_sub(margin).max(margin + 1);
        let minor_scale = isl_scale * 0.88;
        let mut attempts = 0;
        while raw_islands.len() < target_count && attempts < 2600 {
            attempts += 1;
            let ix = world.rng.gen_range_u32(margin, max_x_rng) as f32;
            let iy = world.rng.gen_range_u32(margin, max_y_rng) as f32;
            let rocky = raw_islands.len() % 4 == 3;
            let rad = if rocky {
                (3.2 + world.rng.gen_f32() * 2.1) * minor_scale
            } else {
                (4.6 + world.rng.gen_f32() * 3.4) * minor_scale
            };
            let ok = raw_islands.iter().all(|&(ox, oy, orad, _)| {
                let min_d = rad + orad + sea_gap;
                (ix - ox).powi(2) + (iy - oy).powi(2) >= min_d * min_d
            });
            if ok {
                raw_islands.push((ix, iy, rad, rocky));
            }
        }
        for (ix, iy, rad, rocky) in raw_islands {
            let reach = rad * 1.04 + 2.0;
            archipelago_islands.push((ix, iy, 1.0 / (rad * rad), reach * reach, reach, rocky));
        }
    }

    // ------------------------------------------------------------------------
    // Stage 1 & 2: Continuous Elevation Heightmap + Tectonic Mountain Chains
    // ------------------------------------------------------------------------
    // `elev[idx] <= 0.25` => Ocean; `> 0.25` => Land (`0.60..0.72` Hills, `0.72..0.86` Mountain, `>= 0.86` SnowPeak).
    let mut elev = vec![0.08f32; total];
    let mut row_islands: Vec<(f32, f32, f32, f32, bool)> = Vec::new();

    for y in 0..world.height {
        let fy = y as f32;
        let ny = fy / h;
        let vy = ny * 112.0;
        let y_edge = y.min(world.height - 1 - y);
        if y_edge < 3 {
            continue;
        }

        if preset == WorldPreset::ShatteredArchipelago {
            row_islands.clear();
            for &(ix, iy, inv_rad_sq, reach_sq, reach, rocky) in &archipelago_islands {
                let dy = (fy - iy).abs();
                if dy <= reach {
                    row_islands.push((ix, dy * dy, inv_rad_sq, reach_sq, rocky));
                }
            }
        }

        let row_off = (y as usize) * w_u;
        for x in 0..world.width {
            let x_edge = x.min(world.width - 1 - x);
            if x_edge < 3 {
                continue;
            }
            let fx = x as f32;
            let nx = fx / w;
            let vx = nx * 160.0;
            let idx = row_off + (x as usize);

            let e_val: f32 = match preset {
                WorldPreset::ShatteredArchipelago => {
                    let mut in_any_reach = false;
                    for &(ix, dy_sq, _, reach_sq, _) in &row_islands {
                        let dx = fx - ix;
                        if dx * dx + dy_sq <= reach_sq {
                            in_any_reach = true;
                            break;
                        }
                    }
                    if !in_any_reach {
                        0.08
                    } else {
                        let n = fbm_octaves(nx, ny, seed_h, octaves.min(5));
                        let mut best_val = -1.0f32;
                        let mut is_rocky = false;
                        for &(ix, dy_sq, inv_rad_sq, reach_sq, rocky) in &row_islands {
                            let dx = fx - ix;
                            let d2 = dx * dx + dy_sq;
                            if d2 <= reach_sq {
                                let v = 1.0 - d2 * inv_rad_sq + (n - 0.5) * 0.34;
                                if v > best_val {
                                    best_val = v;
                                    is_rocky = rocky;
                                }
                            }
                        }
                        if best_val <= 0.14 {
                            0.08
                        } else if is_rocky {
                            let r = ridged_fbm(nx * 1.4, ny * 1.4, seed_t, octaves.min(4));
                            (0.32 + best_val * 0.42 + r * 0.24).clamp(0.28, 0.96)
                        } else {
                            let detail = grad_noise_01(vx * 0.12, vy * 0.12, seed_t);
                            let base = 0.28 + best_val * 0.28 + detail * 0.10;
                            base.clamp(0.27, 0.70)
                        }
                    }
                }

                WorldPreset::FracturedFjordsNorth => {
                    let n = fbm_octaves(nx, ny, seed_h, octaves.min(5));
                    let cont_d = ((vx - 80.0) / 68.0).powi(2) + ((vy - 56.0) / 46.0).powi(2);
                    let fjord_wave = ((vx * 0.17 + n * 2.2).sin() * (vy * 0.06).cos()).abs();
                    let land_val = 1.0 - cont_d + (n - 0.5) * 0.55 - fjord_wave * 0.48;
                    if land_val <= 0.16 {
                        0.08
                    } else {
                        let uplift = sample_tectonic_uplift(nx, ny, land_val);
                        let north_boost = (0.55 - ny).max(0.0) * 0.22;
                        (0.29 + land_val.clamp(0.0, 1.0) * 0.26 + uplift * 0.78 + north_boost)
                            .clamp(0.27, 0.98)
                    }
                }

                WorldPreset::OldWorldAndNewWorld => {
                    let n = fbm_octaves(nx, ny, seed_h, octaves);
                    let (wx, wy, _, _, coast_rough) =
                        sample_continent_warp(nx, ny, vx, vy, n, seed_h, octaves);
                    let old_a = ((wx - 34.0) / 29.0).powi(2) + ((wy - 48.0) / 36.0).powi(2);
                    let old_b = ((wx - 44.0) / 22.0).powi(2) + ((wy - 74.0) / 26.0).powi(2);
                    let new_a = ((wx - 126.0) / 26.0).powi(2) + ((wy - 44.0) / 34.0).powi(2);
                    let new_b = ((wx - 119.0) / 22.0).powi(2) + ((wy - 76.0) / 28.0).powi(2);
                    let old_dist = old_a.min(old_b);
                    let new_dist = new_a.min(new_b);
                    let chan_x = vx + (n - 0.5) * 6.0;
                    let in_channel = (71.5..=91.5).contains(&chan_x);
                    let land_val = if in_channel {
                        -1.0
                    } else if chan_x < 71.5 {
                        1.0 - old_dist + coast_rough
                    } else {
                        1.0 - new_dist + coast_rough
                    };
                    if land_val <= 0.14 {
                        0.08
                    } else {
                        let uplift = sample_tectonic_uplift(nx, ny, land_val);
                        (0.28 + land_val.clamp(0.0, 1.1) * 0.22 + uplift).clamp(0.27, 0.99)
                    }
                }

                WorldPreset::TwinContinentsStrait => {
                    let n = fbm_octaves(nx, ny, seed_h, octaves);
                    let (wx, wy, _, _, coast_rough) =
                        sample_continent_warp(nx, ny, vx, vy, n, seed_h, octaves);
                    let west_a = ((wx - 33.0) / 29.5).powi(2) + ((wy - 44.0) / 36.5).powi(2);
                    let west_b = ((wx - 40.0) / 25.0).powi(2) + ((wy - 74.0) / 28.0).powi(2);
                    let pen_w = ((wx - 64.5) / 12.5).powi(2) + ((wy - 56.0) / 11.0).powi(2);

                    let east_a = ((wx - 127.0) / 29.5).powi(2) + ((wy - 44.0) / 36.5).powi(2);
                    let east_b = ((wx - 120.0) / 25.0).powi(2) + ((wy - 74.0) / 28.0).powi(2);
                    let pen_e = ((wx - 95.5) / 12.5).powi(2) + ((wy - 56.0) / 11.0).powi(2);

                    // Continuous N-to-S domain-warped navigable strait preventing N/S lobe fusion!
                    let detail = grad_noise_01(vx * 0.12, vy * 0.12, seed_t);
                    let strait_meander =
                        (fbm(0.52, ny * 1.55 + 0.19, seed_h ^ 0x8811) - 0.5) * 9.0
                            + ((ny * std::f32::consts::TAU).sin() * 2.2);
                    let strait_cx = 80.0 + strait_meander;
                    let pinch = ((vy - 56.0) / 18.0).powi(2).min(1.8);
                    let strait_hw = (3.8 + pinch * 5.8 + (detail - 0.5) * 1.6).max(3.0);
                    let dx_strait = vx - strait_cx;

                    let land_val = if dx_strait.abs() <= strait_hw {
                        -1.0
                    } else if dx_strait < 0.0 {
                        let taper = ((dx_strait.abs() - strait_hw) / 4.5).min(1.0);
                        let best_d = west_a.min(west_b).min(pen_w);
                        (1.0 - best_d + coast_rough * 0.90) * taper - (1.0 - taper) * 0.20
                    } else {
                        let taper = ((dx_strait.abs() - strait_hw) / 4.5).min(1.0);
                        let best_d = east_a.min(east_b).min(pen_e);
                        (1.0 - best_d + coast_rough * 0.90) * taper - (1.0 - taper) * 0.20
                    };
                    if land_val <= 0.14 {
                        0.08
                    } else {
                        let uplift = sample_tectonic_uplift(nx, ny, land_val);
                        (0.28 + land_val.clamp(0.0, 1.1) * 0.22 + uplift).clamp(0.27, 0.99)
                    }
                }

                WorldPreset::MountainSpinePangaea => {
                    let n = fbm_octaves(nx, ny, seed_h, octaves);
                    let (wx, wy, _, _, coast_rough) =
                        sample_continent_warp(nx, ny, vx, vy, n, seed_h, octaves);
                    let lobe_w = ((wx - 54.0) / 46.0).powi(2) + ((wy - 52.0) / 39.0).powi(2);
                    let lobe_e = ((wx - 108.0) / 44.0).powi(2) + ((wy - 60.0) / 38.0).powi(2);
                    let cont_d = lobe_w.min(lobe_e);
                    let land_val = 1.0 - cont_d + coast_rough * 0.85;
                    if land_val <= 0.14 {
                        0.08
                    } else {
                        // Organic warped tectonic mountain spine (zero horizontal ruler bars!).
                        let spine_warp = (fbm(0.47, ny * 1.45 + 0.31, seed_t ^ 0x51A1) - 0.5) * 18.0
                            + ((vy * 0.085 + belt_off_a * 4.0).sin() * 5.0);
                        let spine_x = 80.0 + spine_warp;
                        let dx_spine = (vx - spine_x).abs();
                        let spine_profile = (-((dx_spine / 7.8) * (dx_spine / 7.8))).exp();
                        let ridge = ridged_fbm(nx * 1.15, ny * 1.15, seed_t ^ 0x7777, octaves);
                        let saddle_mod = grad_noise_01(nx * 3.0 + 1.1, ny * 6.5 + 2.3, seed_p);
                        let spine_uplift = spine_profile * (0.42 + ridge * 0.44 - (1.0 - saddle_mod) * 0.10);
                        let side_uplift = sample_tectonic_uplift(nx, ny, land_val) * 0.48;
                        (0.28 + land_val.clamp(0.0, 1.0) * 0.20 + spine_uplift.max(side_uplift))
                            .clamp(0.27, 0.99)
                    }
                }

                WorldPreset::GreatRiverlandsDelta => {
                    let n = fbm_octaves(nx, ny, seed_h, octaves);
                    let (wx, wy, _, _, coast_rough) =
                        sample_continent_warp(nx, ny, vx, vy, n, seed_h, octaves);
                    let south_bay = ((wx - 82.0) / 38.0).powi(2) + ((wy - 108.0) / 22.0).powi(2);
                    let lobe_w = ((wx - 54.0) / 48.0).powi(2) + ((wy - 46.0) / 38.0).powi(2);
                    let lobe_e = ((wx - 108.0) / 46.0).powi(2) + ((wy - 52.0) / 38.0).powi(2);
                    let cont_d = lobe_w.min(lobe_e);
                    let land_val = 1.0 - cont_d + coast_rough * 0.78;
                    if land_val <= 0.12 || south_bay < 0.72 {
                        0.08
                    } else {
                        // Rim highlands in north/west/east funneling watershed rivers into central valley & south delta!
                        let rim_n = ((0.28 - ny).max(0.0) / 0.28).powi(2);
                        let rim_w = ((0.22 - nx).max(0.0) / 0.22).powi(2);
                        let rim_e = ((nx - 0.80).max(0.0) / 0.20).powi(2);
                        let rim = rim_n.max(rim_w * 0.85).max(rim_e * 0.75);
                        let ridge = ridged_fbm(nx, ny, seed_t, octaves);
                        let valley_dip = (1.0 - ((nx - 0.50).abs() / 0.34).min(1.0)) * ny * 0.12;
                        let rim_uplift = rim * (0.34 + ridge * 0.44);
                        (0.30 + land_val.clamp(0.0, 1.0) * 0.16 + rim_uplift - valley_dip)
                            .clamp(0.27, 0.96)
                    }
                }

                WorldPreset::InlandSeaRing => {
                    let n = fbm_octaves(nx, ny, seed_h, octaves);
                    let (_, _, c_warp_x, c_warp_y, coast_rough) =
                        sample_continent_warp(nx, ny, vx, vy, n, seed_h, octaves);
                    let rx = vx + c_warp_x * 0.72;
                    let ry = vy + c_warp_y * 0.72;
                    let lobe_warp =
                        (fbm(nx * 1.75 + 0.37, ny * 1.75 + 0.83, seed_h ^ 0x6666) - 0.5) * 0.28;
                    let outer_d = ((rx - 80.0) / 68.0).powi(2)
                        + ((ry - 56.0) / 47.0).powi(2)
                        + lobe_warp * 0.42;
                    let inner_d = ((rx - 80.0) / 26.5).powi(2)
                        + ((ry - 56.0) / 17.5).powi(2)
                        + lobe_warp * 0.65
                        + coast_rough * 0.42;

                    let west_cy = 53.5
                        + (fbm(nx * 1.6 + 0.21, 0.35, seed_h ^ 0x7711) - 0.5) * 16.0
                        + ((rx * 0.09).sin() * 4.2);
                    let west_flare = (((rx - 44.0) / 22.0).powi(2) * 2.2).min(3.6);
                    let west_hw = (3.4 + (n - 0.5) * 2.2 + west_flare).max(2.4);
                    let west_dy = (ry - west_cy).abs();
                    let in_west_strait = rx < 70.0 && west_dy <= west_hw;
                    let west_bank_dip = if rx < 72.0 && west_dy < west_hw + 3.5 {
                        (1.0 - ((west_dy - west_hw).max(0.0) / 3.5)) * 0.35
                    } else {
                        0.0
                    };

                    let east_cy = 58.5
                        + (fbm(nx * 1.6 + 0.73, 0.65, seed_h ^ 0x7722) - 0.5) * 16.0
                        + ((rx * 0.085 + 1.3).sin() * 4.2);
                    let east_flare = (((rx - 116.0) / 22.0).powi(2) * 2.2).min(3.6);
                    let east_hw = (3.4 + (n - 0.5) * 2.2 + east_flare).max(2.4);
                    let east_dy = (ry - east_cy).abs();
                    let in_east_strait = rx > 90.0 && east_dy <= east_hw;
                    let east_bank_dip = if rx > 88.0 && east_dy < east_hw + 3.5 {
                        (1.0 - ((east_dy - east_hw).max(0.0) / 3.5)) * 0.35
                    } else {
                        0.0
                    };

                    let ring_val = (1.0 - outer_d).min(inner_d - 0.90) + coast_rough * 0.62
                        - west_bank_dip
                        - east_bank_dip;
                    if in_west_strait || in_east_strait || ring_val <= 0.08 {
                        0.08
                    } else {
                        let uplift = sample_tectonic_uplift(nx, ny, ring_val + 0.30);
                        (0.28 + (ring_val + 0.25).clamp(0.0, 1.0) * 0.20 + uplift * 0.92)
                            .clamp(0.27, 0.98)
                    }
                }

                WorldPreset::ThreeCrowns => {
                    let n = fbm_octaves(nx, ny, seed_h, octaves);
                    let (wx, wy, _, _, coast_rough) =
                        sample_continent_warp(nx, ny, vx, vy, n, seed_h, octaves);
                    let nw = ((wx - 35.0) / 30.5).powi(2) + ((wy - 30.0) / 25.5).powi(2);
                    let ne = ((wx - 125.0) / 30.5).powi(2) + ((wy - 30.0) / 25.5).powi(2);
                    let south = ((wx - 80.0) / 36.5).powi(2) + ((wy - 86.0) / 23.5).powi(2);
                    let center_isl = ((wx - 80.0) / 12.0).powi(2) + ((wy - 53.0) / 10.0).powi(2);
                    let best_d = nw.min(ne).min(south).min(center_isl);
                    let land_val = 1.0 - best_d + coast_rough * 0.85;
                    if land_val <= 0.14 {
                        0.08
                    } else {
                        let uplift = sample_tectonic_uplift(nx, ny, land_val);
                        (0.28 + land_val.clamp(0.0, 1.1) * 0.22 + uplift).clamp(0.27, 0.99)
                    }
                }

                WorldPreset::GreatSteppeOasis => {
                    let n = fbm_octaves(nx, ny, seed_h, octaves);
                    let (wx, wy, _, _, coast_rough) =
                        sample_continent_warp(nx, ny, vx, vy, n, seed_h, octaves);
                    let lobe_w = ((wx - 56.0) / 48.0).powi(2) + ((wy - 54.0) / 40.0).powi(2);
                    let lobe_e = ((wx - 108.0) / 46.0).powi(2) + ((wy - 58.0) / 39.0).powi(2);
                    let cont_d = lobe_w.min(lobe_e);
                    let land_val = 1.0 - cont_d + coast_rough * 0.80;
                    if land_val <= 0.14 {
                        0.08
                    } else {
                        // Broad endorheic interior basin ringed by outer highlands & northern ranges
                        let basin_d = (((nx - 0.50) / 0.26).powi(2) + ((ny - 0.55) / 0.22).powi(2)).min(1.5);
                        let basin_dip = (1.0 - (basin_d / 1.1).min(1.0)) * 0.16;
                        let rim_n = ((0.26 - ny).max(0.0) / 0.26).powi(2) * 0.34;
                        let uplift = sample_tectonic_uplift(nx, ny, land_val) * (0.45 + 0.55 * basin_d.min(1.0));
                        (0.32 + land_val.clamp(0.0, 1.0) * 0.18 + uplift + rim_n - basin_dip)
                            .clamp(0.26, 0.97)
                    }
                }

                WorldPreset::Classic | WorldPreset::Random => {
                    let n = fbm_octaves(nx, ny, seed_h, octaves);
                    let (wx, wy, _, _, coast_rough) =
                        sample_continent_warp(nx, ny, vx, vy, n, seed_h, octaves);
                    let main_a = ((wx - 64.0) / 46.0).powi(2) + ((wy - 50.0) / 36.0).powi(2);
                    let main_b = ((wx - 94.0) / 36.0).powi(2) + ((wy - 66.0) / 32.0).powi(2);
                    let isl1 = ((wx - 138.0) / 12.0).powi(2) + ((wy - 32.0) / 10.5).powi(2);
                    let isl2 = ((wx - 136.0) / 13.0).powi(2) + ((wy - 80.0) / 11.5).powi(2);
                    let isl3 = ((wx - 22.0) / 11.0).powi(2) + ((wy - 86.0) / 9.5).powi(2);
                    let best_d = main_a.min(main_b).min(isl1).min(isl2).min(isl3);
                    let land_val = 1.0 - best_d + coast_rough;
                    if land_val <= 0.14 {
                        0.08
                    } else {
                        let uplift = sample_tectonic_uplift(nx, ny, land_val);
                        (0.28 + land_val.clamp(0.0, 1.1) * 0.22 + uplift).clamp(0.27, 0.99)
                    }
                }
            };
            elev[idx] = e_val;
        }
    }

    // ------------------------------------------------------------------------
    // Stage 3: O(W*H) Prevailing-Wind Rain-Shadow Moisture Sweep & Whittaker Biomes
    // ------------------------------------------------------------------------
    let (preset_temp_bias, preset_moist_bias) = match preset {
        WorldPreset::FracturedFjordsNorth => (-0.15f32, 0.04f32),
        WorldPreset::GreatSteppeOasis => (0.09f32, -0.15f32),
        WorldPreset::GreatRiverlandsDelta => (0.05f32, 0.13f32),
        WorldPreset::ShatteredArchipelago => (0.04f32, 0.08f32),
        WorldPreset::MountainSpinePangaea => (0.00f32, 0.00f32),
        _ => (0.00f32, 0.00f32),
    };

    let mut moist_map = vec![0.5f32; total];
    let step_decay = 0.0085 * (160.0 / w.max(64.0));

    for y in 0..h_u {
        let ny = (y as f32) / h;
        let row_off = y * w_u;
        let west_to_east = ny < 0.70;
        let mut air = 0.85f32;
        if west_to_east {
            for x in 0..w_u {
                let idx = row_off + x;
                let e = elev[idx];
                let wm = if e <= 0.25 {
                    air = (air + 0.09).min(1.0);
                    air
                } else if e >= 0.72 {
                    let rain = (air * 1.18).min(1.0);
                    air = (air * 0.62).max(0.05);
                    rain
                } else if e >= 0.60 {
                    let rain = (air * 1.06).min(1.0);
                    air = (air * 0.84).max(0.06);
                    rain
                } else {
                    let rain = air * 0.90;
                    air = (air - step_decay).max(0.06);
                    rain
                };
                moist_map[idx] = wm;
            }
        } else {
            for x in (0..w_u).rev() {
                let idx = row_off + x;
                let e = elev[idx];
                let wm = if e <= 0.25 {
                    air = (air + 0.09).min(1.0);
                    air
                } else if e >= 0.72 {
                    let rain = (air * 1.18).min(1.0);
                    air = (air * 0.62).max(0.05);
                    rain
                } else if e >= 0.60 {
                    let rain = (air * 1.06).min(1.0);
                    air = (air * 0.84).max(0.06);
                    rain
                } else {
                    let rain = air * 0.90;
                    air = (air - step_decay).max(0.06);
                    rain
                };
                moist_map[idx] = wm;
            }
        }
    }

    // Blend wind moisture with gradient noise and classify all 18 land biomes via Whittaker matrix.
    let clim_oct = octaves.min(4);
    for y in 0..world.height {
        let ny = (y as f32) / h;
        let row_off = (y as usize) * w_u;
        for x in 0..world.width {
            let idx = row_off + (x as usize);
            let e = elev[idx];
            if e <= 0.25 {
                let tile = &mut world.tiles[idx];
                tile.terrain = TerrainKind::DeepOcean;
                tile.elevation = (10.0 + (e / 0.25) * 14.0) as u8;
                continue;
            }

            let nx = (x as f32) / w;
            let noise_m = fbm_octaves(nx + 0.31, ny + 0.27, seed_m, clim_oct);
            let noise_t = fbm_octaves(nx + 0.73, ny + 0.19, seed_c, 3);
            let detail = grad_noise_01(nx * 22.0 + 4.1, ny * 16.0 + 1.9, seed_p);

            // Eastern New World in OldWorldAndNewWorld is warmer & wilder!
            let (nw_temp, nw_moist) =
                if preset == WorldPreset::OldWorldAndNewWorld && nx > 0.52 {
                    (0.11f32, 0.08f32)
                } else {
                    (0.0f32, 0.0f32)
                };

            let moist = (moist_map[idx] * 0.56 + noise_m * 0.44 + preset_moist_bias + nw_moist)
                .clamp(0.0, 1.0);
            moist_map[idx] = moist;

            let lapse = ((e - 0.25).max(0.0)) * 0.46;
            let temp = (0.07 + 0.86 * ny + (noise_t - 0.5) * 0.16 - lapse
                + preset_temp_bias
                + nw_temp)
                .clamp(0.0, 1.0);

            let terrain = classify_whittaker_biome(e, temp, moist, detail, preset, nx, ny);
            let tile = &mut world.tiles[idx];
            tile.terrain = terrain;
            tile.elevation = continuous_elevation_u8(terrain, e);
        }
    }

    // ------------------------------------------------------------------------
    // Stage 4: Priority-Flood Watershed Rivers, Deltas & Endorheic Oasis Lakes
    // ------------------------------------------------------------------------
    generate_watershed_rivers(world, preset, &elev, &moist_map);

    // ------------------------------------------------------------------------
    // Stage 5: Natural Mountain Passes (Warped Spine Cols + Connectivity + Cleanup)
    // ------------------------------------------------------------------------
    if preset == WorldPreset::MountainSpinePangaea {
        carve_mountain_spine_passes(world);
    }
    ensure_landmass_connectivity(world);
    demote_isolated_mountain_pass_freckles(world);
}

#[inline]
fn classify_whittaker_biome(
    e: f32,
    temp: f32,
    moist: f32,
    detail: f32,
    preset: WorldPreset,
    nx: f32,
    ny: f32,
) -> TerrainKind {
    // High-altitude chains: continuous Hills -> Mountain -> SnowPeak
    if e >= 0.86 || (e >= 0.80 && temp < 0.30) {
        return TerrainKind::SnowPeak;
    }
    if e >= 0.72 {
        return TerrainKind::Mountain;
    }
    if e >= 0.60 {
        return TerrainKind::Hills;
    }

    // GreatRiverlandsDelta marsh delta bias in southern basin
    if preset == WorldPreset::GreatRiverlandsDelta
        && ny > 0.64
        && (nx - 0.50).abs() < 0.25
        && e < 0.38
        && moist > 0.50
    {
        return TerrainKind::Marsh;
    }

    // Whittaker Climate Matrix unlocking all 18 land biomes across all continental presets
    if temp < 0.27 {
        if moist >= 0.45 {
            TerrainKind::Taiga
        } else {
            TerrainKind::Tundra
        }
    } else if temp < 0.44 {
        if e < 0.33 && moist >= 0.74 {
            TerrainKind::Marsh
        } else if moist >= 0.68 {
            TerrainKind::DenseDeepwoods
        } else if moist >= 0.52 {
            if temp < 0.36 {
                TerrainKind::Taiga
            } else {
                TerrainKind::Forest
            }
        } else if moist >= 0.33 {
            TerrainKind::Plains
        } else {
            TerrainKind::Steppe
        }
    } else if temp < 0.66 {
        if e < 0.34 && moist >= 0.70 {
            TerrainKind::Marsh
        } else if moist >= 0.72 {
            TerrainKind::DenseDeepwoods
        } else if moist >= 0.52 {
            TerrainKind::Forest
        } else if moist >= 0.36 {
            TerrainKind::Plains
        } else if moist >= 0.23 {
            TerrainKind::Steppe
        } else if e < 0.40 && detail > 0.68 {
            TerrainKind::SaltFlat
        } else {
            TerrainKind::Desert
        }
    } else {
        // Warm subtropical / tropical belt
        if e < 0.35 && moist >= 0.72 {
            TerrainKind::Marsh
        } else if moist >= 0.60 {
            TerrainKind::Jungle
        } else if moist >= 0.40 {
            TerrainKind::Savanna
        } else if moist >= 0.26 {
            TerrainKind::Steppe
        } else if e < 0.42 && detail > 0.64 {
            TerrainKind::SaltFlat
        } else {
            TerrainKind::Desert
        }
    }
}

#[inline]
fn continuous_elevation_u8(t: TerrainKind, e: f32) -> u8 {
    let clamped = e.clamp(0.0, 1.0);
    match t {
        TerrainKind::DeepOcean => (8.0 + (clamped / 0.25).min(1.0) * 16.0) as u8,
        TerrainKind::ShallowWater => 36,
        TerrainKind::River | TerrainKind::Lake => 48,
        TerrainKind::SnowPeak => {
            let frac = ((clamped - 0.80) / 0.20).clamp(0.0, 1.0);
            (235.0 + frac * 20.0).round().clamp(235.0, 255.0) as u8
        }
        TerrainKind::Mountain => {
            let frac = ((clamped - 0.72) / 0.14).clamp(0.0, 1.0);
            (196.0 + frac * 38.0).round().clamp(196.0, 234.0) as u8
        }
        TerrainKind::Hills => {
            let frac = ((clamped - 0.60) / 0.12).clamp(0.0, 1.0);
            (148.0 + frac * 44.0).round().clamp(148.0, 192.0) as u8
        }
        TerrainKind::MountainPass => 154,
        _ => {
            let frac = ((clamped - 0.25) / 0.35).clamp(0.0, 1.0);
            (62.0 + frac * 78.0).round().clamp(60.0, 144.0) as u8
        }
    }
}

/// Guarantees that every walkable land pocket on the same physical non-water continent is
/// connected by carving elevation^2-weighted `TerrainKind::MountainPass` saddles with graded
/// `Hills` valley approaches (`disconnected_same_landmass_towns == 0`).
fn ensure_landmass_connectivity(world: &mut SimWorld) {
    let w = world.width as usize;
    let h = world.height as usize;
    let total = w * h;
    if total == 0 {
        return;
    }

    #[inline]
    fn is_physical_land(t: TerrainKind) -> bool {
        !t.is_water()
    }

    #[inline]
    fn is_walkable_continent_tile(t: TerrainKind) -> bool {
        t.is_walkable_land()
    }

    // 1. Flood-fill physical continents (including Mountain & SnowPeak tiles)
    let mut phys_id = vec![0u16; total];
    let mut next_phys = 1u16;
    let mut queue: Vec<usize> = Vec::new();
    for idx in 0..total {
        if phys_id[idx] != 0 || !is_physical_land(world.tiles[idx].terrain) {
            continue;
        }
        let pid = next_phys;
        next_phys = next_phys.saturating_add(1);
        phys_id[idx] = pid;
        queue.clear();
        queue.push(idx);
        let mut head = 0usize;
        while head < queue.len() {
            let cur = queue[head];
            head += 1;
            let cx = cur % w;
            let cy = cur / w;
            let neighbors = [
                (cx.wrapping_sub(1), cy),
                (cx + 1, cy),
                (cx, cy.wrapping_sub(1)),
                (cx, cy + 1),
            ];
            for (nx, ny) in neighbors {
                if nx < w && ny < h {
                    let nidx = ny * w + nx;
                    if phys_id[nidx] == 0 && is_physical_land(world.tiles[nidx].terrain) {
                        phys_id[nidx] = pid;
                        queue.push(nidx);
                    }
                }
            }
        }
    }

    // 2. Iteratively merge any disconnected walkable components sharing a physical continent
    for _pass in 0..4 {
        let mut walk_id = vec![0u16; total];
        let mut next_walk = 1u16;
        let mut comp_phys: Vec<u16> = vec![0];
        let mut comp_tiles: Vec<Vec<(u16, u16)>> = vec![Vec::new()];

        for idx in 0..total {
            if walk_id[idx] != 0 || !is_walkable_continent_tile(world.tiles[idx].terrain) {
                continue;
            }
            let wid = next_walk;
            next_walk = next_walk.saturating_add(1);
            let pid = phys_id[idx];
            walk_id[idx] = wid;
            queue.clear();
            queue.push(idx);
            let mut tiles = Vec::new();
            let mut head = 0usize;
            while head < queue.len() {
                let cur = queue[head];
                head += 1;
                let cx = cur % w;
                let cy = cur / w;
                tiles.push((cx as u16, cy as u16));
                let neighbors = [
                    (cx.wrapping_sub(1), cy),
                    (cx + 1, cy),
                    (cx, cy.wrapping_sub(1)),
                    (cx, cy + 1),
                ];
                for (nx, ny) in neighbors {
                    if nx < w && ny < h {
                        let nidx = ny * w + nx;
                        if walk_id[nidx] == 0
                            && phys_id[nidx] == pid
                            && is_walkable_continent_tile(world.tiles[nidx].terrain)
                        {
                            walk_id[nidx] = wid;
                            queue.push(nidx);
                        }
                    }
                }
            }
            comp_phys.push(pid);
            comp_tiles.push(tiles);
        }

        // Group walkable components by physical continent (deterministic BTreeMap)
        let mut by_phys: BTreeMap<u16, Vec<usize>> = BTreeMap::new();
        #[allow(clippy::needless_range_loop)]
        for cid in 1..comp_tiles.len() {
            let pid = comp_phys[cid];
            if pid != 0 {
                by_phys.entry(pid).or_default().push(cid);
            }
        }

        let mut carved_any = false;
        for (_pid, mut cids) in by_phys {
            if cids.len() < 2 {
                continue;
            }
            cids.sort_by(|&a, &b| comp_tiles[b].len().cmp(&comp_tiles[a].len()).then_with(|| a.cmp(&b)));

            // Collect mountain-adjacent frontier tiles for a component (fallback to all tiles)
            let frontier_of = |world: &SimWorld, tiles: &[(u16, u16)]| -> Vec<(u16, u16)> {
                let mut f: Vec<(u16, u16)> = tiles
                    .iter()
                    .copied()
                    .filter(|&(tx, ty)| {
                        let x = tx as i32;
                        let y = ty as i32;
                        [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().any(|&(dx, dy)| {
                            world.in_bounds(x + dx, y + dy)
                                && world
                                    .tile((x + dx) as u16, (y + dy) as u16)
                                    .terrain
                                    .is_mountain()
                        })
                    })
                    .collect();
                if f.is_empty() {
                    f.extend_from_slice(tiles);
                }
                f
            };

            let mut main_frontier = frontier_of(world, &comp_tiles[cids[0]]);
            for &other_cid in &cids[1..] {
                // Tiny (< 16 tile) pockets trapped inside mountain peaks become solid Mountain
                // instead of carving artificial pass stripes across mountain ridges!
                if comp_tiles[other_cid].len() < 16 {
                    for &(tx, ty) in &comp_tiles[other_cid] {
                        let t = world.tile_mut(tx, ty);
                        t.terrain = TerrainKind::Mountain;
                        t.elevation = 215;
                    }
                    carved_any = true;
                    continue;
                }
                let other_frontier = frontier_of(world, &comp_tiles[other_cid]);
                type PassPair = (u32, (u16, u16), (u16, u16));
                let mut best_pair: Option<PassPair> = None;
                let step_a = (main_frontier.len() / 240).max(1);
                let step_b = (other_frontier.len() / 240).max(1);
                for &a in main_frontier.iter().step_by(step_a) {
                    for &b in other_frontier.iter().step_by(step_b) {
                        let dx = a.0.abs_diff(b.0) as u32;
                        let dy = a.1.abs_diff(b.1) as u32;
                        let d2 = dx * dx + dy * dy;
                        if best_pair.is_none_or(|(bd, _, _)| d2 < bd) {
                            best_pair = Some((d2, a, b));
                        }
                    }
                }
                if let Some((_, a, b)) = best_pair {
                    carve_mountain_pass_saddle(world, a, b);
                    carved_any = true;
                }
                main_frontier.extend(other_frontier);
            }
        }
        if !carved_any {
            break;
        }
    }
}

/// Replaces rigid horizontal ruler cuts on `MountainSpinePangaea` with 3 warped,
/// elevation-seeking natural mountain passes across the continental spine.
fn carve_mountain_spine_passes(world: &mut SimWorld) {
    let w = world.width;
    let h = world.height;
    let bands = [0.25f32, 0.50f32, 0.75f32];
    for (bi, &base_ny) in bands.iter().enumerate() {
        let jitter = (((hash_u64(world.seed ^ ((bi as u64 + 1) * 0x51A7)) & 0xFF) as f32) / 255.0
            - 0.5)
            * 0.10;
        let target_y = ((base_ny + jitter).clamp(0.16, 0.84) * (h as f32)) as u16;
        let y_lo = target_y.saturating_sub(6).max(5);
        let y_hi = (target_y + 6).min(h.saturating_sub(6));
        let x_mid = w / 2;
        let scan_span = (w / 5).max(16);
        let x_left = x_mid.saturating_sub(scan_span).max(5);
        let x_right = (x_mid + scan_span).min(w.saturating_sub(6));

        // Find the lowest-elevation natural saddle row in this latitude band
        type SpineRowCandidate = (u32, (u16, u16), (u16, u16));
        let mut best_row: Option<SpineRowCandidate> = None;
        for ry in y_lo..=y_hi {
            let mut west_anchor: Option<(u16, u16)> = None;
            let mut east_anchor: Option<(u16, u16)> = None;
            let mut ridge_score = 0u32;
            let mut mtn_count = 0u32;
            for rx in x_left..=x_right {
                let t = world.tile(rx, ry);
                if t.terrain.is_mountain() {
                    mtn_count += 1;
                    let e = t.elevation as u32;
                    ridge_score = ridge_score.saturating_add((e * e) / 32);
                } else if t.terrain.is_walkable_land() {
                    if mtn_count == 0 {
                        west_anchor = Some((rx, ry));
                    } else if east_anchor.is_none() {
                        east_anchor = Some((rx, ry));
                    }
                }
            }
            if mtn_count > 0 {
                if let (Some(wa), Some(ea)) = (west_anchor, east_anchor) {
                    if best_row.is_none_or(|(bs, _, _)| ridge_score < bs) {
                        best_row = Some((ridge_score, wa, ea));
                    }
                }
            }
        }
        if let Some((_, a, b)) = best_row {
            carve_mountain_pass_saddle(world, a, b);
        }
    }
}

/// Elevation^2-weighted diagonal-aware Dijkstra pass carver that follows natural ridge cols,
/// bridges diagonal steps cleanly for 4-connected foot travel, and grades `Hills` valley approaches
/// so passes never create abrupt `Plains -> MountainPass -> Mountain` cliffs.
fn carve_mountain_pass_saddle(world: &mut SimWorld, a: (u16, u16), b: (u16, u16)) {
    use std::cmp::Reverse;
    use std::collections::BinaryHeap;

    let pad = 48u16;
    let bx0 = a.0.min(b.0).saturating_sub(pad);
    let by0 = a.1.min(b.1).saturating_sub(pad);
    let bx1 = (a.0.max(b.0) + pad).min(world.width.saturating_sub(1));
    let by1 = (a.1.max(b.1) + pad).min(world.height.saturating_sub(1));
    let bw = (bx1 - bx0 + 1) as usize;
    let bh = (by1 - by0 + 1) as usize;
    let bn = bw * bh;
    if bn == 0 || bn > 400_000 {
        return;
    }
    let to_local = |x: u16, y: u16| -> usize { ((y - by0) as usize) * bw + ((x - bx0) as usize) };

    let mut dist = vec![u32::MAX; bn];
    let mut prev: Vec<Option<(u16, u16)>> = vec![None; bn];
    let mut heap: BinaryHeap<Reverse<(u32, u16, u16)>> = BinaryHeap::new();

    dist[to_local(a.0, a.1)] = 0;
    heap.push(Reverse((0, a.0, a.1)));

    const DIRS_8: [(i32, i32, u32); 8] = [
        (1, 0, 10),
        (-1, 0, 10),
        (0, 1, 10),
        (0, -1, 10),
        (1, 1, 14),
        (1, -1, 14),
        (-1, 1, 14),
        (-1, -1, 14),
    ];

    let mut found = false;
    while let Some(Reverse((d, x, y))) = heap.pop() {
        let idx = to_local(x, y);
        if d > dist[idx] {
            continue;
        }
        if (x, y) == b {
            found = true;
            break;
        }
        for &(ox, oy, dir_mult) in &DIRS_8 {
            let nx = x as i32 + ox;
            let ny = y as i32 + oy;
            if nx < bx0 as i32 || ny < by0 as i32 || nx > bx1 as i32 || ny > by1 as i32 {
                continue;
            }
            let (ux, uy) = (nx as u16, ny as u16);
            if ox != 0 && oy != 0 {
                let c1_water = world.tile(ux, y).terrain.is_water();
                let c2_water = world.tile(x, uy).terrain.is_water();
                if c1_water && c2_water {
                    continue;
                }
            }
            let tile = world.tile(ux, uy);
            let terrain = tile.terrain;
            if !terrain.is_mountain() && !crate::topology::is_passable_on_foot(world, ux, uy) {
                continue;
            }
            // Elevation^2 weighting seeks natural low cols & avoids SnowPeak summits!
            let e = tile.elevation as u32;
            let base_step = if terrain.is_mountain() {
                (e * e) / 20 + 60
            } else if matches!(terrain, TerrainKind::Hills | TerrainKind::MountainPass) {
                (e * e) / 80 + 12
            } else {
                8
            };
            let step = (base_step * dir_mult) / 10;
            let nd = d.saturating_add(step);
            let nidx = to_local(ux, uy);
            if nd < dist[nidx] {
                dist[nidx] = nd;
                prev[nidx] = Some((x, y));
                heap.push(Reverse((nd, ux, uy)));
            }
        }
    }

    if found {
        let mut carved_passes: Vec<(u16, u16)> = Vec::new();
        let mut cur = b;
        for _ in 0..bn {
            let p_opt = prev[to_local(cur.0, cur.1)];
            if world.tile(cur.0, cur.1).terrain.is_mountain() {
                let tile = world.tile_mut(cur.0, cur.1);
                tile.terrain = TerrainKind::MountainPass;
                tile.elevation = 152;
                carved_passes.push(cur);
            }
            if cur == a {
                break;
            }
            let Some(p) = p_opt else {
                break;
            };
            // Diagonal-aware 4-connected bridge: never pick a water corner!
            if cur.0 != p.0 && cur.1 != p.1 {
                let c1 = (cur.0, p.1);
                let c2 = (p.0, cur.1);
                let t1 = world.tile(c1.0, c1.1);
                let t2 = world.tile(c2.0, c2.1);
                let w1 = t1.terrain.is_walkable_land();
                let w2 = t2.terrain.is_walkable_land();
                if !w1 && !w2 {
                    let bridge = if t1.terrain.is_mountain() && t2.terrain.is_mountain() {
                        if t1.elevation <= t2.elevation { c1 } else { c2 }
                    } else if t1.terrain.is_mountain() {
                        c1
                    } else {
                        c2
                    };
                    if world.tile(bridge.0, bridge.1).terrain.is_mountain() {
                        let tile = world.tile_mut(bridge.0, bridge.1);
                        tile.terrain = TerrainKind::MountainPass;
                        tile.elevation = 154;
                        carved_passes.push(bridge);
                    }
                }
            }
            cur = p;
        }

        // Graded Hills valley approaches & SnowPeak step-down around carved pass cols
        for &(px, py) in &carved_passes {
            for dy in -1i32..=1 {
                for dx in -1i32..=1 {
                    if dx == 0 && dy == 0 {
                        continue;
                    }
                    let nx = px as i32 + dx;
                    let ny = py as i32 + dy;
                    if !world.in_bounds(nx, ny) {
                        continue;
                    }
                    let (ux, uy) = (nx as u16, ny as u16);
                    let t = world.tile_mut(ux, uy);
                    if t.terrain == TerrainKind::SnowPeak {
                        t.terrain = TerrainKind::Mountain;
                        t.elevation = t.elevation.min(218);
                    } else if t.terrain.is_walkable_land()
                        && !matches!(t.terrain, TerrainKind::Hills | TerrainKind::MountainPass)
                    {
                        t.terrain = TerrainKind::Hills;
                        t.elevation = t.elevation.clamp(148, 166);
                    }
                }
            }
        }
    }
}

/// Demotes isolated 1-tile `MountainPass` freckles surrounded by plains/lowlands to `Hills`.
fn demote_isolated_mountain_pass_freckles(world: &mut SimWorld) {
    let w = world.width as usize;
    let h = world.height as usize;
    let mut to_demote: Vec<(u16, u16)> = Vec::new();
    for y in 1..h.saturating_sub(1) {
        for x in 1..w.saturating_sub(1) {
            let idx = y * w + x;
            if world.tiles[idx].terrain != TerrainKind::MountainPass {
                continue;
            }
            let mut mtn_n = 0u8;
            let mut pass_n = 0u8;
            for dy in -1i32..=1 {
                for dx in -1i32..=1 {
                    if dx == 0 && dy == 0 {
                        continue;
                    }
                    let nt = world.tiles[((y as i32 + dy) as usize) * w + ((x as i32 + dx) as usize)]
                        .terrain;
                    if nt.is_mountain() {
                        mtn_n += 1;
                    } else if nt == TerrainKind::MountainPass {
                        pass_n += 1;
                    }
                }
            }
            if mtn_n == 0 || (mtn_n == 1 && pass_n == 0) {
                to_demote.push((x as u16, y as u16));
            }
        }
    }
    for (x, y) in to_demote {
        let t = world.tile_mut(x, y);
        t.terrain = TerrainKind::Hills;
        t.elevation = t.elevation.clamp(150, 172);
    }
}

/// O(N) 1024-bucket Priority-Flood watershed river & delta generator:
/// fills depressions, routes rainfall + snowmelt downhill from rainy highlands & `SnowPeak`
/// headwaters into widening lowland rivers & deltas, paints continuous `dist = 1`
/// `FertileFloodplain` banks, and forms genuine arid endorheic lakes on `GreatSteppeOasis`.
fn generate_watershed_rivers(
    world: &mut SimWorld,
    preset: WorldPreset,
    elev: &[f32],
    moist: &[f32],
) {
    if preset == WorldPreset::ShatteredArchipelago && world.width < 512 {
        return;
    }
    let w = world.width as usize;
    let h = world.height as usize;
    let n = w * h;
    if n == 0 {
        return;
    }

    const NUM_BUCKETS: usize = 1024;
    let mut buckets: Vec<Vec<usize>> = (0..NUM_BUCKETS).map(|_| Vec::new()).collect();
    let mut visited = vec![false; n];
    let mut flow_dir = vec![usize::MAX; n];
    let mut order: Vec<usize> = Vec::with_capacity(n);

    // Quantize elevation to 0..1023
    let mut elev_q = vec![0u16; n];
    for i in 0..n {
        elev_q[i] = (elev[i].clamp(0.0, 1.0) * 1023.0).round() as u16;
    }

    // Seed all ocean tiles into Priority-Flood buckets
    for i in 0..n {
        if elev[i] <= 0.25 {
            visited[i] = true;
            buckets[elev_q[i] as usize].push(i);
        }
    }

    // On GreatSteppeOasis, seed 2 genuine interior arid depression sinks so rivers drain into
    // real endorheic oasis lakes instead of only flowing to the outer oceans!
    let mut endorheic_sinks: Vec<usize> = Vec::new();
    if preset == WorldPreset::GreatSteppeOasis {
        let sink_zones = [(0.34f32, 0.48f32, 0.36f32, 0.64f32), (0.54f32, 0.68f32, 0.38f32, 0.66f32)];
        let step = (w / 160).max(1);
        for &(x0, x1, y0, y1) in &sink_zones {
            let ix0 = ((x0 * w as f32) as usize).max(4);
            let ix1 = ((x1 * w as f32) as usize).min(w.saturating_sub(5));
            let iy0 = ((y0 * h as f32) as usize).max(4);
            let iy1 = ((y1 * h as f32) as usize).min(h.saturating_sub(5));
            let mut best: Option<(u16, usize)> = None;
            let mut y = iy0;
            while y < iy1 {
                let mut x = ix0;
                while x < ix1 {
                    let idx = y * w + x;
                    if elev[idx] > 0.25 && elev[idx] < 0.56 {
                        let eq = elev_q[idx];
                        if best.is_none_or(|(be, _)| eq < be) {
                            best = Some((eq, idx));
                        }
                    }
                    x += step;
                }
                y += step;
            }
            if let Some((_, sidx)) = best {
                visited[sidx] = true;
                buckets[0].push(sidx);
                endorheic_sinks.push(sidx);
            }
        }
    }

    // O(N) Bucketed Priority-Flood: builds acyclic downhill drainage tree + topological order
    let mut min_b = 0usize;
    while min_b < NUM_BUCKETS {
        while let Some(cur) = buckets[min_b].pop() {
            order.push(cur);
            let cx = cur % w;
            let cy = cur / w;
            let cur_b = min_b as u16;
            let neighbors = [
                (cx.wrapping_sub(1), cy),
                (cx + 1, cy),
                (cx, cy.wrapping_sub(1)),
                (cx, cy + 1),
            ];
            for (nx, ny) in neighbors {
                if nx < w && ny < h {
                    let nidx = ny * w + nx;
                    if !visited[nidx] {
                        visited[nidx] = true;
                        flow_dir[nidx] = cur;
                        let nb = elev_q[nidx].max(cur_b) as usize;
                        buckets[nb].push(nidx);
                    }
                }
            }
        }
        min_b += 1;
    }

    // Reverse topological flow accumulation weighted by rainfall & highland/SnowPeak snowmelt
    let mut acc = vec![0u32; n];
    for i in 0..n {
        if elev[i] > 0.25 {
            let m = moist[i];
            let t = world.tiles[i].terrain;
            acc[i] = match t {
                TerrainKind::SnowPeak => ((m * 10.0) as u32) + 8,
                TerrainKind::Mountain => ((m * 8.0) as u32) + 5,
                TerrainKind::Hills => ((m * 6.0) as u32) + 3,
                _ => ((m * 4.0) as u32) + 1,
            };
        }
    }
    for &u in order.iter().rev() {
        let p = flow_dir[u];
        if p != usize::MAX && elev[u] > 0.25 {
            acc[p] = acc[p].saturating_add(acc[u]);
        }
    }

    // Thresholds scaled cleanly with map area & preset so major watershed rivers emerge from
    // highland valleys without severing continental foothill aprons into fragmented landmasses.
    let area = n as u32;
    let base_thresh = match preset {
        WorldPreset::GreatRiverlandsDelta => (area / 110).max(180),
        WorldPreset::ShatteredArchipelago => (area / 50).max(420),
        WorldPreset::GreatSteppeOasis => (area / 75).max(240),
        WorldPreset::FracturedFjordsNorth => (area / 75).max(240),
        _ => (area / 58).max(340),
    };
    let wide_thresh = (base_thresh * 24) / 10;
    let delta_thresh = (base_thresh * 50) / 10;

    let mut river_tiles: Vec<(u16, u16)> = Vec::new();
    for y in 3..h.saturating_sub(3) {
        let row = y * w;
        for x in 3..w.saturating_sub(3) {
            let idx = row + x;
            if elev[idx] <= 0.25 || acc[idx] < base_thresh {
                continue;
            }
            if world.tiles[idx].terrain.is_mountain() {
                continue;
            }
            // Leave a 1-tile walkable foothill apron around mountain ridges so headwater streams
            // never fuse with impassable peaks to sever continents in half!
            let adj_mtn = [
                (-1i32, -1i32), (0, -1), (1, -1),
                (-1, 0),                 (1, 0),
                (-1, 1),        (0, 1),  (1, 1),
            ]
            .iter()
            .any(|&(dx, dy)| {
                let nx = x as i32 + dx;
                let ny = y as i32 + dy;
                nx >= 0
                    && ny >= 0
                    && (nx as usize) < w
                    && (ny as usize) < h
                    && world.tiles[(ny as usize) * w + (nx as usize)]
                        .terrain
                        .is_mountain()
            });
            if adj_mtn {
                continue;
            }
            world.tiles[idx].terrain = TerrainKind::River;
            world.tiles[idx].elevation = 48;
            river_tiles.push((x as u16, y as u16));

            if acc[idx] >= wide_thresh {
                // Widen lower course to 2x2 navigable channel!
                for (ox, oy) in [(1usize, 0usize), (0, 1), (1, 1)] {
                    let nx = x + ox;
                    let ny = y + oy;
                    if nx < w - 3 && ny < h - 3 {
                        let nidx = ny * w + nx;
                        let nt = world.tiles[nidx].terrain;
                        if !nt.is_water() && !nt.is_mountain() {
                            world.tiles[nidx].terrain = TerrainKind::River;
                            world.tiles[nidx].elevation = 48;
                            river_tiles.push((nx as u16, ny as u16));
                        }
                    }
                }
            }
            if acc[idx] >= delta_thresh && elev[idx] < 0.36 {
                // Lush lowland delta marshes & braids near estuary
                for dy in -2i32..=2 {
                    for dx in -2i32..=2 {
                        let nx = x as i32 + dx;
                        let ny = y as i32 + dy;
                        if world.in_bounds(nx, ny) {
                            let nidx = (ny as usize) * w + (nx as usize);
                            if matches!(
                                world.tiles[nidx].terrain,
                                TerrainKind::Plains | TerrainKind::Steppe | TerrainKind::Savanna
                            ) && elev[nidx] < 0.34
                            {
                                world.tiles[nidx].terrain = TerrainKind::Marsh;
                            }
                        }
                    }
                }
            }
        }
    }

    // Genuine arid endorheic lakes on GreatSteppeOasis ringed by SaltFlat + compact 1-3 tile Oasis springs
    if !endorheic_sinks.is_empty() {
        let lake_r: i32 = if world.width >= 512 { 4 } else { 3 };
        for &sidx in &endorheic_sinks {
            let sx = (sidx % w) as u16;
            let sy = (sidx / w) as u16;
            carve_lake(world, (sx, sy), lake_r);
            for dy in -(lake_r + 2)..=(lake_r + 2) {
                for dx in -(lake_r + 2)..=(lake_r + 2) {
                    let d2 = dx * dx + dy * dy;
                    if d2 > lake_r * lake_r + 1 && d2 <= (lake_r + 2) * (lake_r + 2) {
                        let nx = sx as i32 + dx;
                        let ny = sy as i32 + dy;
                        if world.in_bounds(nx, ny) {
                            let t = world.tile_mut(nx as u16, ny as u16);
                            if !t.terrain.is_water()
                                && !t.terrain.is_mountain()
                                && matches!(t.terrain, TerrainKind::Desert | TerrainKind::Steppe)
                            {
                                t.terrain = TerrainKind::SaltFlat;
                            }
                        }
                    }
                }
            }
            // Place one compact 1-3 tile Oasis spring on the shore of each endorheic lake
            let shore_x = (sx as i32 + lake_r + 1).clamp(4, world.width as i32 - 5) as u16;
            let shore_y = sy;
            paint_compact_oasis_cluster(world, (shore_x, shore_y), 2);
        }
    } else if !river_tiles.is_empty() {
        // Carve 1 natural freshwater lake near a mid-course river confluence for fishing & MirrorLake sites
        let mid_pos = river_tiles[river_tiles.len() / 2];
        carve_lake(world, mid_pos, 2);
    }

    // Place compact 1-3 tile Oasis springs scattered in arid Desert/SaltFlat basins (never giant rings!)
    place_compact_oases(world);

    // Continuous `dist = 1` `FertileFloodplain` banks (ZERO `±2` polka dots!)
    for &(rx, ry) in &river_tiles {
        for dy in -1i32..=1 {
            for dx in -1i32..=1 {
                if dx == 0 && dy == 0 {
                    continue;
                }
                let bx = rx as i32 + dx;
                let by = ry as i32 + dy;
                if world.in_bounds(bx, by) {
                    let bt = world.tile(bx as u16, by as u16).terrain;
                    if matches!(
                        bt,
                        TerrainKind::Plains
                            | TerrainKind::Steppe
                            | TerrainKind::Savanna
                            | TerrainKind::Forest
                            | TerrainKind::Tundra
                            | TerrainKind::Desert
                            | TerrainKind::SaltFlat
                    ) {
                        world.tile_mut(bx as u16, by as u16).terrain =
                            TerrainKind::FertileFloodplain;
                    }
                }
            }
        }
    }
}

/// Paints a compact 1-3 tile `TerrainKind::Oasis` spring without creating giant circular blobs.
fn paint_compact_oasis_cluster(world: &mut SimWorld, center: (u16, u16), max_tiles: usize) {
    let target = max_tiles.clamp(1, 3);
    let mut painted = 0usize;
    let offsets = [(0i32, 0i32), (1, 0), (0, 1), (-1, 0), (0, -1)];
    for &(dx, dy) in &offsets {
        if painted >= target {
            break;
        }
        let nx = center.0 as i32 + dx;
        let ny = center.1 as i32 + dy;
        if !world.in_bounds(nx, ny) {
            continue;
        }
        let (ux, uy) = (nx as u16, ny as u16);
        let t = world.tile(ux, uy).terrain;
        if !t.is_water() && !t.is_mountain() && t != TerrainKind::Oasis {
            world.tile_mut(ux, uy).terrain = TerrainKind::Oasis;
            painted += 1;
        }
    }
}

/// Places well-spaced, compact 1-3 tile Oasis springs across arid Desert/SaltFlat basins.
fn place_compact_oases(world: &mut SimWorld) {
    let w = world.width as usize;
    let h = world.height as usize;
    let step = (w / 120).max(2);
    let mut candidates: Vec<(u16, u16)> = Vec::new();
    let mut y = 6usize;
    while y < h.saturating_sub(6) {
        let mut x = 6usize;
        while x < w.saturating_sub(6) {
            if matches!(
                world.tiles[y * w + x].terrain,
                TerrainKind::Desert | TerrainKind::SaltFlat
            ) {
                candidates.push((x as u16, y as u16));
            }
            x += step;
        }
        y += step;
    }
    if candidates.is_empty() {
        return;
    }
    world.rng.shuffle(&mut candidates);
    let max_oases: usize = if world.preset == WorldPreset::GreatSteppeOasis {
        6
    } else {
        4
    };
    let mut placed: Vec<(u16, u16)> = Vec::new();
    for pos in candidates {
        if placed.len() >= max_oases {
            break;
        }
        let far_enough = placed.iter().all(|&(ox, oy)| {
            let dx = pos.0.abs_diff(ox) as u32;
            let dy = pos.1.abs_diff(oy) as u32;
            dx * dx + dy * dy >= 16 * 16
        });
        if !far_enough {
            continue;
        }
        // Keep away from any already-placed Oasis so clusters never merge above 3 tiles
        let mut near_oasis = false;
        'chk: for dy in -3i32..=3 {
            for dx in -3i32..=3 {
                let nx = pos.0 as i32 + dx;
                let ny = pos.1 as i32 + dy;
                if world.in_bounds(nx, ny)
                    && world.tile(nx as u16, ny as u16).terrain == TerrainKind::Oasis
                {
                    near_oasis = true;
                    break 'chk;
                }
            }
        }
        if near_oasis {
            continue;
        }
        let sz = world.rng.gen_range_u32(1, 4) as usize; // strictly 1..=3 tiles
        paint_compact_oasis_cluster(world, pos, sz);
        placed.push(pos);
    }
}

fn carve_lake(world: &mut SimWorld, center: (u16, u16), radius: i32) {
    if !world.in_bounds(center.0 as i32, center.1 as i32) {
        return;
    }
    let c_t = world.tile(center.0, center.1).terrain;
    if matches!(c_t, TerrainKind::DeepOcean | TerrainKind::ShallowWater) {
        return;
    }
    for dy in -radius..=radius {
        for dx in -radius..=radius {
            if dx * dx + dy * dy <= radius * radius + 1 {
                let lx = center.0 as i32 + dx;
                let ly = center.1 as i32 + dy;
                if world.in_bounds(lx, ly) {
                    let t = world.tile(lx as u16, ly as u16).terrain;
                    if !matches!(t, TerrainKind::DeepOcean | TerrainKind::ShallowWater)
                        && !t.is_mountain()
                    {
                        world.tile_mut(lx as u16, ly as u16).terrain = TerrainKind::Lake;
                        world.tile_mut(lx as u16, ly as u16).elevation = 48;
                    }
                }
            }
        }
    }
}

fn polish_coast_and_attributes(world: &mut SimWorld) {
    let w = world.width;
    let h = world.height;

    let terrains: Vec<TerrainKind> = world.tiles.iter().map(|t| t.terrain).collect();
    for y in 0..h {
        for x in 0..w {
            let idx = (y as usize) * (w as usize) + (x as usize);
            let cur = terrains[idx];
            if cur == TerrainKind::DeepOcean {
                let mut near_land = false;
                'outer: for dy in -2i32..=2 {
                    for dx in -2i32..=2 {
                        let nx = x as i32 + dx;
                        let ny = y as i32 + dy;
                        if nx >= 0 && ny >= 0 && (nx as u16) < w && (ny as u16) < h {
                            let nt = terrains[(ny as usize) * (w as usize) + (nx as usize)];
                            if !nt.is_water() {
                                near_land = true;
                                break 'outer;
                            }
                        }
                    }
                }
                if near_land {
                    world.tiles[idx].terrain = TerrainKind::ShallowWater;
                    world.tiles[idx].elevation = 36;
                }
            } else if matches!(
                cur,
                TerrainKind::Plains
                    | TerrainKind::Steppe
                    | TerrainKind::Savanna
                    | TerrainKind::Desert
            ) {
                let adj_sea = [(0, -1), (1, 0), (0, 1), (-1, 0)].iter().any(|&(dx, dy)| {
                    let nx = x as i32 + dx;
                    let ny = y as i32 + dy;
                    nx >= 0
                        && ny >= 0
                        && (nx as u16) < w
                        && (ny as u16) < h
                        && matches!(
                            terrains[(ny as usize) * (w as usize) + (nx as usize)],
                            TerrainKind::DeepOcean | TerrainKind::ShallowWater
                        )
                });
                if adj_sea {
                    let beach_n = grad_noise_01(
                        (x as f32 / w as f32) * 14.0 + 3.1,
                        (y as f32 / h as f32) * 10.0 + 7.7,
                        world.seed ^ 0xBEAC_45A9,
                    );
                    if beach_n > 0.44 {
                        world.tiles[idx].terrain = TerrainKind::BeachSand;
                    }
                }
            }
        }
    }

    // Eliminate tiny isolated 1..11 tile sea/lake puddles inland
    let mut visited = vec![false; (w as usize) * (h as usize)];
    let mut stack: Vec<(u16, u16)> = Vec::new();
    let mut component: Vec<usize> = Vec::new();
    for y in 0..h {
        for x in 0..w {
            let start_idx = (y as usize) * (w as usize) + (x as usize);
            if visited[start_idx] {
                continue;
            }
            let t0 = world.tiles[start_idx].terrain;
            if !matches!(
                t0,
                TerrainKind::DeepOcean | TerrainKind::ShallowWater | TerrainKind::Lake
            ) {
                continue;
            }
            visited[start_idx] = true;
            stack.clear();
            component.clear();
            stack.push((x, y));
            while let Some((cx, cy)) = stack.pop() {
                let cidx = (cy as usize) * (w as usize) + (cx as usize);
                component.push(cidx);
                for (dx, dy) in [(0, -1), (1, 0), (0, 1), (-1, 0)] {
                    let nx = cx as i32 + dx;
                    let ny = cy as i32 + dy;
                    if nx >= 0 && ny >= 0 && (nx as u16) < w && (ny as u16) < h {
                        let nidx = (ny as usize) * (w as usize) + (nx as usize);
                        if !visited[nidx]
                            && matches!(
                                world.tiles[nidx].terrain,
                                TerrainKind::DeepOcean | TerrainKind::ShallowWater | TerrainKind::Lake
                            )
                        {
                            visited[nidx] = true;
                            stack.push((nx as u16, ny as u16));
                        }
                    }
                }
            }
            if component.len() < LAKE_MIN_TILES as usize {
                for &idx in &component {
                    world.tiles[idx].terrain = TerrainKind::Plains;
                }
            }
        }
    }

    // Re-verify physical landmass connectivity in case filling tiny puddles merged two pockets across a ridge.
    ensure_landmass_connectivity(world);
    demote_isolated_mountain_pass_freckles(world);

    // Populate realistic tile fertility, forest_density, ore_richness + hard resource belts & finite TileEcology
    let total = (w as usize) * (h as usize);
    world.tile_ecology = vec![TileEcology::default(); total];
    let has_iron_famine = world.seed_quirks.contains(&WorldSeedQuirk::IronFamine);
    let has_horse_bounty = world.seed_quirks.contains(&WorldSeedQuirk::HorsePlainsBounty);
    let ore_seed = world.seed ^ 0x0AE0_BE17;
    let wf = w as f32;
    let hf = h as f32;

    for y in 0..h {
        let ny = (y as f32) / hf;
        let row = (y as usize) * (w as usize);
        for x in 0..w {
            let idx = row + (x as usize);
            let hval = (hash_u64(((x as u64) << 16) ^ (y as u64) ^ world.seed) % 20) as u8;
            let t = world.tiles[idx].terrain;
            if t.is_water() {
                world.tiles[idx].fertility = 0;
                world.tiles[idx].forest_density = 0;
                world.tiles[idx].ore_richness = 0;
                world.tile_ecology[idx] = TileEcology::default();
                continue;
            }
            let nx = (x as f32) / wf;
            // Seed-warped mineral belt concentrating rich iron veins into specific highland corridors
            let belt = grad_noise_01(nx * 5.5 + 1.7, ny * 4.2 + 3.1, ore_seed);
            let in_ore_belt = belt > 0.56;

            let (mut fert, forest, mut ore) = match t {
                TerrainKind::FertileFloodplain => {
                    (84 + (hval % 16), 12 + (hval % 12), 10 + (hval % 10))
                }
                TerrainKind::Plains => (64 + (hval % 20), 14 + (hval % 16), 12 + (hval % 14)),
                TerrainKind::BeachSand => (30 + (hval % 15), 5 + (hval % 8), 10 + (hval % 12)),
                TerrainKind::Forest => (48 + (hval % 16), 66 + (hval % 20), 18 + (hval % 14)),
                TerrainKind::DenseDeepwoods => {
                    (38 + (hval % 15), 84 + (hval % 16), 12 + (hval % 14))
                }
                TerrainKind::Hills => (
                    32 + (hval % 14),
                    22 + (hval % 18),
                    if in_ore_belt { 72 + (hval % 24) } else { 48 + (hval % 22) },
                ),
                TerrainKind::Mountain => (0, 0, if in_ore_belt { 86 + (hval % 14) } else { 72 + (hval % 18) }),
                TerrainKind::MountainPass => (20 + (hval % 10), 12 + (hval % 12), 54 + (hval % 24)),
                TerrainKind::Marsh => (44 + (hval % 16), 26 + (hval % 20), 10 + (hval % 10)),
                TerrainKind::Steppe => (46 + (hval % 18), 6 + (hval % 10), 18 + (hval % 18)),
                TerrainKind::Oasis => (76 + (hval % 16), 36 + (hval % 18), 12 + (hval % 10)),
                TerrainKind::Desert => (8 + (hval % 8), 0, 24 + (hval % 20)),
                TerrainKind::SaltFlat => (6 + (hval % 6), 0, 36 + (hval % 20)),
                TerrainKind::Tundra => (22 + (hval % 14), 30 + (hval % 20), 34 + (hval % 24)),
                TerrainKind::Jungle => (72 + (hval % 16), 90 + (hval % 10), 10 + (hval % 10)),
                TerrainKind::Savanna => (58 + (hval % 18), 16 + (hval % 12), 18 + (hval % 14)),
                TerrainKind::Taiga => (32 + (hval % 14), 76 + (hval % 18), 32 + (hval % 20)),
                TerrainKind::SnowPeak => (0, 0, 90 + (hval % 11)),
                _ => (0, 0, 0),
            };
            if has_horse_bounty && matches!(t, TerrainKind::Steppe | TerrainKind::Plains | TerrainKind::Savanna) {
                fert = fert.saturating_add(10).min(100);
            }
            if has_iron_famine && !matches!(t, TerrainKind::SnowPeak) {
                ore = (ore / 2).max(4);
            }

            let base_reserve: u16 = match t {
                TerrainKind::SnowPeak => 240 + (hval as u16) * 4,
                TerrainKind::Mountain => if in_ore_belt { 210 + (hval as u16) * 3 } else { 145 + (hval as u16) * 2 },
                TerrainKind::Hills | TerrainKind::MountainPass => {
                    if in_ore_belt { 140 + (hval as u16) * 3 } else { 75 + (hval as u16) * 2 }
                }
                TerrainKind::Tundra | TerrainKind::Taiga | TerrainKind::SaltFlat | TerrainKind::Desert => {
                    if in_ore_belt { 48 + (hval as u16) * 2 } else { 18 + (hval as u16) }
                }
                _ => if in_ore_belt { 16 + (hval as u16) / 2 } else { 0 },
            };
            let ore_reserve = if has_iron_famine {
                base_reserve / 2
            } else {
                base_reserve
            };

            world.tiles[idx].fertility = fert;
            world.tiles[idx].forest_density = forest;
            world.tiles[idx].ore_richness = ore;
            world.tile_ecology[idx] = TileEcology {
                ore_reserve,
                forest_scar: 0,
                soil_scar: 0,
                ash_cover: 0,
            };
        }
    }
}

// ============================================================================
// Geography-Bound Flood-Filled Biome Regions (Water & Mountain Constrained)
// ============================================================================

fn generate_biome_regions(world: &mut SimWorld) {
    use std::collections::VecDeque;

    let prefixes = [
        "Emerald", "Golden", "Whispering", "Ironpeak", "Frostbound", "Misty", "Silver",
        "Sunlit", "Stormbreak", "Amber", "Shadow", "High", "Wild", "Quiet", "Ashen", "Azure",
        "Crimson", "Verdant", "Sunken", "Windward",
    ];
    let w = world.width as usize;
    let h = world.height as usize;
    let total = w * h;
    if total == 0 {
        return;
    }

    // 1. Collect well-spaced walkable land candidates via strided scan & farthest-point sampling
    let target_regions: usize = match world.rules.map_size {
        WorldSize::Small => 10,
        WorldSize::Standard | WorldSize::Grand => 12,
        WorldSize::Vast => 14,
        WorldSize::Colossal | WorldSize::Titanic => 16,
    };
    let step = (w / 64).max(2);
    let mut land_pts: Vec<(u16, u16)> = Vec::new();
    let mut y = 4usize;
    while y < h.saturating_sub(4) {
        let mut x = 4usize;
        while x < w.saturating_sub(4) {
            let t = world.tiles[y * w + x].terrain;
            if t.is_walkable_land() {
                land_pts.push((x as u16, y as u16));
            }
            x += step;
        }
        y += step;
    }

    let mut seeds: Vec<(u16, u16)> = Vec::with_capacity(target_regions);
    if !land_pts.is_empty() {
        let first_idx = (hash_u64(world.seed ^ 0x4E61_0123) as usize) % land_pts.len();
        seeds.push(land_pts[first_idx]);
        let mut min_d2 = vec![u32::MAX; land_pts.len()];
        while seeds.len() < target_regions {
            let last = *seeds.last().unwrap();
            let mut best_i = None;
            let mut best_d = 0u32;
            for (i, &(px, py)) in land_pts.iter().enumerate() {
                let dx = px.abs_diff(last.0) as u32;
                let dy = py.abs_diff(last.1) as u32;
                let d2 = dx * dx + dy * dy;
                if d2 < min_d2[i] {
                    min_d2[i] = d2;
                }
                if min_d2[i] > best_d {
                    best_d = min_d2[i];
                    best_i = Some(i);
                }
            }
            match best_i {
                Some(i) if best_d >= 64 => seeds.push(land_pts[i]),
                _ => break,
            }
        }
    }
    if seeds.is_empty() {
        seeds.push((world.width / 2, world.height / 2));
    }

    // 2. Pass 1: Water & Mountain-constrained multi-source BFS across walkable land
    let num_regions = seeds.len();
    let mut tile_reg = vec![u16::MAX; total];
    let mut queue: VecDeque<usize> = VecDeque::with_capacity(num_regions * 32);
    for (ri, &(sx, sy)) in seeds.iter().enumerate() {
        let idx = (sy as usize) * w + (sx as usize);
        if tile_reg[idx] == u16::MAX {
            tile_reg[idx] = ri as u16;
            queue.push_back(idx);
        }
    }

    while let Some(cur) = queue.pop_front() {
        let rid = tile_reg[cur];
        let cx = cur % w;
        let cy = cur / w;
        let neighbors = [
            (cx.wrapping_sub(1), cy),
            (cx + 1, cy),
            (cx, cy.wrapping_sub(1)),
            (cx, cy + 1),
        ];
        for (nx, ny) in neighbors {
            if nx < w && ny < h {
                let nidx = ny * w + nx;
                if tile_reg[nidx] == u16::MAX && world.tiles[nidx].terrain.is_walkable_land() {
                    tile_reg[nidx] = rid;
                    queue.push_back(nidx);
                }
            }
        }
    }

    // 3. Pass 2: Expand from Pass-1 boundaries across remaining mountains, small islands & water
    for idx in 0..total {
        if tile_reg[idx] != u16::MAX {
            let cx = idx % w;
            let cy = idx / w;
            let touches_unassigned = [(cx.wrapping_sub(1), cy), (cx + 1, cy), (cx, cy.wrapping_sub(1)), (cx, cy + 1)]
                .iter()
                .any(|&(nx, ny)| nx < w && ny < h && tile_reg[ny * w + nx] == u16::MAX);
            if touches_unassigned {
                queue.push_back(idx);
            }
        }
    }
    while let Some(cur) = queue.pop_front() {
        let rid = tile_reg[cur];
        let cx = cur % w;
        let cy = cur / w;
        let neighbors = [
            (cx.wrapping_sub(1), cy),
            (cx + 1, cy),
            (cx, cy.wrapping_sub(1)),
            (cx, cy + 1),
        ];
        for (nx, ny) in neighbors {
            if nx < w && ny < h {
                let nidx = ny * w + nx;
                if tile_reg[nidx] == u16::MAX {
                    tile_reg[nidx] = rid;
                    queue.push_back(nidx);
                }
            }
        }
    }

    // 4. Compute dominant biome kind & true land centroid per geography-bound region
    let mut reg_counts: Vec<BTreeMap<BiomeRegionKind, u32>> =
        (0..num_regions).map(|_| BTreeMap::new()).collect();
    let mut sum_x = vec![0u64; num_regions];
    let mut sum_y = vec![0u64; num_regions];
    let mut land_cnt = vec![0u64; num_regions];

    for y in 0..h {
        let row = y * w;
        for x in 0..w {
            let idx = row + x;
            let rid = if tile_reg[idx] == u16::MAX {
                0usize
            } else {
                tile_reg[idx] as usize
            };
            world.tiles[idx].region_id = RegionId(rid as u32);
            let t = world.tiles[idx].terrain;
            if !t.is_water() {
                let kind = biome_kind_for(t);
                *reg_counts[rid].entry(kind).or_insert(0) += 1;
                sum_x[rid] += x as u64;
                sum_y[rid] += y as u64;
                land_cnt[rid] += 1;
            }
        }
    }

    let mut used_names: BTreeSet<String> = BTreeSet::new();
    for ri in 0..num_regions {
        let dom_kind = reg_counts[ri]
            .iter()
            .max_by_key(|&(&k, &c)| (c, k))
            .map(|(&k, _)| k)
            .unwrap_or(BiomeRegionKind::Coast);
        let noun = match dom_kind {
            BiomeRegionKind::Floodplain => "Floodplain",
            BiomeRegionKind::Steppe => "Steppe",
            BiomeRegionKind::Deepwoods => "Deepwoods",
            BiomeRegionKind::Highlands => "Highlands",
            BiomeRegionKind::Tundra => "Tundra",
            BiomeRegionKind::Marsh => "Marshlands",
            BiomeRegionKind::Coast => "Coast",
            BiomeRegionKind::DesertOasis => "Oasis",
            BiomeRegionKind::Strait => "Strait",
            BiomeRegionKind::Jungle => "Jungle",
            BiomeRegionKind::Savanna => "Savanna",
            BiomeRegionKind::Taiga => "Taiga",
        };
        let mut pref = prefixes[(ri + (world.seed as usize)) % prefixes.len()];
        let mut name = format!("{} {}", pref, noun);
        let mut salt = 1usize;
        while used_names.contains(&name) && salt < prefixes.len() {
            pref = prefixes[(ri * 3 + salt * 5 + (world.seed as usize)) % prefixes.len()];
            name = format!("{} {}", pref, noun);
            salt += 1;
        }
        used_names.insert(name.clone());

        let center = match (
            sum_x[ri].checked_div(land_cnt[ri]),
            sum_y[ri].checked_div(land_cnt[ri]),
        ) {
            (Some(cx), Some(cy)) => (cx as u16, cy as u16),
            _ => seeds[ri],
        };

        let rid = RegionId(world.regions.len() as u32);
        world.regions.push(BiomeRegion {
            id: rid,
            name,
            kind: dom_kind,
            center,
            discovered_year: None,
            discovered_by: None,
        });
    }
}

fn biome_kind_for(t: TerrainKind) -> BiomeRegionKind {
    match t {
        TerrainKind::FertileFloodplain | TerrainKind::River | TerrainKind::Plains => {
            BiomeRegionKind::Floodplain
        }
        TerrainKind::Forest | TerrainKind::DenseDeepwoods => BiomeRegionKind::Deepwoods,
        TerrainKind::Jungle => BiomeRegionKind::Jungle,
        TerrainKind::Savanna => BiomeRegionKind::Savanna,
        TerrainKind::Taiga => BiomeRegionKind::Taiga,
        TerrainKind::Hills
        | TerrainKind::Mountain
        | TerrainKind::SnowPeak
        | TerrainKind::MountainPass => BiomeRegionKind::Highlands,
        TerrainKind::Steppe => BiomeRegionKind::Steppe,
        TerrainKind::Tundra => BiomeRegionKind::Tundra,
        TerrainKind::Marsh => BiomeRegionKind::Marsh,
        TerrainKind::Desert | TerrainKind::Oasis | TerrainKind::SaltFlat => {
            BiomeRegionKind::DesertOasis
        }
        TerrainKind::DeepOcean
        | TerrainKind::ShallowWater
        | TerrainKind::BeachSand
        | TerrainKind::Lake => BiomeRegionKind::Coast,
    }
}

// ============================================================================
// Starting Civilizations, Ancestral Cultures, Households & Synced Y1 D1 Towns
// ============================================================================

fn spawn_starting_civilizations(world: &mut SimWorld) {
    let desired_camps = world.starting_camps.clamp(1, 12) as usize;
    let sites = select_starting_town_sites(world, desired_camps);

    // Ensure >= 2 distinct named ancestral cultures at Year 1 (ZERO "Nameless"!).
    let num_cultures = sites.len().clamp(2, 5);
    let mut used_culture_names: BTreeSet<String> = BTreeSet::new();

    for ci in 0..num_cultures {
        let home_idx = ci % sites.len().max(1);
        let home_town = TownId(home_idx as u32);
        let home_pos = sites
            .get(home_idx)
            .copied()
            .unwrap_or((world.width / 2, world.height / 2));
        let (traditions, ethos, dialect_seed, phonetics, aesthetics) =
            seed_biome_matched_culture_identity(world, home_pos, ci);
        let mut cname = String::new();
        for _ in 0..32 {
            let cand = crate::culture_faith::generate_phonetic_name(
                phonetics,
                dialect_seed,
                &mut world.rng,
                "culture",
            );
            if !cand.is_empty() && !used_culture_names.contains(&cand) {
                cname = cand;
                break;
            }
        }
        if cname.is_empty() {
            cname = format!(
                "{} {}",
                CULTURE_NAMES[ci % CULTURE_NAMES.len()],
                ci + 1
            );
        }
        used_culture_names.insert(cname.clone());
        let cid = CultureId(world.cultures.len() as u32);
        world.cultures.push(Culture {
            id: cid,
            name: cname,
            color_idx: ((ci * 5 + 1) % 24) as u8,
            homeland_town: home_town,
            parent_cultures: Vec::new(),
            traditions,
            way_of_life: WayOfLife::FrontierFolk,
            acceptance: BTreeMap::new(),
            created_year: 1,
            ethos,
            dialect_seed,
            heritage_id: HeritageId(ci as u16),
            formed_year: 1,
            prestige_gravity: 10,
            extinct_year: None,
            obsession: None,
            aesthetics,
            phonetics,
        });
    }
    let ccount = world.cultures.len();
    for i in 0..ccount {
        for j in 0..ccount {
            if i != j {
                let acc = world.rng.gen_range_u32(55, 71) as u8;
                let other = CultureId(j as u32);
                world.cultures[i].acceptance.insert(other, acc);
            }
        }
    }
    world.counters.starting_ancestral_cultures = world.cultures.len() as u32;

    for (idx, &(tx, ty)) in sites.iter().enumerate() {
        let culture_id = CultureId((idx % num_cultures) as u32);
        let target_pop = starting_camp_target_pop(world, idx, &sites);
        if world.rules.wanderer_start {
            create_wanderer_band(world, (tx, ty), culture_id, idx, target_pop);
        } else {
            let town_id = create_starting_town(world, (tx, ty), culture_id, idx, target_pop);

            // Borrow-split cleanly before mutating `world.regions`
            let rid = world.tile(tx, ty).region_id;
            let discoverer = world
                .town(town_id)
                .and_then(|t| t.residents.first().copied());
            if let Some(reg) = world.regions.get_mut(rid.index()) {
                if reg.discovered_year.is_none() {
                    reg.discovered_year = Some(1);
                    reg.discovered_by = discoverer;
                }
            }
        }
    }
    // Note: starting camps intentionally begin with empty `known_towns` and `intel`
    // so visible land explorers must organically discover neighboring settlements before trade!
}

fn select_starting_town_sites(world: &mut SimWorld, desired: usize) -> Vec<(u16, u16)> {
    let mut coastal_candidates: Vec<(i32, (u16, u16))> = Vec::new();
    let mut inland_candidates: Vec<(i32, (u16, u16))> = Vec::new();
    let mut all_candidates: Vec<(i32, (u16, u16))> = Vec::new();
    let max_x = if world.preset == WorldPreset::OldWorldAndNewWorld {
        // STRICT: Old World western continent ONLY — eastern New World 100% empty at Year 1!
        ((world.width as f32) * 0.44) as u16
    } else {
        world.width.saturating_sub(6)
    };
    let mid_w = world.width / 2;

    let scan_step = if world.preset == WorldPreset::ShatteredArchipelago {
        (world.width / 320).clamp(1, 4) as usize
    } else {
        (world.width / 160).max(1) as usize
    };
    for y in (6..world.height.saturating_sub(6)).step_by(scan_step) {
        for x in (6..max_x).step_by(scan_step) {
            let t = world.tile(x, y);
            if !t.terrain.is_habitable() || !crate::topology::is_passable_on_foot(world, x, y) {
                continue;
            }
            let lid = crate::topology::landmass_at(world, x, y);
            if lid == 0 {
                continue;
            }
            let mut land_neighbors = 0i32;
            let mut min_ocean_dist = 9i32;
            let mut near_river = false;
            for dy in -7i32..=7 {
                for dx in -7i32..=7 {
                    let nx = x as i32 + dx;
                    let ny = y as i32 + dy;
                    if world.in_bounds(nx, ny) {
                        let (ux, uy) = (nx as u16, ny as u16);
                        let cheb = dx.abs().max(dy.abs());
                        if cheb < min_ocean_dist && crate::topology::is_ocean_tile(world, ux, uy) {
                            min_ocean_dist = cheb;
                        }
                        if dx.abs() <= 2 && dy.abs() <= 2 {
                            if crate::topology::is_passable_on_foot(world, ux, uy) {
                                land_neighbors += 1;
                            }
                            if world.tile(ux, uy).terrain == TerrainKind::River {
                                near_river = true;
                            }
                        }
                    }
                }
            }
            if land_neighbors < 11 {
                continue;
            }
            let is_coastal = find_initial_port_tile(world, (x, y), lid).is_some();
            let is_genuinely_inland = !is_coastal && min_ocean_dist >= 6;
            let mut score = t.fertility as i32 * 2 + land_neighbors * 3;
            if near_river {
                score += 22;
            }
            if t.terrain == TerrainKind::FertileFloodplain {
                score += 22;
            }
            if is_genuinely_inland {
                // Strongly favor deep continental interiors (dist_to_ocean >= 8) and continental heartlands!
                if min_ocean_dist >= 8 {
                    score += 20;
                } else {
                    score += 8;
                }
                let center_x = if world.preset == WorldPreset::OldWorldAndNewWorld {
                    ((world.width as f32) * 0.24) as u16
                } else {
                    world.width / 2
                };
                let center_y = world.height / 2;
                let dist_center = (x.abs_diff(center_x) + y.abs_diff(center_y)) as i32;
                score += (36 - dist_center / 2).max(0);
                if matches!(t.terrain, TerrainKind::Hills | TerrainKind::MountainPass) || t.ore_richness >= 45 {
                    score += 14;
                }
                if matches!(t.terrain, TerrainKind::Forest | TerrainKind::Oasis) {
                    score += 10;
                }
            }
            let jitter = (hash_u64(((x as u64) << 16) ^ (y as u64) ^ world.seed) % 35) as i32;
            let entry = (score + jitter, (x, y));
            all_candidates.push(entry);
            if is_coastal && min_ocean_dist <= 3 {
                let mut coastal_score = score + jitter;
                if min_ocean_dist <= 2 {
                    coastal_score += 18;
                }
                if world.preset == WorldPreset::OldWorldAndNewWorld
                    && x > ((world.width as f32) * 0.28) as u16
                {
                    // Prefer an open-sea eastern-facing port on the Old World shore
                    coastal_score += 24;
                }
                coastal_candidates.push((coastal_score, (x, y)));
            } else if is_genuinely_inland {
                inland_candidates.push(entry);
            }
        }
    }

    // Keep top habitable pool and Fisher-Yates shuffle it so starter settlements spawn randomly
    // across deep continental interiors and central valleys instead of clustering at the same coast!
    coastal_candidates.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    inland_candidates.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    all_candidates.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));

    let top_inland = (inland_candidates.len() * 3 / 4).max(24).min(inland_candidates.len());
    world.rng.shuffle(&mut inland_candidates[..top_inland]);
    let top_coastal = (coastal_candidates.len() * 3 / 4).max(16).min(coastal_candidates.len());
    world.rng.shuffle(&mut coastal_candidates[..top_coastal]);
    let top_all = (all_candidates.len() / 2).max(24).min(all_candidates.len());
    world.rng.shuffle(&mut all_candidates[..top_all]);

    let mut chosen: Vec<(u16, u16)> = Vec::new();
    let spacing = world.rules.map_size.min_town_spacing() as u32;
    let min_sq_strict = (spacing + 2).pow(2);
    let min_sq_hard = spacing.pow(2);

    // Only Archipelago & Fractured Fjords are maritime-first; all continental presets (including
    // InlandSeaRing) pick genuinely inland heartland sites FIRST for both wanderer & town starts!
    let is_maritime_preset = matches!(
        world.preset,
        WorldPreset::ShatteredArchipelago | WorldPreset::FracturedFjordsNorth
    );

    if world.preset == WorldPreset::ShatteredArchipelago {
        let mut used_islands: BTreeSet<u16> = BTreeSet::new();
        // Guarantee coastal harbour ports on distinct islands first so maritime fleets always launch,
        // while also placing viable inland island starts on larger archipelago landmasses!
        let target_coastal = desired.div_ceil(2).max(1).min(desired);
        let mut coastal_picked = 0usize;
        for &(_, pos) in &coastal_candidates {
            if coastal_picked >= target_coastal || chosen.len() >= desired {
                break;
            }
            let lid = crate::topology::landmass_at(world, pos.0, pos.1);
            if used_islands.contains(&lid) {
                continue;
            }
            if site_respects_spacing(pos, &chosen, min_sq_strict) {
                chosen.push(pos);
                used_islands.insert(lid);
                coastal_picked += 1;
            }
        }
        for &(_, pos) in &inland_candidates {
            if chosen.len() >= desired {
                break;
            }
            let lid = crate::topology::landmass_at(world, pos.0, pos.1);
            if used_islands.contains(&lid) {
                continue;
            }
            if site_respects_spacing(pos, &chosen, min_sq_strict) {
                chosen.push(pos);
                used_islands.insert(lid);
            }
        }
        for &(_, pos) in &all_candidates {
            if chosen.len() >= desired {
                break;
            }
            let lid = crate::topology::landmass_at(world, pos.0, pos.1);
            if used_islands.contains(&lid) {
                continue;
            }
            if site_respects_spacing(pos, &chosen, min_sq_strict) {
                chosen.push(pos);
                used_islands.insert(lid);
            }
        }
    } else if world.preset == WorldPreset::TwinContinentsStrait && desired >= 2 {
        // Balance west & east continents AND pick genuinely INLAND sites FIRST!
        let target_coastal = if desired <= 4 { 1 } else { (desired / 3).max(1) }.min(desired.saturating_sub(1));
        let target_inland = desired.saturating_sub(target_coastal);
        let mut need_west = desired.div_ceil(2);
        let mut need_east = desired - need_west;
        let west_cap = mid_w.saturating_sub(4);
        let east_min = mid_w.saturating_add(4);
        let mut inland_picked = 0usize;

        for &(_, pos) in &inland_candidates {
            if inland_picked >= target_inland || chosen.len() >= desired {
                break;
            }
            let is_west = pos.0 < west_cap;
            let is_east = pos.0 > east_min;
            if (is_west && need_west == 0) || (is_east && need_east == 0) || (!is_west && !is_east) {
                continue;
            }
            if site_respects_spacing(pos, &chosen, min_sq_strict) {
                chosen.push(pos);
                inland_picked += 1;
                if is_west {
                    need_west -= 1;
                } else {
                    need_east -= 1;
                }
            }
        }
        for &(_, pos) in &coastal_candidates {
            if chosen.len() >= desired {
                break;
            }
            let is_west = pos.0 < west_cap;
            let is_east = pos.0 > east_min;
            if (is_west && need_west == 0) || (is_east && need_east == 0) || (!is_west && !is_east) {
                continue;
            }
            if site_respects_spacing(pos, &chosen, min_sq_strict) {
                chosen.push(pos);
                if is_west {
                    need_west -= 1;
                } else {
                    need_east -= 1;
                }
            }
        }
        for &(_, pos) in &all_candidates {
            if chosen.len() >= desired {
                break;
            }
            let is_west = pos.0 < west_cap;
            let is_east = pos.0 > east_min;
            if (is_west && need_west == 0) || (is_east && need_east == 0) || (!is_west && !is_east) {
                continue;
            }
            if site_respects_spacing(pos, &chosen, min_sq_strict) {
                chosen.push(pos);
                if is_west {
                    need_west -= 1;
                } else {
                    need_east -= 1;
                }
            }
        }
    } else if !is_maritime_preset {
        // Continental presets: pick `desired - target_coastal` genuinely INLAND sites FIRST
        // (including `desired == 1` -> inland heartland!), then `target_coastal` coastal port sites!
        let target_coastal = if desired <= 1 {
            0
        } else if desired <= 4 {
            1
        } else {
            (desired / 3).max(1)
        }
        .min(desired.saturating_sub(1));
        let target_inland = desired.saturating_sub(target_coastal);
        let mut inland_picked = 0usize;
        for &(_, pos) in &inland_candidates {
            if inland_picked >= target_inland || chosen.len() >= desired {
                break;
            }
            if site_respects_spacing(pos, &chosen, min_sq_strict) {
                chosen.push(pos);
                inland_picked += 1;
            }
        }
        if inland_picked < target_inland {
            for &(_, pos) in &inland_candidates {
                if inland_picked >= target_inland || chosen.len() >= desired {
                    break;
                }
                if site_respects_spacing(pos, &chosen, min_sq_hard) {
                    chosen.push(pos);
                    inland_picked += 1;
                }
            }
        }
        let mut coastal_picked = 0usize;
        for &(_, pos) in &coastal_candidates {
            if coastal_picked >= target_coastal || chosen.len() >= desired {
                break;
            }
            if site_respects_spacing(pos, &chosen, min_sq_strict) {
                chosen.push(pos);
                coastal_picked += 1;
            }
        }
        if coastal_picked < target_coastal {
            for &(_, pos) in &coastal_candidates {
                if coastal_picked >= target_coastal || chosen.len() >= desired {
                    break;
                }
                if site_respects_spacing(pos, &chosen, min_sq_hard) {
                    chosen.push(pos);
                    coastal_picked += 1;
                }
            }
        }
        for &(_, pos) in &inland_candidates {
            if chosen.len() >= desired {
                break;
            }
            if site_respects_spacing(pos, &chosen, min_sq_hard) {
                chosen.push(pos);
            }
        }
    }

    for &(_, pos) in &all_candidates {
        if chosen.len() >= desired {
            break;
        }
        if site_respects_spacing(pos, &chosen, min_sq_strict) {
            chosen.push(pos);
        }
    }

    for &(_, pos) in &all_candidates {
        if chosen.len() >= desired {
            break;
        }
        if site_respects_spacing(pos, &chosen, min_sq_hard) {
            chosen.push(pos);
        }
    }

    // Graceful spacing fallback if a compact preset (e.g. Standard ThreeCrowns with 5+ camps)
    // cannot fit every requested camp at full spacing — preserves strict spacing whenever possible.
    if chosen.len() < desired {
        for frac in [(3u32, 4u32), (1, 2)] {
            let relaxed_sq = ((spacing * frac.0) / frac.1).max(10).pow(2);
            for &(_, pos) in &all_candidates {
                if chosen.len() >= desired {
                    break;
                }
                if site_respects_spacing(pos, &chosen, relaxed_sq) {
                    chosen.push(pos);
                }
            }
        }
    }

    if chosen.is_empty() {
        if let Some(&(_, pos)) = all_candidates.first() {
            chosen.push(pos);
        }
    }
    chosen
}

fn site_respects_spacing(pos: (u16, u16), existing: &[(u16, u16)], min_sq: u32) -> bool {
    existing.iter().all(|&(ex, ey)| {
        let dx = pos.0.abs_diff(ex) as u32;
        let dy = pos.1.abs_diff(ey) as u32;
        dx * dx + dy * dy >= min_sq
    })
}

fn pick_phonetic_town_name(world: &mut SimWorld, culture_id: CultureId) -> String {
    let (profile, dialect_seed) = world
        .culture(culture_id)
        .map(|c| (c.phonetics, c.dialect_seed))
        .unwrap_or((PhoneticProfile::RiverineSoft, 1));
    for _ in 0..40 {
        let cand = crate::culture_faith::generate_phonetic_name(
            profile,
            dialect_seed,
            &mut world.rng,
            "town",
        );
        if !cand.is_empty()
            && !world.towns.iter().any(|t| t.name == cand)
            && !world.wanderer_bands.iter().any(|b| b.town_name == cand)
        {
            return cand;
        }
    }
    pick_town_name(&world.towns, &mut world.rng)
}

fn pick_phonetic_house_name(world: &mut SimWorld, culture_id: CultureId) -> String {
    let (profile, dialect_seed) = world
        .culture(culture_id)
        .map(|c| (c.phonetics, c.dialect_seed))
        .unwrap_or((PhoneticProfile::RiverineSoft, 1));
    for _ in 0..40 {
        let cand = crate::culture_faith::generate_phonetic_name(
            profile,
            dialect_seed,
            &mut world.rng,
            "dynasty",
        );
        if !cand.is_empty() && !world.houses.iter().any(|h| h.name == cand) {
            return cand;
        }
    }
    pick_house_name(&mut world.rng)
}

fn roll_staggered_adult_age(rng: &mut SimRng) -> u16 {
    for _ in 0..16 {
        let a = crate::demography::roll_staggered_founder_age(rng);
        if a >= 16 {
            return a as u16;
        }
    }
    rng.gen_range_u32(18, 46) as u16
}

/// Determines viable closed-system Year-0 founding population for `sites[idx]`:
/// - Connected basin camps (within Era-I overland reach of 2+ sister towns): 16 people (4 lineages)
/// - 1-neighbor basin camps: 18 people (4 lineages)
/// - Isolated islands / solo continents / remote passes (0 Era-I neighbors): 24 people (6 lineages)
fn starting_camp_target_pop(world: &SimWorld, idx: usize, sites: &[(u16, u16)]) -> usize {
    let pos = sites[idx];
    let lid = crate::topology::landmass_at(world, pos.0, pos.1);
    if lid == 0 {
        return 24;
    }
    let max_dist = (world.width as u32 / 2).max(75);
    let max_d2 = max_dist.saturating_mul(max_dist);
    let mut sisters = 0usize;
    for (j, &(ox, oy)) in sites.iter().enumerate() {
        if j == idx {
            continue;
        }
        if crate::topology::landmass_at(world, ox, oy) == lid {
            let dx = pos.0.abs_diff(ox) as u32;
            let dy = pos.1.abs_diff(oy) as u32;
            if dx * dx + dy * dy <= max_d2 {
                sisters += 1;
            }
        }
    }
    if sisters >= 2 {
        16
    } else if sisters == 1 {
        18
    } else {
        24
    }
}

fn create_starting_town(
    world: &mut SimWorld,
    center: (u16, u16),
    culture_id: CultureId,
    idx: usize,
    target_pop: usize,
) -> TownId {
    let town_id = TownId(world.towns.len() as u32);
    let town_name = pick_phonetic_town_name(world, culture_id);
    let land_id = crate::topology::landmass_at(world, center.0, center.1);
    let wild_food_base = crate::demography::compute_town_wild_food_base(world, center);
    let sustainable_food_ema = (wild_food_base.saturating_mul(2)).max((target_pop as u16) * 2 + 8);

    let port_tile = find_initial_port_tile(world, center, land_id);
    let has_ocean = port_tile.is_some();
    let has_fishing = has_ocean || has_nearby_fishing_water(world, center);
    let camp_label = choose_camp_label(world, center, has_fishing);
    let regional_goods = compute_regional_goods(world, center, has_fishing);

    let mut known_techs = BTreeSet::new();
    known_techs.insert(TechId::Agriculture);
    known_techs.insert(TechId::Carpentry);
    if has_ocean
        && matches!(
            world.preset,
            WorldPreset::ShatteredArchipelago
                | WorldPreset::FracturedFjordsNorth
                | WorldPreset::InlandSeaRing
                | WorldPreset::OldWorldAndNewWorld
                | WorldPreset::TwinContinentsStrait
        )
    {
        known_techs.insert(TechId::Sailing);
    } else if matches!(
        world.tile(center.0, center.1).terrain,
        TerrainKind::Steppe | TerrainKind::Hills
    ) {
        known_techs.insert(TechId::AnimalHusbandry);
    }

    let mut stockpiles = [0u32; GoodKind::COUNT];
    stockpiles[GoodKind::Grain as usize] = 65;
    stockpiles[GoodKind::Bread as usize] = 35;
    stockpiles[GoodKind::Firewood as usize] = 48;
    stockpiles[GoodKind::Timber as usize] = 52;
    stockpiles[GoodKind::Stone as usize] = 20;
    if has_fishing {
        stockpiles[GoodKind::Fish as usize] = 32;
    }
    if regional_goods.contains(&GoodKind::Wool) {
        stockpiles[GoodKind::Wool as usize] = 16;
    }
    if regional_goods.contains(&GoodKind::IronOre) {
        stockpiles[GoodKind::IronOre as usize] = 12;
    }
    if regional_goods.contains(&GoodKind::Salt) {
        stockpiles[GoodKind::Salt as usize] = 14;
    }
    if regional_goods.contains(&GoodKind::Horses) {
        stockpiles[GoodKind::Horses as usize] = 6;
    }

    let mut market_prices = [0u32; GoodKind::COUNT];
    for g in GoodKind::ALL {
        market_prices[g as usize] = g.base_price();
    }

    let start_treasury = world.rng.gen_range_u32(85, 130);
    world.economy_ledger.total_minted_gold += start_treasury as u64;

    let barony_id = TitleId(world.titles.len() as u32);
    let town = Town {
        id: town_id,
        name: town_name.clone(),
        alive: true,
        center,
        landmass_id: land_id,
        barony_title: barony_id,
        culture_id,
        faith_id: None,
        founded_year: 1,
        founding_origin: FoundingOrigin::FirstSettlement,
        founded_by_town: None,
        colony_stage: ColonyStage::Metropole,
        colonial_autonomy_desire: 0,
        stage: SettlementStage::Camp,
        camp_label,
        way_of_life: WayOfLife::FrontierFolk,
        way_of_life_adopted_year: None,
        power_blocs: PowerBlocs {
            nobility: 15,
            burghers: 15,
            clergy: 10,
            folk: 60,
        },
        bloc_dominance_years: 0,
        residents: Vec::new(),
        buildings: Vec::new(),
        properties: Vec::new(),
        scaffolds: Vec::new(),
        wall_tiles: Vec::new(),
        wall_tier: 0,
        wall_expanded_once: false,
        dock_tier: 0,
        port_tile,
        has_ocean_access: has_ocean,
        has_fishing_water: has_fishing,
        bridges: Vec::new(),
        canals_count: 0,
        levees_count: 0,
        paved_roads: false,
        is_border_fortress: false,
        treasury: start_treasury,
        debt_total: 0,
        unpaid_garrison_seasons: 0,
        regional_goods,
        stockpiles,
        market_prices,
        granary_food: 150,
        carrying_capacity: (target_pop as u16 + 12).max(28),
        development: 10,
        unrest: 6,
        in_riot: false,
        in_revolt: false,
        guild_strike_active: false,
        estate_share_bp: 1500,
        trade_trips_this_year: 0,
        trade_trips_last_year: 0,
        last_season_revenue: 0,
        last_season_upkeep: 0,
        iron_deficit_seasons: 0,
        economy: EconomyBreakdown::default(),
        weather: WeatherKind::Clear,
        plague_id: None,
        plague_severity: 0,
        gates_quarantined: false,
        livestock_head: 10,
        active_great_work: None,
        completed_great_works: Vec::new(),
        mythic_site: None,
        relics: Vec::new(),
        era: Era::Era1,
        known_techs,
        tech_progress: BTreeMap::new(),
        active_research_focus: None,
        gear_tier: GearTier::Tier0,
        garrison_strength: 5,
        under_siege: None,
        siege_stores_days: 24,
        blockaded_by: None,
        last_battle: None,
        known_towns: BTreeSet::new(),
        intel: BTreeMap::new(),
        trade_partners: BTreeSet::new(),
        charted_colony_sites: Vec::new(),
        charted_inland_sites: Vec::new(),
        explored_sea_sectors: BTreeSet::new(),
        cultural_isolation_years: 0,
        foreign_rule_years: 0,
        first_field_sown: false,
        first_hut_built: false,
        fleet_roster: FleetRoster::default(),
        last_news_year: BTreeMap::new(),
        rumor_leads: Vec::new(),
        war_scar_seasons: 0,
        war_exhaustion: 0,
        transit_tolls_this_year: 0,
        transit_tolls_last_year: 0,
        seasonal_ledger: TownLedger::default(),
        last_season_ledger: TownLedger::default(),
        credit_frozen_until_year: 0,
        colonial_charter_vassal: false,
        food_price_bp: 100,
        dynamic_wage_bp: 100,
        buildings_rev: 0,
        shipyard_queue: Vec::new(),
        biome_archetype: compute_biome_archetype(world, center, has_ocean),
        control: 100,
        is_exclave: false,
        active_festival: None,
        domestic_pride: 20,
        former_names: Vec::new(),
        cultural_control_years: BTreeMap::new(),
        years_under_foreign_culture: 0,
        years_isolated_from_core: 0,
        dormant_techs: BTreeSet::new(),
        tech_exposure: BTreeMap::new(),
        literacy_pct: 5,
        openness_score: 50,
        guild_import_bounty: None,
        secret_followers: BTreeMap::new(),
        wild_food_base,
        sustainable_food_ema,
        consecutive_starve_seasons: 0,
        crowding_bp: 5000,
        last_unrest_breakdown: Vec::new(),
        pacification_dread: 0,
        rebel_organization: 0,
        rebel_war_chest: 0,
        senate_last_vote: None,
    };
    world.towns.push(town);

    let barony_title = Title {
        id: barony_id,
        tier: TitleTier::Barony,
        name: format!("Chiefdom of {}", town_name),
        color_idx: ((idx * 3 + 2) % 24) as u8,
        holder: None,
        de_facto_liege: None,
        de_jure_liege: None,
        town_id: Some(town_id),
        capital_town: Some(town_id),
        government: GovernmentForm::TribalChiefdom,
        succession_law: SuccessionLaw::Primogeniture,
        crown_authority: AuthorityLevel::Low,
        tax_law: ObligationLevel::Normal,
        levy_law: ObligationLevel::Normal,
        religious_policy_zealous: false,
        vassal_contract: None,
        de_jure_drift: None,
        tenure_years_under_liege: 0,
        crushed_rebellion_until_year: None,
        fealty_sworn_year: None,
        golden_age_years: 0,
        de_jure_cemented: false,
        legitimacy: 72,
        administrative_decadence: 0,
        regent: None,
        council: CouncilSeats::default(),
        war_directive: WarDirective::Auto,
        created_year: 1,
        dissolved_year: None,
        founder_name: String::new(),
        peak_towns: 1,
        peak_tier: TitleTier::Barony,
        fall_cause: None,
        rally_cooldown_days: 0,
        last_law_change_year: 0,
        threat: 0,
        herd_strength: 0,
        vassal_obedience: 75,
    };
    world.titles.push(barony_title);

    // TRUE YEAR-1 WILDERNESS START: ONLY 1 Campfire tile (0 huts, 0 farms, 0 halls)!
    place_starting_building(world, town_id, BuildingKind::Campfire, 1, center, None, false);

    // Spawn viable closed-system founder population (16-18 connected / 24 isolated):
    // 4-6 unrelated founding lineages with staggered couples, children, teens, and elders.
    let num_houses = if target_pop >= 22 { 6usize } else { 4usize };
    let mut chief_id: Option<PersonId> = None;
    let mut spawned_count = 0usize;
    let mut couple_parents: Vec<(HouseId, CultureId, PersonId, PersonId, u16)> =
        Vec::with_capacity(num_houses);

    for h_i in 0..num_houses {
        let house_id = HouseId(world.houses.len() as u32);
        let hh_culture = if world.starting_camps == 1 && h_i >= num_houses - 1 && world.cultures.len() > 1 {
            CultureId(1)
        } else {
            culture_id
        };
        let house_name = pick_phonetic_house_name(world, hh_culture);
        world.houses.push(House {
            id: house_id,
            name: house_name,
            color_idx: ((idx * 4 + h_i * 5) % 24) as u8,
            founder_id: PersonId(world.people.len() as u32),
            head_id: Some(PersonId(world.people.len() as u32)),
            parent_house: None,
            founded_year: 1,
            prestige: if h_i == 0 { 35 } else { 12 },
            bloodline: None,
            legacy_renown: BTreeMap::new(),
            unlocked_legacies: BTreeSet::new(),
            house_memories: Vec::new(),
            blood_feuds: BTreeSet::new(),
        });

        let head_role = if h_i == 0 {
            SocialRole::Ruler {
                primary_title: barony_id,
            }
        } else if h_i == 1 {
            SocialRole::Burgher {
                craft: CraftKind::MasonBuilder,
                rank: BurgherRank::Journeyman,
            }
        } else if h_i == 2 && has_fishing {
            SocialRole::Commoner {
                work: CommonerWork::Fisher,
            }
        } else if h_i % 2 == 1 {
            SocialRole::Commoner {
                work: CommonerWork::Woodcutter,
            }
        } else {
            SocialRole::Commoner {
                work: CommonerWork::FreeholderFarmer,
            }
        };

        let spouse_role = if h_i == 0 {
            SocialRole::LandedNoble { house: house_id }
        } else if h_i % 2 == 0 {
            SocialRole::Commoner {
                work: CommonerWork::Woodcutter,
            }
        } else {
            SocialRole::Commoner {
                work: CommonerWork::FreeholderFarmer,
            }
        };

        let mut head_age = roll_staggered_adult_age(&mut world.rng);
        let spouse_age = roll_staggered_adult_age(&mut world.rng);
        if h_i == num_houses - 1 && head_age < 47 && spouse_age < 47 {
            head_age = world.rng.gen_range_u32(47, 59) as u16;
        }
        let head_id = spawn_founding_person(
            world,
            town_id,
            house_id,
            hh_culture,
            Gender::Male,
            head_age,
            head_role,
            if h_i == 0 { 42 } else { 18 },
        );
        let spouse_id = spawn_founding_person(
            world,
            town_id,
            house_id,
            hh_culture,
            Gender::Female,
            spouse_age,
            spouse_role,
            if h_i == 0 { 22 } else { 12 },
        );
        spawned_count += 2;

        if let Some(h) = world.houses.get_mut(house_id.index()) {
            h.founder_id = head_id;
            h.head_id = Some(head_id);
        }
        if let Some(p) = world.person_mut(head_id) {
            p.spouse = Some(spouse_id);
        }
        if let Some(p) = world.person_mut(spouse_id) {
            p.spouse = Some(head_id);
        }

        if h_i == 0 {
            chief_id = Some(head_id);
            let chief_full = world.full_name(head_id);
            if let Some(t) = world.title_mut(barony_id) {
                t.holder = Some(head_id);
                t.founder_name = chief_full;
            }
        }
        couple_parents.push((house_id, hh_culture, head_id, spouse_id, head_age.min(spouse_age)));
    }

    // Fill remaining slots up to `target_pop` with staggered children/teens & unmarried young adults/elders
    let mut extra_i = 0usize;
    while spawned_count < target_pop {
        let (house_id, hh_culture, head_id, spouse_id, min_parent_age) =
            couple_parents[extra_i % couple_parents.len()];
        let gender = if extra_i.is_multiple_of(2) {
            Gender::Male
        } else {
            Gender::Female
        };
        if extra_i % 3 != 2 {
            let max_kid = min_parent_age.saturating_sub(15).clamp(2, 15) as u32;
            let kid_age = world.rng.gen_range_u32(2, max_kid + 1) as u16;
            let kid_id = spawn_founding_person(
                world,
                town_id,
                house_id,
                hh_culture,
                gender,
                kid_age,
                SocialRole::Child,
                0,
            );
            if let Some(k) = world.person_mut(kid_id) {
                k.father = Some(head_id);
                k.mother = Some(spouse_id);
            }
            if let Some(f) = world.person_mut(head_id) {
                f.children.push(kid_id);
            }
            if let Some(m) = world.person_mut(spouse_id) {
                m.children.push(kid_id);
            }
        } else {
            let adult_age = roll_staggered_adult_age(&mut world.rng);
            let role = if extra_i.is_multiple_of(2) {
                SocialRole::Commoner {
                    work: CommonerWork::FreeholderFarmer,
                }
            } else {
                SocialRole::Commoner {
                    work: CommonerWork::Woodcutter,
                }
            };
            let _ = spawn_founding_person(
                world,
                town_id,
                house_id,
                hh_culture,
                gender,
                adult_age,
                role,
                14,
            );
        }
        spawned_count += 1;
        extra_i += 1;
    }

    // Record starting camp terrain as discovered
    let start_terrain = world.tile(center.0, center.1).terrain;
    world.discovered_terrains.insert(start_terrain);

    let pop = world.town(town_id).map(|t| t.residents.len()).unwrap_or(0);
    if let Some(t) = world.town_mut(town_id) {
        t.stage = SettlementStage::from_pop(pop);
    }

    claim_town_territory(world, town_id, 7);

    // Log authentic Year-1 wilderness arrival & founding chronicles
    let chief_actors: Vec<PersonId> = chief_id.into_iter().collect();
    let leader_name = chief_id
        .map(|cid| world.full_name(cid))
        .unwrap_or_else(|| "The founders".to_string());
    let arrival_id = crate::chronicle::log_chronicle(
        world,
        ChronicleCategory::Founding,
        true,
        format!("{} wanderers led by {} arrived in an untouched land", pop, leader_name),
        format!(
            "A small frontier band kindled a lone campfire around {}.",
            town_name
        ),
        Some(town_id),
        Some(center),
        chief_actors.clone(),
        None,
    );
    crate::chronicle::log_chronicle(
        world,
        ChronicleCategory::Founding,
        true,
        format!("{} led the first people to settle at {}", leader_name, town_name),
        format!(
            "The band of {} claimed a hearth at {} with bare hands and timber.",
            pop, town_name
        ),
        Some(town_id),
        Some(center),
        chief_actors,
        Some(arrival_id),
    );

    town_id
}

/// Spawns a nomadic Year-1 band of 8 wanderers starting 4-6 walkable tiles away from `target_site`
/// (true `Towns 0` wilderness arrival!). Found later by `found_town_from_band`.
fn create_wanderer_band(
    world: &mut SimWorld,
    target_site: (u16, u16),
    culture_id: CultureId,
    idx: usize,
    target_pop: usize,
) {
    let unique_name = pick_phonetic_town_name(world, culture_id);

    // Pick a walkable start tile 4-6 tiles from `target_site` on the same landmass
    let target_land_id = crate::topology::landmass_at(world, target_site.0, target_site.1);
    let mut start_tile = target_site;
    let offsets: [(i32, i32); 8] = [
        (-5, -2), (5, -2), (-4, 4), (4, 4),
        (-5, 0), (5, 0), (0, -5), (0, 5),
    ];
    for i in 0..offsets.len() {
        let (ox, oy) = offsets[(idx + i) % offsets.len()];
        let nx = (target_site.0 as i32 + ox).clamp(2, world.width as i32 - 3) as u16;
        let ny = (target_site.1 as i32 + oy).clamp(2, world.height as i32 - 3) as u16;
        if crate::topology::is_passable_on_foot(world, nx, ny)
            && crate::topology::landmass_at(world, nx, ny) == target_land_id
            && world.tile(nx, ny).building.is_none()
        {
            start_tile = (nx, ny);
            break;
        }
    }

    let placeholder_town = TownId(idx as u32);
    let num_houses = if target_pop >= 22 { 6usize } else { 4usize };
    let mut members: Vec<PersonId> = Vec::with_capacity(target_pop);
    let mut leader_id = PersonId(0);
    let mut couple_parents: Vec<(HouseId, PersonId, PersonId, u16)> =
        Vec::with_capacity(num_houses);

    for h_i in 0..num_houses {
        let house_id = HouseId(world.houses.len() as u32);
        let house_name = pick_phonetic_house_name(world, culture_id);
        let first_pid = PersonId(world.people.len() as u32);
        world.houses.push(House {
            id: house_id,
            name: house_name,
            color_idx: ((idx * 4 + h_i * 5) % 24) as u8,
            founder_id: first_pid,
            head_id: Some(first_pid),
            parent_house: None,
            founded_year: 1,
            prestige: if h_i == 0 { 35 } else { 12 },
            bloodline: None,
            legacy_renown: BTreeMap::new(),
            unlocked_legacies: BTreeSet::new(),
            house_memories: Vec::new(),
            blood_feuds: BTreeSet::new(),
        });

        let head_role = if h_i == 1 {
            SocialRole::Burgher {
                craft: CraftKind::MasonBuilder,
                rank: BurgherRank::Journeyman,
            }
        } else if h_i % 2 == 1 {
            SocialRole::Commoner {
                work: CommonerWork::Woodcutter,
            }
        } else {
            SocialRole::Commoner {
                work: CommonerWork::FreeholderFarmer,
            }
        };
        let spouse_role = if h_i == 0 {
            SocialRole::LandedNoble { house: house_id }
        } else if h_i % 2 == 0 {
            SocialRole::Commoner {
                work: CommonerWork::Woodcutter,
            }
        } else {
            SocialRole::Commoner {
                work: CommonerWork::FreeholderFarmer,
            }
        };
        let mut head_age = roll_staggered_adult_age(&mut world.rng);
        let spouse_age = roll_staggered_adult_age(&mut world.rng);
        if h_i == num_houses - 1 && head_age < 47 && spouse_age < 47 {
            head_age = world.rng.gen_range_u32(47, 59) as u16;
        }
        let head_id = spawn_founding_person(
            world,
            placeholder_town,
            house_id,
            culture_id,
            Gender::Male,
            head_age,
            head_role,
            if h_i == 0 { 42 } else { 18 },
        );
        let spouse_id = spawn_founding_person(
            world,
            placeholder_town,
            house_id,
            culture_id,
            Gender::Female,
            spouse_age,
            spouse_role,
            if h_i == 0 { 22 } else { 12 },
        );
        if let Some(p) = world.person_mut(head_id) {
            p.tile = start_tile;
            p.prev_tile = start_tile;
            p.walk_target = Some(target_site);
            p.spouse = Some(spouse_id);
        }
        if let Some(p) = world.person_mut(spouse_id) {
            p.tile = start_tile;
            p.prev_tile = start_tile;
            p.walk_target = Some(target_site);
            p.spouse = Some(head_id);
        }
        if let Some(h) = world.houses.get_mut(house_id.index()) {
            h.founder_id = head_id;
            h.head_id = Some(head_id);
        }
        members.push(head_id);
        members.push(spouse_id);
        if h_i == 0 {
            leader_id = head_id;
        }
        couple_parents.push((house_id, head_id, spouse_id, head_age.min(spouse_age)));
    }

    let mut extra_i = 0usize;
    while members.len() < target_pop {
        let (house_id, head_id, spouse_id, min_parent_age) =
            couple_parents[extra_i % couple_parents.len()];
        let gender = if extra_i.is_multiple_of(2) {
            Gender::Male
        } else {
            Gender::Female
        };
        if extra_i % 3 != 2 {
            let max_kid = min_parent_age.saturating_sub(15).clamp(2, 15) as u32;
            let kid_age = world.rng.gen_range_u32(2, max_kid + 1) as u16;
            let kid_id = spawn_founding_person(
                world,
                placeholder_town,
                house_id,
                culture_id,
                gender,
                kid_age,
                SocialRole::Child,
                0,
            );
            if let Some(k) = world.person_mut(kid_id) {
                k.tile = start_tile;
                k.prev_tile = start_tile;
                k.walk_target = Some(target_site);
                k.father = Some(head_id);
                k.mother = Some(spouse_id);
            }
            if let Some(f) = world.person_mut(head_id) {
                f.children.push(kid_id);
            }
            if let Some(m) = world.person_mut(spouse_id) {
                m.children.push(kid_id);
            }
            members.push(kid_id);
        } else {
            let adult_age = roll_staggered_adult_age(&mut world.rng);
            let role = if extra_i.is_multiple_of(2) {
                SocialRole::Commoner {
                    work: CommonerWork::FreeholderFarmer,
                }
            } else {
                SocialRole::Commoner {
                    work: CommonerWork::Woodcutter,
                }
            };
            let pid = spawn_founding_person(
                world,
                placeholder_town,
                house_id,
                culture_id,
                gender,
                adult_age,
                role,
                14,
            );
            if let Some(p) = world.person_mut(pid) {
                p.tile = start_tile;
                p.prev_tile = start_tile;
                p.walk_target = Some(target_site);
            }
            members.push(pid);
        }
        extra_i += 1;
    }

    // Spread all founding band members across distinct walkable tiles within r=0..=6 of start_tile
    let mut used_tiles: BTreeSet<(u16, u16)> = world
        .people
        .iter()
        .filter(|p| p.alive && !members.contains(&p.id))
        .map(|p| p.tile)
        .collect();
    for &pid in &members {
        let mut chosen_tile = start_tile;
        'ring: for r in 0i32..=6 {
            for dy in -r..=r {
                for dx in -r..=r {
                    if dx.abs().max(dy.abs()) != r {
                        continue;
                    }
                    let nx = start_tile.0 as i32 + dx;
                    let ny = start_tile.1 as i32 + dy;
                    if world.in_bounds(nx, ny) {
                        let cand = (nx as u16, ny as u16);
                        if crate::topology::is_passable_on_foot(world, cand.0, cand.1)
                            && !used_tiles.contains(&cand)
                        {
                            chosen_tile = cand;
                            break 'ring;
                        }
                    }
                }
            }
        }
        used_tiles.insert(chosen_tile);
        if let Some(p) = world.person_mut(pid) {
            p.tile = chosen_tile;
            p.prev_tile = chosen_tile;
            p.visited_towns.clear();
            p.vis.x = chosen_tile.0 as f32 + 0.5;
            p.vis.y = chosen_tile.1 as f32 + 0.5;
            p.vis.initialized = true;
        }
    }

    // Partial Nomadism (~25% of Year-1 bands start as nomadic foragers/raiders tracking deer herds!)
    let is_nomadic = idx > 0 && idx % 4 == 2;
    let leader_name = world.full_name(leader_id);
    world.wanderer_bands.push(WandererBand {
        id: world.wanderer_bands.len() as u16,
        leader: leader_id,
        members,
        culture_id,
        tile: start_tile,
        target_site,
        town_name: unique_name,
        campfire_lit: false,
        camp_days: 0,
        founded_town: None,
        is_nomadic,
        nomad_migrations_left: if is_nomadic { 2 } else { 0 },
        nomad_raid_cooldown: 0,
    });

    let (headline, why) = if is_nomadic {
        (
            format!("Nomadic band led by {} roams the wilds tracking deer herds", leader_name),
            "Foragers and hunters follow wild game across the frontier before adopting agriculture.".to_string(),
        )
    } else {
        (
            format!("{} wanderers led by {} arrived in an untouched land", target_pop, leader_name),
            "A small band treks across open country searching for timber, water, and shelter.".to_string(),
        )
    };
    crate::chronicle::log_chronicle(
        world,
        ChronicleCategory::Founding,
        true,
        headline,
        why,
        None,
        Some(start_tile),
        vec![leader_id],
        None,
    );
}

/// Converts a settled `WandererBand` into a living hamlet (`Town` + `Title` + `Campfire`
/// + initial `Dwelling` scaffolds queued so builders visibly haul logs & raise roofs!).
pub fn found_town_from_band(world: &mut SimWorld, band_idx: usize) -> TownId {
    let (center, culture_id, town_name, raw_leader, raw_members) = {
        let b = &world.wanderer_bands[band_idx];
        (b.target_site, b.culture_id, b.town_name.clone(), b.leader, b.members.clone())
    };
    let members: Vec<PersonId> = raw_members
        .into_iter()
        .filter(|&pid| world.person(pid).is_some_and(|p| p.alive))
        .collect();
    let leader = if world.person(raw_leader).is_some_and(|p| p.alive) {
        raw_leader
    } else {
        members.first().copied().unwrap_or(raw_leader)
    };
    let town_id = TownId(world.towns.len() as u32);
    let idx = town_id.index();
    let target_pop = members.len().max(14);
    let land_id = crate::topology::landmass_at(world, center.0, center.1);
    let wild_food_base = crate::demography::compute_town_wild_food_base(world, center);
    let sustainable_food_ema = (wild_food_base.saturating_mul(2)).max((target_pop as u16) * 2 + 8);
    let port_tile = find_initial_port_tile(world, center, land_id);
    let has_ocean = port_tile.is_some();
    let has_fishing = has_ocean || has_nearby_fishing_water(world, center);
    let camp_label = choose_camp_label(world, center, has_fishing);
    let regional_goods = compute_regional_goods(world, center, has_fishing);

    let mut known_techs = BTreeSet::new();
    known_techs.insert(TechId::Agriculture);
    known_techs.insert(TechId::Carpentry);
    if has_ocean
        && matches!(
            world.preset,
            WorldPreset::ShatteredArchipelago
                | WorldPreset::FracturedFjordsNorth
                | WorldPreset::InlandSeaRing
                | WorldPreset::OldWorldAndNewWorld
                | WorldPreset::TwinContinentsStrait
        )
    {
        known_techs.insert(TechId::Sailing);
    }

    let mut stockpiles = [0u32; GoodKind::COUNT];
    stockpiles[GoodKind::Grain as usize] = 65;
    stockpiles[GoodKind::Bread as usize] = 35;
    stockpiles[GoodKind::Firewood as usize] = 48;
    stockpiles[GoodKind::Timber as usize] = 64;
    stockpiles[GoodKind::Stone as usize] = 20;
    if has_fishing {
        stockpiles[GoodKind::Fish as usize] = 32;
    }
    if regional_goods.contains(&GoodKind::Wool) {
        stockpiles[GoodKind::Wool as usize] = 16;
    }
    if regional_goods.contains(&GoodKind::IronOre) {
        stockpiles[GoodKind::IronOre as usize] = 12;
    }
    if regional_goods.contains(&GoodKind::Salt) {
        stockpiles[GoodKind::Salt as usize] = 14;
    }
    if regional_goods.contains(&GoodKind::Horses) {
        stockpiles[GoodKind::Horses as usize] = 6;
    }
    let mut market_prices = [0u32; GoodKind::COUNT];
    for g in GoodKind::ALL {
        market_prices[g as usize] = g.base_price();
    }

    let start_treasury = world.rng.gen_range_u32(85, 130);
    world.economy_ledger.total_minted_gold += start_treasury as u64;

    let barony_id = TitleId(world.titles.len() as u32);
    let town = Town {
        id: town_id,
        name: town_name.clone(),
        alive: true,
        center,
        landmass_id: land_id,
        barony_title: barony_id,
        culture_id,
        faith_id: None,
        founded_year: world.clock.year,
        founding_origin: FoundingOrigin::FirstSettlement,
        founded_by_town: None,
        colony_stage: ColonyStage::Metropole,
        colonial_autonomy_desire: 0,
        stage: SettlementStage::Camp,
        camp_label,
        way_of_life: WayOfLife::FrontierFolk,
        way_of_life_adopted_year: None,
        power_blocs: PowerBlocs {
            nobility: 15,
            burghers: 15,
            clergy: 10,
            folk: 60,
        },
        bloc_dominance_years: 0,
        residents: members.clone(),
        buildings: Vec::new(),
        properties: Vec::new(),
        scaffolds: Vec::new(),
        wall_tiles: Vec::new(),
        wall_tier: 0,
        wall_expanded_once: false,
        dock_tier: 0,
        port_tile,
        has_ocean_access: has_ocean,
        has_fishing_water: has_fishing,
        bridges: Vec::new(),
        canals_count: 0,
        levees_count: 0,
        paved_roads: false,
        is_border_fortress: false,
        treasury: start_treasury,
        debt_total: 0,
        unpaid_garrison_seasons: 0,
        regional_goods,
        stockpiles,
        market_prices,
        granary_food: 150,
        carrying_capacity: (target_pop as u16 + 12).max(28),
        development: 10,
        unrest: 6,
        in_riot: false,
        in_revolt: false,
        guild_strike_active: false,
        estate_share_bp: 1500,
        trade_trips_this_year: 0,
        trade_trips_last_year: 0,
        last_season_revenue: 0,
        last_season_upkeep: 0,
        iron_deficit_seasons: 0,
        economy: EconomyBreakdown::default(),
        weather: WeatherKind::Clear,
        plague_id: None,
        plague_severity: 0,
        gates_quarantined: false,
        livestock_head: 10,
        active_great_work: None,
        completed_great_works: Vec::new(),
        mythic_site: None,
        relics: Vec::new(),
        era: Era::Era1,
        known_techs,
        tech_progress: BTreeMap::new(),
        active_research_focus: None,
        gear_tier: GearTier::Tier0,
        garrison_strength: 5,
        under_siege: None,
        siege_stores_days: 24,
        blockaded_by: None,
        last_battle: None,
        known_towns: BTreeSet::new(),
        intel: BTreeMap::new(),
        trade_partners: BTreeSet::new(),
        charted_colony_sites: Vec::new(),
        charted_inland_sites: Vec::new(),
        explored_sea_sectors: BTreeSet::new(),
        cultural_isolation_years: 0,
        foreign_rule_years: 0,
        first_field_sown: false,
        first_hut_built: false,
        fleet_roster: FleetRoster::default(),
        last_news_year: BTreeMap::new(),
        rumor_leads: Vec::new(),
        war_scar_seasons: 0,
        war_exhaustion: 0,
        transit_tolls_this_year: 0,
        transit_tolls_last_year: 0,
        seasonal_ledger: TownLedger::default(),
        last_season_ledger: TownLedger::default(),
        credit_frozen_until_year: 0,
        colonial_charter_vassal: false,
        food_price_bp: 100,
        dynamic_wage_bp: 100,
        buildings_rev: 0,
        shipyard_queue: Vec::new(),
        biome_archetype: compute_biome_archetype(world, center, has_ocean),
        control: 100,
        is_exclave: false,
        active_festival: None,
        domestic_pride: 20,
        former_names: Vec::new(),
        cultural_control_years: BTreeMap::new(),
        years_under_foreign_culture: 0,
        years_isolated_from_core: 0,
        dormant_techs: BTreeSet::new(),
        tech_exposure: BTreeMap::new(),
        literacy_pct: 5,
        openness_score: 50,
        guild_import_bounty: None,
        secret_followers: BTreeMap::new(),
        wild_food_base,
        sustainable_food_ema,
        consecutive_starve_seasons: 0,
        crowding_bp: 5000,
        last_unrest_breakdown: Vec::new(),
        pacification_dread: 0,
        rebel_organization: 0,
        rebel_war_chest: 0,
        senate_last_vote: None,
    };
    world.towns.push(town);

    let leader_name = world.full_name(leader);
    world.titles.push(Title {
        id: barony_id,
        tier: TitleTier::Barony,
        name: format!("Chiefdom of {}", town_name),
        color_idx: ((idx * 3 + 2) % 24) as u8,
        holder: Some(leader),
        de_facto_liege: None,
        de_jure_liege: None,
        town_id: Some(town_id),
        capital_town: Some(town_id),
        government: GovernmentForm::TribalChiefdom,
        succession_law: SuccessionLaw::Primogeniture,
        crown_authority: AuthorityLevel::Low,
        tax_law: ObligationLevel::Normal,
        levy_law: ObligationLevel::Normal,
        religious_policy_zealous: false,
        vassal_contract: None,
        de_jure_drift: None,
        tenure_years_under_liege: 0,
        crushed_rebellion_until_year: None,
        fealty_sworn_year: None,
        golden_age_years: 0,
        de_jure_cemented: false,
        legitimacy: 72,
        administrative_decadence: 0,
        regent: None,
        council: CouncilSeats::default(),
        war_directive: WarDirective::Auto,
        created_year: world.clock.year,
        dissolved_year: None,
        founder_name: leader_name.clone(),
        peak_towns: 1,
        peak_tier: TitleTier::Barony,
        fall_cause: None,
        rally_cooldown_days: 0,
        last_law_change_year: 0,
        threat: 0,
        herd_strength: 0,
        vassal_obedience: 75,
    });

    for &pid in &members {
        if let Some(p) = world.person_mut(pid) {
            p.home_town = town_id;
            p.visited_towns.insert(town_id);
            if pid == leader {
                p.role = SocialRole::Ruler {
                    primary_title: barony_id,
                };
            }
        }
    }

    place_starting_building(world, town_id, BuildingKind::Campfire, 1, center, None, false);
    claim_town_territory(world, town_id, 7);

    // Queue 2 starter Dwelling scaffolds so builders immediately haul logs & raise roofs!
    let _ = crate::buildings::queue_scaffold(world, town_id, BuildingKind::Dwelling, 1, None);
    let _ = crate::buildings::queue_scaffold(world, town_id, BuildingKind::Dwelling, 1, None);

    let rid = world.tile(center.0, center.1).region_id;
    if let Some(reg) = world.regions.get_mut(rid.index()) {
        if reg.discovered_year.is_none() {
            reg.discovered_year = Some(world.clock.year);
            reg.discovered_by = Some(leader);
        }
    }
    let start_terrain = world.tile(center.0, center.1).terrain;
    world.discovered_terrains.insert(start_terrain);

    crate::chronicle::log_chronicle(
        world,
        ChronicleCategory::Founding,
        true,
        format!("{} led the wanderers to found {}", leader_name, town_name),
        format!(
            "A band of {} built their first hearth at {} and raised timber scaffolds.",
            members.len(),
            town_name
        ),
        Some(town_id),
        Some(center),
        vec![leader],
        None,
    );

    town_id
}

fn find_initial_port_tile(
    world: &SimWorld,
    center: (u16, u16),
    land_id: u16,
) -> Option<(u16, u16)> {
    let mut best: Option<(u32, (u16, u16))> = None;
    for dy in -5i32..=5 {
        for dx in -5i32..=5 {
            let nx = center.0 as i32 + dx;
            let ny = center.1 as i32 + dy;
            if !world.in_bounds(nx, ny) {
                continue;
            }
            let (ux, uy) = (nx as u16, ny as u16);
            let d2 = (dx * dx + dy * dy) as u32;
            if d2 <= 28
                && crate::topology::is_ocean_tile(world, ux, uy)
                && crate::topology::tile_touches_landmass(world, ux, uy, land_id)
                && best.is_none_or(|(bd, _)| d2 < bd)
            {
                best = Some((d2, (ux, uy)));
            }
        }
    }
    best.map(|(_, p)| p)
}

fn has_nearby_fishing_water(world: &SimWorld, center: (u16, u16)) -> bool {
    for dy in -4i32..=4 {
        for dx in -4i32..=4 {
            let nx = center.0 as i32 + dx;
            let ny = center.1 as i32 + dy;
            if world.in_bounds(nx, ny)
                && crate::topology::is_fishing_water_tile(world, nx as u16, ny as u16)
            {
                return true;
            }
        }
    }
    false
}

fn place_starting_building(
    world: &mut SimWorld,
    town_id: TownId,
    kind: BuildingKind,
    tier: u8,
    tile_pos: (u16, u16),
    owner_id: Option<PersonId>,
    is_noble_estate: bool,
) -> Option<PropertyId> {
    let bid = BuildingId(world.buildings.len() as u32);
    let mut prop_out = None;
    let needs_prop = matches!(
        kind,
        BuildingKind::Dwelling | BuildingKind::FarmPlot | BuildingKind::Pasture
    );
    if needs_prop {
        let pid = PropertyId(world.properties.len() as u32);
        world.properties.push(Property {
            id: pid,
            town_id,
            building_id: bid,
            kind,
            owner_id,
            tenants: Vec::new(),
            apprentices: Vec::new(),
            estimated_value: if is_noble_estate { 55 } else { 25 },
            rent_per_season: if is_noble_estate { 4 } else { 2 },
            is_noble_estate,
        });
        if let Some(t) = world.town_mut(town_id) {
            t.properties.push(pid);
        }
        prop_out = Some(pid);
    }

    world.buildings.push(Building {
        id: bid,
        town_id,
        kind,
        tier,
        tile: tile_pos,
        condition: 100,
        property_id: prop_out,
        crop_kind: CropKind::Wheat,
        crop_growth: 0,
        soil_health: 100,
        abandoned_years: 0,
        great_work: None,
    });
    if let Some(t) = world.town_mut(town_id) {
        t.buildings.push(bid);
    }
    if world.in_bounds(tile_pos.0 as i32, tile_pos.1 as i32) {
        world.tile_mut(tile_pos.0, tile_pos.1).building = Some(bid);
    }
    prop_out
}

#[allow(clippy::too_many_arguments)]
fn spawn_founding_person(
    world: &mut SimWorld,
    town_id: TownId,
    house_id: HouseId,
    culture_id: CultureId,
    gender: Gender,
    age: u16,
    role: SocialRole,
    starting_wealth: u32,
) -> PersonId {
    let pid = PersonId(world.people.len() as u32);
    let (profile, dialect_seed) = world
        .culture(culture_id)
        .map(|c| (c.phonetics, c.dialect_seed))
        .unwrap_or((PhoneticProfile::RiverineSoft, 1));
    let first_name = crate::culture_faith::generate_phonetic_name(
        profile,
        dialect_seed,
        &mut world.rng,
        "person",
    );
    let (mind, traits) = generate_mind_and_traits(&mut world.rng);
    let appearance = random_appearance(&mut world.rng);
    let center = world.town(town_id).map(|t| t.center).unwrap_or((10, 10));
    let slot_idx = world.town(town_id).map(|t| t.residents.len()).unwrap_or(0);
    // Spread starting founders organically across distinct walkable tiles (r=1..=6) so nobody stacks!
    let mut start_tile = center;
    'ring: for r in 1i32..=6 {
        for dy in -r..=r {
            for dx in -r..=r {
                if dx.abs().max(dy.abs()) != r {
                    continue;
                }
                let nx = center.0 as i32 + dx;
                let ny = center.1 as i32 + dy;
                if world.in_bounds(nx, ny) {
                    let (ux, uy) = (nx as u16, ny as u16);
                    if crate::topology::is_passable_on_foot(world, ux, uy)
                        && !world.people.iter().any(|p| p.alive && p.tile == (ux, uy))
                    {
                        start_tile = (ux, uy);
                        break 'ring;
                    }
                }
            }
        }
    }
    // Give each wanderer a distinct initial scouting/foraging walk_target (r=3..6)
    const SCOUT_OFFSETS: [(i32, i32); 8] = [
        (4, -2), (-4, 2), (2, 4), (-2, -4),
        (5, 2), (-5, -2), (0, 5), (0, -5),
    ];
    let mut initial_target = None;
    let (sdx, sdy) = SCOUT_OFFSETS[slot_idx % SCOUT_OFFSETS.len()];
    for step in 0i32..3 {
        let scale_dx = sdx - sdx.signum() * step;
        let scale_dy = sdy - sdy.signum() * step;
        let nx = center.0 as i32 + scale_dx;
        let ny = center.1 as i32 + scale_dy;
        if world.in_bounds(nx, ny) && crate::topology::is_passable_on_foot(world, nx as u16, ny as u16) {
            initial_target = Some((nx as u16, ny as u16));
            break;
        }
    }

    let skills = Skills {
        combat: world.rng.gen_range_u32(15, 55) as u8,
        leadership: world.rng.gen_range_u32(15, 60) as u8,
        diplomacy: world.rng.gen_range_u32(15, 55) as u8,
        intrigue: world.rng.gen_range_u32(10, 50) as u8,
        scholarship: world.rng.gen_range_u32(15, 55) as u8,
        trading: world.rng.gen_range_u32(15, 55) as u8,
        farming: world.rng.gen_range_u32(20, 65) as u8,
        crafting: world.rng.gen_range_u32(18, 60) as u8,
        foraging: world.rng.gen_range_u32(20, 65) as u8,
        exploration: world.rng.gen_range_u32(15, 55) as u8,
    };

    world.economy_ledger.total_minted_gold += starting_wealth as u64;

    let effective_role = if age < 16 { SocialRole::Child } else { role };
    let initial_task = match effective_role {
        SocialRole::Child => TownTask::Playing,
        SocialRole::Ruler { .. } => TownTask::Inspecting,
        SocialRole::Commoner {
            work: CommonerWork::Woodcutter,
        } => TownTask::ChoppingWood,
        SocialRole::Commoner {
            work: CommonerWork::Fisher,
        } => TownTask::Fishing,
        SocialRole::Burgher { .. } => TownTask::Foraging,
        _ => {
            if slot_idx.is_multiple_of(2) {
                TownTask::Exploring
            } else {
                TownTask::Foraging
            }
        }
    };
    let person = Person {
        id: pid,
        first_name,
        house_id,
        gender,
        birth_year: 1u32.saturating_sub(age as u32),
        age,
        alive: true,
        appearance,
        home_town: town_id,
        tile: start_tile,
        prev_tile: start_tile,
        walk_target: initial_target,
        walk_path: Vec::new(),
        carrying: CarryKind::None,
        vis: PersonVisState::default(),
        culture_id,
        faith_id: None,
        role: effective_role,
        occupation_locked: false,
        workplace: None,
        daily_order: DailyOrder::WorkFocus,
        activity: ActivityMode::InTown { task: initial_task },
        health: world.rng.gen_range_u32(82, 100) as u8,
        hunger: 90,
        thirst: 95,
        energy: 90,
        company: 75,
        stress: world.rng.gen_range_u32(0, 14) as u8,
        mind,
        traits,
        coping_traits: Vec::new(),
        skills,
        wealth: starting_wealth,
        prestige: if matches!(effective_role, SocialRole::Ruler { .. }) {
            30
        } else {
            5
        },
        gold_debt: 0,
        father: None,
        mother: None,
        spouse: None,
        betrothal: None,
        children: Vec::new(),
        guardian: None,
        wards: Vec::new(),
        is_diplomatic_hostage_of: None,
        is_bastard: false,
        is_knight: false,
        traitor_revocation_cause: false,
        exiled_from: None,
        child_of_prophecy: false,
        blessed_until_year: None,
        plague_immune: BTreeSet::new(),
        bloodline: None,
        relations: BTreeMap::new(),
        opinion_modifiers: BTreeMap::new(),
        claims: Vec::new(),
        owned_properties: Vec::new(),
        home_property: None,
        artifacts: Vec::new(),
        life_path: None,
        ambition: None,
        ambition_progress: 0,
        memories: Vec::new(),
        epitaph: None,
        cooldowns: BTreeMap::new(),
            memory_bank: None,
            conqueror_until_year: None,
        immune_strains_mask: 0,
        visited_towns: BTreeSet::from([town_id]),
    };
    world.people.push(person);
    if let Some(t) = world.town_mut(town_id) {
        t.residents.push(pid);
    }
    pid
}

/// Rolls 1-2 deterministic `WorldSeedQuirk`s giving each generated world unique macro flavor.
fn roll_world_seed_quirks(world: &mut SimWorld) {
    world.seed_quirks.clear();
    let mut pool = WorldSeedQuirk::ALL.to_vec();
    world.rng.shuffle(&mut pool);
    let count = if world.rng.chance_pct(55) { 2 } else { 1 };
    for q in pool.into_iter().take(count) {
        world.seed_quirks.push(q);
    }
}

/// Computes the dominant `BiomeArchetype` for a settlement centered at `center`.
pub fn compute_biome_archetype(
    world: &SimWorld,
    center: (u16, u16),
    has_ocean: bool,
) -> BiomeArchetype {
    if world.preset == WorldPreset::ShatteredArchipelago {
        return BiomeArchetype::Archipelago;
    }
    let mut floodplain = 0u32;
    let mut steppe = 0u32;
    let mut highland = 0u32;
    let mut deepwoods = 0u32;
    let mut tundra = 0u32;
    let mut ocean = 0u32;
    for dy in -6i32..=6 {
        for dx in -6i32..=6 {
            let nx = center.0 as i32 + dx;
            let ny = center.1 as i32 + dy;
            if !world.in_bounds(nx, ny) {
                continue;
            }
            let (ux, uy) = (nx as u16, ny as u16);
            match world.tile(ux, uy).terrain {
                TerrainKind::DeepOcean | TerrainKind::ShallowWater => ocean += 1,
                TerrainKind::FertileFloodplain
                | TerrainKind::Plains
                | TerrainKind::River
                | TerrainKind::Marsh => floodplain += 1,
                TerrainKind::Steppe
                | TerrainKind::Savanna
                | TerrainKind::Desert
                | TerrainKind::Oasis
                | TerrainKind::SaltFlat => steppe += 1,
                TerrainKind::Hills
                | TerrainKind::Mountain
                | TerrainKind::SnowPeak
                | TerrainKind::MountainPass => highland += 1,
                TerrainKind::Forest | TerrainKind::DenseDeepwoods | TerrainKind::Jungle => {
                    deepwoods += 1
                }
                TerrainKind::Tundra | TerrainKind::Taiga => tundra += 1,
                _ => {}
            }
        }
    }
    if has_ocean && ocean >= 48 {
        return BiomeArchetype::Archipelago;
    }
    let scores = [
        (floodplain, BiomeArchetype::Floodplain),
        (steppe, BiomeArchetype::Steppe),
        (highland, BiomeArchetype::Highland),
        (deepwoods, BiomeArchetype::Deepwoods),
        (tundra, BiomeArchetype::Tundra),
    ];
    scores
        .into_iter()
        .max_by_key(|&(c, a)| (c, a))
        .map(|(_, a)| a)
        .unwrap_or(BiomeArchetype::Floodplain)
}

/// Places 6-10 unique, geography-matched `WorldLandmark`s across the map,
/// strictly avoiding overlaps with `MythicSite`s, buildings, walls, and town centers.
fn place_world_landmarks(world: &mut SimWorld) {
    world.landmarks.clear();
    let target = world.rng.gen_range_u32(6, 11) as usize;
    let mut kinds = LandmarkKind::ALL.to_vec();
    world.rng.shuffle(&mut kinds);
    // If target > 8, append 2 extra shuffled kinds so we can reach 9-10 landmarks cleanly
    let mut extra = LandmarkKind::ALL.to_vec();
    world.rng.shuffle(&mut extra);
    kinds.extend(extra.into_iter().take(4));

    let prefixes = [
        "Ashen", "Iron", "Sunken", "Elder", "Storm", "Gilded", "Frost", "Crimson", "Whispering",
        "Silent", "Shattered", "High", "Sunless", "Azure",
    ];
    let mut placed: Vec<(u16, u16)> = Vec::new();
    let mut used_names: BTreeSet<String> = BTreeSet::new();
    let scan_step = (world.width / 120).max(2) as usize;

    for kind in kinds {
        if world.landmarks.len() >= target {
            break;
        }
        let mut pool: Vec<(u16, u16)> = Vec::new();
        for y in (6..world.height.saturating_sub(6)).step_by(scan_step) {
            for x in (6..world.width.saturating_sub(6)).step_by(scan_step) {
                let t = world.tile(x, y);
                if t.site.is_some() || t.building.is_some() || t.wall != WallKind::None {
                    continue;
                }
                if world.towns.iter().any(|tw| {
                    let dx = tw.center.0.abs_diff(x) as u32;
                    let dy = tw.center.1.abs_diff(y) as u32;
                    dx * dx + dy * dy < 36
                }) {
                    continue;
                }
                if placed.iter().any(|&(px, py)| {
                    let dx = px.abs_diff(x) as u32;
                    let dy = py.abs_diff(y) as u32;
                    dx * dx + dy * dy < 14 * 14
                }) {
                    continue;
                }
                let ok = match kind {
                    LandmarkKind::VolcanicCaldera => {
                        matches!(t.terrain, TerrainKind::Mountain | TerrainKind::SnowPeak | TerrainKind::Hills)
                    }
                    LandmarkKind::IronGatePass => {
                        matches!(t.terrain, TerrainKind::MountainPass | TerrainKind::Hills)
                    }
                    LandmarkKind::GrandRiverDelta => {
                        matches!(t.terrain, TerrainKind::Marsh | TerrainKind::FertileFloodplain)
                            && adj_to_freshwater(world, x, y)
                    }
                    LandmarkKind::AncientMeteorCrater => {
                        matches!(
                            t.terrain,
                            TerrainKind::Steppe | TerrainKind::Plains | TerrainKind::Savanna | TerrainKind::Desert
                        )
                    }
                    LandmarkKind::TwinFjords => {
                        matches!(t.terrain, TerrainKind::Tundra | TerrainKind::Taiga | TerrainKind::Hills)
                            && adj_to_ocean(world, x, y)
                    }
                    LandmarkKind::SaltFlats => {
                        matches!(t.terrain, TerrainKind::SaltFlat | TerrainKind::Desert | TerrainKind::Steppe)
                    }
                    LandmarkKind::SunkenCauseway => {
                        t.terrain == TerrainKind::ShallowWater
                            && [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().any(|&(dx, dy)| {
                                let nx = x as i32 + dx;
                                let ny = y as i32 + dy;
                                world.in_bounds(nx, ny)
                                    && world.tile(nx as u16, ny as u16).terrain.is_walkable_land()
                            })
                    }
                    LandmarkKind::SacredMonolith => {
                        matches!(
                            t.terrain,
                            TerrainKind::DenseDeepwoods | TerrainKind::Jungle | TerrainKind::Forest | TerrainKind::Hills
                        )
                    }
                };
                if ok {
                    pool.push((x, y));
                }
            }
        }
        // Fallback to any unobstructed walkable land tile if this preset lacks the niche biome
        if pool.is_empty() && kind != LandmarkKind::SunkenCauseway {
            for y in (8..world.height.saturating_sub(8)).step_by(scan_step * 2) {
                for x in (8..world.width.saturating_sub(8)).step_by(scan_step * 2) {
                    let t = world.tile(x, y);
                    if !t.terrain.is_walkable_land()
                        || t.site.is_some()
                        || t.building.is_some()
                        || t.wall != WallKind::None
                    {
                        continue;
                    }
                    if placed.iter().any(|&(px, py)| {
                        let dx = px.abs_diff(x) as u32;
                        let dy = py.abs_diff(y) as u32;
                        dx * dx + dy * dy < 14 * 14
                    }) {
                        continue;
                    }
                    pool.push((x, y));
                }
            }
        }
        if let Some(&(lx, ly)) = world.rng.choose(&pool) {
            let id = world.landmarks.len() as u16;
            let label = kind.label();
            let mut name = String::new();
            for salt in 0..prefixes.len() {
                let cand_pref =
                    prefixes[(id as usize + salt * 3 + (world.seed as usize)) % prefixes.len()];
                let duplicates_label_word = label
                    .split_whitespace()
                    .any(|w| w.eq_ignore_ascii_case(cand_pref));
                if duplicates_label_word {
                    continue;
                }
                let cand = format!("{} {}", cand_pref, label);
                let has_adj_dup = cand
                    .split_whitespace()
                    .collect::<Vec<_>>()
                    .windows(2)
                    .any(|w| w[0].eq_ignore_ascii_case(w[1]));
                if !has_adj_dup && !used_names.contains(&cand) {
                    name = cand;
                    break;
                }
            }
            if name.is_empty() {
                name = label.to_string();
            }
            used_names.insert(name.clone());
            let rid = world.tile(lx, ly).region_id;
            world.landmarks.push(WorldLandmark {
                id,
                kind,
                name,
                tile: (lx, ly),
                region_id: rid,
                discovered_year: None,
                owner_realm: None,
                active_toggle: kind == LandmarkKind::SunkenCauseway,
            });
            placed.push((lx, ly));
        }
    }
}

// ============================================================================
// Biome-Matched Mythic Sites of Power (Gated by `rules.mysticism`)
// ============================================================================

fn place_mythic_sites(world: &mut SimWorld) {
    let (min_s, max_s) = world.rules.mysticism.target_site_count();
    if max_s == 0 {
        return;
    }
    let target_sites = world
        .rng
        .gen_range_u32(min_s as u32, (max_s as u32) + 1) as usize;
    let mut kinds: Vec<SiteKind> = SiteKind::ALL.to_vec();
    world.rng.shuffle(&mut kinds);

    let mut placed_positions: Vec<(u16, u16)> = Vec::new();
    for kind in kinds {
        if world.mythic_sites.len() >= target_sites {
            break;
        }
        if let Some((sx, sy)) = find_biome_matched_site_tile(world, kind, &placed_positions) {
            let sid = SiteId(world.mythic_sites.len() as u32);
            let controller = world
                .towns
                .iter()
                .filter(|t| t.alive && t.mythic_site.is_none())
                .filter(|t| {
                    let dx = t.center.0.abs_diff(sx) as u32;
                    let dy = t.center.1.abs_diff(sy) as u32;
                    dx * dx + dy * dy <= 18 * 18
                        && t.landmass_id != 0
                        && t.landmass_id == crate::topology::landmass_at(world, sx, sy)
                })
                .min_by_key(|t| {
                    let dx = t.center.0.abs_diff(sx) as u32;
                    let dy = t.center.1.abs_diff(sy) as u32;
                    dx * dx + dy * dy
                })
                .map(|t| t.id);

            world.mythic_sites.push(MythicSite {
                id: sid,
                kind,
                tile: (sx, sy),
                controlling_town: controller,
                discovered: controller.is_some(),
                delves_completed: 0,
                last_delved_year: None,
                effect_ticks: if controller.is_some() { 1 } else { 0 },
                cooldown_until_year: 0,
                vault_era: 0,
            });
            world.tile_mut(sx, sy).site = Some(sid);
            // Sculpt a volcanic ash & ore crater around Obsidian Forge
            if kind == SiteKind::ObsidianForge {
                for dy in -2i32..=2 {
                    for dx in -2i32..=2 {
                        let nx = sx as i32 + dx;
                        let ny = sy as i32 + dy;
                        if world.in_bounds(nx, ny) {
                            let d2 = dx * dx + dy * dy;
                            let t = world.tile_mut(nx as u16, ny as u16);
                            if !t.terrain.is_water() && t.building.is_none() {
                                t.ore_richness = t.ore_richness.max(92);
                                t.forest_density = t.forest_density.min(10);
                                if d2 >= 3 && t.terrain != TerrainKind::MountainPass {
                                    t.terrain = TerrainKind::Hills;
                                }
                            }
                        }
                    }
                }
            }
            if let Some(tid) = controller {
                if let Some(t) = world.town_mut(tid) {
                    t.mythic_site = Some(sid);
                }
            }
            placed_positions.push((sx, sy));
        }
    }

    if world.mythic_sites.len() < min_s {
        for kind in SiteKind::ALL {
            if world.mythic_sites.len() >= min_s {
                break;
            }
            if world.mythic_sites.iter().any(|s| s.kind == kind) {
                continue;
            }
            if let Some((sx, sy)) = find_any_walkable_site_tile(world, &placed_positions) {
                let sid = SiteId(world.mythic_sites.len() as u32);
                world.mythic_sites.push(MythicSite {
                    id: sid,
                    kind,
                    tile: (sx, sy),
                    controlling_town: None,
                    discovered: false,
                    delves_completed: 0,
                    last_delved_year: None,
                    effect_ticks: 0,
        cooldown_until_year: 0,
        vault_era: 0,
                });
                world.tile_mut(sx, sy).site = Some(sid);
                placed_positions.push((sx, sy));
            }
        }
    }
}

fn find_biome_matched_site_tile(
    world: &mut SimWorld,
    kind: SiteKind,
    existing: &[(u16, u16)],
) -> Option<(u16, u16)> {
    let mut best: Vec<(u16, u16)> = Vec::new();
    let scan_step = if world.preset == WorldPreset::ShatteredArchipelago {
        (world.width / 320).clamp(1, 4) as usize
    } else {
        (world.width / 160).max(1) as usize
    };
    for y in (6..world.height.saturating_sub(6)).step_by(scan_step) {
        for x in (6..world.width.saturating_sub(6)).step_by(scan_step) {
            let t = world.tile(x, y);
            if !crate::topology::is_passable_on_foot(world, x, y)
                || t.building.is_some()
                || t.site.is_some()
            {
                continue;
            }
            if world.towns.iter().any(|tw| {
                let dx = tw.center.0.abs_diff(x) as u32;
                let dy = tw.center.1.abs_diff(y) as u32;
                dx * dx + dy * dy < 16
            }) {
                continue;
            }
            if existing.iter().any(|&(ex, ey)| {
                let dx = ex.abs_diff(x) as u32;
                let dy = ey.abs_diff(y) as u32;
                dx * dx + dy * dy < 16 * 16
            }) {
                continue;
            }

            let matches_biome = match kind {
                SiteKind::FallenStar => matches!(
                    t.terrain,
                    TerrainKind::Steppe | TerrainKind::Plains | TerrainKind::Savanna
                ),
                SiteKind::HollowOak => matches!(
                    t.terrain,
                    TerrainKind::DenseDeepwoods | TerrainKind::Forest | TerrainKind::Jungle
                ),
                SiteKind::SunlessBarrow => matches!(
                    t.terrain,
                    TerrainKind::Hills
                        | TerrainKind::Tundra
                        | TerrainKind::Desert
                        | TerrainKind::Taiga
                ),
                SiteKind::OraclesSpring => matches!(
                    t.terrain,
                    TerrainKind::Oasis
                        | TerrainKind::Hills
                        | TerrainKind::FertileFloodplain
                        | TerrainKind::Savanna
                ),
                SiteKind::SunkenVault | SiteKind::LeviathansGraveyard | SiteKind::EternalBeacon => {
                    adj_to_ocean(world, x, y)
                }
                SiteKind::ObsidianForge => {
                    matches!(t.terrain, TerrainKind::MountainPass | TerrainKind::Hills)
                }
                SiteKind::MirrorLake => adj_to_freshwater(world, x, y),
                SiteKind::GlassSpire => matches!(
                    t.terrain,
                    TerrainKind::Desert
                        | TerrainKind::Oasis
                        | TerrainKind::Steppe
                        | TerrainKind::Savanna
                ),
                SiteKind::WeepingMonolith => matches!(
                    t.terrain,
                    TerrainKind::Marsh | TerrainKind::DenseDeepwoods | TerrainKind::Jungle
                ),
                SiteKind::CrownOfStones => matches!(
                    t.terrain,
                    TerrainKind::Hills
                        | TerrainKind::Tundra
                        | TerrainKind::MountainPass
                        | TerrainKind::Taiga
                ),
            };
            if matches_biome {
                best.push((x, y));
            }
        }
    }
    world.rng.choose(&best).copied()
}

fn find_any_walkable_site_tile(world: &mut SimWorld, existing: &[(u16, u16)]) -> Option<(u16, u16)> {
    let mut pool = Vec::new();
    for y in 8..world.height.saturating_sub(8) {
        for x in 8..world.width.saturating_sub(8) {
            let t = world.tile(x, y);
            if !crate::topology::is_passable_on_foot(world, x, y)
                || t.building.is_some()
                || t.site.is_some()
            {
                continue;
            }
            if existing.iter().any(|&(ex, ey)| {
                let dx = ex.abs_diff(x) as u32;
                let dy = ey.abs_diff(y) as u32;
                dx * dx + dy * dy < 14 * 14
            }) {
                continue;
            }
            pool.push((x, y));
        }
    }
    world.rng.choose(&pool).copied()
}

fn adj_to_ocean(world: &SimWorld, x: u16, y: u16) -> bool {
    [(0, -1), (1, 0), (0, 1), (-1, 0)].iter().any(|&(dx, dy)| {
        let nx = x as i32 + dx;
        let ny = y as i32 + dy;
        world.in_bounds(nx, ny) && crate::topology::is_ocean_tile(world, nx as u16, ny as u16)
    })
}

fn adj_to_freshwater(world: &SimWorld, x: u16, y: u16) -> bool {
    [(0, -1), (1, 0), (0, 1), (-1, 0)].iter().any(|&(dx, dy)| {
        let nx = x as i32 + dx;
        let ny = y as i32 + dy;
        world.in_bounds(nx, ny)
            && matches!(
                world.tile(nx as u16, ny as u16).terrain,
                TerrainKind::Lake | TerrainKind::River
            )
    })
}

// ============================================================================
// Roaming Deer Herds
// ============================================================================

fn spawn_deer_herds(world: &mut SimWorld) {
    let target = match world.rules.map_size {
        WorldSize::Small => world.rng.gen_range_u32(12, 18) as usize,
        WorldSize::Standard => world.rng.gen_range_u32(16, 23) as usize,
        WorldSize::Grand => world.rng.gen_range_u32(22, 32) as usize,
        WorldSize::Vast => world.rng.gen_range_u32(45, 65) as usize,
        WorldSize::Colossal => world.rng.gen_range_u32(75, 110) as usize,
        WorldSize::Titanic => world.rng.gen_range_u32(110, 150) as usize,
    };
    let mut attempts = 0;
    while world.deer_herds.len() < target && attempts < 900 {
        attempts += 1;
        let x = world.rng.gen_range_u32(5, world.width as u32 - 5) as u16;
        let y = world.rng.gen_range_u32(5, world.height as u32 - 5) as u16;
        let t = world.tile(x, y).terrain;
        if matches!(
            t,
            TerrainKind::Forest
                | TerrainKind::Plains
                | TerrainKind::Steppe
                | TerrainKind::Tundra
                | TerrainKind::Taiga
                | TerrainKind::Savanna
        ) && world.tile(x, y).building.is_none()
        {
            let count = world.rng.gen_range_u32(3, 9) as u8;
            world.deer_herds.push(DeerHerd {
                tile: (x, y),
                prev_tile: (x, y),
                count,
                vis: DeerVisState::default(),
            });
        }
    }
}

// ============================================================================
// Shared Public Generators & Helpers (Reusable by demography.rs / maritime.rs)
// ============================================================================

pub fn pick_person_name(gender: Gender, rng: &mut SimRng) -> String {
    let pool = match gender {
        Gender::Male => MALE_NAMES,
        Gender::Female => FEMALE_NAMES,
    };
    pool[rng.gen_range_usize(pool.len())].to_string()
}

pub fn pick_house_name(rng: &mut SimRng) -> String {
    let p = HOUSE_PREFIXES[rng.gen_range_usize(HOUSE_PREFIXES.len())];
    let s = HOUSE_SUFFIXES[rng.gen_range_usize(HOUSE_SUFFIXES.len())];
    format!("{}{}", p, s)
}

pub fn pick_town_name(existing: &[Town], rng: &mut SimRng) -> String {
    for _ in 0..40 {
        let p = TOWN_PREFIXES[rng.gen_range_usize(TOWN_PREFIXES.len())];
        let s = TOWN_SUFFIXES[rng.gen_range_usize(TOWN_SUFFIXES.len())];
        let name = format!("{}{}", p, s);
        if !existing.iter().any(|t| t.name == name) {
            return name;
        }
    }
    format!("Newhaven {}", existing.len() + 1)
}

pub fn pick_two_distinct_traditions(rng: &mut SimRng) -> Vec<CulturalTradition> {
    let all = [
        CulturalTradition::FeudalLevies,
        CulturalTradition::MaritimeBanking,
        CulturalTradition::HighlandRaiding,
        CulturalTradition::SacredLiturgies,
        CulturalTradition::CharteredGuilds,
        CulturalTradition::MasterSmithcraft,
        CulturalTradition::SteppeHorsemanship,
        CulturalTradition::ScholarlyChronicles,
    ];
    let first = all[rng.gen_range_usize(all.len())];
    let compatible: Vec<CulturalTradition> = all
        .iter()
        .copied()
        .filter(|&tr| tr != first && !first.are_antagonistic(tr))
        .collect();
    let second = compatible[rng.gen_range_usize(compatible.len())];
    vec![first, second]
}

/// Seeds biome-matched `CulturalTradition`s, `[martial, mercantile, pious, traditional]` ethos,
/// deterministic `dialect_seed`, `PhoneticProfile`, and `CultureAesthetics` for a Year-1 ancestral culture.
fn seed_biome_matched_culture_identity(
    world: &mut SimWorld,
    home_pos: (u16, u16),
    ci: usize,
) -> (
    Vec<CulturalTradition>,
    [i8; 4],
    u16,
    PhoneticProfile,
    CultureAesthetics,
) {
    let lid = crate::topology::landmass_at(world, home_pos.0, home_pos.1);
    let is_coastal = find_initial_port_tile(world, home_pos, lid).is_some();

    let mut steppe_cnt = 0u32;
    let mut desert_cnt = 0u32;
    let mut hills_cnt = 0u32;
    let mut tundra_cnt = 0u32;
    let mut woods_cnt = 0u32;
    let mut plains_cnt = 0u32;
    let mut high_ore = 0u32;

    for dy in -6i32..=6 {
        for dx in -6i32..=6 {
            let nx = home_pos.0 as i32 + dx;
            let ny = home_pos.1 as i32 + dy;
            if !world.in_bounds(nx, ny) {
                continue;
            }
            let t = world.tile(nx as u16, ny as u16);
            if t.ore_richness >= 60 {
                high_ore += 1;
            }
            match t.terrain {
                TerrainKind::Steppe | TerrainKind::Savanna => steppe_cnt += 1,
                TerrainKind::Desert | TerrainKind::Oasis | TerrainKind::SaltFlat => {
                    steppe_cnt += 1;
                    desert_cnt += 1;
                }
                TerrainKind::Hills
                | TerrainKind::Mountain
                | TerrainKind::SnowPeak
                | TerrainKind::MountainPass => hills_cnt += 1,
                TerrainKind::Tundra | TerrainKind::Taiga => {
                    hills_cnt += 1;
                    tundra_cnt += 1;
                }
                TerrainKind::Forest
                | TerrainKind::DenseDeepwoods
                | TerrainKind::Jungle
                | TerrainKind::Marsh => woods_cnt += 1,
                TerrainKind::Plains | TerrainKind::FertileFloodplain => plains_cnt += 1,
                _ => {}
            }
        }
    }

    let primary = if is_coastal {
        CulturalTradition::MaritimeBanking
    } else if steppe_cnt >= hills_cnt && steppe_cnt >= woods_cnt && steppe_cnt >= plains_cnt {
        CulturalTradition::SteppeHorsemanship
    } else if hills_cnt >= woods_cnt && hills_cnt >= plains_cnt {
        if high_ore >= 16 && world.rng.chance_pct(45) {
            CulturalTradition::MasterSmithcraft
        } else {
            CulturalTradition::HighlandRaiding
        }
    } else if woods_cnt >= plains_cnt {
        if world.rng.chance_pct(55) {
            CulturalTradition::SacredLiturgies
        } else {
            CulturalTradition::ScholarlyChronicles
        }
    } else if world.rng.chance_pct(50) {
        CulturalTradition::FeudalLevies
    } else {
        CulturalTradition::CharteredGuilds
    };

    let secondary_pool = [
        CulturalTradition::FeudalLevies,
        CulturalTradition::MaritimeBanking,
        CulturalTradition::HighlandRaiding,
        CulturalTradition::SacredLiturgies,
        CulturalTradition::CharteredGuilds,
        CulturalTradition::MasterSmithcraft,
        CulturalTradition::SteppeHorsemanship,
        CulturalTradition::ScholarlyChronicles,
    ];
    let compatible_secondary: Vec<CulturalTradition> = secondary_pool
        .iter()
        .copied()
        .filter(|&tr| tr != primary && !primary.are_antagonistic(tr))
        .collect();
    let secondary = compatible_secondary[world.rng.gen_range_usize(compatible_secondary.len())];

    let mut ethos = [
        world.rng.gen_inclusive_i32(-30, 30),
        world.rng.gen_inclusive_i32(-30, 30),
        world.rng.gen_inclusive_i32(-30, 30),
        world.rng.gen_inclusive_i32(-30, 30),
    ];
    if is_coastal {
        ethos[1] += 28; // mercantile
    }
    if steppe_cnt >= 14 {
        ethos[0] += 22; // martial
        ethos[3] += 16; // traditional
    }
    if hills_cnt >= 14 {
        ethos[0] += 20;
        ethos[3] += 20;
    }
    if woods_cnt >= 18 {
        ethos[2] += 18; // pious
        ethos[3] += 16;
    }
    if plains_cnt >= 20 {
        ethos[1] += 12;
        ethos[2] += 10;
    }
    let mut ethos_i8 = [
        ethos[0].clamp(-80, 80) as i8,
        ethos[1].clamp(-80, 80) as i8,
        ethos[2].clamp(-80, 80) as i8,
        ethos[3].clamp(-80, 80) as i8,
    ];
    if ethos_i8 == [0, 0, 0, 0] {
        ethos_i8[0] = 12;
    }

    let dialect_seed = (world.rng.next_u64() as u16).max(1);

    // Biome-matched PhoneticProfile & CultureAesthetics
    const PRIMARY_PALETTE: [[u8; 3]; 6] = [
        [68, 114, 178],
        [176, 62, 58],
        [56, 134, 92],
        [152, 92, 168],
        [188, 126, 48],
        [64, 148, 156],
    ];
    const ACCENT_PALETTE: [[u8; 3]; 6] = [
        [224, 192, 96],
        [232, 224, 204],
        [216, 166, 78],
        [204, 186, 224],
        [118, 56, 44],
        [228, 210, 144],
    ];
    let primary_rgb = PRIMARY_PALETTE[ci % PRIMARY_PALETTE.len()];
    let accent_rgb = ACCENT_PALETTE[(ci + 1) % ACCENT_PALETTE.len()];

    let (phonetics, aesthetics) = if desert_cnt >= 10 {
        (
            PhoneticProfile::DesertSibilant,
            CultureAesthetics {
                clothing: ClothingStyle::KaftanRobe,
                headwear: HeadwearStyle::Turban,
                banner: BannerShape::Gonfalon,
                sail: SailStyle::Lateen,
                plaza_prop: PlazaPropStyle::Obelisk,
                primary_rgb,
                accent_rgb,
            },
        )
    } else if steppe_cnt >= hills_cnt && steppe_cnt >= woods_cnt && steppe_cnt >= plains_cnt {
        (
            PhoneticProfile::SteppeGuttural,
            CultureAesthetics {
                clothing: ClothingStyle::QuiltedCoat,
                headwear: HeadwearStyle::FurCap,
                banner: BannerShape::Horsetail,
                sail: SailStyle::Junk,
                plaza_prop: PlazaPropStyle::FireBrazier,
                primary_rgb,
                accent_rgb,
            },
        )
    } else if tundra_cnt >= 10 || (hills_cnt >= woods_cnt && hills_cnt >= plains_cnt) {
        (
            PhoneticProfile::NordicHard,
            CultureAesthetics {
                clothing: ClothingStyle::FurParka,
                headwear: HeadwearStyle::KettleHelm,
                banner: BannerShape::Swallowtail,
                sail: SailStyle::Square,
                plaza_prop: PlazaPropStyle::Runestone,
                primary_rgb,
                accent_rgb,
            },
        )
    } else if is_coastal {
        (
            PhoneticProfile::LatinateFlow,
            CultureAesthetics {
                clothing: ClothingStyle::TogaSash,
                headwear: HeadwearStyle::Circlet,
                banner: BannerShape::Gonfalon,
                sail: SailStyle::Lateen,
                plaza_prop: PlazaPropStyle::Fountain,
                primary_rgb,
                accent_rgb,
            },
        )
    } else if woods_cnt >= plains_cnt {
        (
            PhoneticProfile::CelticMist,
            CultureAesthetics {
                clothing: ClothingStyle::TunicCloak,
                headwear: HeadwearStyle::Hood,
                banner: BannerShape::Pennant,
                sail: SailStyle::Square,
                plaza_prop: PlazaPropStyle::StoneWell,
                primary_rgb,
                accent_rgb,
            },
        )
    } else {
        (
            PhoneticProfile::RiverineSoft,
            CultureAesthetics {
                clothing: ClothingStyle::BrigandineVest,
                headwear: HeadwearStyle::Hood,
                banner: BannerShape::SquareStandard,
                sail: SailStyle::Square,
                plaza_prop: PlazaPropStyle::MarketCanopy,
                primary_rgb,
                accent_rgb,
            },
        )
    };

    (
        vec![primary, secondary],
        ethos_i8,
        dialect_seed,
        phonetics,
        aesthetics,
    )
}

/// Chooses an accurate non-puddle camp label strictly reflecting real terrain & fishing water.
pub fn choose_camp_label(world: &SimWorld, center: (u16, u16), has_fishing: bool) -> String {
    if has_fishing {
        return "Fishing camp".to_string();
    }
    let mut forests = 0u32;
    let mut hills = 0u32;
    let mut steppe = 0u32;
    for dy in -3i32..=3 {
        for dx in -3i32..=3 {
            let nx = center.0 as i32 + dx;
            let ny = center.1 as i32 + dy;
            if world.in_bounds(nx, ny) {
                match world.tile(nx as u16, ny as u16).terrain {
                    TerrainKind::Forest
                    | TerrainKind::DenseDeepwoods
                    | TerrainKind::Jungle
                    | TerrainKind::Taiga => forests += 1,
                    TerrainKind::Hills
                    | TerrainKind::Mountain
                    | TerrainKind::SnowPeak
                    | TerrainKind::Tundra => hills += 1,
                    TerrainKind::Steppe
                    | TerrainKind::Savanna
                    | TerrainKind::Oasis
                    | TerrainKind::Desert => steppe += 1,
                    _ => {}
                }
            }
        }
    }
    if hills >= 8 {
        "Highland camp".to_string()
    } else if forests >= 9 {
        "Woodland camp".to_string()
    } else if steppe >= 8 {
        "Hunting camp".to_string()
    } else {
        "Foraging camp".to_string()
    }
}

/// Scans surrounding tiles (radius 7) to identify real biome-locked surplus goods.
pub fn compute_regional_goods(
    world: &SimWorld,
    center: (u16, u16),
    has_fishing: bool,
) -> Vec<GoodKind> {
    let mut goods = BTreeSet::new();
    if has_fishing {
        goods.insert(GoodKind::Fish);
    }
    let mut plains = 0u32;
    let mut woods = 0u32;
    let mut ore_tiles = 0u32;
    let mut steppe = 0u32;
    let mut salt_src = 0u32;
    let mut herbs_src = 0u32;
    let mut oasis_src = 0u32;

    for dy in -7i32..=7 {
        for dx in -7i32..=7 {
            let nx = center.0 as i32 + dx;
            let ny = center.1 as i32 + dy;
            if !world.in_bounds(nx, ny) {
                continue;
            }
            let t = world.tile(nx as u16, ny as u16);
            match t.terrain {
                TerrainKind::Plains | TerrainKind::FertileFloodplain => plains += 1,
                TerrainKind::Forest | TerrainKind::DenseDeepwoods => {
                    woods += 1;
                    if t.terrain == TerrainKind::DenseDeepwoods {
                        herbs_src += 1;
                    }
                }
                TerrainKind::Jungle => {
                    woods += 1;
                    herbs_src += 1;
                    oasis_src += 1;
                }
                TerrainKind::Taiga => {
                    woods += 1;
                    ore_tiles += 1;
                }
                TerrainKind::Hills
                | TerrainKind::Mountain
                | TerrainKind::SnowPeak
                | TerrainKind::MountainPass => {
                    ore_tiles += 1;
                }
                TerrainKind::Steppe | TerrainKind::Savanna => steppe += 1,
                TerrainKind::Oasis | TerrainKind::Desert => oasis_src += 1,
                TerrainKind::Marsh => {
                    herbs_src += 1;
                    salt_src += 1;
                }
                TerrainKind::SaltFlat | TerrainKind::BeachSand => salt_src += 1,
                TerrainKind::Tundra => {
                    woods += 1;
                    ore_tiles += 1;
                }
                _ => {}
            }
        }
    }

    if plains >= 10 {
        goods.insert(GoodKind::Grain);
    }
    if plains >= 30 {
        goods.insert(GoodKind::Horses);
    }
    if woods >= 8 {
        goods.insert(GoodKind::Timber);
        goods.insert(GoodKind::Firewood);
    }
    if ore_tiles >= 5 {
        goods.insert(GoodKind::Stone);
        goods.insert(GoodKind::IronOre);
    }
    if steppe >= 6 {
        goods.insert(GoodKind::Wool);
        goods.insert(GoodKind::Horses);
    }
    if salt_src >= 4 {
        goods.insert(GoodKind::Salt);
    }
    if herbs_src >= 4 {
        goods.insert(GoodKind::Herbs);
    }
    if oasis_src >= 3 {
        goods.insert(GoodKind::Spice);
        goods.insert(GoodKind::Horses);
    }
    if goods.is_empty() {
        goods.insert(GoodKind::Grain);
        goods.insert(GoodKind::Timber);
    }
    goods.into_iter().collect()
}

pub fn claim_town_territory(world: &mut SimWorld, town_id: TownId, radius: i32) {
    let Some((center, land_id)) = world.town(town_id).map(|t| (t.center, t.landmass_id)) else {
        return;
    };
    let r2 = radius * radius;
    for dy in -radius..=radius {
        for dx in -radius..=radius {
            if dx * dx + dy * dy > r2 {
                continue;
            }
            let nx = center.0 as i32 + dx;
            let ny = center.1 as i32 + dy;
            if !world.in_bounds(nx, ny) {
                continue;
            }
            let (ux, uy) = (nx as u16, ny as u16);
            if land_id != 0 && crate::topology::landmass_at(world, ux, uy) != land_id {
                continue;
            }
            let tile = world.tile_mut(ux, uy);
            if tile.owner_town.is_none() && !tile.terrain.is_water() {
                tile.owner_town = Some(town_id);
            }
        }
    }
}

pub fn generate_mind_and_traits(rng: &mut SimRng) -> (MindAxes, Vec<Trait>) {
    let mind = MindAxes {
        brave_vs_cautious: rng.gen_inclusive_i32(-85, 85) as i8,
        compassionate_vs_cruel: rng.gen_inclusive_i32(-85, 85) as i8,
        zealous_vs_cynical: rng.gen_inclusive_i32(-85, 85) as i8,
        generous_vs_greedy: rng.gen_inclusive_i32(-85, 85) as i8,
        just_vs_arbitrary: rng.gen_inclusive_i32(-85, 85) as i8,
        ambitious_vs_content: rng.gen_inclusive_i32(-85, 85) as i8,
        honest_vs_deceitful: rng.gen_inclusive_i32(-85, 85) as i8,
        gregarious_vs_shy: rng.gen_inclusive_i32(-85, 85) as i8,
    };

    let mut ranked = [
        (
            mind.brave_vs_cautious.unsigned_abs(),
            if mind.brave_vs_cautious >= 0 {
                Trait::Brave
            } else {
                Trait::Cautious
            },
        ),
        (
            mind.compassionate_vs_cruel.unsigned_abs(),
            if mind.compassionate_vs_cruel >= 0 {
                Trait::Compassionate
            } else {
                Trait::Cruel
            },
        ),
        (
            mind.zealous_vs_cynical.unsigned_abs(),
            if mind.zealous_vs_cynical >= 0 {
                Trait::Zealous
            } else {
                Trait::Cynical
            },
        ),
        (
            mind.generous_vs_greedy.unsigned_abs(),
            if mind.generous_vs_greedy >= 0 {
                Trait::Generous
            } else {
                Trait::Greedy
            },
        ),
        (
            mind.just_vs_arbitrary.unsigned_abs(),
            if mind.just_vs_arbitrary >= 0 {
                Trait::Just
            } else {
                Trait::Arbitrary
            },
        ),
        (
            mind.ambitious_vs_content.unsigned_abs(),
            if mind.ambitious_vs_content >= 0 {
                Trait::Ambitious
            } else {
                Trait::Content
            },
        ),
        (
            mind.honest_vs_deceitful.unsigned_abs(),
            if mind.honest_vs_deceitful >= 0 {
                Trait::Honest
            } else {
                Trait::Deceitful
            },
        ),
        (
            mind.gregarious_vs_shy.unsigned_abs(),
            if mind.gregarious_vs_shy >= 0 {
                Trait::Gregarious
            } else {
                Trait::Shy
            },
        ),
    ];
    ranked.sort_by_key(|a| std::cmp::Reverse(a.0));
    let traits = vec![ranked[0].1, ranked[1].1, ranked[2].1];
    (mind, traits)
}

pub fn random_appearance(rng: &mut SimRng) -> CharacterAppearance {
    CharacterAppearance {
        skin_tone_idx: rng.gen_range_u32(0, 6) as u8,
        hair_color_idx: rng.gen_range_u32(0, 7) as u8,
        hair_style_idx: rng.gen_range_u32(0, 6) as u8,
        tunic_color_idx: rng.gen_range_u32(0, 12) as u8,
    }
}

#[cfg(test)]
mod wave5_worldgen_preset_tests {
    use super::*;

    #[test]
    fn twin_continents_strait_keeps_distinct_continents_and_navigable_strait() {
        let rules = WorldRules {
            map_size: WorldSize::Standard,
            wanderer_start: false,
            ..WorldRules::default()
        };
        for seed in [101u64, 683_132, 999_991] {
            let mut world =
                SimWorld::new_with_rules(seed, WorldPreset::TwinContinentsStrait, rules);

            // Count tiles per landmass on West vs East half -> two distinct major continents!
            let mut west_lms: BTreeMap<u16, usize> = BTreeMap::new();
            let mut east_lms: BTreeMap<u16, usize> = BTreeMap::new();
            let mid_x = world.width / 2;
            for y in 0..world.height {
                for x in 0..world.width {
                    let lm = crate::topology::landmass_at(&world, x, y);
                    if lm != 0 {
                        if x < mid_x {
                            *west_lms.entry(lm).or_insert(0) += 1;
                        } else {
                            *east_lms.entry(lm).or_insert(0) += 1;
                        }
                    }
                }
            }
            let (&dom_west, &west_area) = west_lms
                .iter()
                .max_by_key(|&(_, &c)| c)
                .expect("west continent must exist");
            let (&dom_east, &east_area) = east_lms
                .iter()
                .max_by_key(|&(_, &c)| c)
                .expect("east continent must exist");
            assert_ne!(
                dom_west, dom_east,
                "TwinContinentsStrait seed {} fused N/S lobes into one landmass!",
                seed
            );
            assert!(west_area >= 1500 && east_area >= 1500);

            // Verify continuous N-to-S navigable sea route through the central strait
            let north_sea = (world.width / 2, 1);
            let south_sea = (world.width / 2, world.height - 2);
            assert!(
                crate::topology::find_sea_route(&mut world, north_sea, south_sea).is_some(),
                "TwinContinentsStrait seed {} strait is not navigable N-to-S",
                seed
            );
        }
    }

    #[test]
    fn inland_sea_ring_warps_organically_and_connects_straits() {
        let rules = WorldRules {
            map_size: WorldSize::Standard,
            wanderer_start: false,
            ..WorldRules::default()
        };
        for seed in [909_090u64, 100_023, 314_159] {
            let mut world = SimWorld::new_with_rules(seed, WorldPreset::InlandSeaRing, rules);
            let (w, h) = (world.width, world.height);
            let center_sea = (w / 2, h / 2);
            assert!(
                crate::topology::is_ocean_tile(&world, center_sea.0, center_sea.1),
                "InlandSeaRing seed {} center must be navigable ocean",
                seed
            );
            // Both outer West and outer East oceans must connect via navigable straits to the Inland Sea!
            assert!(
                crate::topology::find_sea_route(&mut world, (1, h / 2), center_sea).is_some(),
                "InlandSeaRing seed {} west strait sealed!",
                seed
            );
            assert!(
                crate::topology::find_sea_route(&mut world, (w - 2, h / 2), center_sea).is_some(),
                "InlandSeaRing seed {} east strait sealed!",
                seed
            );
        }
    }

    #[test]
    fn titanic_shattered_archipelago_scales_islands_with_inland_viability() {
        let rules = WorldRules {
            map_size: WorldSize::Titanic,
            mysticism: MysticismMode::Historical,
            starting_camps: Some(8),
            wanderer_start: false,
            director_pacing: DirectorPacing::Normal,
            god_tools_enabled: false,
        };
        let world = SimWorld::new_with_rules(424_242, WorldPreset::ShatteredArchipelago, rules);
        let mut lm_sizes: BTreeMap<u16, usize> = BTreeMap::new();
        for &lm in &world.topology.landmass_id {
            if lm != 0 {
                *lm_sizes.entry(lm).or_insert(0) += 1;
            }
        }
        let mut sizes: Vec<usize> = lm_sizes.values().copied().collect();
        sizes.sort_unstable_by(|a, b| b.cmp(a));
        assert!(
            sizes.len() >= 30,
            "Expected >= 30 distinct islands on Titanic ShatteredArchipelago, got {}",
            sizes.len()
        );
        assert!(
            sizes[0] >= 5_000,
            "Expected major Titanic archipelago landmass >= 5000 tiles, got {}",
            sizes[0]
        );
        let living_towns = world.towns.iter().filter(|t| t.alive).count();
        let coastal_ports = world
            .towns
            .iter()
            .filter(|t| t.alive && t.has_ocean_access)
            .count();
        let inland_towns = world
            .towns
            .iter()
            .filter(|t| t.alive && !t.has_ocean_access)
            .count();
        assert_eq!(living_towns, 8);
        assert!(
            coastal_ports >= 2 && inland_towns >= 1,
            "Expected both coastal ports ({}) and viable inland starts ({}) on Titanic ShatteredArchipelago",
            coastal_ports,
            inland_towns
        );
    }

    #[test]
    fn wave6_realistic_worldgen_biomes_snowpeak_passes_rivers_regions_cultures() {
        let rules = WorldRules {
            map_size: WorldSize::Grand,
            wanderer_start: false,
            ..WorldRules::default()
        };
        let presets = [
            WorldPreset::Classic,
            WorldPreset::MountainSpinePangaea,
            WorldPreset::GreatSteppeOasis,
            WorldPreset::OldWorldAndNewWorld,
            WorldPreset::GreatRiverlandsDelta,
        ];
        let mut saw_jungle = false;
        let mut saw_savanna = false;
        let mut saw_taiga = false;
        let mut saw_snowpeak = false;

        for preset in presets {
            let world = SimWorld::new_with_rules(77_777, preset, rules);
            let mut river_count = 0usize;
            let mut lake_count = 0usize;
            let mut floodplain_adj_river = 0usize;
            let w = world.width as usize;
            let h = world.height as usize;

            for y in 0..h {
                for x in 0..w {
                    let t = world.tile(x as u16, y as u16);
                    match t.terrain {
                        TerrainKind::Jungle => saw_jungle = true,
                        TerrainKind::Savanna => saw_savanna = true,
                        TerrainKind::Taiga => saw_taiga = true,
                        TerrainKind::SnowPeak => {
                            saw_snowpeak = true;
                            assert!(
                                t.elevation >= 235,
                                "SnowPeak elevation must be >= 235, got {}",
                                t.elevation
                            );
                            assert_eq!(t.fertility, 0, "SnowPeak fertility must be 0");
                            assert!(
                                (88..=100).contains(&t.ore_richness),
                                "SnowPeak ore must be in 88..=100, got {}",
                                t.ore_richness
                            );
                        }
                        TerrainKind::River => {
                            river_count += 1;
                            for dy in -1i32..=1 {
                                for dx in -1i32..=1 {
                                    let nx = x as i32 + dx;
                                    let ny = y as i32 + dy;
                                    if world.in_bounds(nx, ny)
                                        && matches!(
                                            world.tile(nx as u16, ny as u16).terrain,
                                            TerrainKind::FertileFloodplain | TerrainKind::Oasis
                                        )
                                    {
                                        floodplain_adj_river += 1;
                                    }
                                }
                            }
                        }
                        TerrainKind::Lake => lake_count += 1,
                        TerrainKind::MountainPass => {
                            // No isolated 1-tile MountainPass freckles surrounded by plains
                            let mut adj_mtn = 0u8;
                            for dy in -1i32..=1 {
                                for dx in -1i32..=1 {
                                    if dx == 0 && dy == 0 {
                                        continue;
                                    }
                                    let nx = x as i32 + dx;
                                    let ny = y as i32 + dy;
                                    if world.in_bounds(nx, ny)
                                        && world.tile(nx as u16, ny as u16).terrain.is_mountain()
                                    {
                                        adj_mtn += 1;
                                    }
                                }
                            }
                            assert!(
                                adj_mtn >= 1,
                                "Isolated MountainPass freckle found at ({}, {}) on {:?}",
                                x,
                                y,
                                preset
                            );
                        }
                        _ => {}
                    }
                }
            }

            assert!(
                river_count >= 20,
                "Expected watershed rivers on {:?}, got {} tiles",
                preset,
                river_count
            );
            assert!(
                floodplain_adj_river > 0,
                "Expected continuous dist=1 floodplain/oasis banks on {:?}",
                preset
            );
            if preset == WorldPreset::GreatSteppeOasis {
                assert!(
                    lake_count >= LAKE_MIN_TILES as usize,
                    "Expected genuine endorheic lakes on GreatSteppeOasis, got {}",
                    lake_count
                );
            }

            // Year-1 ancestral cultures must have non-zero ethos, dialect_seed, and 2 non-antagonistic traditions
            assert!(world.cultures.len() >= 2);
            for c in &world.cultures {
                assert_ne!(c.ethos, [0, 0, 0, 0], "Culture ethos must be seeded");
                assert_ne!(c.dialect_seed, 0, "Culture dialect_seed must be seeded");
                assert_eq!(c.traditions.len(), 2);
                assert_ne!(c.traditions[0], c.traditions[1]);
                assert!(
                    !c.traditions[0].are_antagonistic(c.traditions[1]),
                    "Year-0 culture {} has antagonistic traditions {:?}",
                    c.name,
                    c.traditions
                );
            }
            for tw in &world.towns {
                assert!(
                    (14..=26).contains(&tw.residents.len()),
                    "Expected viable closed-system starting camp pop 14..=26, got {}",
                    tw.residents.len()
                );
                assert_eq!(tw.stage, SettlementStage::Camp);
            }
            assert!(world.regions.len() >= 6);
            assert!(
                (1..=2).contains(&world.seed_quirks.len()),
                "Expected 1-2 WorldSeedQuirks on {:?}, got {}",
                preset,
                world.seed_quirks.len()
            );
            assert!(
                (6..=10).contains(&world.landmarks.len()),
                "Expected 6-10 WorldLandmarks on {:?}, got {}",
                preset,
                world.landmarks.len()
            );
            for lm in &world.landmarks {
                let lt = world.tile(lm.tile.0, lm.tile.1);
                assert!(
                    lt.site.is_none() && lt.wall == WallKind::None,
                    "Landmark {:?} overlapped mythic site or wall",
                    lm.kind
                );
                assert!(
                    !lm.name.to_ascii_lowercase().contains("sunken sunken"),
                    "Landmark name must never contain duplicate Sunken prefix: {}",
                    lm.name
                );
                let words: Vec<&str> = lm.name.split_whitespace().collect();
                assert!(
                    !words.windows(2).any(|w| w[0].eq_ignore_ascii_case(w[1])),
                    "Landmark name must never have adjacent duplicate words: {}",
                    lm.name
                );
            }
            let living_y0 = world.people.iter().filter(|p| p.alive).count() as u32;
            assert_eq!(world.initial_year0_population, living_y0);
            assert_eq!(world.total_births, 0);
            assert_eq!(world.total_deaths, 0);
            assert_eq!(world.external_spawns_after_y0, 0);
            let (circ_g, net_minted_g) = crate::diagnostics::compute_world_gold_totals(&world);
            assert_eq!(
                circ_g as i64 - net_minted_g,
                0,
                "Fresh world on {:?} must have 0 gold drift (circ={}, net_minted={})",
                preset,
                circ_g,
                net_minted_g
            );
            let diag = crate::diagnostics::run_diagnostics(&world);
            assert_eq!(diag.gold_conservation_drift, 0);
            for tw in &world.towns {
                assert!(tw.wild_food_base > 0);
                assert!(tw.sustainable_food_ema >= 24);
            }
            assert_eq!(world.tile_ecology.len(), world.tiles.len());
            assert!(
                world.tile_ecology.iter().any(|e| e.ore_reserve > 0),
                "Expected positive finite ore_reserve in tile_ecology on {:?}",
                preset
            );
            assert!(
                !world.director.deck.is_empty(),
                "Expected director::init_director to populate shock deck"
            );

            // Compact 1-3 tile Oasis invariant: no connected Oasis cluster > 3 tiles!
            let mut seen_oasis = vec![false; w * h];
            for oy in 0..h {
                for ox in 0..w {
                    let oidx = oy * w + ox;
                    if seen_oasis[oidx] || world.tiles[oidx].terrain != TerrainKind::Oasis {
                        continue;
                    }
                    seen_oasis[oidx] = true;
                    let mut stack = vec![(ox, oy)];
                    let mut cluster_sz = 0usize;
                    while let Some((cx, cy)) = stack.pop() {
                        cluster_sz += 1;
                        for (dx, dy) in [(-1i32, 0), (1, 0), (0, -1), (0, 1)] {
                            let nx = cx as i32 + dx;
                            let ny = cy as i32 + dy;
                            if nx >= 0 && ny >= 0 && (nx as usize) < w && (ny as usize) < h {
                                let nidx = (ny as usize) * w + (nx as usize);
                                if !seen_oasis[nidx]
                                    && world.tiles[nidx].terrain == TerrainKind::Oasis
                                {
                                    seen_oasis[nidx] = true;
                                    stack.push((nx as usize, ny as usize));
                                }
                            }
                        }
                    }
                    assert!(
                        cluster_sz <= 3,
                        "Oasis cluster at ({}, {}) on {:?} had {} tiles (max 3)",
                        ox,
                        oy,
                        preset,
                        cluster_sz
                    );
                }
            }
        }

        assert!(saw_jungle, "Expected Jungle biome across continental presets");
        assert!(saw_savanna, "Expected Savanna biome across continental presets");
        assert!(saw_taiga, "Expected Taiga biome across continental presets");
        assert!(saw_snowpeak, "Expected SnowPeak biome across continental presets");
    }
}
