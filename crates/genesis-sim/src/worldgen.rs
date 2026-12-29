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
    };

    // 1. Sculpt terrain according to resolved preset scaled cleanly to (width, height).
    generate_terrain(&mut world, preset);

    // 2. Clean stray tiny puddles, paint beaches & coastal shallows, compute tile attributes.
    polish_coast_and_attributes(&mut world);

    // 3. Precompute topology before placing regions, sites, and starting towns.
    crate::topology::rebuild_topology(&mut world);

    // 4. Generate named BiomeRegions covering the map.
    generate_biome_regions(&mut world);

    // 5. Place starting towns (>= 23 spacing, >= 2 ancestral cultures, Y1 D1 synced pop).
    spawn_starting_civilizations(&mut world);

    // 6. Place biome-matched Mythic Sites strictly gated by `rules.mysticism`
    //    (Historical spawns 0 supernatural sites; Grounded 6..8; HighMythic 9..12).
    if world.rules.mysticism.allows_mythic() {
        place_mythic_sites(&mut world);
    }

    // 7. Spawn roaming Deer herds scaled to map area.
    spawn_deer_herds(&mut world);

    // 8. Final Tick-0 sync (topology, beachheads, titles, economy breakdown, milestones).
    world.sync_derived_state();
    world
}

// ============================================================================
// Deterministic 2D Value Noise (Zero External Dependencies)
// ============================================================================

#[inline]
fn hash_u64(mut x: u64) -> u64 {
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^ (x >> 31)
}

#[inline]
fn lattice_noise(ix: i32, iy: i32, seed: u64) -> f32 {
    let key = (ix as u64).wrapping_mul(0x9E37_79B9)
        ^ (iy as u64).wrapping_mul(0x85EB_CA6B)
        ^ seed;
    ((hash_u64(key) >> 40) as f32) / ((1u64 << 24) as f32)
}

fn smooth_noise(x: f32, y: f32, seed: u64) -> f32 {
    let ix = x.floor() as i32;
    let iy = y.floor() as i32;
    let fx = x - (ix as f32);
    let fy = y - (iy as f32);
    let u = fx * fx * (3.0 - 2.0 * fx);
    let v = fy * fy * (3.0 - 2.0 * fy);

    let a = lattice_noise(ix, iy, seed);
    let b = lattice_noise(ix + 1, iy, seed);
    let c = lattice_noise(ix, iy + 1, seed);
    let d = lattice_noise(ix + 1, iy + 1, seed);

    let top = a + (b - a) * u;
    let bot = c + (d - c) * u;
    top + (bot - top) * v
}

fn fbm(nx: f32, ny: f32, seed: u64) -> f32 {
    // Normalized coordinates (0..1) scaled cleanly so coastlines stay crisp on Small/Standard/Grand
    let sx = nx * 160.0;
    let sy = ny * 112.0;
    let n1 = smooth_noise(sx * 0.045, sy * 0.045, seed);
    let n2 = smooth_noise(sx * 0.095, sy * 0.095, seed.wrapping_add(1337));
    let n3 = smooth_noise(sx * 0.19, sy * 0.19, seed.wrapping_add(7919));
    n1 * 0.56 + n2 * 0.30 + n3 * 0.14
}

// ============================================================================
// Terrain Sculptors for All Concrete Geography Presets (Size-Independent!)
// ============================================================================

fn generate_terrain(world: &mut SimWorld, preset: WorldPreset) {
    let w = world.width as f32;
    let h = world.height as f32;
    let seed_h = world.seed ^ 0x51A7_9001;
    let seed_m = world.seed ^ 0xA3C1_7743;
    let seed_t = world.seed ^ 0xF00D_CAFE;

    #[inline]
    fn sample_mtn(nx: f32, ny: f32, seed_t: u64) -> f32 {
        let warp_x = (fbm(nx + 0.17, ny + 0.63, seed_t) - 0.5) * 0.22;
        let warp_y = (fbm(nx + 0.71, ny + 0.19, seed_t.wrapping_add(4099)) - 0.5) * 0.22;
        fbm(
            (nx + warp_x) * 1.35,
            (ny + warp_y) * 1.35,
            seed_t.wrapping_add(9973),
        )
    }

    #[inline]
    fn sample_continent_warp(nx: f32, ny: f32, vx: f32, vy: f32, n: f32, seed_h: u64) -> (f32, f32, f32, f32, f32) {
        let c_warp_x = (fbm(nx * 1.15 + 0.13, ny * 1.15 + 0.41, seed_h ^ 0x1111) - 0.5) * 26.0
            + (fbm(nx * 2.4 + 0.52, ny * 2.4 + 0.17, seed_h ^ 0x4444) - 0.5) * 10.0;
        let c_warp_y = (fbm(nx * 1.15 + 0.67, ny * 1.15 + 0.23, seed_h ^ 0x2222) - 0.5) * 20.0
            + (fbm(nx * 2.4 + 0.29, ny * 2.4 + 0.73, seed_h ^ 0x5555) - 0.5) * 8.0;
        let coast_rough = (n - 0.5) * 0.66
            + (fbm(nx * 2.1 + 0.09, ny * 2.1 + 0.61, seed_h ^ 0x3333) - 0.5) * 0.34;
        (vx + c_warp_x, vy + c_warp_y, c_warp_x, c_warp_y, coast_rough)
    }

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

    let mut row_islands: Vec<(f32, f32, f32, f32, bool)> = Vec::new();
    for y in 0..world.height {
        let fy = y as f32;
        let ny = fy / h; // 0..1
        let vy = ny * 112.0;
        let y_edge = y.min(world.height - 1 - y);
        if y_edge < 3 {
            for x in 0..world.width {
                let tile = world.tile_mut(x, y);
                tile.terrain = TerrainKind::DeepOcean;
                tile.elevation = 10;
            }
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

        for x in 0..world.width {
            // Mandatory navigable ocean frame (3 tiles on border) — checked before any noise evaluations!
            let x_edge = x.min(world.width - 1 - x);
            if x_edge < 3 {
                let tile = world.tile_mut(x, y);
                tile.terrain = TerrainKind::DeepOcean;
                tile.elevation = 10;
                continue;
            }

            let fx = x as f32;
            let nx = fx / w; // 0..1
            let vx = nx * 160.0;

            let (terrain, n_elev) = match preset {
                WorldPreset::ShatteredArchipelago => {
                    // Fast spatial pre-reject: skip all fbm calls on open-ocean tiles outside island reaches!
                    let mut in_any_reach = false;
                    for &(ix, dy_sq, _, reach_sq, _) in &row_islands {
                        let dx = fx - ix;
                        if dx * dx + dy_sq <= reach_sq {
                            in_any_reach = true;
                            break;
                        }
                    }
                    if !in_any_reach {
                        let tile = world.tile_mut(x, y);
                        tile.terrain = TerrainKind::DeepOcean;
                        tile.elevation = 14;
                        continue;
                    }
                    let n = fbm(nx, ny, seed_h);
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
                    let t = if best_val <= 0.14 {
                        TerrainKind::DeepOcean
                    } else if is_rocky {
                        if best_val > 0.72 {
                            TerrainKind::Mountain
                        } else if best_val > 0.36 {
                            TerrainKind::Hills
                        } else {
                            TerrainKind::Plains
                        }
                    } else {
                        let moist = fbm(nx + 0.31, ny + 0.27, seed_m);
                        let detail = smooth_noise(vx * 0.14, vy * 0.14, seed_t);
                        if best_val > 0.76 && detail > 0.65 {
                            TerrainKind::Hills
                        } else if moist > 0.76 {
                            TerrainKind::DenseDeepwoods
                        } else if moist > 0.58 {
                            TerrainKind::Forest
                        } else {
                            TerrainKind::Plains
                        }
                    };
                    (t, n)
                }

                WorldPreset::FracturedFjordsNorth => {
                    // Only 1-2 fbm calls per tile (zero redundant continent-warp or mountain-warp calls!)
                    let n = fbm(nx, ny, seed_h);
                    let cont_d = ((vx - 80.0) / 68.0).powi(2) + ((vy - 56.0) / 46.0).powi(2);
                    let fjord_wave = ((vx * 0.17 + n * 2.2).sin() * (vy * 0.06).cos()).abs();
                    let land_val = 1.0 - cont_d + (n - 0.5) * 0.55 - fjord_wave * 0.48;
                    let t = if land_val <= 0.16 {
                        TerrainKind::DeepOcean
                    } else {
                        let moist = fbm(nx + 0.31, ny + 0.27, seed_m);
                        if ny < 0.38 || (ny < 0.55 && moist < 0.45) {
                            if land_val > 0.72 {
                                TerrainKind::Mountain
                            } else if land_val > 0.52 {
                                TerrainKind::Hills
                            } else if moist > 0.58 {
                                TerrainKind::DenseDeepwoods
                            } else {
                                TerrainKind::Tundra
                            }
                        } else if land_val > 0.70 {
                            TerrainKind::Hills
                        } else if moist > 0.54 {
                            TerrainKind::Forest
                        } else {
                            TerrainKind::Plains
                        }
                    };
                    (t, n)
                }

                WorldPreset::OldWorldAndNewWorld => {
                    let n = fbm(nx, ny, seed_h);
                    let (wx, wy, _, _, coast_rough) =
                        sample_continent_warp(nx, ny, vx, vy, n, seed_h);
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
                    let t = if land_val <= 0.14 {
                        TerrainKind::DeepOcean
                    } else {
                        let moist = fbm(nx + 0.31, ny + 0.27, seed_m);
                        let mtn = sample_mtn(nx, ny, seed_t);
                        classify_temperate_land(land_val, moist, mtn, ny, false)
                    };
                    (t, n)
                }

                WorldPreset::TwinContinentsStrait => {
                    let n = fbm(nx, ny, seed_h);
                    let (wx, wy, _, _, coast_rough) =
                        sample_continent_warp(nx, ny, vx, vy, n, seed_h);
                    let west_a = ((wx - 34.0) / 27.5).powi(2) + ((wy - 44.0) / 35.0).powi(2);
                    let west_b = ((wx - 41.0) / 23.0).powi(2) + ((wy - 74.0) / 26.5).powi(2);
                    let pen_w = ((wx - 64.5) / 12.5).powi(2) + ((wy - 56.0) / 11.0).powi(2);

                    let east_a = ((wx - 126.0) / 27.5).powi(2) + ((wy - 44.0) / 35.0).powi(2);
                    let east_b = ((wx - 119.0) / 23.0).powi(2) + ((wy - 74.0) / 26.5).powi(2);
                    let pen_e = ((wx - 95.5) / 12.5).powi(2) + ((wy - 56.0) / 11.0).powi(2);

                    // Continuous N-to-S domain-warped navigable strait preventing N/S lobe fusion!
                    let detail = smooth_noise(vx * 0.14, vy * 0.14, seed_t);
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
                    let t = if land_val <= 0.14 {
                        TerrainKind::DeepOcean
                    } else {
                        let moist = fbm(nx + 0.31, ny + 0.27, seed_m);
                        let mtn = sample_mtn(nx, ny, seed_t);
                        classify_temperate_land(land_val, moist, mtn, ny, false)
                    };
                    (t, n)
                }

                WorldPreset::MountainSpinePangaea => {
                    let n = fbm(nx, ny, seed_h);
                    let (wx, wy, _, _, coast_rough) =
                        sample_continent_warp(nx, ny, vx, vy, n, seed_h);
                    let lobe_w = ((wx - 54.0) / 46.0).powi(2) + ((wy - 52.0) / 39.0).powi(2);
                    let lobe_e = ((wx - 108.0) / 44.0).powi(2) + ((wy - 60.0) / 38.0).powi(2);
                    let cont_d = lobe_w.min(lobe_e);
                    let land_val = 1.0 - cont_d + coast_rough * 0.85;
                    let t = if land_val <= 0.14 {
                        TerrainKind::DeepOcean
                    } else {
                        let moist = fbm(nx + 0.31, ny + 0.27, seed_m);
                        let detail = smooth_noise(vx * 0.14, vy * 0.14, seed_t);
                        let spine_x = 80.0 + ((vy * 0.08).sin() * 4.5);
                        let dx_spine = (vx - spine_x).abs();
                        let in_pass = (vy - 28.0).abs() <= 2.0
                            || (vy - 56.0).abs() <= 2.0
                            || (vy - 84.0).abs() <= 2.0;
                        if dx_spine <= 3.0 {
                            if in_pass {
                                TerrainKind::MountainPass
                            } else {
                                TerrainKind::Mountain
                            }
                        } else if dx_spine <= 6.0 {
                            TerrainKind::Hills
                        } else if vx > spine_x + 6.0 && moist < 0.56 {
                            if moist < 0.36 && detail > 0.62 {
                                TerrainKind::Hills
                            } else {
                                TerrainKind::Steppe
                            }
                        } else {
                            let mtn = sample_mtn(nx, ny, seed_t);
                            classify_temperate_land(land_val, moist, mtn, ny, false)
                        }
                    };
                    (t, n)
                }

                WorldPreset::GreatRiverlandsDelta => {
                    let n = fbm(nx, ny, seed_h);
                    let (wx, wy, _, _, coast_rough) =
                        sample_continent_warp(nx, ny, vx, vy, n, seed_h);
                    let south_bay = ((wx - 82.0) / 38.0).powi(2) + ((wy - 108.0) / 22.0).powi(2);
                    let lobe_w = ((wx - 54.0) / 48.0).powi(2) + ((wy - 46.0) / 38.0).powi(2);
                    let lobe_e = ((wx - 108.0) / 46.0).powi(2) + ((wy - 52.0) / 38.0).powi(2);
                    let cont_d = lobe_w.min(lobe_e);
                    let land_val = 1.0 - cont_d + coast_rough * 0.78;
                    let t = if land_val <= 0.12 || south_bay < 0.72 {
                        TerrainKind::DeepOcean
                    } else if vy < 22.0 || vx < 24.0 {
                        if n > 0.66 {
                            TerrainKind::Mountain
                        } else {
                            TerrainKind::Hills
                        }
                    } else {
                        let moist = fbm(nx + 0.31, ny + 0.27, seed_m);
                        if vy > 72.0 && (vx - 80.0).abs() < 36.0 {
                            if moist > 0.52 {
                                TerrainKind::Marsh
                            } else {
                                TerrainKind::FertileFloodplain
                            }
                        } else if moist > 0.58 {
                            TerrainKind::FertileFloodplain
                        } else if moist > 0.44 {
                            TerrainKind::Forest
                        } else {
                            TerrainKind::Plains
                        }
                    };
                    (t, n)
                }

                WorldPreset::InlandSeaRing => {
                    let n = fbm(nx, ny, seed_h);
                    let (_, _, c_warp_x, c_warp_y, coast_rough) =
                        sample_continent_warp(nx, ny, vx, vy, n, seed_h);
                    // Organic domain-warped ring & inner sea + domain-warped straits in the same (rx, ry) frame!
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
                    let t = if in_west_strait || in_east_strait || ring_val <= 0.08 {
                        TerrainKind::DeepOcean
                    } else {
                        let moist = fbm(nx + 0.31, ny + 0.27, seed_m);
                        let mtn = sample_mtn(nx, ny, seed_t);
                        classify_temperate_land(ring_val + 0.30, moist, mtn, ny, false)
                    };
                    (t, n)
                }

                WorldPreset::ThreeCrowns => {
                    let n = fbm(nx, ny, seed_h);
                    let (wx, wy, _, _, coast_rough) =
                        sample_continent_warp(nx, ny, vx, vy, n, seed_h);
                    let nw = ((wx - 36.0) / 28.0).powi(2) + ((wy - 30.0) / 23.0).powi(2);
                    let ne = ((wx - 124.0) / 28.0).powi(2) + ((wy - 30.0) / 23.0).powi(2);
                    let south = ((wx - 80.0) / 34.0).powi(2) + ((wy - 86.0) / 21.0).powi(2);
                    let center_isl = ((wx - 80.0) / 11.5).powi(2) + ((wy - 53.0) / 9.5).powi(2);
                    let best_d = nw.min(ne).min(south).min(center_isl);
                    let land_val = 1.0 - best_d + coast_rough * 0.85;
                    let t = if land_val <= 0.14 {
                        TerrainKind::DeepOcean
                    } else {
                        let moist = fbm(nx + 0.31, ny + 0.27, seed_m);
                        let mtn = sample_mtn(nx, ny, seed_t);
                        classify_temperate_land(land_val, moist, mtn, ny, false)
                    };
                    (t, n)
                }

                WorldPreset::GreatSteppeOasis => {
                    let n = fbm(nx, ny, seed_h);
                    let (wx, wy, _, _, coast_rough) =
                        sample_continent_warp(nx, ny, vx, vy, n, seed_h);
                    let lobe_w = ((wx - 56.0) / 48.0).powi(2) + ((wy - 54.0) / 40.0).powi(2);
                    let lobe_e = ((wx - 108.0) / 46.0).powi(2) + ((wy - 58.0) / 39.0).powi(2);
                    let cont_d = lobe_w.min(lobe_e);
                    let land_val = 1.0 - cont_d + coast_rough * 0.80;
                    let t = if land_val <= 0.14 {
                        TerrainKind::DeepOcean
                    } else {
                        let moist = fbm(nx + 0.31, ny + 0.27, seed_m);
                        let detail = smooth_noise(vx * 0.14, vy * 0.14, seed_t);
                        let oasis_centers = [(48.0, 56.0), (80.0, 44.0), (80.0, 72.0), (114.0, 56.0)];
                        let near_oasis = oasis_centers
                            .iter()
                            .any(|&(ox, oy)| ((vx - ox).powi(2) + (vy - oy).powi(2)) < 26.0);
                        if near_oasis {
                            TerrainKind::Oasis
                        } else if ny < 0.24 && detail > 0.52 {
                            TerrainKind::Hills
                        } else if (nx - 0.5).abs() < 0.26 && (ny - 0.55).abs() < 0.24 && moist < 0.50
                        {
                            if detail > 0.70 {
                                TerrainKind::SaltFlat
                            } else {
                                TerrainKind::Desert
                            }
                        } else if moist > 0.66 {
                            TerrainKind::Plains
                        } else {
                            TerrainKind::Steppe
                        }
                    };
                    (t, n)
                }

                WorldPreset::Classic | WorldPreset::Random => {
                    let n = fbm(nx, ny, seed_h);
                    let (wx, wy, _, _, coast_rough) =
                        sample_continent_warp(nx, ny, vx, vy, n, seed_h);
                    let main_a = ((wx - 64.0) / 46.0).powi(2) + ((wy - 50.0) / 36.0).powi(2);
                    let main_b = ((wx - 94.0) / 36.0).powi(2) + ((wy - 66.0) / 32.0).powi(2);
                    let isl1 = ((wx - 138.0) / 12.0).powi(2) + ((wy - 32.0) / 10.5).powi(2);
                    let isl2 = ((wx - 136.0) / 13.0).powi(2) + ((wy - 80.0) / 11.5).powi(2);
                    let isl3 = ((wx - 22.0) / 11.0).powi(2) + ((wy - 86.0) / 9.5).powi(2);
                    let best_d = main_a.min(main_b).min(isl1).min(isl2).min(isl3);
                    let land_val = 1.0 - best_d + coast_rough;
                    let t = if land_val <= 0.14 {
                        TerrainKind::DeepOcean
                    } else {
                        let moist = fbm(nx + 0.31, ny + 0.27, seed_m);
                        let mtn = sample_mtn(nx, ny, seed_t);
                        classify_temperate_land(land_val, moist, mtn, ny, true)
                    };
                    (t, n)
                }
            };

            let tile = world.tile_mut(x, y);
            tile.terrain = terrain;
            tile.elevation = elevation_for(terrain, n_elev);
        }
    }

    carve_rivers_and_lakes(world, preset);
    ensure_landmass_connectivity(world);
}

fn classify_temperate_land(
    land_val: f32,
    moist: f32,
    mtn: f32,
    ny: f32,
    allow_tundra: bool,
) -> TerrainKind {
    // Domain-warped multi-octave fbm mountain massifs (~7-12% Mountain peaks + rolling Hills
    // foothills) leaving 72-80% of continental interiors open fertile Plains, Forests & Floodplains!
    if land_val <= 0.14 {
        TerrainKind::DeepOcean
    } else if mtn > 0.71 && land_val > 0.42 {
        TerrainKind::Mountain
    } else if mtn > 0.63 && land_val > 0.32 {
        TerrainKind::Hills
    } else if allow_tundra && ny < 0.16 && moist < 0.52 {
        TerrainKind::Tundra
    } else if moist > 0.70 {
        TerrainKind::DenseDeepwoods
    } else if moist > 0.52 {
        TerrainKind::Forest
    } else if moist < 0.28 && ny > 0.62 {
        TerrainKind::Steppe
    } else if moist > 0.44 && land_val < 0.52 {
        TerrainKind::FertileFloodplain
    } else {
        TerrainKind::Plains
    }
}

/// Guarantees that every walkable land pocket on the same physical non-water continent is
/// connected by carving 2-tile-wide `TerrainKind::MountainPass` saddles wherever mountains
/// sever a continent (`disconnected_same_landmass_towns == 0`).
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

    // 1. Flood-fill physical continents (including Mountain tiles)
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
                                && world.tile((x + dx) as u16, (y + dy) as u16).terrain
                                    == TerrainKind::Mountain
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
                // instead of carving long artificial vertical pass stripes across mountain ridges!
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
                // Subsample deterministically if huge so worst-case is O(1) fast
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
        for (ox, oy) in [(1i32, 0), (-1, 0), (0, 1), (0, -1)] {
            let nx = x as i32 + ox;
            let ny = y as i32 + oy;
            if nx < bx0 as i32 || ny < by0 as i32 || nx > bx1 as i32 || ny > by1 as i32 {
                continue;
            }
            let (ux, uy) = (nx as u16, ny as u16);
            let terrain = world.tile(ux, uy).terrain;
            if terrain != TerrainKind::Mountain
                && !crate::topology::is_passable_on_foot(world, ux, uy)
            {
                continue;
            }
            let step = if terrain == TerrainKind::Mountain { 4 } else { 1 };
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
        let mut cur = b;
        for _ in 0..bn {
            if world.tile(cur.0, cur.1).terrain == TerrainKind::Mountain {
                let tile = world.tile_mut(cur.0, cur.1);
                tile.terrain = TerrainKind::MountainPass;
                tile.elevation = 148;
            }
            if cur == a {
                break;
            }
            let Some(p) = prev[to_local(cur.0, cur.1)] else {
                break;
            };
            cur = p;
        }
    }
}

fn elevation_for(t: TerrainKind, n: f32) -> u8 {
    let jitter = (n * 24.0) as u8;
    match t {
        TerrainKind::DeepOcean => 12u8.saturating_add(jitter / 3),
        TerrainKind::ShallowWater => 34u8.saturating_add(jitter / 3),
        TerrainKind::River | TerrainKind::Lake => 48u8.saturating_add(jitter / 3),
        TerrainKind::BeachSand | TerrainKind::Marsh => 60u8.saturating_add(jitter / 2),
        TerrainKind::FertileFloodplain | TerrainKind::Oasis => 74u8.saturating_add(jitter / 2),
        TerrainKind::Plains | TerrainKind::Steppe | TerrainKind::SaltFlat | TerrainKind::Desert => {
            92u8.saturating_add(jitter)
        }
        TerrainKind::Forest | TerrainKind::DenseDeepwoods | TerrainKind::Tundra => {
            110u8.saturating_add(jitter)
        }
        TerrainKind::Hills | TerrainKind::MountainPass => 162u8.saturating_add(jitter),
        TerrainKind::Mountain => 220u8.saturating_add(jitter),
    }
}

fn pt(world: &SimWorld, nx: f32, ny: f32) -> (u16, u16) {
    let x = ((nx * world.width as f32) as u16).clamp(4, world.width.saturating_sub(5));
    let y = ((ny * world.height as f32) as u16).clamp(4, world.height.saturating_sub(5));
    (x, y)
}

fn carve_rivers_and_lakes(world: &mut SimWorld, preset: WorldPreset) {
    match preset {
        WorldPreset::GreatRiverlandsDelta => {
            let a0 = pt(world, 0.21, 0.18);
            let a1 = pt(world, 0.44, 0.90);
            let b0 = pt(world, 0.50, 0.16);
            let b1 = pt(world, 0.51, 0.92);
            let c0 = pt(world, 0.77, 0.22);
            let c1 = pt(world, 0.57, 0.90);
            let d0 = pt(world, 0.14, 0.52);
            let d1 = pt(world, 0.34, 0.62);
            let e0 = pt(world, 0.84, 0.54);
            let e1 = pt(world, 0.66, 0.64);
            let l0 = pt(world, 0.35, 0.42);
            carve_river_line(world, a0, a1, 2);
            carve_river_line(world, b0, b1, 2);
            carve_river_line(world, c0, c1, 2);
            carve_river_line(world, d0, d1, 1);
            carve_river_line(world, e0, e1, 1);
            carve_lake(world, l0, 3);
        }
        WorldPreset::OldWorldAndNewWorld => {
            let a0 = pt(world, 0.16, 0.28);
            let a1 = pt(world, 0.48, 0.48); // Wide navigable Old World river into central sea
            let a2_0 = pt(world, 0.24, 0.74);
            let a2_1 = pt(world, 0.04, 0.60);
            let b0 = pt(world, 0.84, 0.26);
            let b1 = pt(world, 0.54, 0.54); // Wide navigable New World river into central sea
            let b2_0 = pt(world, 0.78, 0.76);
            let b2_1 = pt(world, 0.96, 0.64);
            let l0 = pt(world, 0.24, 0.60);
            carve_river_line(world, a0, a1, 2);
            carve_river_line(world, a2_0, a2_1, 1);
            carve_river_line(world, b0, b1, 2);
            carve_river_line(world, b2_0, b2_1, 1);
            carve_lake(world, l0, 3);
        }
        WorldPreset::TwinContinentsStrait => {
            let a0 = pt(world, 0.16, 0.29);
            let a1 = pt(world, 0.50, 0.50); // Wide river into central strait
            let a2_0 = pt(world, 0.24, 0.74);
            let a2_1 = pt(world, 0.04, 0.66);
            let b0 = pt(world, 0.84, 0.30);
            let b1 = pt(world, 0.50, 0.55); // Wide river into central strait
            let b2_0 = pt(world, 0.76, 0.76);
            let b2_1 = pt(world, 0.96, 0.66);
            let l0 = pt(world, 0.26, 0.56);
            carve_river_line(world, a0, a1, 2);
            carve_river_line(world, a2_0, a2_1, 1);
            carve_river_line(world, b0, b1, 2);
            carve_river_line(world, b2_0, b2_1, 1);
            carve_lake(world, l0, 3);
        }
        WorldPreset::MountainSpinePangaea => {
            let a0 = pt(world, 0.44, 0.26);
            let a1 = pt(world, 0.04, 0.44); // Wide western navigable river to coast
            let a2_0 = pt(world, 0.42, 0.70);
            let a2_1 = pt(world, 0.08, 0.84);
            let b0 = pt(world, 0.56, 0.34);
            let b1 = pt(world, 0.96, 0.54); // Wide eastern navigable river to coast
            let b2_0 = pt(world, 0.58, 0.72);
            let b2_1 = pt(world, 0.92, 0.82);
            let l0 = pt(world, 0.33, 0.63);
            carve_river_line(world, a0, a1, 2);
            carve_river_line(world, a2_0, a2_1, 1);
            carve_river_line(world, b0, b1, 2);
            carve_river_line(world, b2_0, b2_1, 1);
            carve_lake(world, l0, 3);
        }
        WorldPreset::GreatSteppeOasis => {
            let a0 = pt(world, 0.32, 0.24);
            let a1 = pt(world, 0.04, 0.44); // Wide steppe river to west sea
            let b0 = pt(world, 0.68, 0.24);
            let b1 = pt(world, 0.96, 0.48); // Wide steppe river to east sea
            let c0 = pt(world, 0.50, 0.68);
            let c1 = pt(world, 0.50, 0.96);
            carve_river_line(world, a0, a1, 2);
            carve_river_line(world, b0, b1, 2);
            carve_river_line(world, c0, c1, 1);
        }
        WorldPreset::InlandSeaRing => {
            let a0 = pt(world, 0.25, 0.29);
            let a1 = pt(world, 0.44, 0.46); // Wide navigable river into the Inland Sea
            let b0 = pt(world, 0.75, 0.71);
            let b1 = pt(world, 0.56, 0.54); // Wide navigable river into the Inland Sea
            let c0 = pt(world, 0.75, 0.29);
            let c1 = pt(world, 0.58, 0.44);
            let d0 = pt(world, 0.25, 0.71);
            let d1 = pt(world, 0.42, 0.56);
            carve_river_line(world, a0, a1, 2);
            carve_river_line(world, b0, b1, 2);
            carve_river_line(world, c0, c1, 1);
            carve_river_line(world, d0, d1, 1);
        }
        WorldPreset::ThreeCrowns => {
            let a0 = pt(world, 0.18, 0.22);
            let a1 = pt(world, 0.44, 0.44);
            let b0 = pt(world, 0.82, 0.22);
            let b1 = pt(world, 0.56, 0.44);
            let c0 = pt(world, 0.50, 0.84);
            let c1 = pt(world, 0.50, 0.60);
            carve_river_line(world, a0, a1, 2);
            carve_river_line(world, b0, b1, 2);
            carve_river_line(world, c0, c1, 2);
        }
        WorldPreset::Classic => {
            let a0 = pt(world, 0.36, 0.29);
            let a1 = pt(world, 0.04, 0.46); // Wide navigable river to west coast
            let b0 = pt(world, 0.54, 0.36);
            let b1 = pt(world, 0.88, 0.52);
            let c0 = pt(world, 0.48, 0.66);
            let c1 = pt(world, 0.48, 0.94);
            let l0 = pt(world, 0.40, 0.55);
            carve_river_line(world, a0, a1, 2);
            carve_river_line(world, b0, b1, 1);
            carve_river_line(world, c0, c1, 1);
            carve_lake(world, l0, 3);
        }
        WorldPreset::FracturedFjordsNorth => {
            let a0 = pt(world, 0.32, 0.42);
            let a1 = pt(world, 0.32, 0.88);
            let b0 = pt(world, 0.66, 0.44);
            let b1 = pt(world, 0.66, 0.90);
            carve_river_line(world, a0, a1, 1);
            carve_river_line(world, b0, b1, 1);
        }
        WorldPreset::ShatteredArchipelago | WorldPreset::Random => {}
    }

    // Extra rivers & lakes on Vast / Colossal / Titanic worlds so massive continents stay lush!
    if world.width >= 512 && preset != WorldPreset::ShatteredArchipelago {
        for _ in 0..4 {
            let sx = world.rng.gen_range_u32(
                (world.width as u32) / 5,
                ((world.width as u32) * 4) / 5,
            ) as u16;
            let sy = world.rng.gen_range_u32(
                (world.height as u32) / 5,
                ((world.height as u32) * 4) / 5,
            ) as u16;
            if world.tile(sx, sy).terrain.is_walkable_land() {
                let gx = if sx < world.width / 2 { 4 } else { world.width - 5 };
                let gy = (sy as i32 + world.rng.gen_inclusive_i32(-36, 36))
                    .clamp(4, world.height as i32 - 5) as u16;
                carve_river_line(world, (sx, sy), (gx, gy), 1);
            }
        }
    }
}

fn carve_river_line(world: &mut SimWorld, start: (u16, u16), goal: (u16, u16), width: i32) {
    let mut x = start.0 as i32;
    let mut y = start.1 as i32;
    let gx = goal.0 as i32;
    let gy = goal.1 as i32;

    let max_steps = ((world.width as usize) + (world.height as usize)) * 2;
    for step in 0..max_steps {
        if !world.in_bounds(x, y) {
            break;
        }
        let cur_t = world.tile(x as u16, y as u16).terrain;
        if matches!(cur_t, TerrainKind::DeepOcean | TerrainKind::ShallowWater) {
            break;
        }
        let span = (width - 1).max(0);
        for oy in 0..=span {
            for ox in 0..=span {
                let rx = x + ox;
                let ry = y + oy;
                if world.in_bounds(rx, ry) {
                    let t = world.tile(rx as u16, ry as u16).terrain;
                    if !matches!(
                        t,
                        TerrainKind::DeepOcean | TerrainKind::ShallowWater | TerrainKind::Mountain
                    ) {
                        world.tile_mut(rx as u16, ry as u16).terrain = TerrainKind::River;
                    }
                }
            }
        }
        for (dx, dy) in [(0, -2), (2, 0), (0, 2), (-2, 0)] {
            let bx = x + dx;
            let by = y + dy;
            if world.in_bounds(bx, by) {
                let bt = world.tile(bx as u16, by as u16).terrain;
                if matches!(bt, TerrainKind::Plains | TerrainKind::Steppe) {
                    world.tile_mut(bx as u16, by as u16).terrain = TerrainKind::FertileFloodplain;
                }
            }
        }
        if (x - gx).abs() <= 1 && (y - gy).abs() <= 1 {
            break;
        }
        let dx = (gx - x).signum();
        let dy = (gy - y).signum();
        if step % 3 == 0 && dx != 0 && dy != 0 {
            if world.rng.chance_pct(50) {
                x += dx;
            } else {
                y += dy;
            }
        } else if (gx - x).abs() >= (gy - y).abs() {
            x += dx;
        } else {
            y += dy;
        }
    }
}

fn carve_lake(world: &mut SimWorld, center: (u16, u16), radius: i32) {
    if !world.in_bounds(center.0 as i32, center.1 as i32)
        || world.tile(center.0, center.1).terrain.is_water()
    {
        return;
    }
    for dy in -radius..=radius {
        for dx in -radius..=radius {
            if dx * dx + dy * dy <= radius * radius + 1 {
                let lx = center.0 as i32 + dx;
                let ly = center.1 as i32 + dy;
                if world.in_bounds(lx, ly) {
                    let t = world.tile(lx as u16, ly as u16).terrain;
                    if !matches!(t, TerrainKind::DeepOcean | TerrainKind::ShallowWater) {
                        world.tile_mut(lx as u16, ly as u16).terrain = TerrainKind::Lake;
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
            } else if matches!(cur, TerrainKind::Plains | TerrainKind::Steppe) {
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
                if adj_sea && (x.wrapping_mul(17) ^ y.wrapping_mul(31)) % 3 == 0 {
                    world.tiles[idx].terrain = TerrainKind::BeachSand;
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

    // Populate realistic tile fertility, forest_density, ore_richness
    for y in 0..h {
        for x in 0..w {
            let idx = (y as usize) * (w as usize) + (x as usize);
            let hval = (hash_u64(((x as u64) << 16) ^ (y as u64) ^ world.seed) % 20) as u8;
            let t = world.tiles[idx].terrain;
            let (fert, forest, ore) = match t {
                TerrainKind::DeepOcean
                | TerrainKind::ShallowWater
                | TerrainKind::River
                | TerrainKind::Lake => (0, 0, 0),
                TerrainKind::FertileFloodplain => {
                    (84 + (hval % 16), 12 + (hval % 12), 10 + (hval % 10))
                }
                TerrainKind::Plains => (64 + (hval % 20), 14 + (hval % 16), 12 + (hval % 14)),
                TerrainKind::BeachSand => (30 + (hval % 15), 5 + (hval % 8), 10 + (hval % 12)),
                TerrainKind::Forest => (48 + (hval % 16), 66 + (hval % 20), 18 + (hval % 14)),
                TerrainKind::DenseDeepwoods => {
                    (38 + (hval % 15), 84 + (hval % 16), 12 + (hval % 14))
                }
                TerrainKind::Hills => (32 + (hval % 14), 22 + (hval % 18), 66 + (hval % 30)),
                TerrainKind::Mountain => (0, 0, 82 + (hval % 18)),
                TerrainKind::MountainPass => (20 + (hval % 10), 12 + (hval % 12), 54 + (hval % 24)),
                TerrainKind::Marsh => (44 + (hval % 16), 26 + (hval % 20), 10 + (hval % 10)),
                TerrainKind::Steppe => (46 + (hval % 18), 6 + (hval % 10), 18 + (hval % 18)),
                TerrainKind::Oasis => (76 + (hval % 16), 36 + (hval % 18), 12 + (hval % 10)),
                TerrainKind::Desert => (8 + (hval % 8), 0, 24 + (hval % 20)),
                TerrainKind::SaltFlat => (6 + (hval % 6), 0, 36 + (hval % 20)),
                TerrainKind::Tundra => (22 + (hval % 14), 30 + (hval % 20), 34 + (hval % 24)),
            };
            world.tiles[idx].fertility = fert;
            world.tiles[idx].forest_density = forest;
            world.tiles[idx].ore_richness = ore;
        }
    }
}

// ============================================================================
// Named Biome Regions
// ============================================================================

fn generate_biome_regions(world: &mut SimWorld) {
    let prefixes = [
        "Emerald", "Golden", "Whispering", "Ironpeak", "Frostbound", "Misty", "Silver",
        "Sunlit", "Stormbreak", "Amber", "Shadow", "High", "Wild", "Quiet", "Ashen", "Azure",
    ];
    let grid_cols = 4u16;
    let grid_rows = 3u16;
    let cw = world.width / grid_cols;
    let ch = world.height / grid_rows;

    let mut used_names: BTreeSet<String> = BTreeSet::new();
    for ry in 0..grid_rows {
        for rx in 0..grid_cols {
            let cx = rx * cw + cw / 2;
            let cy = ry * ch + ch / 2;

            let mut counts: BTreeMap<BiomeRegionKind, u32> = BTreeMap::new();
            for y in (ry * ch)..((ry + 1) * ch).min(world.height) {
                for x in (rx * cw)..((rx + 1) * cw).min(world.width) {
                    let kind = biome_kind_for(world.tile(x, y).terrain);
                    *counts.entry(kind).or_insert(0) += 1;
                }
            }
            let dom_kind = counts
                .into_iter()
                .max_by_key(|&(k, c)| (c, k))
                .map(|(k, _)| k)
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
            };
            let idx = (ry * grid_cols + rx) as usize;
            let mut pref = prefixes[(idx + (world.seed as usize)) % prefixes.len()];
            let mut name = format!("{} {}", pref, noun);
            if used_names.contains(&name) {
                pref = prefixes[(idx * 3 + 5) % prefixes.len()];
                name = format!("{} {}", pref, noun);
            }
            used_names.insert(name.clone());

            let rid = RegionId(world.regions.len() as u32);
            world.regions.push(BiomeRegion {
                id: rid,
                name,
                kind: dom_kind,
                center: (cx, cy),
                discovered_year: None,
                discovered_by: None,
            });
        }
    }

    for y in 0..world.height {
        for x in 0..world.width {
            let best_r = world
                .regions
                .iter()
                .min_by_key(|r| {
                    let dx = x.abs_diff(r.center.0) as u32;
                    let dy = y.abs_diff(r.center.1) as u32;
                    dx * dx + dy * dy
                })
                .map(|r| r.id)
                .unwrap_or(RegionId(0));
            world.tile_mut(x, y).region_id = best_r;
        }
    }
}

fn biome_kind_for(t: TerrainKind) -> BiomeRegionKind {
    match t {
        TerrainKind::FertileFloodplain | TerrainKind::River | TerrainKind::Plains => {
            BiomeRegionKind::Floodplain
        }
        TerrainKind::Steppe => BiomeRegionKind::Steppe,
        TerrainKind::Forest | TerrainKind::DenseDeepwoods => BiomeRegionKind::Deepwoods,
        TerrainKind::Hills | TerrainKind::Mountain | TerrainKind::MountainPass => {
            BiomeRegionKind::Highlands
        }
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
    let mut culture_pool: Vec<&'static str> = CULTURE_NAMES.to_vec();
    world.rng.shuffle(&mut culture_pool);

    for ci in 0..num_cultures {
        let cname = culture_pool[ci % culture_pool.len()].to_string();
        let home_town = TownId((ci % sites.len().max(1)) as u32);
        let traditions = pick_two_distinct_traditions(&mut world.rng);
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
        if world.rules.wanderer_start {
            create_wanderer_band(world, (tx, ty), culture_id, idx);
        } else {
            let town_id = create_starting_town(world, (tx, ty), culture_id, idx);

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

fn create_starting_town(
    world: &mut SimWorld,
    center: (u16, u16),
    culture_id: CultureId,
    idx: usize,
) -> TownId {
    let town_id = TownId(world.towns.len() as u32);
    let town_name = pick_town_name(&world.towns, &mut world.rng);
    let land_id = crate::topology::landmass_at(world, center.0, center.1);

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
        granary_food: 110,
        carrying_capacity: 22,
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
    };
    world.titles.push(barony_title);

    // TRUE YEAR-1 WILDERNESS START: ONLY 1 Campfire tile (0 huts, 0 farms, 0 halls)!
    place_starting_building(world, town_id, BuildingKind::Campfire, 1, center, None, false);

    // Spawn exactly 8 nomadic wanderers (3 founding couples + 2 children) -> Camp of 8!
    let mut chief_id: Option<PersonId> = None;
    for h_i in 0..3 {
        let house_id = HouseId(world.houses.len() as u32);
        let house_name = pick_house_name(&mut world.rng);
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

        let hh_culture = if world.starting_camps == 1 && h_i == 2 && world.cultures.len() > 1 {
            CultureId(1)
        } else {
            culture_id
        };

        let head_role = if h_i == 0 {
            SocialRole::Ruler {
                primary_title: barony_id,
            }
        } else if h_i == 1 {
            SocialRole::Burgher {
                craft: CraftKind::MasonBuilder,
                rank: BurgherRank::Journeyman,
            }
        } else if has_fishing {
            SocialRole::Commoner {
                work: CommonerWork::Fisher,
            }
        } else {
            SocialRole::Commoner {
                work: CommonerWork::FreeholderFarmer,
            }
        };

        let spouse_role = if h_i == 0 {
            SocialRole::LandedNoble { house: house_id }
        } else if h_i == 1 {
            SocialRole::Commoner {
                work: CommonerWork::FreeholderFarmer,
            }
        } else {
            SocialRole::Commoner {
                work: CommonerWork::Woodcutter,
            }
        };

        let head_age = world.rng.gen_range_u32(23, 35) as u16;
        let spouse_age = world.rng.gen_range_u32(21, 33) as u16;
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

        // First 2 couples each bring 1 child -> 6 adults + 2 children = exact Camp of 8!
        if h_i < 2 {
            let gender = if h_i == 0 {
                Gender::Male
            } else {
                Gender::Female
            };
            let kid_age = world.rng.gen_range_u32(4, 13) as u16;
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
        }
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
        format!("8 wanderers led by {} arrived in an untouched land", leader_name),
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
) {
    let town_name = pick_town_name(&world.towns, &mut world.rng);
    // Avoid duplicate names among queued wanderer bands
    let unique_name = if world.wanderer_bands.iter().any(|b| b.town_name == town_name) {
        format!("{}vale", town_name)
    } else {
        town_name
    };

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
    let mut members: Vec<PersonId> = Vec::with_capacity(8);
    let mut leader_id = PersonId(0);

    for h_i in 0..3 {
        let house_id = HouseId(world.houses.len() as u32);
        let house_name = pick_house_name(&mut world.rng);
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

        let head_role = if h_i == 0 {
            SocialRole::Commoner {
                work: CommonerWork::FreeholderFarmer,
            }
        } else if h_i == 1 {
            SocialRole::Burgher {
                craft: CraftKind::MasonBuilder,
                rank: BurgherRank::Journeyman,
            }
        } else {
            SocialRole::Commoner {
                work: CommonerWork::FreeholderFarmer,
            }
        };
        let spouse_role = if h_i == 0 {
            SocialRole::LandedNoble { house: house_id }
        } else if h_i == 1 {
            SocialRole::Commoner {
                work: CommonerWork::FreeholderFarmer,
            }
        } else {
            SocialRole::Commoner {
                work: CommonerWork::Woodcutter,
            }
        };
        let head_age = world.rng.gen_range_u32(23, 35) as u16;
        let spouse_age = world.rng.gen_range_u32(21, 33) as u16;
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
        if h_i < 2 {
            let gender = if h_i == 0 { Gender::Male } else { Gender::Female };
            let kid_age = world.rng.gen_range_u32(4, 13) as u16;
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
        }
    }

    // Spread the 8 founding band members across 8 distinct walkable tiles within r=1..=3 of start_tile
    const BAND_OFFSETS: [(i32, i32); 12] = [
        (0, 0), (1, 0), (-1, 0), (0, 1), (0, -1),
        (2, -1), (-2, 1), (1, 2), (-1, -2), (2, 1), (-2, -1), (3, 0),
    ];
    let mut used_tiles: Vec<(u16, u16)> = Vec::new();
    for (idx, &pid) in members.iter().enumerate() {
        let mut chosen_tile = start_tile;
        for attempt in 0..BAND_OFFSETS.len() {
            let (dx, dy) = BAND_OFFSETS[(idx + attempt) % BAND_OFFSETS.len()];
            let nx = start_tile.0 as i32 + dx;
            let ny = start_tile.1 as i32 + dy;
            if world.in_bounds(nx, ny) {
                let cand = (nx as u16, ny as u16);
                if crate::topology::is_passable_on_foot(world, cand.0, cand.1)
                    && !used_tiles.contains(&cand)
                {
                    chosen_tile = cand;
                    break;
                }
            }
        }
        used_tiles.push(chosen_tile);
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
            format!("8 wanderers led by {} arrived in an untouched land", leader_name),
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
    let land_id = crate::topology::landmass_at(world, center.0, center.1);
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
        granary_food: 110,
        carrying_capacity: 22,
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
    let first_name = pick_person_name(gender, &mut world.rng);
    let (mind, traits) = generate_mind_and_traits(&mut world.rng);
    let appearance = random_appearance(&mut world.rng);
    let center = world.town(town_id).map(|t| t.center).unwrap_or((10, 10));
    let slot_idx = world.town(town_id).map(|t| t.residents.len()).unwrap_or(0);
    // Spread starting wanderers organically across walkable ring tiles (r=1..3) so nobody stacks on 1 block!
    const RING_OFFSETS: [(i32, i32); 12] = [
        (1, 0), (-1, 0), (0, 1), (0, -1),
        (2, -1), (-2, 1), (1, 2), (-1, -2),
        (2, 2), (-2, -2), (3, 0), (-3, 0),
    ];
    let mut start_tile = center;
    for attempt in 0..RING_OFFSETS.len() {
        let (dx, dy) = RING_OFFSETS[(slot_idx + attempt) % RING_OFFSETS.len()];
        let nx = center.0 as i32 + dx;
        let ny = center.1 as i32 + dy;
        if world.in_bounds(nx, ny) {
            let (ux, uy) = (nx as u16, ny as u16);
            if crate::topology::is_passable_on_foot(world, ux, uy)
                && !world.people.iter().any(|p| p.alive && p.home_town == town_id && p.tile == (ux, uy))
            {
                start_tile = (ux, uy);
                break;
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
        visited_towns: BTreeSet::from([town_id]),
    };
    world.people.push(person);
    if let Some(t) = world.town_mut(town_id) {
        t.residents.push(pid);
    }
    pid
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
                SiteKind::FallenStar => matches!(t.terrain, TerrainKind::Steppe | TerrainKind::Plains),
                SiteKind::HollowOak => matches!(t.terrain, TerrainKind::DenseDeepwoods | TerrainKind::Forest),
                SiteKind::SunlessBarrow => matches!(t.terrain, TerrainKind::Hills | TerrainKind::Tundra | TerrainKind::Desert),
                SiteKind::OraclesSpring => matches!(t.terrain, TerrainKind::Oasis | TerrainKind::Hills | TerrainKind::FertileFloodplain),
                SiteKind::SunkenVault | SiteKind::LeviathansGraveyard | SiteKind::EternalBeacon => {
                    adj_to_ocean(world, x, y)
                }
                SiteKind::ObsidianForge => {
                    matches!(t.terrain, TerrainKind::MountainPass | TerrainKind::Hills)
                }
                SiteKind::MirrorLake => adj_to_freshwater(world, x, y),
                SiteKind::GlassSpire => matches!(t.terrain, TerrainKind::Desert | TerrainKind::Oasis | TerrainKind::Steppe),
                SiteKind::WeepingMonolith => matches!(t.terrain, TerrainKind::Marsh | TerrainKind::DenseDeepwoods),
                SiteKind::CrownOfStones => matches!(t.terrain, TerrainKind::Hills | TerrainKind::Tundra | TerrainKind::MountainPass),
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
            TerrainKind::Forest | TerrainKind::Plains | TerrainKind::Steppe | TerrainKind::Tundra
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
    let i = rng.gen_range_usize(all.len());
    let mut j = rng.gen_range_usize(all.len());
    if j == i {
        j = (i + 1) % all.len();
    }
    vec![all[i], all[j]]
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
                    TerrainKind::Forest | TerrainKind::DenseDeepwoods => forests += 1,
                    TerrainKind::Hills | TerrainKind::Mountain | TerrainKind::Tundra => hills += 1,
                    TerrainKind::Steppe | TerrainKind::Oasis | TerrainKind::Desert => steppe += 1,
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
                TerrainKind::Hills | TerrainKind::Mountain | TerrainKind::MountainPass => {
                    ore_tiles += 1;
                }
                TerrainKind::Steppe => steppe += 1,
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
}
