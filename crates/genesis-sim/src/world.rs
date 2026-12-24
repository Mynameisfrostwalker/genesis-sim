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
}

/// Complete, lossless, deterministic world state for Genesis: Civilisation Simulator.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SimWorld {
    pub save_version: u32,
    pub seed: u64,
    pub requested_preset: WorldPreset,
    pub preset: WorldPreset, // Resolved concrete preset (never "Random" after worldgen!)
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
}

impl SimWorld {
    /// Generates a brand-new deterministic world ready at Year 1 Spring Day 1 Dawn
    /// with synced non-zero town populations and precomputed topology.
    pub fn new(seed: u64, preset: WorldPreset, starting_camps: u8) -> Self {
        crate::worldgen::generate_world(seed, preset, starting_camps.clamp(1, 8))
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
        self.people.iter().filter(|p| p.alive).count()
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

    // ------------------------------------------------------------------------
    // Unified Discrete Tick Orchestrator (Identical Math Across 1x..100x!)
    // ------------------------------------------------------------------------

    /// Advances simulation by 1 DayPhase (4 phases/day, 32 days/year).
    pub fn step_phase(&mut self) {
        self.clock.total_phases += 1;

        // Per-phase physical movement & field/war enactment
        crate::travel::step_phase_travelers(self);
        crate::maritime::step_phase_ships(self);
        crate::war::step_phase_armies(self);
        crate::people::step_phase_villagers(self);

        let next_phase = self.clock.phase.next();
        self.clock.phase = next_phase;
        if next_phase == DayPhase::Dawn {
            self.step_day_internal();
        }
    }

    fn step_day_internal(&mut self) {
        self.clock.total_days += 1;
        crate::siege::step_day_sieges(self);
        crate::economy::step_day_economy(self);
        crate::buildings::step_day_scaffolds(self);
        crate::trade::step_day_trade(self);
        crate::plague::step_day_plagues(self);
        crate::demography::step_day_demography(self);
        crate::god_mode::step_day_prayers(self);
        crate::inhabit::step_day_inhabit(self);

        // Amortized daily political/diplomatic/intrigue bucket (`town_idx % 8`)
        let bucket = (self.clock.day_in_season.saturating_sub(1)) as usize;
        crate::politics::step_day_bucket(self, bucket);
        crate::diplomacy::step_day_bucket(self, bucket);
        crate::intrigue::step_day_bucket(self, bucket);

        if self.clock.day_in_season < DAYS_PER_SEASON {
            self.clock.day_in_season += 1;
        } else {
            self.clock.day_in_season = 1;
            let next_season = self.clock.season.next();
            self.clock.season = next_season;
            self.step_season_internal();
            if next_season == Season::Spring {
                self.clock.year += 1;
                self.step_year_internal();
            }
        }
    }

    fn step_season_internal(&mut self) {
        crate::climate::step_season_climate(self);
        crate::economy::step_season_economy(self);
        crate::buildings::step_season_buildings_and_works(self);
        crate::tech::step_season_tech_and_blocs(self);
        crate::politics::step_season_politics(self);
        crate::culture_faith::step_season_culture_faith(self);
        crate::war::step_season_wars(self);
        crate::maritime::step_season_maritime(self);
        crate::mystic::step_season_mystic(self);
        crate::chronicle::step_season_gatherings_and_milestones(self);
    }

    fn step_year_internal(&mut self) {
        crate::climate::step_year_climate(self);
        crate::demography::step_year_demography(self);
        crate::titles::step_year_titles(self);
        crate::culture_faith::step_year_culture_faith(self);
        crate::buildings::step_year_ecology_and_ruins(self);
        crate::mystic::step_year_mystic(self);
        crate::chronicle::step_year_history(self);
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

    /// Recomputes derived caches immediately after worldgen or Save -> Load (Tick 0 sync).
    pub fn sync_derived_state(&mut self) {
        crate::topology::rebuild_topology(self);
        crate::titles::reconcile_all_titles(self);
        crate::economy::recompute_all_town_economies(self);
        crate::chronicle::update_milestones(self);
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
