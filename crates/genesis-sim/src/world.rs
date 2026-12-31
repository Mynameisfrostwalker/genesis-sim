//! Core `SimWorld` aggregate state, unified discrete tick orchestrator, and §9 public API facade.

use crate::id::*;
use crate::rng::SimRng;
use crate::types::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// Monotonic runtime counters tracked during simulation for `SimDiagnostics` auditing.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct RuntimeCounters {
    pub in_field_walk_home_aborts: u32,
    pub siege_breaches_by_civilians: u32,
    pub unknown_cross_town_leaks: u32,
    pub early_archetypes_before_y20: u32,
    pub close_or_young_divergences: u32,
    pub colony_dumped_while_empty_islands_exist: u32,
    pub amphibious_landed_inside_walls: u32,
    pub amphibious_siege_without_blockade: u32,
    pub imprisoned_own_faith_leader: u32,
    pub child_illegal_actions: u32,
    pub bloodless_conquest_adventures: u32,
    pub truce_violations: u32,
    pub slain_and_captured_same_person: u32,
    pub bloodless_battle_logs: u32,
    pub zero_convert_chronicle_spam: u32,
    pub rebel_redeclared_within_12yrs: u32,
    pub prisoner_started_faction_or_war: u32,
    #[serde(default)]
    pub illegal_town_independence: u32,
    #[serde(default)]
    pub war_score_100_snapback: u32,
    #[serde(default)]
    pub siege_without_active_war: u32,
    #[serde(default)]
    pub adult_under_child_regent: u32,
    #[serde(default)]
    pub traitor_remains_heir: u32,
    #[serde(default)]
    pub peace_driver_while_at_war: u32,
    #[serde(default)]
    pub vassal_foreign_war_drift: u32,

    // Liveness counters
    pub starting_ancestral_cultures: u32,
    pub de_jure_duchies_created: u32,
    pub de_jure_vassal_kingdoms_created: u32,
    pub de_jure_drifts_completed: u32,
    pub de_jure_empires_cemented: u32,
    pub ai_traitor_revocations: u32,
    pub personal_unions_formed: u32,
    pub total_schemes_started: u32,
    pub sieges_fallen: u32,
    pub army_field_camps: u32,
    pub army_forages: u32,
    pub overseas_colonies_founded: u32,
    pub naval_battles_fought: u32,
    pub mythic_delves_completed: u32,
    pub world_omens_fired: u32,
    pub peacetime_gatherings_held: u32,
    pub higher_gear_battles: u32,
    pub higher_gear_wins: u32,
    pub next_dilemma_id: u32,
    #[serde(default)]
    pub alliance_calls_honoured: u32,
    #[serde(default)]
    pub allied_armies_fought: u32,
    #[serde(default)]
    pub allied_siege_reliefs: u32,
    #[serde(default)]
    pub intra_realm_relief_shipments: u32,
    #[serde(default)]
    pub crown_infra_grants: u32,
    #[serde(default)]
    pub new_world_intra_colony_trades: u32,
    #[serde(default)]
    pub archipelago_colonies_by_y100: u32,
    #[serde(default)]
    pub higher_power_battles: u32,
    #[serde(default)]
    pub higher_power_wins: u32,
    // v4 Sprint 3-8 forbidden & liveness counters
    #[serde(default)]
    pub independent_newly_founded_colony: u32,
    #[serde(default)]
    pub iron_producer_no_iron_bug: u32,
    #[serde(default)]
    pub late_first_field_spam: u32,
    #[serde(default)]
    pub besieged_or_revolting_towns_booming: u32,
    #[serde(default)]
    pub indebted_town_booming: u32,
    #[serde(default)]
    pub sovereign_loans_issued: u32,
    #[serde(default)]
    pub debt_defaults_or_foreclosures: u32,
    #[serde(default)]
    pub estate_buyouts: u32,
    #[serde(default)]
    pub land_concentration_revolts: u32,
    #[serde(default)]
    pub supply_starved_gear_degrades: u32,
    #[serde(default)]
    pub resource_or_chokepoint_wars: u32,
    #[serde(default)]
    pub route_linked_bandits_and_pirates: u32,
    #[serde(default)]
    pub cobblestone_roads_upgraded: u32,
    #[serde(default)]
    pub transit_tolls_collected: u32,
    #[serde(default)]
    pub delayed_overseas_news_delivered: u32,
    #[serde(default)]
    pub rumor_leads_generated: u32,
    #[serde(default)]
    pub ships_built: u32,
    #[serde(default)]
    pub ships_sunk_or_captured: u32,
    #[serde(default)]
    pub commerce_raids_at_sea: u32,
    #[serde(default)]
    pub forward_outposts_founded: u32,
    #[serde(default)]
    pub colonial_autonomy_revolts: u32,
    #[serde(default)]
    pub three_pillar_battles: u32,
    #[serde(default)]
    pub ransoms_paid: u32,
    #[serde(default)]
    pub personality_macro_events: u32,
    #[serde(default)]
    pub mid_game_regime_shifts: u32,
    #[serde(default)]
    pub claimant_wars_fought: u32,
    #[serde(default)]
    pub liberty_faction_demands: u32,
    #[serde(default)]
    pub regency_events_or_coups: u32,
    #[serde(default)]
    pub vassal_border_wars: u32,
    #[serde(default)]
    pub mercenary_mutinies: u32,
    #[serde(default)]
    pub refugee_tech_transfers: u32,
    #[serde(default)]
    pub puritan_reformations: u32,
    #[serde(default)]
    pub border_syncretisms: u32,
    // v5 physical contact & ambient cooldown tracking
    #[serde(default)]
    pub physical_first_contacts: u32,
    #[serde(default)]
    pub fake_teleported_contacts: u32,
    #[serde(default)]
    pub insult_card_spam_events: u32,
    #[serde(default)]
    pub last_ambient_card_day: u32,
    #[serde(default)]
    pub last_ambient_card_kind: String,
    #[serde(default)]
    pub ambient_card_cooldowns: std::collections::BTreeMap<String, u32>,
    // v7 inland colony liveness & role interaction safety counters
    #[serde(default)]
    pub inland_colonies_founded: u32,
    #[serde(default)]
    pub role_leaked_interactions: u32,
    #[serde(default)]
    pub next_pact_id: u32,
    #[serde(default)]
    pub next_betrothal_id: u32,
    #[serde(default)]
    pub disconnected_peace_annexation: u32,
}

/// Complete, lossless, deterministic world state for Genesis: Civilisation Simulator.
/// Ephemeral per-town building & resource-edge anchor cache for step_phase_villagers.
#[derive(Clone, Debug, Default)]
pub struct TownAnchorsCache {
    pub synced_year: u32,
    pub buildings_len: usize,
    pub buildings_rev: u32,
    pub center: (u16, u16),
    pub wall_tier: u8,
    pub center_walkable: bool,
    pub town_hall_b: Option<(BuildingId, (u16, u16))>,
    pub temple_b: Option<(BuildingId, (u16, u16))>,
    pub tavern_b: Option<(BuildingId, (u16, u16))>,
    pub well_b: Option<(BuildingId, (u16, u16))>,
    pub granary_b: Option<(BuildingId, (u16, u16))>,
    pub market_b: Option<(BuildingId, (u16, u16))>,
    pub library_b: Option<(BuildingId, (u16, u16))>,
    pub guardhouse_b: Option<(BuildingId, (u16, u16))>,
    pub dock_b: Option<(BuildingId, (u16, u16))>,
    pub graveyard_b: Option<(BuildingId, (u16, u16))>,
    pub dwellings: Vec<(BuildingId, (u16, u16))>,
    pub farms: Vec<(BuildingId, (u16, u16))>,
    pub workshops: Vec<(BuildingId, (u16, u16))>,
    pub forest_edges: [(u16, u16); 16],
    pub forest_len: usize,
    pub ore_edges: [(u16, u16); 16],
    pub ore_len: usize,
    pub fish_edges: [(u16, u16); 16],
    pub fish_len: usize,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SimWorld {
    pub save_version: u32,
    #[serde(skip)]
    pub first_alive_person: usize,
    #[serde(skip)]
    pub first_active_ship: usize,
    #[serde(skip)]
    pub first_active_army: usize,
    #[serde(skip)]
    pub first_active_camp: usize,
    #[serde(skip)]
    pub first_active_scheme: usize,
    #[serde(skip)]
    pub first_active_faction: usize,
    #[serde(skip)]
    pub town_anchors_cache: Vec<TownAnchorsCache>,
    #[serde(skip)]
    pub field_traveler_cache: Vec<usize>,
    #[serde(skip)]
    pub field_cache_synced_day: Option<u32>,
    pub seed: u64,
    pub requested_preset: WorldPreset,
    pub preset: WorldPreset, // Resolved concrete preset (never "Random" after worldgen!)
    #[serde(default)]
    pub rules: WorldRules,
    pub starting_camps: u8,
    pub rng: SimRng,
    pub clock: SimClock,

    // Spatial Map & Precomputed Topology
    pub width: u16,
    pub height: u16,
    pub tiles: Vec<Tile>,
    pub topology: WorldTopology,
    pub regions: Vec<BiomeRegion>,
    pub climate: ClimateState,
    pub deer_herds: Vec<DeerHerd>,
    /// Flat `width * height` cached contiguous BFS/Voronoi territory ownership grid.
    #[serde(default)]
    pub territory_owner: Vec<Option<TownId>>,
    /// Biomes/terrains physically discovered by scouts or settlers.
    #[serde(default)]
    pub discovered_terrains: BTreeSet<TerrainKind>,
    /// Flat `width * height` organic foot/cart road wear intensity (`0..=255`).
    #[serde(default)]
    pub road_wear: Vec<u8>,
    /// Ephemeral visual-only event scenes rendered at 1x–5x (excluded from `state_hash()` & saves).
    #[serde(skip)]
    pub active_scenes: Vec<VisualScene>,
    /// Ephemeral living wildlife, birds, livestock, smoke & water ripples (excluded from `state_hash()` & saves).
    #[serde(skip)]
    pub ambient_life: AmbientWorldLife,
    /// Nomadic Year-1 wanderer bands trekking to found the world's first hamlets.
    #[serde(default)]
    pub wanderer_bands: Vec<WandererBand>,

    // Single-Source-of-Truth Feudal & Social Graphs
    pub titles: Vec<Title>,
    pub towns: Vec<Town>,
    pub people: Vec<Person>,
    pub houses: Vec<House>,
    pub bloodlines: Vec<Bloodline>,
    pub cultures: Vec<Culture>,
    pub faiths: Vec<Faith>,
    pub relics: Vec<Relic>,

    // Economy, Buildings, Infrastructure & Ruins
    pub buildings: Vec<Building>,
    pub properties: Vec<Property>,
    pub scaffolds: Vec<Scaffold>,
    pub bridges: Vec<Bridge>,
    pub ruins: Vec<HistoricalRuin>,
    pub loans: Vec<DebtLoan>,
    pub economy_ledger: EconomyLedger,

    // Internal Politics, Diplomacy, Intrigue & Non-State Actors
    pub factions: Vec<Faction>,
    pub pacts: Vec<DiplomaticPact>,
    pub betrothals: Vec<Betrothal>,
    pub guilds: Vec<Guild>,
    pub orders: Vec<HolyOrder>,
    pub camps: Vec<LandlessCamp>,
    pub secrets: Vec<Secret>,
    pub hooks: Vec<Hook>,
    pub schemes: Vec<Scheme>,

    // Single-Source-of-Truth Warfare, Sieges, Maritime & Plagues
    pub active_wars: Vec<War>,
    pub past_wars: Vec<War>,
    pub truces: Vec<Truce>,
    #[serde(default)]
    pub town_locks: TownLockLedger,
    pub armies: Vec<Army>,
    pub sieges: Vec<Siege>,
    pub ships: Vec<Ship>,
    pub caravans: Vec<Caravan>,
    pub plagues: Vec<PlagueWave>,

    // Mysticism, History, Milestones, God Mode & Inhabit State
    pub mythic_sites: Vec<MythicSite>,
    pub artifacts: Vec<Artifact>,
    pub omens: Vec<WorldOmen>,
    pub gatherings: Vec<PeacetimeGathering>,
    pub chronicle: Vec<ChronicleEntry>,
    pub named_ages: Vec<NamedAge>,
    #[serde(default)]
    pub seen_ages: BTreeSet<String>,
    pub prayers: Vec<PrayerRequest>,
    pub milestones: [bool; TOTAL_MILESTONES],
    pub divine_favour: u32,
    pub divine_aspect: DivineAspect,
    pub inhabited_person: Option<PersonId>,
    pub pending_dilemma: Option<DilemmaCard>,
    pub pending_handoff: Option<SuccessionHandoff>,
    pub watch_pins: BTreeSet<WatchPin>,
    pub auto_slow_enabled: bool,
    pub auto_slow_filter: AutoSlowFilter,
    pub auto_slow_alert: Option<AutoSlowAlert>,
    pub counters: RuntimeCounters,

    // Wave 6 World Geography, Story Engine, Geopolitics, Domiciles, Milestones & Timelapse
    #[serde(default)]
    pub landmarks: Vec<WorldLandmark>,
    #[serde(default)]
    pub seed_quirks: Vec<WorldSeedQuirk>,
    #[serde(default)]
    pub tile_ecology: Vec<TileEcology>,
    #[serde(default)]
    pub town_edges: Vec<TownEdge>,
    #[serde(default)]
    pub director: HistoricalDirector,
    #[serde(default)]
    pub story_arcs: Vec<StoryArc>,
    #[serde(default)]
    pub struggles: Vec<RegionalStruggle>,
    #[serde(default)]
    pub historic_sites: Vec<HistoricSite>,
    #[serde(default)]
    pub stu_tracker: StUSurpriseTracker,
    #[serde(default)]
    pub diplomatic_plays: Vec<DiplomaticPlay>,
    #[serde(default)]
    pub trade_posts: Vec<ForeignTradePost>,
    #[serde(default)]
    pub spy_networks: Vec<SpyNetwork>,
    #[serde(default)]
    pub domiciles: Vec<LandlessDomicile>,
    #[serde(default)]
    pub milestone_records: Vec<MilestoneRecord>,
    #[serde(default)]
    pub pinned_entities: BTreeSet<PinnedEntity>,
    #[serde(default)]
    pub timelapse_frames: Vec<TimelapseFrame>,

    // Wave 6B Closed-System Demographic Conservation Counters
    #[serde(default)]
    pub initial_year0_population: u32,
    #[serde(default)]
    pub total_births: u32,
    #[serde(default)]
    pub total_deaths: u32,
    #[serde(default)]
    pub external_spawns_after_y0: u32,
}

impl SimWorld {
    /// Generates a brand-new deterministic world using explicit `WorldRules` (map size, mysticism mode,
    /// optional starting camps), ready at Year 1 Spring Day 1 Dawn with synced non-zero town populations.
    pub fn new_with_rules(seed: u64, preset: WorldPreset, rules: WorldRules) -> Self {
        crate::worldgen::generate_world_with_rules(seed, preset, rules)
    }

    /// Generates a brand-new deterministic world with default Grand Empire rules (`224x160`, `Grounded`)
    /// and the specified starting camp count.
    pub fn new(seed: u64, preset: WorldPreset, starting_camps: u8) -> Self {
        let rules = WorldRules {
            starting_camps: Some(starting_camps.clamp(1, 12)),
            ..WorldRules::default()
        };
        Self::new_with_rules(seed, preset, rules)
    }

    /// Convenience constructor delegating directly to `WorldRules::default()`.
    pub fn new_default(seed: u64, preset: WorldPreset) -> Self {
        Self::new_with_rules(seed, preset, WorldRules::default())
    }

    // ------------------------------------------------------------------------
    // Core Coordinate & Entity Accessors
    // ------------------------------------------------------------------------

    #[inline]
    pub fn in_bounds(&self, x: i32, y: i32) -> bool {
        x >= 0 && y >= 0 && (x as u16) < self.width && (y as u16) < self.height
    }

    #[inline]
    pub fn tile_idx(&self, x: u16, y: u16) -> usize {
        (y as usize) * (self.width as usize) + (x as usize)
    }

    #[inline]
    pub fn tile(&self, x: u16, y: u16) -> &Tile {
        &self.tiles[self.tile_idx(x, y)]
    }

    #[inline]
    pub fn tile_mut(&mut self, x: u16, y: u16) -> &mut Tile {
        let idx = self.tile_idx(x, y);
        &mut self.tiles[idx]
    }

    #[inline]
    pub fn person(&self, id: PersonId) -> Option<&Person> {
        self.people.get(id.index())
    }

    #[inline]
    pub fn person_mut(&mut self, id: PersonId) -> Option<&mut Person> {
        self.people.get_mut(id.index())
    }

    #[inline]
    pub fn town(&self, id: TownId) -> Option<&Town> {
        self.towns.get(id.index())
    }

    #[inline]
    pub fn town_mut(&mut self, id: TownId) -> Option<&mut Town> {
        self.towns.get_mut(id.index())
    }

    #[inline]
    pub fn title(&self, id: TitleId) -> Option<&Title> {
        self.titles.get(id.index())
    }

    #[inline]
    pub fn title_mut(&mut self, id: TitleId) -> Option<&mut Title> {
        self.titles.get_mut(id.index())
    }

    #[inline]
    pub fn house(&self, id: HouseId) -> Option<&House> {
        self.houses.get(id.index())
    }

    #[inline]
    pub fn culture(&self, id: CultureId) -> Option<&Culture> {
        self.cultures.get(id.index())
    }

    #[inline]
    pub fn faith(&self, id: FaithId) -> Option<&Faith> {
        self.faiths.get(id.index())
    }

    pub fn full_name(&self, person_id: PersonId) -> String {
        if let Some(p) = self.person(person_id) {
            if let Some(h) = self.house(p.house_id) {
                if !h.name.is_empty() {
                    return format!("{} {}", p.first_name, h.name);
                }
            }
            return p.first_name.clone();
        }
        "Unknown".to_string()
    }

    pub fn living_town_count(&self) -> usize {
        self.towns.iter().filter(|t| t.alive).count()
    }

    pub fn living_population(&self) -> usize {
        let start = self.first_alive_person.min(self.people.len());
        self.people[start..].iter().filter(|p| p.alive).count()
    }

    pub fn milestones_count(&self) -> u8 {
        self.milestones.iter().filter(|&&b| b).count() as u8
    }

    pub fn highest_era(&self) -> Era {
        self.towns
            .iter()
            .filter(|t| t.alive)
            .map(|t| t.era)
            .max()
            .unwrap_or(Era::Era1)
    }

    pub fn alloc_pact_id(&mut self) -> PactId {
        let floor = self.pacts.iter().map(|p| p.id.0 + 1).max().unwrap_or(0);
        let next = self.counters.next_pact_id.max(floor);
        self.counters.next_pact_id = next.saturating_add(1);
        PactId(next)
    }

    pub fn alloc_betrothal_id(&mut self) -> BetrothalId {
        let floor = self.betrothals.iter().map(|b| b.id.0 + 1).max().unwrap_or(0);
        let next = self.counters.next_betrothal_id.max(floor);
        self.counters.next_betrothal_id = next.saturating_add(1);
        BetrothalId(next)
    }

    // ------------------------------------------------------------------------
    // Unified Discrete Tick Orchestrator (Identical Math Across 1x..100x!)
    // ------------------------------------------------------------------------

    /// Advances visual-only smooth subtick walking and ephemeral scene lifetimes at `1x–5x`.
    /// Never called at `10x–100x` and NEVER perturbs `SimRng`, guaranteeing bit-exact `1x` vs `100x` determinism.
    pub fn step_subtick_visual(&mut self) {
        // Sync prev_tile -> tile for discrete movers so subtick_alpha cycling never rubber-bands.
        for a in &mut self.armies {
            if a.active {
                a.prev_tile = a.tile;
            }
        }
        for s in &mut self.ships {
            if s.active {
                s.prev_tile = s.tile;
            }
        }
        for d in &mut self.deer_herds {
            d.prev_tile = d.tile;
        }
        crate::people::step_subtick_walking(self);
        crate::trade::step_subtick_caravans(self);
    }

    /// Advances continuous 60-FPS organic villager steering, roaming wildlife (deer, pasture livestock,
    /// forest wolves), soaring birds, rising smoke puffs, and water ripples at `1x–5x`.
    /// Purely visual — NEVER mutates `world.rng`, `state_hash()`, or save files!
    pub fn step_visual_kinematics(&mut self, dt_secs: f32, speed_mult: f32) {
        let dt = dt_secs.clamp(0.0, 0.1);
        if dt <= 0.0 {
            return;
        }
        crate::people::step_visual_kinematics(self, dt, speed_mult);
        crate::trade::step_subtick_caravans_visual(self, dt, speed_mult);
        crate::climate::step_wildlife_visual(self, dt, speed_mult);
    }

    /// Snaps all ephemeral visual coordinates to authoritative tile centers (used at `10x–100x`).
    pub fn snap_visual_kinematics(&mut self) {
        for p in &mut self.people {
            p.vis.x = p.tile.0 as f32 + 0.5 + p.vis.lane_ox;
            p.vis.y = p.tile.1 as f32 + 0.5 + p.vis.lane_oy;
            p.vis.initialized = true;
            p.vis.waypoints.clear();
            p.vis.pause_secs = 0.0;
        }
        for c in &mut self.caravans {
            c.vis_x = c.tile.0 as f32 + 0.5;
            c.vis_y = c.tile.1 as f32 + 0.5;
            c.vis_initialized = true;
        }
        for d in &mut self.deer_herds {
            d.vis.x = d.tile.0 as f32 + 0.5;
            d.vis.y = d.tile.1 as f32 + 0.5;
            d.vis.target_x = d.vis.x;
            d.vis.target_y = d.vis.y;
            d.vis.initialized = true;
        }
    }

    /// Pushes an ephemeral visual-only scene (capped at 64 concurrent scenes for frame-time safety).
    pub fn push_visual_scene(&mut self, scene: VisualScene) {
        if self.active_scenes.len() >= 64 {
            self.active_scenes.remove(0);
        }
        self.active_scenes.push(scene);
    }

    /// Advances simulation by 1 DayPhase (4 phases/day, 32 days/year).
    pub fn step_phase(&mut self) {
        self.clock.total_phases += 1;
        if self.clock.total_phases == 1 && prof_enabled() {
            PROF_NS.with(|p| *p.borrow_mut() = [0u64; PROF_SLOTS]);
        }

        // Per-phase physical movement & field/war enactment
        prof_time!(0, crate::travel::step_phase_travelers(self));
        prof_time!(1, crate::maritime::step_phase_ships(self));
        prof_time!(2, crate::war::step_phase_armies(self));
        prof_time!(3, crate::people::step_phase_villagers(self));

        let next_phase = self.clock.phase.next();
        self.clock.phase = next_phase;
        if next_phase == DayPhase::Dawn {
            self.step_day_internal();
        }
    }

    fn step_day_internal(&mut self) {
        self.clock.total_days += 1;
        // Invalidate previous day's field traveler cache immediately at the day boundary so
        // `record_nearby_visited_towns` never skips newly spawned/relocated travelers via `total_days - 1`.
        self.field_cache_synced_day = None;
        // Atomic daily VFX scene TTL prune & combat-scene purge when no war/siege is active
        prof_time!(21, {
            let any_war_or_siege = !self.active_wars.is_empty()
                || self.towns.iter().any(|t| t.alive && t.under_siege.is_some());
            for scene in &mut self.active_scenes {
                scene.ttl_subticks = scene.ttl_subticks.saturating_sub(4);
            }
            self.active_scenes.retain(|s| {
                s.ttl_subticks > 0
                    && (any_war_or_siege
                        || !matches!(
                            s.kind,
                            VisualSceneKind::FieldClash | VisualSceneKind::SiegeAssault
                        ))
            });
            if !self.wanderer_bands.is_empty() {
                crate::people::step_day_wanderer_bands(self);
            }
        });
        prof_time!(4, crate::siege::step_day_sieges(self));
        prof_time!(5, crate::economy::step_day_economy(self));
        prof_time!(6, crate::buildings::step_day_scaffolds(self));
        prof_time!(7, crate::trade::step_day_trade(self));
        prof_time!(8, crate::plague::step_day_plagues(self));
        prof_time!(9, crate::demography::step_day_demography(self));
        prof_time!(10, crate::people::record_nearby_visited_towns(self));
        prof_time!(11, {
            crate::god_mode::step_day_prayers(self);
            crate::inhabit::step_day_inhabit(self);
        });

        // Amortized daily political/diplomatic/intrigue bucket (`town_idx % 8`)
        let bucket = (self.clock.day_in_season.saturating_sub(1)) as usize;
        prof_time!(12, crate::politics::step_day_bucket(self, bucket));
        prof_time!(13, crate::diplomacy::step_day_bucket(self, bucket));
        prof_time!(14, crate::intrigue::step_day_bucket(self, bucket));

        if self.clock.day_in_season < DAYS_PER_SEASON {
            self.clock.day_in_season += 1;
        } else {
            self.clock.day_in_season = 1;
            let next_season = self.clock.season.next();
            self.clock.season = next_season;
            prof_time!(15, self.step_season_internal());
            if next_season == Season::Spring {
                self.clock.year += 1;
                prof_time!(16, self.step_year_internal());
                if prof_enabled() && (self.clock.year == 201 || self.clock.year == 501) {
                    dump_prof_report(self.clock.year.saturating_sub(1));
                }
            }
        }

        // Keep wars, regencies, town economy breakdowns, and milestones 100% reconciled
        // at end of every day so live frames AND Tick-0 Save->Reload stay bit-exact!
        prof_time!(17, self.reconcile_wars_and_regencies());
        prof_time!(18, {
            self.reconcile_camps_and_outlaws_daily();
            crate::politics::prune_empty_landless_camps(self);
        });
        prof_time!(19, crate::economy::recompute_all_town_economies(self));
        prof_time!(20, crate::chronicle::update_milestones(self));

        // Sync discrete mover prev_tile -> tile at end of every day identically at 1x and 100x
        // (including deactivated armies/ships so mid-day disbands NEVER diverge `state_hash()`!).
        let army_start = self.first_active_army.min(self.armies.len());
        for a in &mut self.armies[army_start..] {
            a.prev_tile = a.tile;
        }
        let ship_start = self.first_active_ship.min(self.ships.len());
        for s in &mut self.ships[ship_start..] {
            s.prev_tile = s.tile;
        }
        for d in &mut self.deer_herds {
            d.prev_tile = d.tile;
        }

        // Advance O(1) monotonic dead-prefix cursors (safe: dead people/ships/armies never reactivate,
        // and prev_tile == tile is already guaranteed above so save/reload state_hash stays bit-exact!).
        while self.first_alive_person < self.people.len()
            && !self.people[self.first_alive_person].alive
        {
            self.first_alive_person += 1;
        }
        while self.first_active_ship < self.ships.len()
            && !self.ships[self.first_active_ship].active
            && self.ships[self.first_active_ship].prev_tile
                == self.ships[self.first_active_ship].tile
        {
            self.first_active_ship += 1;
        }
        while self.first_active_army < self.armies.len()
            && !self.armies[self.first_active_army].active
            && self.armies[self.first_active_army].prev_tile
                == self.armies[self.first_active_army].tile
        {
            self.first_active_army += 1;
        }
        while self.first_active_camp < self.camps.len() && !self.camps[self.first_active_camp].active {
            self.first_active_camp += 1;
        }
        while self.first_active_scheme < self.schemes.len()
            && !self.schemes[self.first_active_scheme].active
        {
            self.first_active_scheme += 1;
        }
        while self.first_active_faction < self.factions.len()
            && !self.factions[self.first_active_faction].active
        {
            self.first_active_faction += 1;
        }
    }

    /// Daily invariant guard: prunes dead camp members, disbands any active camp that fell below
    /// 2 living members (`one_member_camps == 0`), and relocates any stray `OutcastKind::Outlaw`
    /// still in `ActivityMode::InTown` to `WildernessExile` outside town (`outlaw_inside_town == 0`).
    fn reconcile_camps_and_outlaws_daily(&mut self) {
        let mut lone_survivors: Vec<(PersonId, (u16, u16), u32)> = Vec::new();
        let camp_start = self.first_active_camp.min(self.camps.len());
        for c_idx in camp_start..self.camps.len() {
            if !self.camps[c_idx].active {
                continue;
            }
            let alive_members: Vec<PersonId> = self.camps[c_idx]
                .members
                .iter()
                .copied()
                .filter(|&pid| self.people.get(pid.index()).is_some_and(|p| p.alive))
                .collect();
            self.camps[c_idx].members = alive_members;
            if self.camps[c_idx].members.len() < 2 {
                let camp_tile = self.camps[c_idx].tile;
                let camp_gold = std::mem::take(&mut self.camps[c_idx].treasury);
                if let Some(&lone) = self.camps[c_idx].members.first() {
                    lone_survivors.push((lone, camp_tile, camp_gold));
                } else if camp_gold > 0 {
                    self.economy_ledger.total_destroyed_gold = self
                        .economy_ledger
                        .total_destroyed_gold
                        .saturating_add(camp_gold as u64);
                }
                self.camps[c_idx].active = false;
                self.camps[c_idx].hired_by = None;
                self.camps[c_idx].active_contract = None;
                self.camps[c_idx].members.clear();
            } else if !self.camps[c_idx].members.contains(&self.camps[c_idx].leader_id) {
                self.camps[c_idx].leader_id = self.camps[c_idx].members[0];
            }
        }
        for (pid, _camp_tile, camp_gold) in lone_survivors {
            let mut handed_gold = false;
            let home_town = self.people.get(pid.index()).map(|p| p.home_town);
            if let Some(ht) = home_town {
                if let Some(t) = self.town_mut(ht) {
                    t.residents.retain(|&id| id != pid);
                }
                let out_tile = crate::travel::find_outside_town_walkable_tile(self, ht, 3);
                if let Some(p) = self.person_mut(pid) {
                    if p.alive {
                        p.wealth = p.wealth.saturating_add(camp_gold);
                        handed_gold = true;
                        p.prev_tile = p.tile;
                        p.tile = out_tile;
                        p.walk_target = None;
                        p.walk_path.clear();
                        p.activity = ActivityMode::WildernessExile {
                            banished_from: ht,
                            camp_tile: out_tile,
                        };
                    }
                }
                crate::travel::register_field_traveler(self, pid);
            }
            if !handed_gold && camp_gold > 0 {
                self.economy_ledger.total_destroyed_gold = self
                    .economy_ledger
                    .total_destroyed_gold
                    .saturating_add(camp_gold as u64);
            }
        }

        // Evict any living OutcastKind::Outlaw in town AND enforce exile integrity at day end
        let p_start = self.first_alive_person.min(self.people.len());
        let mut stray_outlaws: Vec<(PersonId, TownId)> = Vec::new();
        let mut exiled_checks: Vec<(PersonId, TownId)> = Vec::new();
        for p in &self.people[p_start..] {
            if !p.alive {
                continue;
            }
            if matches!(
                p.role,
                SocialRole::Outcast {
                    kind: OutcastKind::Outlaw
                }
            ) && matches!(p.activity, ActivityMode::InTown { .. })
            {
                stray_outlaws.push((p.id, p.home_town));
            }
            if let Some(bt) = p.exiled_from {
                exiled_checks.push((p.id, bt));
            }
        }
        for (pid, ht) in stray_outlaws {
            if let Some(t) = self.town_mut(ht) {
                t.residents.retain(|&id| id != pid);
            }
            let out_tile = crate::travel::find_outside_town_walkable_tile(self, ht, 3);
            if let Some(p) = self.person_mut(pid) {
                p.prev_tile = p.tile;
                p.tile = out_tile;
                p.walk_target = None;
                p.walk_path.clear();
                p.activity = ActivityMode::WildernessExile {
                    banished_from: ht,
                    camp_tile: out_tile,
                };
            }
        }
        for (pid, bt) in exiled_checks {
            crate::travel::enforce_exile_integrity_for_person(self, pid, bt);
        }
    }

    fn step_season_internal(&mut self) {
        prof_time!(22, crate::climate::step_season_climate(self));
        prof_time!(23, crate::economy::step_season_economy(self));
        prof_time!(24, crate::buildings::step_season_buildings_and_works(self));
        prof_time!(25, crate::tech::step_season_tech_and_blocs(self));
        prof_time!(26, {
            crate::politics::step_season_politics(self);
            let living_tids: Vec<TownId> = self
                .towns
                .iter()
                .filter(|t| t.alive)
                .map(|t| t.id)
                .collect();
            for tid in living_tids {
                crate::politics::step_season_revolt_pressure(self, tid);
            }
        });
        prof_time!(27, crate::culture_faith::step_season_culture_faith(self));
        prof_time!(28, crate::war::step_season_wars(self));
        prof_time!(29, crate::maritime::step_season_maritime(self));
        prof_time!(30, crate::mystic::step_season_mystic(self));
        prof_time!(31, crate::chronicle::step_season_gatherings_and_milestones(self));
        crate::titles::reconcile_all_titles(self);
    }

    fn step_year_internal(&mut self) {
        if self.clock.year > 5 {
            for t in &mut self.towns {
                t.first_field_sown = true;
            }
        }
        let port_sync_due = self.clock.year >= 3
            && (self.width < 512 || self.clock.year.is_multiple_of(3));
        if port_sync_due {
            prof_time!(32, crate::topology::sync_coastal_territory_ports(self));
        }
        prof_time!(33, crate::climate::step_year_climate(self));
        prof_time!(34, crate::demography::step_year_demography(self));
        prof_time!(35, crate::titles::step_year_titles(self));
        prof_time!(36, crate::culture_faith::step_year_culture_faith(self));
        prof_time!(37, crate::buildings::step_year_ecology_and_ruins(self));
        prof_time!(38, crate::mystic::step_year_mystic(self));
        prof_time!(39, crate::chronicle::step_year_history(self));
        crate::director::step_year_director(self);
        crate::arcs::step_year_arcs(self);
        crate::struggles::step_year_struggles(self);
        if self.clock.year.is_multiple_of(5)
            && self
                .timelapse_frames
                .last()
                .is_none_or(|f| f.year < self.clock.year)
        {
            let total_pop = self.living_population() as u32;
            let town_owners: Vec<(TownId, Option<TitleId>, u8)> = self
                .towns
                .iter()
                .filter(|t| t.alive)
                .map(|t| {
                    let top = crate::titles::top_liege(self, t.barony_title);
                    (t.id, Some(top), t.development.min(255) as u8)
                })
                .collect();
            self.timelapse_frames.push(TimelapseFrame {
                year: self.clock.year,
                total_pop,
                town_owners,
            });
        }
        if self.clock.year > 1 && self.clock.year.is_multiple_of(50) {
            self.archive_old_history();
        }
    }

    /// Invoked every 50 years to keep 500–1000+ year saves and ticks lean: compacts bulky
    /// transient fields (`memories`, `opinion_modifiers`, `relations`, `walk_path`, `cooldowns`)
    /// on ancient dead non-notable commoners while strictly preserving Dynasty Tree parent/child
    /// links, Rulers, Heroes, Notable Houses, Epitaphs, Wars, Named Ages, and Ruins.
    pub fn archive_old_history(&mut self) {
        let cutoff_year = self.clock.year.saturating_sub(40);
        let mut protected: BTreeSet<PersonId> = BTreeSet::new();
        for t in &self.titles {
            if let Some(h) = t.holder {
                protected.insert(h);
            }
        }
        for h in &self.houses {
            protected.insert(h.founder_id);
            if let Some(head) = h.head_id {
                protected.insert(head);
            }
        }
        for b in &self.bloodlines {
            protected.insert(b.founder_id);
        }
        for f in &self.faiths {
            if let Some(pid) = f.founder_id {
                protected.insert(pid);
            }
            if let Some(pid) = f.head_of_faith {
                protected.insert(pid);
            }
        }
        for r in &self.relics {
            if let Some(pid) = r.subject_person {
                protected.insert(pid);
            }
        }
        for a in &self.artifacts {
            if let Some(pid) = a.owner_id {
                protected.insert(pid);
            }
        }

        for p in &mut self.people {
            if p.alive {
                continue;
            }
            let death_year = match p.activity {
                ActivityMode::Dead { year, .. } => year,
                _ => continue,
            };
            if death_year > cutoff_year {
                continue;
            }
            let is_notable = protected.contains(&p.id)
                || p.epitaph.is_some()
                || p.child_of_prophecy
                || p.is_knight
                || p.bloodline.is_some()
                || p.prestige >= 50
                || !p.claims.is_empty()
                || matches!(
                    p.role,
                    SocialRole::Ruler { .. }
                        | SocialRole::Clergy { .. }
                        | SocialRole::LandedNoble { .. }
                );
            if !is_notable {
                p.memories.clear();
                p.opinion_modifiers.clear();
                p.relations.clear();
                p.walk_path.clear();
                p.walk_target = None;
                p.cooldowns.clear();
                p.plague_immune.clear();
            }
        }

        // Prune dead scholars, dead exiles & expired raid cooldowns to keep 500yr+ saves lean
        let people_ref = &self.people;
        self.economy_ledger.scholar_manuscripts.retain(|pid, _| {
            people_ref.get(pid.index()).is_some_and(|p| {
                p.alive && matches!(p.activity, ActivityMode::InFieldMission { .. })
            })
        });
        self.town_locks
            .realm_exiles
            .retain(|pid, _| people_ref.get(pid.index()).is_some_and(|p| p.alive));
        let cur_day = self.clock.total_days;
        let camps_ref = &self.camps;
        self.town_locks.camp_raid_cooldown.retain(|cid, &mut until| {
            until > cur_day && camps_ref.get(cid.index()).is_some_and(|c| c.active)
        });
    }

    pub fn step_days(&mut self, days: u32) {
        let phases = days.saturating_mul(PHASES_PER_DAY as u32);
        for _ in 0..phases {
            self.step_phase();
        }
    }

    pub fn step_years(&mut self, years: u32) {
        self.step_days(years.saturating_mul(DAYS_PER_YEAR));
    }

    /// Recomputes derived caches & reconciles wars, regencies (`age >= 16` exit), economy,
    /// and milestones immediately after worldgen or Save -> Load (Tick 0 sync).
    pub fn sync_derived_state(&mut self) {
        let expected_tiles = (self.width as usize).saturating_mul(self.height as usize);
        let topology_intact = self.topology.width == self.width
            && self.topology.height == self.height
            && self.topology.landmass_id.len() == expected_tiles
            && self.topology.water_body_id.len() == expected_tiles;
        if !topology_intact {
            crate::topology::rebuild_topology(self);
        }
        if self.tile_ecology.len() != expected_tiles {
            self.tile_ecology = vec![TileEcology::default(); expected_tiles];
        }
        self.reconcile_wars_and_regencies();
        crate::titles::reconcile_all_titles(self);
        crate::economy::recompute_all_town_economies(self);
        crate::chronicle::update_milestones(self);
    }

    /// Idempotent Tick-0 reconciliation for active wars, orphaned sieges, adult regency exits,
    /// and expired town-level truce/fealty/rebellion locks. Never perturbs `SimRng`.
    pub fn reconcile_wars_and_regencies(&mut self) {
        let year = self.clock.year;
        self.town_locks.prune_expired(year);

        // Exit regencies immediately once holder reaches adulthood (age >= 16) and is not imprisoned,
        // or if the regent themselves is dead or a child (< 16).
        for idx in 0..self.titles.len() {
            let clear_regent = {
                let title = &self.titles[idx];
                if title.dissolved_year.is_some() {
                    title.regent.is_some()
                } else if let Some(reg) = &title.regent {
                    let regent_invalid = !self
                        .people
                        .get(reg.regent_id.index())
                        .is_some_and(|rp| rp.alive && rp.age >= 16);
                    let holder_is_free_adult = title
                        .holder
                        .and_then(|hid| self.people.get(hid.index()))
                        .is_some_and(|hp| {
                            hp.alive
                                && hp.age >= 16
                                && !matches!(hp.activity, ActivityMode::Imprisoned { .. })
                        });
                    regent_invalid || holder_is_free_adult
                } else {
                    false
                }
            };
            if clear_regent {
                self.titles[idx].regent = None;
            }
        }

        // Properly conclude any finished/invalidated/malformed wars via `end_war` so armies disband!
        let to_conclude: Vec<(WarId, WarOutcome)> = self
            .active_wars
            .iter()
            .filter(|w| w.outcome.is_some() || w.attackers.is_empty() || w.defenders.is_empty())
            .map(|w| (w.id, w.outcome.unwrap_or(WarOutcome::Invalidated)))
            .collect();
        for (wid, outcome) in to_conclude {
            crate::war::end_war(self, wid, outcome);
        }
        let active_war_ids: BTreeSet<WarId> = self.active_wars.iter().map(|w| w.id).collect();
        self.sieges.retain(|s| {
            active_war_ids.contains(&s.war_id)
                && self
                    .towns
                    .get(s.town_id.index())
                    .is_some_and(|t| t.alive)
        });
        for town in &mut self.towns {
            if let Some(wid) = town.under_siege {
                if !active_war_ids.contains(&wid) || !town.alive {
                    town.under_siege = None;
                    town.blockaded_by = None;
                }
            }
        }
        crate::war::reconcile_war_truce_and_prisoner_factions(self);
    }

    // ------------------------------------------------------------------------
    // §9 Public Cross-Crate Query & Command API
    // ------------------------------------------------------------------------

    pub fn execute(&mut self, cmd: PlayerCommand) -> CommandResult {
        crate::inhabit::execute_command(self, cmd)
    }

    pub fn to_json_save(&self) -> Result<String, SaveError> {
        crate::save::to_json_save(self)
    }

    pub fn from_json_save(json: &str) -> Result<Self, SaveError> {
        crate::save::from_json_save(json)
    }

    pub fn to_binary_save(&self) -> Result<Vec<u8>, SaveError> {
        crate::save::to_binary_save(self)
    }

    pub fn from_binary_save(bytes: &[u8]) -> Result<Self, SaveError> {
        crate::save::from_binary_save(bytes)
    }

    pub fn to_portable_code(&self) -> Result<String, SaveError> {
        crate::save::to_portable_code(self)
    }

    pub fn from_portable_code(code: &str) -> Result<Self, SaveError> {
        crate::save::from_portable_code(code)
    }

    pub fn state_hash(&self) -> u64 {
        crate::save::state_hash(self)
    }

    pub fn run_diagnostics(&self) -> SimDiagnostics {
        crate::diagnostics::run_diagnostics(self)
    }

    pub fn get_targeted_interactions(&self, actor: PersonId, target: PersonId) -> Vec<InteractionOption> {
        crate::inhabit::get_targeted_interactions(self, actor, target)
    }

    pub fn get_opinion_breakdown(&self, from: PersonId, to: PersonId) -> OpinionBreakdown {
        crate::people::compute_opinion_breakdown(self, from, to)
    }

    pub fn era_check(&self, town: TownId) -> EraRequirementCheck {
        crate::tech::evaluate_era_requirements(self, town)
    }

    pub fn war_score_for(&self, war: WarId, realm: TitleId) -> i32 {
        self.active_wars
            .iter()
            .chain(self.past_wars.iter())
            .find(|w| w.id == war)
            .map(|w| w.score_for(realm))
            .unwrap_or(0)
    }

    pub fn known_world_counts(&self, town_id: TownId) -> (usize, usize) {
        let total_other = self.living_town_count().saturating_sub(1);
        let known = self
            .town(town_id)
            .map(|t| {
                t.known_towns
                    .iter()
                    .filter(|&&other| other != town_id && self.town(other).is_some_and(|ot| ot.alive))
                    .count()
            })
            .unwrap_or(0);
        (known.min(total_other), total_other)
    }

    pub fn inhabit_role_bar_kind(&self, person: PersonId) -> RoleBarKind {
        crate::inhabit::classify_role_bar(self, person)
    }
}

const PROF_SLOTS: usize = 40;
const PROF_NAMES: [&str; PROF_SLOTS] = [
    "phase_travelers",
    "phase_ships",
    "phase_armies",
    "phase_villagers",
    "day_sieges",
    "day_economy",
    "day_scaffolds",
    "day_trade",
    "day_plagues",
    "day_demography",
    "day_visited_towns",
    "day_prayers_inhabit",
    "day_politics_bucket",
    "day_diplomacy_bucket",
    "day_intrigue_bucket",
    "season_internal",
    "year_internal",
    "reconcile_wars_reg",
    "reconcile_camps",
    "recompute_all_econ",
    "update_milestones",
    "day_scenes_wanderers",
    "  s_climate",
    "  s_economy",
    "  s_buildings",
    "  s_tech",
    "  s_politics",
    "  s_culture_faith",
    "  s_wars",
    "  s_maritime",
    "  s_mystic",
    "  s_chronicle",
    "  y_ports",
    "  y_climate",
    "  y_demography",
    "  y_titles_people",
    "  y_culture_faith",
    "  y_ecology_ruins",
    "  y_mystic",
    "  y_history",
];

thread_local! {
    static PROF_NS: std::cell::RefCell<[u64; PROF_SLOTS]> = const { std::cell::RefCell::new([0u64; PROF_SLOTS]) };
}

#[inline]
fn prof_enabled() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("GENESIS_PROFILE").is_some())
}

macro_rules! prof_time {
    ($slot:expr, $expr:expr) => {{
        if prof_enabled() {
            let t0 = std::time::Instant::now();
            let r = $expr;
            let ns = t0.elapsed().as_nanos() as u64;
            PROF_NS.with(|p| p.borrow_mut()[$slot] += ns);
            r
        } else {
            $expr
        }
    }};
}
use prof_time;

fn dump_prof_report(completed_years: u32) {
    PROF_NS.with(|p| {
        let arr = *p.borrow();
        let total_ns: u64 = arr[..22].iter().sum::<u64>().max(1);
        let mut rows: Vec<(u64, &str)> = arr
            .iter()
            .copied()
            .zip(PROF_NAMES.iter().copied())
            .collect();
        rows.sort_by_key(|a| std::cmp::Reverse(a.0));
        eprintln!("=== GENESIS_PROFILE @ Year {} ({:.2}s accounted) ===", completed_years, total_ns as f64 / 1e9);
        for (ns, name) in rows {
            if ns >= 50_000_000 {
                eprintln!("  {:22} {:8.1} ms  ({:5.1}%)", name, ns as f64 / 1e6, (ns as f64 * 100.0) / total_ns as f64);
            }
        }
    });
}
