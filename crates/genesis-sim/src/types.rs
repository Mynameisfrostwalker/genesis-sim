//! Authoritative shared domain types, enums, static registries, and formatting helpers
//! for Genesis: Civilisation Simulator.
//!
//! Zero `HashMap`/`HashSet` usage — strictly deterministic `Vec`/`BTreeMap`/`BTreeSet`.

use crate::id::*;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// Deterministic JSON + bincode serializer for tuple-keyed `BTreeMap`s (JSON object keys
/// must be strings, so tuple-keyed maps serialize as sorted `[(K, V), ...]` arrays).
mod btree_as_vec {
    use serde::{Deserialize, Deserializer, Serialize, Serializer};
    use std::collections::BTreeMap;

    pub fn serialize<K, V, S>(map: &BTreeMap<K, V>, serializer: S) -> Result<S::Ok, S::Error>
    where
        K: Serialize,
        V: Serialize,
        S: Serializer,
    {
        let entries: Vec<(&K, &V)> = map.iter().collect();
        entries.serialize(serializer)
    }

    pub fn deserialize<'de, K, V, D>(deserializer: D) -> Result<BTreeMap<K, V>, D::Error>
    where
        K: Ord + Deserialize<'de>,
        V: Deserialize<'de>,
        D: Deserializer<'de>,
    {
        let entries = Vec::<(K, V)>::deserialize(deserializer)?;
        Ok(entries.into_iter().collect())
    }
}

// ============================================================================
// Constants & Formatting Helpers
// ============================================================================

pub const DEFAULT_MAP_WIDTH: u16 = 224;
pub const DEFAULT_MAP_HEIGHT: u16 = 160;
pub const DAYS_PER_SEASON: u8 = 8;
pub const SEASONS_PER_YEAR: u8 = 4;
pub const DAYS_PER_YEAR: u32 = (DAYS_PER_SEASON as u32) * (SEASONS_PER_YEAR as u32); // 32 days/yr
pub const PHASES_PER_DAY: u8 = 4;
pub const MIN_TOWN_SPACING: u16 = 23;
pub const TRUCE_DURATION_YEARS: u32 = 12;
pub const TOWN_TRUCE_YEARS: u32 = 12;
pub const TOWN_FEALTY_LOCK_YEARS: u32 = 10;
pub const DE_JURE_DRIFT_YEARS: u16 = 35;
pub const EMPIRE_CEMENT_YEARS: u16 = 20;
pub const EMPIRE_CEMENT_MIN_TOWNS: usize = 5;
pub const CULTURE_DIVERGENCE_YEARS: u16 = 65;
pub const CULTURE_DIVERGENCE_MIN_DIST: u16 = 55;
pub const CULTURE_HYBRID_YEARS: u16 = 45;
pub const CULTURE_HYBRID_MIN_ACCEPTANCE: u8 = 50;
pub const OCEAN_MIN_TILES: u32 = 80;
pub const LAKE_MIN_TILES: u32 = 12;
pub const LIFE_PATH_TOTAL_STEPS: u8 = 5;
pub const TOTAL_MILESTONES: usize = 7;

pub mod text {
    /// Clean English singular/plural formatter preventing `"1 towns"` or `"1 raiders"`.
    #[inline]
    pub fn plural(count: usize, singular: &str, plural_form: &str) -> String {
        if count == 1 {
            format!("1 {}", singular)
        } else {
            format!("{} {}", count, plural_form)
        }
    }

    /// Clean Roman numeral suffix for duplicate heirlooms (never `"the Younger the Younger"`).
    pub fn roman_numeral(n: u32) -> &'static str {
        match n {
            1 => "I",
            2 => "II",
            3 => "III",
            4 => "IV",
            5 => "V",
            6 => "VI",
            7 => "VII",
            8 => "VIII",
            9 => "IX",
            10 => "X",
            _ => "X+",
        }
    }

    /// Formats a signed integer war score safely without `-0`.
    pub fn format_signed_pct(val: i32) -> String {
        let clamped = val.clamp(-100, 100);
        if clamped > 0 {
            format!("+{}%", clamped)
        } else if clamped < 0 {
            format!("{}%", clamped)
        } else {
            "0%".to_string()
        }
    }
}

// ============================================================================
// 1. World Geography Presets, Size, Mysticism Rules, Town Locks & Topology
// ============================================================================

#[derive(Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash, Debug, Serialize, Deserialize)]
#[derive(Default)]
pub enum WorldSize {
    Small,
    Standard,
    #[default]
    Grand,
    Vast,
    Colossal,
    Titanic,
}


impl WorldSize {
    pub const ALL: [WorldSize; 6] = [
        Self::Small,
        Self::Standard,
        Self::Grand,
        Self::Vast,
        Self::Colossal,
        Self::Titanic,
    ];

    #[inline]
    pub const fn dimensions(self) -> (u16, u16) {
        match self {
            Self::Small => (128, 96),
            Self::Standard => (160, 112),
            Self::Grand => (224, 160),
            Self::Vast => (512, 384),
            Self::Colossal => (1024, 768),
            Self::Titanic => (2000, 2000),
        }
    }

    #[inline]
    pub const fn width(self) -> u16 {
        self.dimensions().0
    }

    #[inline]
    pub const fn height(self) -> u16 {
        self.dimensions().1
    }

    #[inline]
    pub const fn min_town_spacing(self) -> u16 {
        match self {
            Self::Small | Self::Standard | Self::Grand => MIN_TOWN_SPACING,
            Self::Vast => 36,
            Self::Colossal => 56,
            Self::Titanic => 88,
        }
    }

    #[inline]
    pub const fn default_minimap_zoom(self) -> f32 {
        match self {
            Self::Small | Self::Standard | Self::Grand => 1.0,
            Self::Vast => 2.2,
            Self::Colossal => 4.0,
            Self::Titanic => 7.5,
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Small => "Small (128x96)",
            Self::Standard => "Standard (160x112)",
            Self::Grand => "Grand (224x160)",
            Self::Vast => "Vast (512x384)",
            Self::Colossal => "Colossal (1024x768)",
            Self::Titanic => "Titanic (2000x2000)",
        }
    }

    pub const fn default_starting_camps(self) -> u8 {
        match self {
            Self::Small => 2,
            Self::Standard => 3,
            Self::Grand => 4,
            Self::Vast => 6,
            Self::Colossal => 8,
            Self::Titanic => 10,
        }
    }
}

fn default_true() -> bool {
    true
}

#[derive(Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash, Debug, Serialize, Deserialize)]
#[derive(Default)]
pub enum MysticismMode {
    Historical,
    #[default]
    Grounded,
    HighMythic,
}


impl MysticismMode {
    pub const ALL: [MysticismMode; 3] = [Self::Historical, Self::Grounded, Self::HighMythic];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Historical => "Historical",
            Self::Grounded => "Grounded",
            Self::HighMythic => "High Mythic",
        }
    }

    pub const fn description(self) -> &'static str {
        match self {
            Self::Historical => {
                "Pure grounded medieval history with zero Mythic Sites, Mythic Artifacts, Omens, or Prophecies."
            }
            Self::Grounded => {
                "Rare biome-matched Mythic Sites, consequential artifacts, and occasional world omens (default)."
            }
            Self::HighMythic => {
                "Abundant Mythic Sites, frequent delving expeditions, and dramatic omens & bloodlines."
            }
        }
    }

    #[inline]
    pub const fn allows_mythic(self) -> bool {
        !matches!(self, Self::Historical)
    }

    #[inline]
    pub const fn target_site_count(self) -> (usize, usize) {
        match self {
            Self::Historical => (0, 0),
            Self::Grounded => (6, 8),
            Self::HighMythic => (9, 12),
        }
    }
}

#[derive(Copy, Clone, Eq, PartialEq, Debug, Serialize, Deserialize)]
pub struct WorldRules {
    pub map_size: WorldSize,
    pub mysticism: MysticismMode,
    pub starting_camps: Option<u8>,
    #[serde(default = "default_true")]
    pub wanderer_start: bool,
    #[serde(default)]
    pub director_pacing: DirectorPacing,
    #[serde(default)]
    pub god_tools_enabled: bool,
}

impl Default for WorldRules {
    fn default() -> Self {
        Self {
            map_size: WorldSize::Grand,
            mysticism: MysticismMode::Grounded,
            starting_camps: None,
            wanderer_start: true,
            director_pacing: DirectorPacing::Normal,
            god_tools_enabled: false,
        }
    }
}

impl WorldRules {
    #[inline]
    pub const fn resolved_starting_camps(self) -> u8 {
        match self.starting_camps {
            Some(c) if c < 1 => 1,
            Some(c) if c > 12 => 12,
            Some(c) => c,
            None => self.map_size.default_starting_camps(),
        }
    }
}

/// Canonical Single-Source-of-Truth Town-Level Independence, Truce & Fealty Lock Ledger.
/// Strictly deterministic (`BTreeMap` only) and lossless-serializable.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TownLockLedger {
    /// `(town_id, liege_title_id) -> expires_year` (12-year truce, absolute).
    #[serde(default, with = "btree_as_vec")]
    pub town_truce_until: BTreeMap<(TownId, TitleId), u32>,
    /// `(town_id, liege_title_id) -> expires_year` (10-year fealty lock, waived ONLY on explicit contract breach).
    #[serde(default, with = "btree_as_vec")]
    pub town_fealty_lock_until: BTreeMap<(TownId, TitleId), u32>,
    /// `town_id -> expires_year` (12-year post-crushed-rebellion garrison lockdown).
    #[serde(default)]
    pub crushed_rebellion_until: BTreeMap<TownId, u32>,
    /// `(embargoing_realm, target_realm) -> expires_year` (chokepoint trade embargoes).
    #[serde(default, with = "btree_as_vec")]
    pub trade_embargo_until: BTreeMap<(TitleId, TitleId), u32>,
    /// `person_id -> banishing_realm` (realm-wide banishment across Town / Duchy / Kingdom / Empire).
    #[serde(default)]
    pub realm_exiles: BTreeMap<PersonId, TitleId>,
    /// `camp_id -> total_day` cooldown preventing OutlawBand wall-bounce loops.
    #[serde(default)]
    pub camp_raid_cooldown: BTreeMap<CampId, u32>,
    /// `town_id -> (conquering_realm, expires_year)` conquest lock used by diplomacy/threat.
    #[serde(default)]
    pub conquest_locks: BTreeMap<TownId, (TitleId, u32)>,
}

impl TownLockLedger {
    #[inline]
    pub fn is_truce_active(&self, town: TownId, liege: TitleId, current_year: u32) -> bool {
        self.town_truce_until
            .get(&(town, liege))
            .is_some_and(|&until| until > current_year)
    }

    #[inline]
    pub fn is_fealty_locked(&self, town: TownId, liege: TitleId, current_year: u32) -> bool {
        self.town_fealty_lock_until
            .get(&(town, liege))
            .is_some_and(|&until| until > current_year)
    }

    #[inline]
    pub fn is_rebellion_crushed(&self, town: TownId, current_year: u32) -> bool {
        self.crushed_rebellion_until
            .get(&town)
            .is_some_and(|&until| until > current_year)
    }

    pub fn stamp_truce(
        &mut self,
        town: TownId,
        liege: TitleId,
        current_year: u32,
        duration_years: u32,
    ) {
        let expires = current_year.saturating_add(duration_years);
        self.town_truce_until
            .entry((town, liege))
            .and_modify(|e| *e = (*e).max(expires))
            .or_insert(expires);
    }

    pub fn stamp_fealty_lock(
        &mut self,
        town: TownId,
        liege: TitleId,
        current_year: u32,
        duration_years: u32,
    ) {
        let expires = current_year.saturating_add(duration_years);
        self.town_fealty_lock_until
            .entry((town, liege))
            .and_modify(|e| *e = (*e).max(expires))
            .or_insert(expires);
    }

    pub fn stamp_crushed_rebellion(
        &mut self,
        town: TownId,
        current_year: u32,
        duration_years: u32,
    ) {
        let expires = current_year.saturating_add(duration_years);
        self.crushed_rebellion_until
            .entry(town)
            .and_modify(|e| *e = (*e).max(expires))
            .or_insert(expires);
    }

    /// Waives the 10-year voluntary fealty lock ONLY when the liege explicitly breaches
    /// that town's feudal contract (does NOT waive active truces or crushed-rebellion lockdowns).
    pub fn waive_fealty_lock(&mut self, town: TownId, liege: TitleId) {
        self.town_fealty_lock_until.remove(&(town, liege));
    }

    /// Authoritative gate checked before ANY town may secede or join an Independence rebellion.
    pub fn can_town_secede_or_rebel(
        &self,
        town: TownId,
        liege: TitleId,
        current_year: u32,
        contract_breached: bool,
    ) -> Result<(), &'static str> {
        if self.is_truce_active(town, liege, current_year) {
            return Err("Town is bound by an active 12-year truce with its liege.");
        }
        if self.is_rebellion_crushed(town, current_year) {
            return Err("Town is under post-rebellion garrison lockdown.");
        }
        if !contract_breached && self.is_fealty_locked(town, liege, current_year) {
            return Err("Town is bound by an active 10-year fealty lock.");
        }
        Ok(())
    }

    #[inline]
    pub fn is_embargoed(&self, by_realm: TitleId, target_realm: TitleId, current_year: u32) -> bool {
        self.trade_embargo_until
            .get(&(by_realm, target_realm))
            .is_some_and(|&until| until > current_year)
    }

    pub fn set_embargo(
        &mut self,
        by_realm: TitleId,
        target_realm: TitleId,
        current_year: u32,
        duration_years: u32,
    ) {
        let expires = current_year.saturating_add(duration_years.max(1));
        self.trade_embargo_until
            .entry((by_realm, target_realm))
            .and_modify(|e| *e = (*e).max(expires))
            .or_insert(expires);
    }

    pub fn clear_embargo(&mut self, realm_a: TitleId, realm_b: TitleId) {
        self.trade_embargo_until.remove(&(realm_a, realm_b));
        self.trade_embargo_until.remove(&(realm_b, realm_a));
    }

    pub fn prune_expired(&mut self, current_year: u32) {
        self.town_truce_until
            .retain(|_, &mut until| until > current_year);
        self.town_fealty_lock_until
            .retain(|_, &mut until| until > current_year);
        self.crushed_rebellion_until
            .retain(|_, &mut until| until > current_year);
        self.trade_embargo_until
            .retain(|_, &mut until| until > current_year);
    }
}

#[derive(Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash, Debug, Serialize, Deserialize)]
pub enum WorldPreset {
    OldWorldAndNewWorld,
    TwinContinentsStrait,
    ShatteredArchipelago,
    MountainSpinePangaea,
    GreatRiverlandsDelta,
    InlandSeaRing,
    ThreeCrowns,
    FracturedFjordsNorth,
    GreatSteppeOasis,
    Classic,
    Random,
}

impl WorldPreset {
    pub const ALL: [WorldPreset; 11] = [
        WorldPreset::OldWorldAndNewWorld,
        WorldPreset::TwinContinentsStrait,
        WorldPreset::ShatteredArchipelago,
        WorldPreset::MountainSpinePangaea,
        WorldPreset::GreatRiverlandsDelta,
        WorldPreset::InlandSeaRing,
        WorldPreset::ThreeCrowns,
        WorldPreset::FracturedFjordsNorth,
        WorldPreset::GreatSteppeOasis,
        WorldPreset::Classic,
        WorldPreset::Random,
    ];

    pub const CONCRETE_NINE: [WorldPreset; 9] = [
        WorldPreset::OldWorldAndNewWorld,
        WorldPreset::TwinContinentsStrait,
        WorldPreset::ShatteredArchipelago,
        WorldPreset::MountainSpinePangaea,
        WorldPreset::GreatRiverlandsDelta,
        WorldPreset::InlandSeaRing,
        WorldPreset::ThreeCrowns,
        WorldPreset::FracturedFjordsNorth,
        WorldPreset::GreatSteppeOasis,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::OldWorldAndNewWorld => "Old World & Uncharted New World",
            Self::TwinContinentsStrait => "Twin Continents & Narrow Strait",
            Self::ShatteredArchipelago => "Shattered Archipelago",
            Self::MountainSpinePangaea => "Mountain-Spine Pangaea",
            Self::GreatRiverlandsDelta => "Great Riverlands & Marsh Delta",
            Self::InlandSeaRing => "Inland Sea Ring",
            Self::ThreeCrowns => "Three Crowns",
            Self::FracturedFjordsNorth => "Fractured Fjords & Northern Wastes",
            Self::GreatSteppeOasis => "Great Steppe & Oasis Basin",
            Self::Classic => "Classic",
            Self::Random => "Random",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Self::OldWorldAndNewWorld => {
                "All Year-1 settlements begin on the western Old World; a rich eastern New World awaits sea discovery and colonization."
            }
            Self::TwinContinentsStrait => {
                "Two balanced continents separated by a central sea and one contestable narrow strait."
            }
            Self::ShatteredArchipelago => {
                "Dozens of fertile and rocky islands across open ocean favoring sailing, republics, corsairs, and island empires."
            }
            Self::MountainSpinePangaea => {
                "One vast continent bisected by an impassable mountain spine pierced by 2-3 narrow fortress passes."
            }
            Self::GreatRiverlandsDelta => {
                "Broad navigable rivers, lush floodplains, marsh delta, and highland ore rims centered on great bridges and river tolls."
            }
            Self::InlandSeaRing => {
                "A navigable central sea ringed by fertile peninsulas, straits, and coastal trade hegemony."
            }
            Self::ThreeCrowns => {
                "Three continental peninsulas radiating around a contested central crossroads island."
            }
            Self::FracturedFjordsNorth => {
                "Deep glacial inlets, rugged highlands, snowy timber valleys, and sea raiders."
            }
            Self::GreatSteppeOasis => {
                "Wide grasslands and arid salt basins linked by oasis corridors, cavalry steppe hosts, and caravan routes."
            }
            Self::Classic => "Balanced organic continent with sheltered bays, rivers, and outer islands.",
            Self::Random => "Deterministically picks one of the nine geography presets from the world seed.",
        }
    }
}

#[derive(Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash, Debug, Serialize, Deserialize)]
pub enum MapMode {
    Terrain,
    Realms,
    Peoples,
    Faiths,
    Trade,
    Unrest,
}

impl MapMode {
    pub const ALL: [MapMode; 6] = [
        MapMode::Terrain,
        MapMode::Realms,
        MapMode::Peoples,
        MapMode::Faiths,
        MapMode::Trade,
        MapMode::Unrest,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Terrain => "Terrain",
            Self::Realms => "Realms",
            Self::Peoples => "Peoples",
            Self::Faiths => "Faiths",
            Self::Trade => "Trade",
            Self::Unrest => "Unrest",
        }
    }
}

#[derive(Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash, Debug, Serialize, Deserialize)]
pub enum TerrainKind {
    DeepOcean,
    ShallowWater,
    River,
    Lake,
    BeachSand,
    Plains,
    FertileFloodplain,
    Forest,
    DenseDeepwoods,
    Hills,
    Mountain,
    MountainPass,
    Marsh,
    Steppe,
    Desert,
    Oasis,
    Tundra,
    SaltFlat,
    Jungle,
    Savanna,
    Taiga,
    SnowPeak,
}

impl TerrainKind {
    #[inline]
    pub fn is_water(self) -> bool {
        matches!(
            self,
            Self::DeepOcean | Self::ShallowWater | Self::River | Self::Lake
        )
    }

    #[inline]
    pub fn is_mountain(self) -> bool {
        matches!(self, Self::Mountain | Self::SnowPeak)
    }

    #[inline]
    pub fn is_walkable_land(self) -> bool {
        !self.is_water() && !self.is_mountain()
    }

    #[inline]
    pub fn is_habitable(self) -> bool {
        matches!(
            self,
            Self::Plains
                | Self::FertileFloodplain
                | Self::Forest
                | Self::Steppe
                | Self::Hills
                | Self::Oasis
                | Self::BeachSand
                | Self::Tundra
                | Self::Savanna
                | Self::Taiga
        )
    }

    #[inline]
    pub fn is_navigable_sea(self) -> bool {
        matches!(self, Self::DeepOcean | Self::ShallowWater | Self::River)
    }
}

#[derive(Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash, Debug, Serialize, Deserialize)]
pub enum RoadTier {
    None,
    Dirt,
    Cobble,
    PavedHighway,
}

#[derive(Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash, Debug, Serialize, Deserialize)]
pub enum WallKind {
    None,
    TimberPalisade,
    TimberGate,
    TimberTower,
    StoneWall,
    Gatehouse,
    WaterGate,
    Watchtower,
}

#[derive(Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash, Debug, Serialize, Deserialize)]
pub enum BridgeMaterial {
    None,
    Timber,
    TimberBurned,
    StoneArch,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Tile {
    pub terrain: TerrainKind,
    pub elevation: u8,         // 0..=255
    pub fertility: u8,         // 0..=100 (affected by ecology, canals, floods)
    pub forest_density: u8,    // 0..=100 (affected by logging/regrowth)
    pub ore_richness: u8,      // 0..=100
    pub road: RoadTier,
    pub road_traffic: u16,     // Drives organic Dirt -> Cobble -> Paved upgrades
    pub wall: WallKind,
    #[serde(default)]
    pub wall_owner_town: Option<TownId>,
    pub bridge: BridgeMaterial,
    pub has_canal: bool,
    pub has_levee: bool,
    pub building: Option<BuildingId>,
    pub site: Option<SiteId>,
    pub ruin: Option<RuinId>,
    pub region_id: RegionId,
    pub owner_town: Option<TownId>, // Territorial claim for Realms/Peoples/Faiths overlay
}

#[derive(Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash, Debug, Serialize, Deserialize)]
pub enum BiomeRegionKind {
    Floodplain,
    Steppe,
    Deepwoods,
    Highlands,
    Tundra,
    Marsh,
    Coast,
    DesertOasis,
    Strait,
    Jungle,
    Savanna,
    Taiga,
}

#[derive(Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash, Debug, Default, Serialize, Deserialize)]
pub enum BiomeArchetype {
    #[default]
    Floodplain,
    Steppe,
    Highland,
    Deepwoods,
    Tundra,
    Archipelago,
}

impl BiomeArchetype {
    pub const ALL: [BiomeArchetype; 6] = [
        Self::Floodplain,
        Self::Steppe,
        Self::Highland,
        Self::Deepwoods,
        Self::Tundra,
        Self::Archipelago,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Floodplain => "Floodplain",
            Self::Steppe => "Steppe",
            Self::Highland => "Highland",
            Self::Deepwoods => "Deepwoods",
            Self::Tundra => "Tundra",
            Self::Archipelago => "Archipelago",
        }
    }
}

#[derive(Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash, Debug, Serialize, Deserialize)]
pub enum LandmarkKind {
    VolcanicCaldera,
    IronGatePass,
    GrandRiverDelta,
    AncientMeteorCrater,
    TwinFjords,
    SaltFlats,
    SunkenCauseway,
    SacredMonolith,
}

impl LandmarkKind {
    pub const ALL: [LandmarkKind; 8] = [
        Self::VolcanicCaldera,
        Self::IronGatePass,
        Self::GrandRiverDelta,
        Self::AncientMeteorCrater,
        Self::TwinFjords,
        Self::SaltFlats,
        Self::SunkenCauseway,
        Self::SacredMonolith,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::VolcanicCaldera => "Volcanic Caldera",
            Self::IronGatePass => "Iron Gate Pass",
            Self::GrandRiverDelta => "Grand River Delta",
            Self::AncientMeteorCrater => "Ancient Meteor Crater",
            Self::TwinFjords => "Twin Fjords",
            Self::SaltFlats => "Salt Flats",
            Self::SunkenCauseway => "Sunken Causeway",
            Self::SacredMonolith => "Sacred Monolith",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct WorldLandmark {
    pub id: u16,
    pub kind: LandmarkKind,
    pub name: String,
    pub tile: (u16, u16),
    pub region_id: RegionId,
    #[serde(default)]
    pub discovered_year: Option<u32>,
    #[serde(default)]
    pub owner_realm: Option<TitleId>,
    #[serde(default)]
    pub active_toggle: bool,
}

#[derive(Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash, Debug, Serialize, Deserialize)]
pub enum WorldSeedQuirk {
    IronFamine,
    LongWinters,
    HorsePlainsBounty,
    RestlessSeas,
}

impl WorldSeedQuirk {
    pub const ALL: [WorldSeedQuirk; 4] = [
        Self::IronFamine,
        Self::LongWinters,
        Self::HorsePlainsBounty,
        Self::RestlessSeas,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::IronFamine => "Iron Famine",
            Self::LongWinters => "Long Winters",
            Self::HorsePlainsBounty => "Horse Plains Bounty",
            Self::RestlessSeas => "Restless Seas",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
pub struct TileEcology {
    pub ore_reserve: u16,
    pub forest_scar: u8,
    pub soil_scar: u8,
    pub ash_cover: u8,
}

#[derive(Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash, Debug, Serialize, Deserialize)]
pub enum EdgeKind {
    Overland,
    River,
    MountainPass,
    SeaLane,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct TownEdge {
    pub a: TownId,
    pub b: TownId,
    pub kind: EdgeKind,
    pub distance: u16,
    pub chokepoint_tile: Option<(u16, u16)>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct BiomeRegion {
    pub id: RegionId,
    pub name: String,
    pub kind: BiomeRegionKind,
    pub center: (u16, u16),
    pub discovered_year: Option<u32>,
    pub discovered_by: Option<PersonId>,
}

/// Precomputed spatial & maritime connectivity updated only on worldgen or bridge/wall edits.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct WorldTopology {
    pub width: u16,
    pub height: u16,
    /// `0` = non-walkable water/mountain, `1..=K` = contiguous walkable land + intact bridges.
    pub landmass_id: Vec<u16>,
    /// `0` = land, `1..=M` = contiguous water bodies.
    pub water_body_id: Vec<u16>,
    /// Indexed by `water_body_id as usize`.
    pub water_body_size: Vec<u32>,
    /// Indexed by `water_body_id as usize`: true iff size >= OCEAN_MIN_TILES.
    pub is_ocean: Vec<bool>,
    /// Indexed by `water_body_id as usize`: true iff size >= LAKE_MIN_TILES or River.
    pub is_lake_or_river: Vec<bool>,
    /// Coarse 4x4 ocean navigation graph for instant O(1)-cached sea A* around islands.
    pub sea_graph: SeaGraph,
    /// Cached town-to-town land road & sea port paths.
    pub route_cache: RouteCache,
    /// Version bumped whenever tiles/bridges/walls change so renderers & caches stay synced.
    pub topology_version: u32,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct SeaGraph {
    pub cell_size: u16, // 4
    pub cols: u16,
    pub rows: u16,
    /// `true` if the coarse 4x4 cell contains navigable ocean water.
    pub navigable: Vec<bool>,
    /// Representative water tile `(x, y)` inside each navigable coarse cell.
    pub cell_anchor: Vec<(u16, u16)>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct RouteCache {
    /// Cached sea waypoints between town pairs `(min(a,b), max(a,b))` — rebuilt lazily (`S-8`).
    #[serde(skip)]
    pub sea_routes: BTreeMap<(TownId, TownId), Vec<(u16, u16)>>,
    /// Cached land waypoints between town pairs `(min(a,b), max(a,b))` — rebuilt lazily (`S-8`).
    #[serde(skip)]
    pub land_routes: BTreeMap<(TownId, TownId), Vec<(u16, u16)>>,
    /// Precomputed outside-wall coastal landing beachheads per coastal town.
    #[serde(default)]
    pub outer_beachheads: BTreeMap<TownId, Vec<(u16, u16)>>,
    #[serde(skip)]
    pub total_searches: u64,
    #[serde(skip)]
    pub failed_searches: u64,
}

// ============================================================================
// 2. Calendar, Climate Cycles & Season-Locked Weather
// ============================================================================

#[derive(Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash, Debug, Serialize, Deserialize)]
pub enum Season {
    Spring = 0,
    Summer = 1,
    Autumn = 2,
    Winter = 3,
}

impl Season {
    pub const ALL: [Season; 4] = [Self::Spring, Self::Summer, Self::Autumn, Self::Winter];

    pub fn label(self) -> &'static str {
        match self {
            Self::Spring => "Spring",
            Self::Summer => "Summer",
            Self::Autumn => "Autumn",
            Self::Winter => "Winter",
        }
    }

    pub fn short(self) -> &'static str {
        match self {
            Self::Spring => "Spr",
            Self::Summer => "Sum",
            Self::Autumn => "Aut",
            Self::Winter => "Win",
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::Spring => Self::Summer,
            Self::Summer => Self::Autumn,
            Self::Autumn => Self::Winter,
            Self::Winter => Self::Spring,
        }
    }
}

#[derive(Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash, Debug, Serialize, Deserialize)]
pub enum DayPhase {
    Dawn = 0,
    Day = 1,
    Dusk = 2,
    Night = 3,
}

impl DayPhase {
    pub fn label(self) -> &'static str {
        match self {
            Self::Dawn => "Dawn",
            Self::Day => "Day",
            Self::Dusk => "Dusk",
            Self::Night => "Night",
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::Dawn => Self::Day,
            Self::Day => Self::Dusk,
            Self::Dusk => Self::Night,
            Self::Night => Self::Dawn,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SimClock {
    pub year: u32,
    pub season: Season,
    pub day_in_season: u8, // 1..=8
    pub phase: DayPhase,
    pub total_days: u32,
    pub total_phases: u64,
}

impl Default for SimClock {
    fn default() -> Self {
        Self {
            year: 1,
            season: Season::Spring,
            day_in_season: 1,
            phase: DayPhase::Dawn,
            total_days: 0,
            total_phases: 0,
        }
    }
}

#[derive(Copy, Clone, Eq, PartialEq, Debug, Serialize, Deserialize)]
pub enum ClimateCycle {
    Mild,
    BountifulEra,
    GreatDrought,
    LittleIceAge,
}

impl ClimateCycle {
    pub fn label(self) -> &'static str {
        match self {
            Self::Mild => "Temperate",
            Self::BountifulEra => "Bountiful Warmth",
            Self::GreatDrought => "Great Drought",
            Self::LittleIceAge => "Little Ice Age",
        }
    }
}

#[derive(Copy, Clone, Eq, PartialEq, Debug, Serialize, Deserialize)]
pub enum WeatherKind {
    Clear,
    SpringRain,
    SummerStorm,
    AutumnGale,
    WinterSnow,
    Blizzard,
    DroughtHeat,
}

impl WeatherKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Clear => "Clear",
            Self::SpringRain => "Spring rain",
            Self::SummerStorm => "Summer storm",
            Self::AutumnGale => "Autumn gale",
            Self::WinterSnow => "Winter snow",
            Self::Blizzard => "Winter blizzard",
            Self::DroughtHeat => "Scorching drought",
        }
    }

    /// Strict season compatibility check (prevents QA Bug 3.2: `"Spring rain"` in Winter!).
    pub fn is_valid_for_season(self, season: Season) -> bool {
        match self {
            Self::Clear => true,
            Self::SpringRain => season == Season::Spring,
            Self::SummerStorm => season == Season::Summer,
            Self::AutumnGale => season == Season::Autumn,
            Self::WinterSnow | Self::Blizzard => season == Season::Winter,
            Self::DroughtHeat => matches!(season, Season::Summer | Season::Autumn),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ClimateState {
    pub cycle: ClimateCycle,
    pub cycle_years_remaining: u16,
    pub global_weather: WeatherKind,
    pub active_hazards: Vec<SeasonHazard>,
}

impl Default for ClimateState {
    fn default() -> Self {
        Self {
            cycle: ClimateCycle::Mild,
            cycle_years_remaining: 24,
            global_weather: WeatherKind::Clear,
            active_hazards: Vec::new(),
        }
    }
}

#[derive(Copy, Clone, Eq, PartialEq, Debug, Serialize, Deserialize)]
pub enum HazardKind {
    RiverFlood,
    CoastalStorm,
    MountainAvalanche,
    WinterPredators,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SeasonHazard {
    pub kind: HazardKind,
    pub region_id: RegionId,
    pub town_id: Option<TownId>,
    pub severity: u8, // 1..=100
    pub days_remaining: u8,
}

// ============================================================================
// 3. Closed-Loop 15-Commodity Economy, Buildings, Scaffolds, Ruins & Town
// ============================================================================

#[derive(Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash, Debug, Serialize, Deserialize)]
pub enum GoodKind {
    Grain = 0,
    Fish = 1,
    Bread = 2,
    Firewood = 3,
    Timber = 4,
    Stone = 5,
    IronOre = 6,
    Salt = 7,
    Wool = 8,
    Horses = 9,
    Spice = 10,
    Herbs = 11,
    Cloth = 12,
    Tools = 13,
    Arms = 14,
    Brew = 15,
    Luxuries = 16,
}

impl GoodKind {
    pub const COUNT: usize = 17;
    pub const ALL: [GoodKind; 17] = [
        Self::Grain,
        Self::Fish,
        Self::Bread,
        Self::Firewood,
        Self::Timber,
        Self::Stone,
        Self::IronOre,
        Self::Salt,
        Self::Wool,
        Self::Horses,
        Self::Spice,
        Self::Herbs,
        Self::Cloth,
        Self::Tools,
        Self::Arms,
        Self::Brew,
        Self::Luxuries,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Grain => "Grain",
            Self::Fish => "Fish",
            Self::Bread => "Bread",
            Self::Firewood => "Firewood",
            Self::Timber => "Timber",
            Self::Stone => "Stone",
            Self::IronOre => "Iron Ore",
            Self::Salt => "Salt",
            Self::Wool => "Wool",
            Self::Horses => "Horses",
            Self::Spice => "Spice",
            Self::Herbs => "Herbs",
            Self::Cloth => "Cloth",
            Self::Tools => "Tools",
            Self::Arms => "Arms",
            Self::Brew => "Brew",
            Self::Luxuries => "Luxuries",
        }
    }

    pub fn base_price(self) -> u32 {
        match self {
            Self::Grain => 3,
            Self::Fish => 4,
            Self::Bread => 5,
            Self::Firewood => 4,
            Self::Timber => 5,
            Self::Stone => 7,
            Self::IronOre => 10,
            Self::Salt => 9,
            Self::Wool => 6,
            Self::Horses => 18,
            Self::Spice => 20,
            Self::Herbs => 9,
            Self::Cloth => 12,
            Self::Tools => 16,
            Self::Arms => 24,
            Self::Brew => 7,
            Self::Luxuries => 28,
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct EconomyLedger {
    pub total_minted_gold: u64,
    pub total_destroyed_gold: u64,
    pub total_trade_volume_gold: u64,
    pub total_taxes_collected: u64,
    pub total_wages_paid: u64,
    pub total_tolls_collected: u64,
    pub total_ransoms_paid: u64,
    /// Conserved Faith Treasuries funded by tithes & pilgrim offerings.
    #[serde(default)]
    pub faith_treasuries: BTreeMap<FaithId, u32>,
    /// Latest visible church expenditure / political act per faith (surfaced in UI & Temple hover).
    #[serde(default)]
    pub faith_last_spend: BTreeMap<FaithId, String>,
    /// Physical Traveling Scholars currently carrying `(TechId, dest_town)` manuscripts on the map.
    #[serde(default)]
    pub scholar_manuscripts: BTreeMap<PersonId, (TechId, TownId)>,
}

#[derive(Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Debug, Serialize, Deserialize)]
pub enum EconomyTier {
    Ruined,     // 0..=19
    Crisis,     // 20..=34
    Struggling, // 35..=49
    Steady,     // 50..=69
    Prosperous, // 70..=84
    Booming,    // 85..=100
}

impl EconomyTier {
    pub fn from_score(score: u8) -> Self {
        match score {
            0..=19 => Self::Ruined,
            20..=34 => Self::Crisis,
            35..=49 => Self::Struggling,
            50..=69 => Self::Steady,
            70..=84 => Self::Prosperous,
            _ => Self::Booming,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Ruined => "Ruined",
            Self::Crisis => "In Crisis",
            Self::Struggling => "Struggling",
            Self::Steady => "Steady",
            Self::Prosperous => "Prosperous",
            Self::Booming => "Booming",
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct EconomyDriver {
    pub label: String,
    pub delta: i16,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct EconomyBreakdown {
    pub score: u8,
    pub tier: EconomyTier,
    pub hard_cap_reason: Option<String>,
    pub drivers: Vec<EconomyDriver>,
}

impl Default for EconomyBreakdown {
    fn default() -> Self {
        Self {
            score: 52,
            tier: EconomyTier::Steady,
            hard_cap_reason: None,
            drivers: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DebtLoan {
    pub id: LoanId,
    pub borrower_town: TownId,
    pub creditor_town: Option<TownId>,
    pub creditor_guild: Option<GuildId>,
    pub creditor_person: Option<PersonId>,
    pub principal: u32,
    pub amount_due: u32,
    pub due_year: u32,
    pub defaulted: bool,
}

#[derive(Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash, Debug, Serialize, Deserialize)]
pub enum BuildingKind {
    // Tier 3 (unlimited multiples)
    Dwelling,
    // Tier 2 (bounded multiples)
    FarmPlot,
    Pasture,
    // Tier 1 (strictly 1 per town, upgradable in place)
    Campfire,
    TownHall,
    Granary,
    Well,
    Kiln,
    Smithy,
    Weaver,
    Windmill,
    Market,     // STRICT: requires TechId::Mathematics
    Tavern,
    Temple,
    Library,
    Apothecary,
    Guardhouse,
    Dock,       // STRICT: requires is_ocean adjacency
    Graveyard,
}

impl BuildingKind {
    pub fn is_unique_per_town(self) -> bool {
        matches!(
            self,
            Self::Campfire
                | Self::TownHall
                | Self::Granary
                | Self::Well
                | Self::Market
                | Self::Temple
                | Self::Library
                | Self::Dock
                | Self::Graveyard
        )
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Dwelling => "Dwelling",
            Self::FarmPlot => "Farm",
            Self::Pasture => "Pasture",
            Self::Campfire => "Hearth",
            Self::TownHall => "Town Hall",
            Self::Granary => "Granary",
            Self::Well => "Well",
            Self::Kiln => "Kiln",
            Self::Smithy => "Smithy",
            Self::Weaver => "Weaver",
            Self::Windmill => "Mill",
            Self::Market => "Market",
            Self::Tavern => "Tavern",
            Self::Temple => "Temple",
            Self::Library => "Library",
            Self::Apothecary => "Apothecary",
            Self::Guardhouse => "Guardhouse",
            Self::Dock => "Dock",
            Self::Graveyard => "Graveyard",
        }
    }

    pub fn tier_label(self, tier: u8) -> &'static str {
        match (self, tier) {
            (Self::Dwelling, 1) => "Mud Hut",
            (Self::Dwelling, 2) => "Timber Cottage",
            (Self::Dwelling, 3) => "Stone Cottage",
            (Self::Dwelling, _) => "Noble Estate",
            (Self::TownHall, 1) => "Moot Hall",
            (Self::TownHall, 2) => "Burgess Keep",
            (Self::TownHall, 3) => "Stone Keep",
            (Self::TownHall, _) => "Grand Citadel",
            (Self::Temple, 1) => "Wayside Shrine",
            (Self::Temple, 2) => "Parish Chapel",
            (Self::Temple, 3) => "Stone Abbey",
            (Self::Temple, _) => "Grand Cathedral",
            (Self::Dock, 1) => "Wooden Pier",
            (Self::Dock, 2) => "Stone Harbour",
            (Self::Dock, _) => "Grand Port",
            _ => self.label(),
        }
    }
}

fn default_soil_health() -> u8 {
    100
}

fn default_food_price_bp() -> u16 {
    100
}

#[derive(Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash, Debug, Default, Serialize, Deserialize)]
pub enum CropKind {
    #[default]
    Wheat,
    Flax,
    Barley,
    Rice,
    Rye,
}

impl CropKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Wheat => "Wheat",
            Self::Flax => "Flax",
            Self::Barley => "Barley",
            Self::Rice => "Rice",
            Self::Rye => "Rye",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Building {
    pub id: BuildingId,
    pub town_id: TownId,
    pub kind: BuildingKind,
    pub tier: u8, // 1..=4
    pub tile: (u16, u16),
    pub condition: u8, // 0..=100
    pub property_id: Option<PropertyId>,
    #[serde(default)]
    pub crop_growth: u8,
    #[serde(default)]
    pub crop_kind: CropKind,
    #[serde(default = "default_soil_health")]
    pub soil_health: u8,
    #[serde(default)]
    pub abandoned_years: u8,
    #[serde(default)]
    pub great_work: Option<GreatWorkKind>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Scaffold {
    pub id: ScaffoldId,
    pub town_id: TownId,
    pub kind: BuildingKind,
    pub target_tier: u8,
    pub target_building: Option<BuildingId>,
    pub tile: (u16, u16),
    pub timber_needed: u16,
    pub timber_delivered: u16,
    pub stone_needed: u16,
    pub stone_delivered: u16,
    pub progress: u8, // 0..=100
    pub is_wall: bool,
    pub is_bridge: bool,
}

#[derive(Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash, Debug, Serialize, Deserialize)]
pub enum GreatWorkKind {
    DrainMarsh,
    ClearAncientRuins,
    DeepCistern,
    GrandMonument,
    GreatCathedral,
    GreatTollBridge,
}

impl GreatWorkKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::DrainMarsh => "Drain the Marshlands",
            Self::ClearAncientRuins => "Clear Ancient Ruins",
            Self::DeepCistern => "Deep Stone Cistern",
            Self::GrandMonument => "Grand Monument",
            Self::GreatCathedral => "Great Cathedral",
            Self::GreatTollBridge => "Great Toll Bridge",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct GreatWork {
    pub kind: GreatWorkKind,
    pub town_id: TownId,
    pub progress: u8, // 0..=100
    pub completed: bool,
    pub started_year: u32,
    pub completed_year: Option<u32>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Bridge {
    pub id: BridgeId,
    pub town_id: TownId,
    pub tiles: Vec<(u16, u16)>,
    pub material: BridgeMaterial,
    pub tolls_this_year: u32,
    pub tolls_last_year: u32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct HistoricalRuin {
    pub id: RuinId,
    pub old_town_name: String,
    pub tile: (u16, u16),
    pub founded_year: u32,
    pub fell_year: u32,
    pub fall_cause: String,
    pub buried_gold: u32,
    pub buried_stone: u16,
    pub lost_techs: Vec<TechId>,
    pub buried_artifacts: Vec<ArtifactId>,
    pub delved_count: u16,
    pub resettled: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Property {
    pub id: PropertyId,
    pub town_id: TownId,
    pub building_id: BuildingId,
    pub kind: BuildingKind,
    pub owner_id: Option<PersonId>,
    pub tenants: Vec<PersonId>,     // STRICT: NEVER contains Ruler/Clergy/LandedNoble!
    pub apprentices: Vec<PersonId>,
    pub estimated_value: u32,
    pub rent_per_season: u32,
    pub is_noble_estate: bool,
}

#[derive(Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Debug, Serialize, Deserialize)]
pub enum SettlementStage {
    Camp,
    Hamlet,
    Village,
    Town,
    City,
    Metropolis,
}

impl SettlementStage {
    pub fn from_pop(pop: usize) -> Self {
        match pop {
            0..=26 => Self::Camp,
            27..=44 => Self::Hamlet,
            45..=79 => Self::Village,
            80..=139 => Self::Town,
            140..=219 => Self::City,
            _ => Self::Metropolis,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Camp => "Camp",
            Self::Hamlet => "Hamlet",
            Self::Village => "Village",
            Self::Town => "Town",
            Self::City => "City",
            Self::Metropolis => "Metropolis",
        }
    }
}

#[derive(Copy, Clone, Eq, PartialEq, Debug, Serialize, Deserialize)]
pub enum FoundingOrigin {
    FirstSettlement,
    OvercrowdedColony,
    ResourceOutpost,
    TradeOutpost,
    MonasticShrine,
    RoyalBorderFortress,
    ExileHereticRefuge,
    OverseasColony,
    ResettledRuin,
}

impl FoundingOrigin {
    pub fn label(self) -> &'static str {
        match self {
            Self::FirstSettlement => "a First Settlement",
            Self::OvercrowdedColony => "an Overcrowded Colony",
            Self::ResourceOutpost => "a Resource Outpost",
            Self::TradeOutpost => "a Trade Outpost",
            Self::MonasticShrine => "a Monastic Shrine",
            Self::RoyalBorderFortress => "a Royal Border Fortress",
            Self::ExileHereticRefuge => "an Exile Refuge",
            Self::OverseasColony => "an Overseas Colony",
            Self::ResettledRuin => "a Resettled Ruin",
        }
    }
}

#[derive(Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Debug, Serialize, Deserialize)]
pub enum ColonyStage {
    Metropole,
    Outpost,
    SupportedColony,
    SelfSufficientDominion,
}

impl ColonyStage {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Metropole => "Homeland",
            Self::Outpost => "Outpost",
            Self::SupportedColony => "Supported Colony",
            Self::SelfSufficientDominion => "Self-Sufficient Dominion",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
pub struct PowerBlocs {
    pub nobility: u8, // Sum of all 4 == 100
    pub burghers: u8,
    pub clergy: u8,
    pub folk: u8,
}

impl PowerBlocs {
    pub fn normalize(&mut self) {
        let sum = self.nobility as u32 + self.burghers as u32 + self.clergy as u32 + self.folk as u32;
        if sum == 0 {
            self.folk = 100;
            return;
        }
        self.nobility = ((self.nobility as u32 * 100) / sum) as u8;
        self.burghers = ((self.burghers as u32 * 100) / sum) as u8;
        self.clergy = ((self.clergy as u32 * 100) / sum) as u8;
        let used = self.nobility + self.burghers + self.clergy;
        self.folk = 100u8.saturating_sub(used);
    }
}

#[derive(Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash, Debug, Serialize, Deserialize)]
pub enum WayOfLife {
    FrontierFolk,
    FeudalKingdom,
    MaritimeMerchantRepublic,
    HighlandClan,
    SacredCity,
    FreeCharteredCity,
}

impl WayOfLife {
    pub fn label(self) -> &'static str {
        match self {
            Self::FrontierFolk => "Frontier Folk",
            Self::FeudalKingdom => "Feudal Kingdom",
            Self::MaritimeMerchantRepublic => "Maritime Merchant Republic",
            Self::HighlandClan => "Highland Clan",
            Self::SacredCity => "Sacred City",
            Self::FreeCharteredCity => "Free Chartered City",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct IntelRecord {
    pub target_town: TownId,
    pub last_updated_year: u32,
    pub last_known_ruler: Option<PersonId>,
    pub last_known_realm: Option<TitleId>,
    pub last_known_at_war: bool,
    pub last_known_plague: bool,
    pub is_rumor_only: bool, // True until physical contact occurs!
}

#[derive(Copy, Clone, Default, Debug, Serialize, Deserialize)]
pub struct FleetRoster {
    pub cogs: u8,
    pub caravels: u8,
    pub war_galleys: u8,
    pub repair_progress: u8,
}

impl FleetRoster {
    #[inline]
    pub fn total(&self) -> u16 {
        self.cogs as u16 + self.caravels as u16 + self.war_galleys as u16
    }
}

#[derive(Copy, Clone, Default, Debug, Serialize, Deserialize)]
pub struct TownLedger {
    pub tax_income: i32,
    #[serde(default)]
    pub vassal_tribute: i32,
    pub toll_income: i32,
    pub trade_profit: i32,
    pub garrison_wages: i32,
    pub civic_wages: i32,
    pub upkeep_cost: i32,
    pub food_produced: i32,
    pub food_consumed: i32,
    pub net_gold_flow: i32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Town {
    pub id: TownId,
    pub name: String,
    pub alive: bool,
    pub center: (u16, u16),
    pub landmass_id: u16,
    pub barony_title: TitleId,
    pub culture_id: CultureId,
    pub faith_id: Option<FaithId>,
    pub founded_year: u32,
    pub founding_origin: FoundingOrigin,
    pub founded_by_town: Option<TownId>,
    pub colony_stage: ColonyStage,
    pub colonial_autonomy_desire: u8, // 0..=100
    pub stage: SettlementStage,
    pub camp_label: String, // "Fishing camp" ONLY if adjacent ocean/river/lake (NEVER puddle!)
    pub way_of_life: WayOfLife,
    pub way_of_life_adopted_year: Option<u32>,
    pub power_blocs: PowerBlocs,
    pub bloc_dominance_years: u8,

    // Spatial resident & building buckets (O(local) lookups!)
    pub residents: Vec<PersonId>,
    pub buildings: Vec<BuildingId>,
    pub properties: Vec<PropertyId>,
    pub scaffolds: Vec<ScaffoldId>,
    pub wall_tiles: Vec<(u16, u16)>,
    pub wall_tier: u8, // 0 = unfortified, 1 = palisades, 2 = stone walls
    pub wall_expanded_once: bool,
    pub dock_tier: u8, // 0 = no port, 1 = Wooden Pier, 2 = Stone Harbour, 3 = Grand Port
    pub port_tile: Option<(u16, u16)>,
    pub has_ocean_access: bool,
    pub has_fishing_water: bool, // ocean OR river OR lake >= 12 tiles
    pub bridges: Vec<BridgeId>,
    pub canals_count: u8,
    pub levees_count: u8,
    pub paved_roads: bool,
    pub is_border_fortress: bool,

    // Economy & Demography
    pub treasury: u32,
    pub debt_total: u32,
    pub unpaid_garrison_seasons: u8,
    pub regional_goods: Vec<GoodKind>,
    pub stockpiles: [u32; GoodKind::COUNT],
    pub market_prices: [u32; GoodKind::COUNT],
    pub granary_food: u32,
    #[serde(default = "default_food_price_bp")]
    pub food_price_bp: u16, // 100..=500 (100 = 1.00x base food price)
    pub carrying_capacity: u16,
    pub development: u16, // 0..=100+
    pub unrest: u8,       // 0..=100
    pub in_riot: bool,
    pub in_revolt: bool,
    pub guild_strike_active: bool,
    pub estate_share_bp: u16, // 0..=10000 (% noble estates vs freehold)
    pub trade_trips_this_year: u16,
    #[serde(default)]
    pub trade_trips_last_year: u16,
    #[serde(default)]
    pub last_season_revenue: u32,
    #[serde(default)]
    pub last_season_upkeep: u32,
    #[serde(default)]
    pub iron_deficit_seasons: u8,
    pub economy: EconomyBreakdown,
    #[serde(default)]
    pub senate_last_vote: Option<String>,
    pub weather: WeatherKind,
    pub plague_id: Option<PlagueId>,
    pub plague_severity: u8, // 0..=100
    pub gates_quarantined: bool,
    pub livestock_head: u16,
    pub active_great_work: Option<GreatWork>,
    pub completed_great_works: Vec<GreatWorkKind>,
    pub mythic_site: Option<SiteId>,
    pub relics: Vec<RelicId>,

    // Tech & Era
    pub era: Era,
    pub known_techs: BTreeSet<TechId>,
    pub tech_progress: BTreeMap<TechId, u16>, // 0..=1000
    pub active_research_focus: Option<TechId>,

    // Military & Siege
    pub gear_tier: GearTier,
    pub garrison_strength: u16,
    pub under_siege: Option<WarId>,
    pub siege_stores_days: u16,
    pub blockaded_by: Option<TitleId>,
    pub last_battle: Option<BattleRecord>,

    // Information, Exploration & Trade Partners
    pub known_towns: BTreeSet<TownId>,
    pub intel: BTreeMap<TownId, IntelRecord>,
    pub trade_partners: BTreeSet<TownId>,
    pub charted_colony_sites: Vec<(u16, u16)>,
    #[serde(default)]
    pub charted_inland_sites: Vec<(u16, u16, FoundingOrigin)>,
    pub explored_sea_sectors: BTreeSet<u16>,
    pub cultural_isolation_years: u16,
    pub foreign_rule_years: u16,
    #[serde(default)]
    pub first_field_sown: bool,
    #[serde(default)]
    pub first_hut_built: bool,
    #[serde(default)]
    pub fleet_roster: FleetRoster,
    #[serde(default)]
    pub last_news_year: BTreeMap<TitleId, u16>,
    #[serde(default)]
    pub rumor_leads: Vec<(TownId, (u16, u16))>,
    #[serde(default)]
    pub war_scar_seasons: u8,
    #[serde(default)]
    pub war_exhaustion: u8,
    #[serde(default)]
    pub transit_tolls_this_year: u32,
    #[serde(default)]
    pub transit_tolls_last_year: u32,
    #[serde(default)]
    pub seasonal_ledger: TownLedger,
    #[serde(default)]
    pub last_season_ledger: TownLedger,
    #[serde(default)]
    pub credit_frozen_until_year: u32,
    #[serde(default)]
    pub colonial_charter_vassal: bool,
    #[serde(default = "default_wage_bp")]
    pub dynamic_wage_bp: u16,
    #[serde(default)]
    pub buildings_rev: u32,
    #[serde(default)]
    pub shipyard_queue: Vec<(ShipKind, u8)>,
    #[serde(default)]
    pub biome_archetype: BiomeArchetype,
    #[serde(default = "default_control")]
    pub control: u8,
    #[serde(default)]
    pub is_exclave: bool,
    #[serde(default)]
    pub active_festival: Option<ActiveFestival>,
    #[serde(default)]
    pub domestic_pride: u8,
    #[serde(default)]
    pub former_names: Vec<FormerNameRecord>,
    #[serde(default)]
    pub cultural_control_years: BTreeMap<CultureId, u16>,
    #[serde(default)]
    pub years_under_foreign_culture: u16,
    #[serde(default)]
    pub years_isolated_from_core: u16,
    #[serde(default)]
    pub dormant_techs: BTreeSet<TechId>,
    #[serde(default)]
    pub tech_exposure: BTreeMap<TechId, u16>,
    #[serde(default)]
    pub literacy_pct: u8,
    #[serde(default = "default_openness")]
    pub openness_score: u8,
    #[serde(default)]
    pub guild_import_bounty: Option<GoodKind>,
    #[serde(default)]
    pub secret_followers: BTreeMap<FaithId, u8>,
    #[serde(default)]
    pub wild_food_base: u16,
    #[serde(default)]
    pub sustainable_food_ema: u16,
    #[serde(default)]
    pub consecutive_starve_seasons: u8,
    #[serde(default)]
    pub crowding_bp: u16,
    #[serde(default)]
    pub last_unrest_breakdown: Vec<String>,
    /// Wave 6C: Fear/deterrence suppressing immediate repeat uprisings (0..=100).
    /// Decays by ~5 every Spring, drops sharply (-55%) on ruler death / major crown defeat.
    #[serde(default)]
    pub pacification_dread: u8,
    /// Wave 6C: Clandestine dissident organization level (0..=100).
    #[serde(default)]
    pub rebel_organization: u8,
    /// Wave 6C: Conserved coin chest funded by dissidents (counted in `compute_world_gold_totals`).
    #[serde(default)]
    pub rebel_war_chest: u32,
}

fn default_control() -> u8 {
    100
}

fn default_openness() -> u8 {
    50
}

#[derive(Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash, Debug, Serialize, Deserialize)]
pub enum FestivalMood {
    GrandFeast,
    GrimFast,
    HarvestJubilee,
    SolsticeVigil,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ActiveFestival {
    pub mood: FestivalMood,
    pub name: String,
    pub ends_total_day: u32,
    pub cost_paid: u32,
}

fn default_wage_bp() -> u16 {
    100
}

/// Nomadic Year-1 wanderer band trekking across untouched land before kindling a hearth
/// and formally founding the world's first hamlets.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct WandererBand {
    pub id: u16,
    pub leader: PersonId,
    pub members: Vec<PersonId>,
    pub culture_id: CultureId,
    pub tile: (u16, u16),
    pub target_site: (u16, u16),
    pub town_name: String,
    pub campfire_lit: bool,
    pub camp_days: u8,
    pub founded_town: Option<TownId>,
    #[serde(default)]
    pub is_nomadic: bool,
    #[serde(default)]
    pub nomad_migrations_left: u8,
    #[serde(default)]
    pub nomad_raid_cooldown: u8,
}

// ============================================================================
// 4. Feudal TitleGraph, Contracts, Councils, Factions & Non-State Actors
// ============================================================================

#[derive(Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash, Debug, Serialize, Deserialize)]
pub enum TitleTier {
    Barony = 1,
    Duchy = 2,
    Kingdom = 3,
    Empire = 4,
}

impl TitleTier {
    pub fn label(self) -> &'static str {
        match self {
            Self::Barony => "Barony",
            Self::Duchy => "Duchy",
            Self::Kingdom => "Kingdom",
            Self::Empire => "Empire",
        }
    }

    pub fn tier_number(self) -> u8 {
        self as u8
    }
}

#[derive(Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash, Debug, Serialize, Deserialize)]
pub enum GovernmentForm {
    TribalChiefdom,
    FeudalMonarchy,
    MaritimeRepublic,
    FreeCharteredCity,
    Theocracy,
    HighlandClan,
    PeasantCommune,
    SteppeKhanate,
}

impl GovernmentForm {
    pub const fn label(self) -> &'static str {
        match self {
            Self::TribalChiefdom => "Tribal Chiefdom",
            Self::FeudalMonarchy => "Feudal Monarchy",
            Self::MaritimeRepublic => "Maritime Republic",
            Self::FreeCharteredCity => "Free Chartered City",
            Self::Theocracy => "Theocracy",
            Self::HighlandClan => "Highland Clan",
            Self::PeasantCommune => "Peasant Commune",
            Self::SteppeKhanate => "Steppe Khanate",
        }
    }

    pub fn ruler_title(self, tier: TitleTier, is_vassal: bool) -> &'static str {
        match (self, tier, is_vassal) {
            (Self::MaritimeRepublic, TitleTier::Empire | TitleTier::Kingdom, false) => "High Archon",
            (Self::MaritimeRepublic, _, _) => "Archon",
            (Self::FreeCharteredCity, _, _) => "Mayor",
            (Self::PeasantCommune, _, _) => "Tribune",
            (Self::SteppeKhanate, TitleTier::Empire, false) => "Great Khan",
            (Self::SteppeKhanate, _, _) => "Khan",
            (Self::Theocracy, _, _) => "High Priest",
            (Self::HighlandClan, TitleTier::Kingdom | TitleTier::Empire, false) => "High Chief",
            (Self::HighlandClan, _, _) => "Chief",
            (Self::TribalChiefdom, _, _) => "Chief",
            (Self::FeudalMonarchy, TitleTier::Empire, false) => "Emperor",
            (Self::FeudalMonarchy, TitleTier::Kingdom, false) => "King",
            (Self::FeudalMonarchy, TitleTier::Kingdom, true) => "Vassal King",
            (Self::FeudalMonarchy, TitleTier::Duchy, _) => "Duke",
            (Self::FeudalMonarchy, TitleTier::Barony, _) => "Baron",
            (_, TitleTier::Empire, _) => "Emperor",
        }
    }

    /// Unique realm prefix for each government form and title tier.
    pub const fn tier_prefix(self, tier: TitleTier) -> &'static str {
        match (self, tier) {
            (Self::TribalChiefdom, TitleTier::Barony) => "Chiefdom",
            (Self::TribalChiefdom, TitleTier::Duchy) => "High Chiefdom",
            (Self::TribalChiefdom, TitleTier::Kingdom) => "Confederation",
            (Self::TribalChiefdom, TitleTier::Empire) => "Grand Confederation",

            (Self::FeudalMonarchy, TitleTier::Barony) => "Barony",
            (Self::FeudalMonarchy, TitleTier::Duchy) => "Duchy",
            (Self::FeudalMonarchy, TitleTier::Kingdom) => "Kingdom",
            (Self::FeudalMonarchy, TitleTier::Empire) => "Empire",

            (Self::MaritimeRepublic, TitleTier::Barony) => "Trade Port",
            (Self::MaritimeRepublic, TitleTier::Duchy) => "Merchant League",
            (Self::MaritimeRepublic, TitleTier::Kingdom) => "Maritime Republic",
            (Self::MaritimeRepublic, TitleTier::Empire) => "Thalassocracy",

            (Self::FreeCharteredCity, TitleTier::Barony) => "Free Town",
            (Self::FreeCharteredCity, TitleTier::Duchy) => "Chartered League",
            (Self::FreeCharteredCity, TitleTier::Kingdom) => "Free Republic",
            (Self::FreeCharteredCity, TitleTier::Empire) => "Grand Commonwealth",

            (Self::Theocracy, TitleTier::Barony) => "Parish",
            (Self::Theocracy, TitleTier::Duchy) => "Bishopric",
            (Self::Theocracy, TitleTier::Kingdom) => "Theocracy",
            (Self::Theocracy, TitleTier::Empire) => "Holy Dominion",

            (Self::HighlandClan, TitleTier::Barony) => "Clan Hold",
            (Self::HighlandClan, TitleTier::Duchy) => "High Clan",
            (Self::HighlandClan, TitleTier::Kingdom) => "Clan Union",
            (Self::HighlandClan, TitleTier::Empire) => "Great Clan Union",

            (Self::PeasantCommune, TitleTier::Barony) => "Commune",
            (Self::PeasantCommune, TitleTier::Duchy) => "Free Commons",
            (Self::PeasantCommune, TitleTier::Kingdom) => "Commonwealth",
            (Self::PeasantCommune, TitleTier::Empire) => "Grand Commune",

            (Self::SteppeKhanate, TitleTier::Barony) => "Horde Camp",
            (Self::SteppeKhanate, TitleTier::Duchy) => "Ulus",
            (Self::SteppeKhanate, TitleTier::Kingdom) => "Khanate",
            (Self::SteppeKhanate, TitleTier::Empire) => "Khaganate",
        }
    }
}

#[derive(Copy, Clone, Eq, PartialEq, Debug, Serialize, Deserialize)]
pub enum SuccessionLaw {
    Primogeniture,
    Partition,
    FeudalElective,
    Tanistry,
}

impl SuccessionLaw {
    pub fn label(self) -> &'static str {
        match self {
            Self::Primogeniture => "Primogeniture",
            Self::Partition => "Partition",
            Self::FeudalElective => "Elective",
            Self::Tanistry => "Tanistry",
        }
    }
}

#[derive(Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Debug, Serialize, Deserialize)]
pub enum AuthorityLevel {
    Low,
    Medium,
    High,
}

impl AuthorityLevel {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Low => "Low",
            Self::Medium => "Medium",
            Self::High => "High",
        }
    }
}

#[derive(Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Debug, Serialize, Deserialize)]
pub enum ObligationLevel {
    Low,
    Normal,
    High,
}

impl ObligationLevel {
    pub fn label(self) -> &'static str {
        match self {
            Self::Low => "Low",
            Self::Normal => "Normal",
            Self::High => "High",
        }
    }

    pub fn levy_share_bp(self) -> u32 {
        match self {
            Self::Low => 4_000,
            Self::Normal => 6_500,
            Self::High => 9_000,
        }
    }

    pub fn tax_mult_bp(self) -> u32 {
        match self {
            Self::Low => 7_000,
            Self::Normal => 10_000,
            Self::High => 13_500,
        }
    }
}

#[derive(Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash, Debug, Serialize, Deserialize)]
pub enum SpecialRight {
    GuaranteedCouncilSeat,
    ReligiousProtection,
    CoinageTradeRights,
    TitleRevocationProtection,
}

impl SpecialRight {
    pub const fn label(self) -> &'static str {
        match self {
            Self::GuaranteedCouncilSeat => "Guaranteed Council Seat",
            Self::ReligiousProtection => "Religious Protection",
            Self::CoinageTradeRights => "Coinage & Trade Rights",
            Self::TitleRevocationProtection => "Title Revocation Protection",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FeudalContract {
    pub tax: ObligationLevel,
    pub levy: ObligationLevel,
    pub rights: BTreeSet<SpecialRight>,
}

impl Default for FeudalContract {
    fn default() -> Self {
        Self {
            tax: ObligationLevel::Normal,
            levy: ObligationLevel::Normal,
            rights: BTreeSet::new(),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DeJureDrift {
    pub target_crown: TitleId,
    pub years: u16, // 0..=35
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RegencyState {
    pub regent_id: PersonId,
    pub entrenchment: u8, // 0..=100
    pub embezzled_gold: u32,
}

#[derive(Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash, Debug, Serialize, Deserialize)]
pub enum CouncilSeat {
    Marshal,
    Steward,
    Spymaster,
    CourtChaplain,
    Chancellor,
}

impl CouncilSeat {
    pub const ALL: [CouncilSeat; 5] = [
        Self::Marshal,
        Self::Steward,
        Self::Spymaster,
        Self::CourtChaplain,
        Self::Chancellor,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Marshal => "Marshal",
            Self::Steward => "Steward",
            Self::Spymaster => "Spymaster",
            Self::CourtChaplain => "Court Chaplain",
            Self::Chancellor => "Chancellor",
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct CouncilSeats {
    pub marshal: Option<PersonId>,
    pub steward: Option<PersonId>,
    pub spymaster: Option<PersonId>,
    pub court_chaplain: Option<PersonId>,
    pub chancellor: Option<PersonId>,
}

impl CouncilSeats {
    pub fn get(&self, seat: CouncilSeat) -> Option<PersonId> {
        match seat {
            CouncilSeat::Marshal => self.marshal,
            CouncilSeat::Steward => self.steward,
            CouncilSeat::Spymaster => self.spymaster,
            CouncilSeat::CourtChaplain => self.court_chaplain,
            CouncilSeat::Chancellor => self.chancellor,
        }
    }

    pub fn set(&mut self, seat: CouncilSeat, holder: Option<PersonId>) {
        match seat {
            CouncilSeat::Marshal => self.marshal = holder,
            CouncilSeat::Steward => self.steward = holder,
            CouncilSeat::Spymaster => self.spymaster = holder,
            CouncilSeat::CourtChaplain => self.court_chaplain = holder,
            CouncilSeat::Chancellor => self.chancellor = holder,
        }
    }

    pub fn contains(&self, person: PersonId) -> bool {
        self.marshal == Some(person)
            || self.steward == Some(person)
            || self.spymaster == Some(person)
            || self.court_chaplain == Some(person)
            || self.chancellor == Some(person)
    }

    pub fn remove_person(&mut self, person: PersonId) {
        if self.marshal == Some(person) {
            self.marshal = None;
        }
        if self.steward == Some(person) {
            self.steward = None;
        }
        if self.spymaster == Some(person) {
            self.spymaster = None;
        }
        if self.court_chaplain == Some(person) {
            self.court_chaplain = None;
        }
        if self.chancellor == Some(person) {
            self.chancellor = None;
        }
    }
}

#[derive(Copy, Clone, Eq, PartialEq, Debug, Serialize, Deserialize)]
pub enum WarDirective {
    Auto,
    BesiegeTown(TownId),
    RelieveTown(TownId),
    BlockadePort(TownId),
    DefendCapital,
    LeadHostPersonally,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Title {
    pub id: TitleId,
    pub tier: TitleTier,
    pub name: String,
    pub color_idx: u8,
    pub holder: Option<PersonId>,
    pub de_facto_liege: Option<TitleId>,
    pub de_jure_liege: Option<TitleId>,
    pub town_id: Option<TownId>,
    pub capital_town: Option<TownId>,
    pub government: GovernmentForm,
    pub succession_law: SuccessionLaw,
    pub crown_authority: AuthorityLevel,
    pub tax_law: ObligationLevel,
    pub levy_law: ObligationLevel,
    pub religious_policy_zealous: bool,
    pub vassal_contract: Option<FeudalContract>,
    pub de_jure_drift: Option<DeJureDrift>,
    pub tenure_years_under_liege: u16,
    pub crushed_rebellion_until_year: Option<u32>,
    pub fealty_sworn_year: Option<u32>,
    pub golden_age_years: u16,
    pub de_jure_cemented: bool,
    pub legitimacy: u8, // 0..=100
    pub administrative_decadence: u8, // 0..=100
    pub regent: Option<RegencyState>,
    pub council: CouncilSeats,
    pub war_directive: WarDirective,
    pub created_year: u32,
    pub dissolved_year: Option<u32>,
    pub founder_name: String,
    pub peak_towns: u16,
    pub peak_tier: TitleTier,
    pub fall_cause: Option<String>,
    #[serde(default)]
    pub rally_cooldown_days: u16,
    #[serde(default)]
    pub last_law_change_year: u32,
    #[serde(default)]
    pub threat: u8,
    #[serde(default)]
    pub herd_strength: u16,
    #[serde(default = "default_obedience")]
    pub vassal_obedience: u8,
}

fn default_obedience() -> u8 {
    75
}

#[derive(Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash, Debug, Serialize, Deserialize)]
pub enum FactionKind {
    Independence,
    Claimant,
    LibertyCharter,
    RegencyCoup,
}

impl FactionKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Independence => "Independence League",
            Self::Claimant => "Claimant Faction",
            Self::LibertyCharter => "Liberty Charter League",
            Self::RegencyCoup => "Regency Coup",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Faction {
    pub id: FactionId,
    pub name: String,
    pub target_realm: TitleId,
    pub kind: FactionKind,
    pub leader_id: PersonId,
    pub claimant_id: Option<PersonId>,
    /// Vassal Barony/Duchy titles in this faction (each vassal in AT MOST ONE faction!).
    pub member_titles: BTreeSet<TitleId>,
    pub discontent: u8, // 0..=100
    pub power_pct_of_crown: u16,
    pub created_year: u32,
    pub active: bool,
}

#[derive(Copy, Clone, Eq, PartialEq, Debug, Serialize, Deserialize)]
pub enum PactKind {
    Alliance,
    NonAggression,
    DefensivePact,
    TradeCharter,
    Federation,
}

impl PactKind {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Alliance => "Alliance",
            Self::NonAggression => "Non-Aggression Pact",
            Self::DefensivePact => "Defensive Pact",
            Self::TradeCharter => "Trade Charter",
            Self::Federation => "Federation",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DiplomaticPact {
    pub id: PactId,
    pub kind: PactKind,
    pub realm_a: TitleId,
    pub realm_b: TitleId,
    pub created_year: u32,
}

#[derive(Copy, Clone, Eq, PartialEq, Debug, Serialize, Deserialize)]
pub enum GuildKind {
    Merchants,
    SmithsAndMasons,
    WeaversAndArtisans,
    Shipwrights,
}

impl GuildKind {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Merchants => "Merchants",
            Self::SmithsAndMasons => "Smiths & Masons",
            Self::WeaversAndArtisans => "Weavers & Artisans",
            Self::Shipwrights => "Shipwrights",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Guild {
    pub id: GuildId,
    pub name: String,
    pub kind: GuildKind,
    pub guildmaster: Option<PersonId>,
    pub chapters: BTreeSet<TownId>,
    pub members: BTreeSet<PersonId>,
    pub treasury: u32,
    pub power: u8, // 0..=100
    pub striking_towns: BTreeSet<TownId>,
}

#[derive(Copy, Clone, Eq, PartialEq, Debug, Serialize, Deserialize)]
pub enum OrderKind {
    MonasticScholars,
    HolyKnights,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct HolyOrder {
    pub id: OrderId,
    pub name: String,
    pub kind: OrderKind,
    pub faith_id: FaithId,
    pub grandmaster: Option<PersonId>,
    pub commandery_town: TownId,
    pub members: BTreeSet<PersonId>,
    pub troops: u16,
    pub treasury: u32,
}

#[derive(Copy, Clone, Eq, PartialEq, Debug, Serialize, Deserialize)]
pub enum CampKind {
    MercenaryCompany,
    AdventurerBand,
    OutlawBand,
}

#[derive(Copy, Clone, Eq, PartialEq, Debug, Serialize, Deserialize)]
pub enum ContractKind {
    MilitaryHire(WarId),
    CaravanEscort(TownId),
    BanditHunt(CampId),
    ConquestAdventure(TownId),
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LandlessCamp {
    pub id: CampId,
    pub name: String,
    pub kind: CampKind,
    pub leader_id: PersonId,
    pub members: Vec<PersonId>,
    pub tile: (u16, u16),
    pub target_tile: (u16, u16),
    pub treasury: u32,
    pub rations_days: u16,
    pub hired_by: Option<TitleId>,
    pub unpaid_seasons: u8,
    pub active_contract: Option<ContractKind>,
    pub active: bool,
}

// ============================================================================
// 5. People, Mutually Exclusive Roles & Activities, 16-Axis Mind, Intrigue,
//    Dynasties, Cultures & Faiths
// ============================================================================

#[derive(Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash, Debug, Serialize, Deserialize)]
pub enum Gender {
    Male,
    Female,
}

#[derive(Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash, Debug, Serialize, Deserialize)]
pub enum CraftKind {
    Blacksmith,
    MasonBuilder,
    Merchant,
    Weaver,
    Miller,
    PotterKiln,
    Apothecary,
    Tavernkeep,
    Shipwright,
    Scholar,
}

impl CraftKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Blacksmith => "Smith",
            Self::MasonBuilder => "Builder",
            Self::Merchant => "Trader",
            Self::Weaver => "Weaver",
            Self::Miller => "Miller",
            Self::PotterKiln => "Potter",
            Self::Apothecary => "Healer",
            Self::Tavernkeep => "Innkeeper",
            Self::Shipwright => "Shipwright",
            Self::Scholar => "Scholar",
        }
    }
}

#[derive(Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash, Debug, Serialize, Deserialize)]
pub enum BurgherRank {
    Apprentice,
    Journeyman,
    Master,
    Guildmaster,
    Patrician,
}

impl BurgherRank {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Apprentice => "Apprentice",
            Self::Journeyman => "Journeyman",
            Self::Master => "Master",
            Self::Guildmaster => "Guildmaster",
            Self::Patrician => "Patrician",
        }
    }
}

#[derive(Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash, Debug, Serialize, Deserialize)]
pub enum CommonerWork {
    FreeholderFarmer,
    TenantFarmer,
    Woodcutter,
    Miner,
    Fisher,
    Shepherd,
    Watchman,
    Sailor,
    Laborer,
}

impl CommonerWork {
    pub const fn label(self) -> &'static str {
        match self {
            Self::FreeholderFarmer => "Freeholder Farmer",
            Self::TenantFarmer => "Tenant Farmer",
            Self::Woodcutter => "Woodcutter",
            Self::Miner => "Miner",
            Self::Fisher => "Fisher",
            Self::Shepherd => "Shepherd",
            Self::Watchman => "Watchman",
            Self::Sailor => "Sailor",
            Self::Laborer => "Laborer",
        }
    }
}

#[derive(Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash, Debug, Serialize, Deserialize)]
pub enum OutcastKind {
    Exile,
    Adventurer,
    Mercenary,
    Outlaw,
    Corsair,
    WanderingBard,
}

impl OutcastKind {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Exile => "Exile",
            Self::Adventurer => "Adventurer",
            Self::Mercenary => "Mercenary",
            Self::Outlaw => "Outlaw",
            Self::Corsair => "Corsair",
            Self::WanderingBard => "Wandering Bard",
        }
    }
}

/// Canonical mutually exclusive Social Role (impossible for Ruler/Clergy/Noble to do tenant labor!).
#[derive(Copy, Clone, Eq, PartialEq, Debug, Serialize, Deserialize)]
pub enum SocialRole {
    Child,
    Ruler { primary_title: TitleId },
    Clergy { faith: FaithId, is_head: bool },
    LandedNoble { house: HouseId },
    Burgher { craft: CraftKind, rank: BurgherRank },
    Commoner { work: CommonerWork },
    ImpoverishedGentry { house: HouseId },
    Outcast { kind: OutcastKind },
}

impl SocialRole {
    pub fn is_exempt_from_menial_labor(self) -> bool {
        matches!(
            self,
            Self::Ruler { .. } | Self::Clergy { .. } | Self::LandedNoble { .. }
        )
    }
}

#[derive(Copy, Clone, Eq, PartialEq, Debug, Serialize, Deserialize)]
pub enum TownTask {
    Sleeping,
    Working(BuildingId),
    Governing,
    InspectingEstate(BuildingId),
    TrainingAtArms,
    Studying,
    Feasting,
    Preaching,
    Socializing,
    Foraging,
    Playing,
    Exploring,
    ChoppingWood,
    Hauling,
    Fishing,
    Patrolling,
    Inspecting,
    Trading,
    Idle,
}

impl TownTask {
    /// Crisp human-readable phrase for tooltips and Character Inspector.
    pub const fn describe(&self) -> &'static str {
        match self {
            Self::Sleeping => "Resting indoors",
            Self::Working(_) => "Working a building",
            Self::Governing => "Governing the realm",
            Self::InspectingEstate(_) => "Inspecting estate holdings",
            Self::TrainingAtArms => "Training at arms",
            Self::Studying => "Studying lore and scrolls",
            Self::Feasting => "Feasting at the hall",
            Self::Preaching => "Preaching to the faithful",
            Self::Socializing => "Socializing at the hearth",
            Self::Foraging => "Foraging the wilds",
            Self::Playing => "Playing around camp",
            Self::Exploring => "Scouting the surrounding lands",
            Self::ChoppingWood => "Chopping timber",
            Self::Hauling => "Hauling supplies",
            Self::Fishing => "Fishing nearby waters",
            Self::Patrolling => "Patrolling the perimeter",
            Self::Inspecting => "Inspecting local works",
            Self::Trading => "Trading at the market",
            Self::Idle => "Lingering about town",
        }
    }
}

#[derive(Copy, Clone, Eq, PartialEq, Debug, Serialize, Deserialize)]
pub enum FieldMissionKind {
    LandExplore,
    SeaExplore,
    SettlerExpedition,
    TradeCaravan,
    DiplomaticEnvoy,
    MythicDelve(SiteId),
    RuinDelve(RuinId),
    Pilgrimage(TownId),
    Tournament(TownId),
    RefugeeFlight(TownId),
    ExileRefuge(TownId),
    CampMarch(CampId),
    EconomicMigrant,
    RefugeeExodus,
}

#[derive(Clone, Eq, PartialEq, Debug, Serialize, Deserialize)]
pub struct FieldMission {
    pub kind: FieldMissionKind,
    pub origin_town: TownId,
    pub target_tile: (u16, u16),
    pub rations_days: u16,
    pub camped_tonight: bool,
    pub sponsor_id: Option<PersonId>, // Noble/Ruler patron sponsoring a delve
    #[serde(default)]
    pub returning_home: bool,
    #[serde(default)]
    pub path: Vec<(u16, u16)>,
    #[serde(default)]
    pub discovered_towns: Vec<TownId>,
    #[serde(default)]
    pub pending_proposal: Option<PactKind>,
    #[serde(default)]
    pub target_realm: Option<TitleId>,
}

#[derive(Copy, Clone, Eq, PartialEq, Debug)]
pub enum InhabitGateAction {
    Migrate,
    LeadSettlers,
    TradeTrip,
    SendEnvoy,
    WarAndPeace,
    VassalCharter,
    JoinFaction,
    RivalAction,
    Enlist,
    Delve,
    WarDirective,
    CultureHybrid,
    FoundColony,
}

#[derive(Copy, Clone, Eq, PartialEq, Debug, Serialize, Deserialize)]
pub enum DeathCause {
    OldAge,
    Battle,
    SiegeStarvation,
    Plague,
    Execution,
    MurderPlot,
    Duel,
    DelveHazard,
    Shipwreck,
    WinterExposure,
    ChildbirthOrFever,
    Starvation,
    Dehydration,
}

impl DeathCause {
    pub fn label(self) -> &'static str {
        match self {
            Self::OldAge => "died of old age",
            Self::Battle => "fell in battle",
            Self::SiegeStarvation => "starved during a siege",
            Self::Plague => "succumbed to plague",
            Self::Execution => "was executed",
            Self::MurderPlot => "died under suspicious circumstances",
            Self::Duel => "fell in a duel",
            Self::DelveHazard => "perished delving a ruin",
            Self::Shipwreck => "was lost at sea",
            Self::WinterExposure => "froze in the wilderness",
            Self::ChildbirthOrFever => "died of fever",
            Self::Starvation => "starved to death",
            Self::Dehydration => "died of dehydration",
        }
    }
}

/// Canonical mutually exclusive Activity & Location State Machine.
#[derive(Clone, Eq, PartialEq, Debug, Serialize, Deserialize)]
pub enum ActivityMode {
    InTown { task: TownTask },
    InFieldMission { mission: FieldMission },
    InArmy { army_id: ArmyId },
    AtSea { ship_id: ShipId },
    WildernessExile { banished_from: TownId, camp_tile: (u16, u16) },
    Imprisoned { captor_town: TownId, captor_realm: TitleId, since_day: u32, ransom_gold: u32 },
    Dead { year: u32, season: Season, cause: DeathCause },
}

#[derive(Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash, Debug, Serialize, Deserialize)]
pub enum Trait {
    Brave,
    Cautious,
    Compassionate,
    Cruel,
    Zealous,
    Cynical,
    Generous,
    Greedy,
    Just,
    Arbitrary,
    Ambitious,
    Content,
    Honest,
    Deceitful,
    Gregarious,
    Shy,
    Wrathful,
    Patient,
    Diligent,
    Lazy,
}

impl Trait {
    pub fn label(self) -> &'static str {
        match self {
            Self::Brave => "Brave",
            Self::Cautious => "Cautious",
            Self::Compassionate => "Compassionate",
            Self::Cruel => "Cruel",
            Self::Zealous => "Zealous",
            Self::Cynical => "Cynical",
            Self::Generous => "Generous",
            Self::Greedy => "Greedy",
            Self::Just => "Just",
            Self::Arbitrary => "Arbitrary",
            Self::Ambitious => "Ambitious",
            Self::Content => "Content",
            Self::Honest => "Honest",
            Self::Deceitful => "Deceitful",
            Self::Gregarious => "Gregarious",
            Self::Shy => "Shy",
            Self::Wrathful => "Wrathful",
            Self::Patient => "Patient",
            Self::Diligent => "Diligent",
            Self::Lazy => "Lazy",
        }
    }
}

#[derive(Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash, Debug, Serialize, Deserialize)]
pub enum CopingTrait {
    Drunkard,
    Reclusive,
    Flagellant,
    Confidant,
}

impl CopingTrait {
    pub fn label(self) -> &'static str {
        match self {
            Self::Drunkard => "Drunkard",
            Self::Reclusive => "Reclusive",
            Self::Flagellant => "Flagellant",
            Self::Confidant => "Confidant",
        }
    }
}

/// 8 bipolar axes (= 16 poles) in `-100..=100` driving macro AI and Stress math.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
pub struct MindAxes {
    pub brave_vs_cautious: i8,       // +Brave / -Cautious
    pub compassionate_vs_cruel: i8,  // +Compassionate / -Cruel
    pub zealous_vs_cynical: i8,      // +Zealous / -Cynical
    pub generous_vs_greedy: i8,      // +Generous / -Greedy
    pub just_vs_arbitrary: i8,       // +Just / -Arbitrary
    pub ambitious_vs_content: i8,    // +Ambitious / -Content
    pub honest_vs_deceitful: i8,     // +Honest / -Deceitful
    pub gregarious_vs_shy: i8,       // +Gregarious / -Shy
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
pub struct Skills {
    pub combat: u8,       // 0..=100
    pub leadership: u8,   // 0..=100
    pub diplomacy: u8,    // 0..=100
    pub intrigue: u8,     // 0..=100
    pub scholarship: u8,  // 0..=100
    pub trading: u8,      // 0..=100
    pub farming: u8,      // 0..=100
    pub crafting: u8,     // 0..=100
    pub foraging: u8,     // 0..=100
    pub exploration: u8,  // 0..=100
}

impl Skills {
    pub fn tier_label(score: u8) -> &'static str {
        match score {
            0..=34 => "Novice",
            35..=69 => "Adept",
            _ => "Master",
        }
    }
}

#[derive(Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash, Debug, Serialize, Deserialize)]
pub enum RelationshipKind {
    Friend,
    BestFriend,
    Rival,
    Nemesis,
    Lover,
    Mentor,
    Apprentice,
    Ward,
    Hostage,
    SwornVengeance,
}

impl RelationshipKind {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Friend => "Friend",
            Self::BestFriend => "Best Friend",
            Self::Rival => "Rival",
            Self::Nemesis => "Nemesis",
            Self::Lover => "Lover",
            Self::Mentor => "Mentor",
            Self::Apprentice => "Apprentice",
            Self::Ward => "Ward",
            Self::Hostage => "Diplomatic Hostage",
            Self::SwornVengeance => "Sworn Vengeance",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct OpinionModifier {
    pub label: String,
    pub value: i16,
    pub expires_year: Option<u32>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct OpinionBreakdown {
    pub total: i16, // -100..=100
    pub relation: Option<RelationshipKind>,
    pub modifiers: Vec<OpinionModifier>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Memory {
    pub year: u32,
    pub season: Season,
    pub key: String, // Deduplication key (prevents duplicate "Mourned my sister" rows!)
    pub text: String,
    pub other_person: Option<PersonId>,
}

#[derive(Copy, Clone, Eq, PartialEq, Debug, Serialize, Deserialize)]
pub enum DailyOrder {
    WorkFocus,
    TrainCraft,
    MarketTrade,
    SocializeTavern,
    TendHearth,
    RestRecover,
}

#[derive(Copy, Clone, Eq, PartialEq, Debug, Serialize, Deserialize)]
pub enum LifePathKind {
    CraftAndMerchant,
    SwordAndAdventurer,
    Shadow,
    Faith,
}

impl LifePathKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::CraftAndMerchant => "The Craft and Merchant Path",
            Self::SwordAndAdventurer => "The Sword and Adventurer Path",
            Self::Shadow => "The Shadow Path",
            Self::Faith => "The Faith Path",
        }
    }

    /// Always 5 canonical steps (`1..=5`), guaranteeing Dilemma Card & Character Sheet never disagree!
    pub fn step_objective(self, step: u8) -> &'static str {
        match (self, step) {
            (Self::CraftAndMerchant, 1) => "Become an Apprentice or Master a Craft",
            (Self::CraftAndMerchant, 2) => "Own a Workshop or Ship",
            (Self::CraftAndMerchant, 3) => "Profit from a Scarce Trade Good",
            (Self::CraftAndMerchant, 4) => "Become Guildmaster",
            (Self::CraftAndMerchant, _) => "Buy a Mayor's Charter or Earn Ennoblement",
            (Self::SwordAndAdventurer, 1) => "Join Town Watch or Mercenary Band",
            (Self::SwordAndAdventurer, 2) => "Win a Battle or Honour Duel",
            (Self::SwordAndAdventurer, 3) => "Lead an Adventurer or Mercenary Band",
            (Self::SwordAndAdventurer, 4) => "Earn Knighthood",
            (Self::SwordAndAdventurer, _) => "Seize a Frontier Holding or Claim",
            (Self::Shadow, 1) => "Uncover a Local Secret",
            (Self::Shadow, 2) => "Blackmail a Notable for a Hook",
            (Self::Shadow, 3) => "Recruit Agents into a Scheme",
            (Self::Shadow, 4) => "Blackmail a Councillor or Ruler",
            (Self::Shadow, _) => "Orchestrate a Palace Coup or Uprising",
            (Self::Faith, 1) => "Serve as Pilgrim or Novice",
            (Self::Faith, 2) => "Tend a Plague or Witness a Miracle",
            (Self::Faith, 3) => "Join or Found a Monastic Order or Heresy",
            (Self::Faith, 4) => "Convert a Town or Noble House",
            (Self::Faith, _) => "Become High Priest or Reform the Faith",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LifePathProgress {
    pub kind: LifePathKind,
    pub step: u8, // 1..=LIFE_PATH_TOTAL_STEPS (5)
    pub completed: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TitleClaim {
    pub title_id: TitleId,
    pub strong: bool, // true = Strong (pressed), false = Weak (unpressed)
    pub acquired_year: u32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CharacterAppearance {
    pub skin_tone_idx: u8,
    pub hair_color_idx: u8,
    pub hair_style_idx: u8,
    pub tunic_color_idx: u8,
}

#[derive(Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash, Debug, Default, Serialize, Deserialize)]
pub enum CarryKind {
    #[default]
    None,
    Timber,
    Stone,
    Grain,
    Scroll,
    Torch,
}

/// Ephemeral 1x–5x visual-only kinematics for a living villager (`#[serde(skip)]` — never saved or hashed).
#[derive(Clone, Debug, Default)]
pub struct PersonVisState {
    pub x: f32,
    pub y: f32,
    pub initialized: bool,
    pub pause_secs: f32,
    pub facing_left: bool,
    pub bob_phase: f32,
    pub lane_ox: f32,
    pub lane_oy: f32,
    pub waypoints: Vec<(f32, f32)>,
    pub chat_timer: f32,
    pub step_cooldown: f32,
    pub vis_goal: Option<(u16, u16)>,
    pub last_auth_tile: (u16, u16),
}

#[derive(Clone, Debug, Default)]
pub struct DeerVisState {
    pub x: f32,
    pub y: f32,
    pub target_x: f32,
    pub target_y: f32,
    pub pause_secs: f32,
    pub initialized: bool,
    pub fleeing: bool,
    pub bob_phase: f32,
}

#[derive(Clone, Debug)]
pub struct PastureAnimal {
    pub building_id: BuildingId,
    pub x: f32,
    pub y: f32,
    pub home_x: f32,
    pub home_y: f32,
    pub target_x: f32,
    pub target_y: f32,
    pub pause_secs: f32,
    pub is_cow: bool,
    pub facing_left: bool,
}

#[derive(Clone, Debug)]
pub struct WildPredator {
    pub x: f32,
    pub y: f32,
    pub target_x: f32,
    pub target_y: f32,
    pub pause_secs: f32,
    pub home_x: u16,
    pub home_y: u16,
    pub facing_left: bool,
}

#[derive(Clone, Debug)]
pub struct SoaringBird {
    pub x: f32,
    pub y: f32,
    pub vx: f32,
    pub vy: f32,
    pub flap_phase: f32,
}

#[derive(Clone, Debug)]
pub struct SmokePuff {
    pub x: f32,
    pub y: f32,
    pub age: f32,
    pub max_age: f32,
    pub drift_x: f32,
    pub warm: bool,
}

#[derive(Clone, Debug)]
pub struct WaterRipple {
    pub x: f32,
    pub y: f32,
    pub age: f32,
    pub max_age: f32,
}

/// Ephemeral ambient wildlife & atmospheric FX (`#[serde(skip)]`, zero `SimRng` mutation).
#[derive(Clone, Debug, Default)]
pub struct AmbientWorldLife {
    pub initialized: bool,
    pub time_secs: f32,
    pub livestock: Vec<PastureAnimal>,
    pub predators: Vec<WildPredator>,
    pub birds: Vec<SoaringBird>,
    pub smoke_puffs: Vec<SmokePuff>,
    pub water_ripples: Vec<WaterRipple>,
    pub smoke_spawn_accum: f32,
    pub ripple_spawn_accum: f32,
    pub last_pasture_count: usize,
}

fn default_company_need() -> u8 {
    75
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Person {
    pub id: PersonId,
    pub first_name: String,
    pub house_id: HouseId,
    pub gender: Gender,
    pub birth_year: u32,
    pub age: u16,
    pub alive: bool,
    pub appearance: CharacterAppearance,

    pub home_town: TownId,
    #[serde(default)]
    pub visited_towns: BTreeSet<TownId>,
    pub tile: (u16, u16),
    #[serde(default)]
    pub prev_tile: (u16, u16),
    #[serde(default)]
    pub walk_target: Option<(u16, u16)>,
    #[serde(default)]
    pub walk_path: Vec<(u16, u16)>,
    #[serde(default)]
    pub carrying: CarryKind,
    #[serde(skip)]
    pub vis: PersonVisState,
    pub culture_id: CultureId,
    pub faith_id: Option<FaithId>,

    pub role: SocialRole,
    #[serde(default)]
    pub workplace: Option<BuildingId>,
    pub occupation_locked: bool, // TRUE for inhabited character
    pub daily_order: DailyOrder,
    pub activity: ActivityMode,

    // Vitals & Inner Mind
    pub health: u8,       // 0..=100
    pub hunger: u8,       // 0..=100 (100 = full)
    pub thirst: u8,       // 0..=100 (100 = hydrated)
    pub energy: u8,       // 0..=100 (100 = rested)
    #[serde(default = "default_company_need")]
    pub company: u8,      // 0..=100 (100 = socialized)
    pub stress: u8,       // 0..=100
    pub mind: MindAxes,
    pub traits: Vec<Trait>, // 2..=3 traits
    pub coping_traits: Vec<CopingTrait>, // max 2
    pub skills: Skills,
    pub wealth: u32,
    pub prestige: i32,
    pub gold_debt: u32,

    // Family & Generational Ties
    pub father: Option<PersonId>,
    pub mother: Option<PersonId>,
    pub spouse: Option<PersonId>,
    pub betrothal: Option<BetrothalId>,
    pub children: Vec<PersonId>,
    pub guardian: Option<PersonId>,    // Ward/Hostage/Apprentice mentor (age 8..15)
    pub wards: Vec<PersonId>,
    pub is_diplomatic_hostage_of: Option<TitleId>,
    pub is_bastard: bool,
    pub is_knight: bool,
    pub traitor_revocation_cause: bool,
    pub exiled_from: Option<TownId>,
    pub child_of_prophecy: bool,
    pub blessed_until_year: Option<u32>,
    pub plague_immune: BTreeSet<PlagueId>,
    pub bloodline: Option<BloodlineId>,

    // Relations, Intrigue, Property, Heirlooms & Paths
    pub relations: BTreeMap<PersonId, RelationshipKind>,
    pub opinion_modifiers: BTreeMap<PersonId, Vec<OpinionModifier>>,
    pub claims: Vec<TitleClaim>,
    pub owned_properties: Vec<PropertyId>,
    pub home_property: Option<PropertyId>,
    pub artifacts: Vec<ArtifactId>,
    pub life_path: Option<LifePathProgress>,
    pub ambition: Option<String>,
    pub ambition_progress: u8,
    pub memories: Vec<Memory>, // Deduplicated by Memory::key
    pub epitaph: Option<String>,
    pub cooldowns: BTreeMap<String, u32>, // action_key -> expires_total_day
    #[serde(default)]
    pub memory_bank: Option<NotableMemoryBank>,
    #[serde(default)]
    pub conqueror_until_year: Option<u32>,
    #[serde(default)]
    pub immune_strains_mask: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Betrothal {
    pub id: BetrothalId,
    pub person_a: PersonId,
    pub person_b: PersonId,
    pub arranged_year: u32,
    pub pact_id: Option<PactId>,
}

#[derive(Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash, Debug, Serialize, Deserialize)]
pub enum SecretKind {
    Murderer,
    SecretHeretic,
    Embezzler,
    ForbiddenLover,
    BastardParentage,
    TreasonousConspirator,
}

impl SecretKind {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Murderer => "Murderer",
            Self::SecretHeretic => "Secret Heretic",
            Self::Embezzler => "Embezzler",
            Self::ForbiddenLover => "Forbidden Lover",
            Self::BastardParentage => "Bastard Parentage",
            Self::TreasonousConspirator => "Treasonous Conspirator",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Secret {
    pub id: SecretId,
    pub kind: SecretKind,
    pub owner_id: PersonId,
    pub related_person: Option<PersonId>,
    pub summary: String,
    pub known_by: BTreeSet<PersonId>,
    pub exposed: bool,
    pub created_year: u32,
}

#[derive(Copy, Clone, Eq, PartialEq, Debug, Serialize, Deserialize)]
pub enum HookStrength {
    Weak,
    Strong,
}

impl HookStrength {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Weak => "Weak",
            Self::Strong => "Strong",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Hook {
    pub id: HookId,
    pub holder_id: PersonId,
    pub target_id: PersonId,
    pub strength: HookStrength,
    pub reason: String,
    pub secret_id: Option<SecretId>,
    pub created_year: u32,
    pub expires_year: Option<u32>,
    pub spent: bool,
}

#[derive(Copy, Clone, Eq, PartialEq, Debug, Serialize, Deserialize)]
pub enum SchemeKind {
    Murder,
    Abduct,
    FabricateClaim,
    PalaceCoup,
    StealArtifact,
    LongSway,
    Befriend,
    Seduce,
}

impl SchemeKind {
    pub fn is_hostile(self) -> bool {
        matches!(
            self,
            Self::Murder | Self::Abduct | Self::FabricateClaim | Self::PalaceCoup | Self::StealArtifact
        )
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Murder => "Murder Plot",
            Self::Abduct => "Abduction Plot",
            Self::FabricateClaim => "Fabricate Claim",
            Self::PalaceCoup => "Palace Coup",
            Self::StealArtifact => "Steal Artifact",
            Self::LongSway => "Sway Scheme",
            Self::Befriend => "Befriend Scheme",
            Self::Seduce => "Seduce Scheme",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Scheme {
    pub id: SchemeId,
    pub kind: SchemeKind,
    pub owner_id: PersonId,
    pub target_id: PersonId,
    pub agents: BTreeSet<PersonId>,
    pub progress: u8,       // 0..=100
    pub success_chance: u8, // 5..=95
    pub secrecy: u8,        // 0..=100
    pub started_year: u32,
    pub mid_dilemma_fired: bool,
    pub active: bool,
    #[serde(default)]
    pub origin_chronicle_id: Option<ChronicleId>,
}

#[derive(Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash, Debug, Serialize, Deserialize)]
pub enum DynasticLegacyTrack {
    HouseOfCoin,
    BloodOfIron,
    WhisperingHouse,
    KeepersOfLore,
}

impl DynasticLegacyTrack {
    pub fn label(self) -> &'static str {
        match self {
            Self::HouseOfCoin => "House of Coin",
            Self::BloodOfIron => "Blood of Iron",
            Self::WhisperingHouse => "Whispering House",
            Self::KeepersOfLore => "Keepers of Lore",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct HouseMemory {
    pub year: u32,
    pub target_house: HouseId,
    pub is_grievance: bool, // true = blood feud grudge, false = sworn oath/alliance
    pub magnitude: i16,
    pub reason: String,
    pub expires_year: u32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct House {
    pub id: HouseId,
    pub name: String,
    pub color_idx: u8,
    pub founder_id: PersonId,
    pub head_id: Option<PersonId>,
    pub parent_house: Option<HouseId>, // Cadet branch link
    pub founded_year: u32,
    pub prestige: i32,
    pub bloodline: Option<BloodlineId>,
    pub legacy_renown: BTreeMap<DynasticLegacyTrack, u32>,
    pub unlocked_legacies: BTreeSet<DynasticLegacyTrack>,
    pub house_memories: Vec<HouseMemory>,
    pub blood_feuds: BTreeSet<HouseId>,
}

#[derive(Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash, Debug, Serialize, Deserialize)]
pub enum BloodlineKind {
    // Blessings
    StarTouched,
    GroveBlessed,
    MiracleBorn,
    BeaconSworn,
    // Curses
    BarrowBlighted,
    ShadowMarked,
    OathCursed,
}

impl BloodlineKind {
    pub fn is_curse(self) -> bool {
        matches!(self, Self::BarrowBlighted | Self::ShadowMarked | Self::OathCursed)
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::StarTouched => "Star-Touched",
            Self::GroveBlessed => "Grove-Blessed",
            Self::MiracleBorn => "Miracle-Born",
            Self::BeaconSworn => "Beacon-Sworn",
            Self::BarrowBlighted => "Barrow-Blighted",
            Self::ShadowMarked => "Shadow-Marked",
            Self::OathCursed => "Oath-Cursed",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Bloodline {
    pub id: BloodlineId,
    pub kind: BloodlineKind,
    pub founder_id: PersonId,
    pub house_id: HouseId,
    pub founded_year: u32,
    pub lifted_year: Option<u32>,
}

#[derive(Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash, Debug, Serialize, Deserialize)]
pub enum CulturalTradition {
    FeudalLevies,
    MaritimeBanking,
    HighlandRaiding,
    SacredLiturgies,
    CharteredGuilds,
    MasterSmithcraft,
    SteppeHorsemanship,
    ScholarlyChronicles,
}

impl CulturalTradition {
    pub const fn are_antagonistic(self, other: Self) -> bool {
        use CulturalTradition::*;
        matches!(
            (self, other),
            (MaritimeBanking, SteppeHorsemanship)
                | (SteppeHorsemanship, MaritimeBanking)
                | (MaritimeBanking, HighlandRaiding)
                | (HighlandRaiding, MaritimeBanking)
                | (SacredLiturgies, HighlandRaiding)
                | (HighlandRaiding, SacredLiturgies)
                | (CharteredGuilds, HighlandRaiding)
                | (HighlandRaiding, CharteredGuilds)
        )
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::FeudalLevies => "duchies, feudal contracts and heavy levies",
            Self::MaritimeBanking => "harbour leagues, sea charts and maritime banking",
            Self::HighlandRaiding => "highland clans, honour duels and swift raids",
            Self::SacredLiturgies => "sacred shrines, pilgrimage roads and pious orders",
            Self::CharteredGuilds => "free charters, craft guilds and market halls",
            Self::MasterSmithcraft => "deep forges, fine mail and masterwork arms",
            Self::SteppeHorsemanship => "open pastures, swift horse hosts and caravan trails",
            Self::ScholarlyChronicles => "libraries, codices and wide scholarship",
        }
    }
}

#[derive(Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash, Debug, Default, Serialize, Deserialize)]
pub struct HeritageId(pub u16);

#[derive(Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash, Debug, Default, Serialize, Deserialize)]
pub enum PhoneticProfile {
    #[default]
    NordicHard,
    LatinateFlow,
    SteppeGuttural,
    CelticMist,
    DesertSibilant,
    RiverineSoft,
}

impl PhoneticProfile {
    pub const ALL: [PhoneticProfile; 6] = [
        Self::NordicHard,
        Self::LatinateFlow,
        Self::SteppeGuttural,
        Self::CelticMist,
        Self::DesertSibilant,
        Self::RiverineSoft,
    ];
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FormerNameRecord {
    pub name: String,
    pub culture_id: Option<CultureId>,
    pub renamed_year: u32,
}

#[derive(Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash, Debug, Default, Serialize, Deserialize)]
pub enum ClothingStyle {
    #[default]
    TunicCloak,
    QuiltedCoat,
    KaftanRobe,
    FurParka,
    TogaSash,
    BrigandineVest,
}

#[derive(Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash, Debug, Default, Serialize, Deserialize)]
pub enum HeadwearStyle {
    #[default]
    None,
    Hood,
    FurCap,
    Turban,
    Circlet,
    KettleHelm,
}

#[derive(Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash, Debug, Default, Serialize, Deserialize)]
pub enum BannerShape {
    #[default]
    Pennant,
    Swallowtail,
    SquareStandard,
    Gonfalon,
    Horsetail,
}

#[derive(Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash, Debug, Default, Serialize, Deserialize)]
pub enum SailStyle {
    #[default]
    Square,
    Lateen,
    Junk,
}

#[derive(Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash, Debug, Default, Serialize, Deserialize)]
pub enum PlazaPropStyle {
    #[default]
    StoneWell,
    Runestone,
    MarketCanopy,
    Fountain,
    FireBrazier,
    Obelisk,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct CultureAesthetics {
    pub clothing: ClothingStyle,
    pub headwear: HeadwearStyle,
    pub banner: BannerShape,
    pub sail: SailStyle,
    pub plaza_prop: PlazaPropStyle,
    pub primary_rgb: [u8; 3],
    pub accent_rgb: [u8; 3],
}

impl Default for CultureAesthetics {
    fn default() -> Self {
        Self {
            clothing: ClothingStyle::TunicCloak,
            headwear: HeadwearStyle::Hood,
            banner: BannerShape::Pennant,
            sail: SailStyle::Square,
            plaza_prop: PlazaPropStyle::StoneWell,
            primary_rgb: [96, 128, 168],
            accent_rgb: [212, 180, 96],
        }
    }
}

#[derive(Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash, Debug, Serialize, Deserialize)]
pub enum CulturalObsession {
    RelicHunting,
    TowerBuilding,
    HorseRacing,
    SilkTrade,
    LawCoding,
    DeepMining,
}

impl CulturalObsession {
    pub const ALL: [CulturalObsession; 6] = [
        Self::RelicHunting,
        Self::TowerBuilding,
        Self::HorseRacing,
        Self::SilkTrade,
        Self::LawCoding,
        Self::DeepMining,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::RelicHunting => "Relic Hunting",
            Self::TowerBuilding => "Tower Building",
            Self::HorseRacing => "Horse Racing",
            Self::SilkTrade => "Silk Trade",
            Self::LawCoding => "Law Coding",
            Self::DeepMining => "Deep Mining",
        }
    }
}

#[derive(Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash, Debug, Default, Serialize, Deserialize)]
pub enum FaithOrganization {
    UnorganizedFolk,
    #[default]
    Organized,
    ReformedSchism,
}

#[derive(Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash, Debug, Serialize, Deserialize)]
pub enum FaithPrecept {
    CharityFirst,
    CrusadingZeal,
    SilentContemplation,
    SacredMerchants,
    AncestorVeneration,
    PuritanAusterity,
}

impl FaithPrecept {
    pub const ALL: [FaithPrecept; 6] = [
        Self::CharityFirst,
        Self::CrusadingZeal,
        Self::SilentContemplation,
        Self::SacredMerchants,
        Self::AncestorVeneration,
        Self::PuritanAusterity,
    ];
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Culture {
    pub id: CultureId,
    pub name: String,
    pub color_idx: u8,
    pub homeland_town: TownId,
    pub parent_cultures: Vec<CultureId>,
    pub traditions: Vec<CulturalTradition>, // STRICT: deduplicated (never repeats!)
    pub way_of_life: WayOfLife,
    pub acceptance: BTreeMap<CultureId, u8>, // 0..=100 whole points
    pub created_year: u32,
    #[serde(default)]
    pub ethos: [i8; 4], // [martial, mercantile, pious, traditional]
    #[serde(default)]
    pub dialect_seed: u16,
    #[serde(default)]
    pub heritage_id: HeritageId,
    #[serde(default)]
    pub formed_year: u32,
    #[serde(default)]
    pub prestige_gravity: u16,
    #[serde(default)]
    pub extinct_year: Option<u32>,
    #[serde(default)]
    pub obsession: Option<CulturalObsession>,
    #[serde(default)]
    pub aesthetics: CultureAesthetics,
    #[serde(default)]
    pub phonetics: PhoneticProfile,
}

#[derive(Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash, Debug, Serialize, Deserialize)]
pub enum Doctrine {
    WarriorClergy,
    SacredHospitality,
    MonasticScholars,
    TitheWealth,
    DivineKingship,
    TolerantSyncretism,
    AsceticVows,
}

impl Doctrine {
    pub fn label(self) -> &'static str {
        match self {
            Self::WarriorClergy => "Warrior Clergy",
            Self::SacredHospitality => "Sacred Hospitality",
            Self::MonasticScholars => "Monastic Scholars",
            Self::TitheWealth => "Tithe Wealth",
            Self::DivineKingship => "Divine Kingship",
            Self::TolerantSyncretism => "Tolerant Syncretism",
            Self::AsceticVows => "Ascetic Vows",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Faith {
    pub id: FaithId,
    pub name: String,
    pub color_idx: u8,
    pub founder_id: Option<PersonId>,
    pub head_of_faith: Option<PersonId>,
    pub holy_site_town: Option<TownId>,
    pub parent_faith: Option<FaithId>,
    pub is_heresy: bool,
    pub is_syncretic: bool,
    pub doctrines: Vec<Doctrine>, // 3 mechanical doctrines
    pub fervor: u8,               // 0..=100
    pub founded_year: u32,
    #[serde(default)]
    pub clerical_decadence: u8,   // 0..=100
    #[serde(default)]
    pub syncretic_with: BTreeSet<FaithId>,
    #[serde(default)]
    pub organization: FaithOrganization,
    #[serde(default)]
    pub formed_year: u32,
    #[serde(default)]
    pub liturgical_language_heritage: Option<HeritageId>,
    #[serde(default)]
    pub precepts: Vec<FaithPrecept>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Relic {
    pub id: RelicId,
    pub name: String,
    pub faith_id: FaithId,
    pub subject_person: Option<PersonId>, // If "Ashes/Bones", subject MUST be dead!
    pub is_remains: bool,
    pub housed_in_town: TownId,
    pub created_year: u32,
}

// ============================================================================
// 6. 41 Technologies & 6 Historical Eras (Year 1 -> Year 1000+)
// ============================================================================

#[derive(Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash, Debug, Serialize, Deserialize)]
pub enum Era {
    Era1 = 1,
    Era2 = 2,
    Era3 = 3,
    Era4 = 4,
    Era5 = 5,
    Era6 = 6,
}

impl Era {
    pub const ALL: [Era; 6] = [
        Self::Era1,
        Self::Era2,
        Self::Era3,
        Self::Era4,
        Self::Era5,
        Self::Era6,
    ];

    #[inline]
    pub const fn era_number(self) -> u8 {
        self as u8
    }

    pub const fn roman(self) -> &'static str {
        match self {
            Self::Era1 => "Era I",
            Self::Era2 => "Era II",
            Self::Era3 => "Era III",
            Self::Era4 => "Era IV",
            Self::Era5 => "Era V",
            Self::Era6 => "Era VI",
        }
    }

    pub const fn title(self) -> &'static str {
        match self {
            Self::Era1 => "Frontier and Timber",
            Self::Era2 => "Feudal Consolidation",
            Self::Era3 => "High Medieval and Guilds",
            Self::Era4 => "Renaissance and Exploration",
            Self::Era5 => "Gunpowder and Absolutism",
            Self::Era6 => "Enlightenment and Grand Empires",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Era1 => "Era I — Frontier & Timber",
            Self::Era2 => "Era II — Feudal Consolidation",
            Self::Era3 => "Era III — High Medieval & Guilds",
            Self::Era4 => "Era IV — Renaissance & Exploration",
            Self::Era5 => "Era V — Gunpowder & Absolutism",
            Self::Era6 => "Era VI — Enlightenment & Grand Empires",
        }
    }

    pub const fn target_year_hint(self) -> &'static str {
        match self {
            Self::Era1 => "~Y1–50",
            Self::Era2 => "~Y50–130",
            Self::Era3 => "~Y130–230",
            Self::Era4 => "~Y230–360",
            Self::Era5 => "~Y360–520",
            Self::Era6 => "~Y520–1000+",
        }
    }

    pub const fn next(self) -> Option<Self> {
        match self {
            Self::Era1 => Some(Self::Era2),
            Self::Era2 => Some(Self::Era3),
            Self::Era3 => Some(Self::Era4),
            Self::Era4 => Some(Self::Era5),
            Self::Era5 => Some(Self::Era6),
            Self::Era6 => None,
        }
    }
}

#[derive(Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash, Debug, Serialize, Deserialize)]
pub enum TechId {
    // Era I (7)
    Agriculture,
    AnimalHusbandry,
    Pottery,
    Carpentry,
    Herbalism,
    Sailing,
    Palisades,
    // Era II (7)
    LegalCodes,
    Metallurgy,
    Masonry,
    Writing,
    CropRotation,
    Shipbuilding,
    Milling,
    // Era III (7)
    GuildCharters,
    Coinage,
    Cartography,
    Mathematics,
    Siegecraft,
    FeudalHeraldry,
    Quarantine,
    // Era IV (6)
    SteelArms,
    Engineering,
    OceanNavigation,
    GrandArchitecture,
    BankingCredit,
    PrintingLore,
    // Era V (7) — Gunpowder & Absolutism
    Blackpowder,
    PikeAndShot,
    StarFortifications,
    Galleons,
    CharteredCompanies,
    Universities,
    Parliamentarism,
    // Era VI (7) — Enlightenment & Grand Empires
    FieldArtillery,
    StandingRegiments,
    Broadsheets,
    PublicHospitals,
    GrandCanals,
    Constitutionalism,
    EnlightenmentThought,
    // Wave 6 Regional, Maritime, Economic & Statecraft Expansion (15 -> 56 total!)
    TerraceFarming,
    StirrupsAndCompositeBows,
    ClinkerLongships,
    DeepShaftMining,
    CanalLocksAndDikes,
    CharcoalCoppicing,
    SaltPreservation,
    DoubleEntryBookkeeping,
    RoyalPostalRelays,
    QuarantineLazarettos,
    StarFortresses,
    Manufactories,
    DiplomaticCiphers,
    LettersOfMarque,
    PublicPamphlets,
}

#[derive(Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash, Debug, Serialize, Deserialize)]
pub enum TechOriginGate {
    Any,
    Highland,
    Steppe,
    Coastal,
    Forest,
    Floodplain,
    SaltOrTrade,
}

impl TechId {
    pub const ALL: [TechId; 56] = [
        Self::Agriculture,
        Self::AnimalHusbandry,
        Self::Pottery,
        Self::Carpentry,
        Self::Herbalism,
        Self::Sailing,
        Self::Palisades,
        Self::LegalCodes,
        Self::Metallurgy,
        Self::Masonry,
        Self::Writing,
        Self::CropRotation,
        Self::Shipbuilding,
        Self::Milling,
        Self::GuildCharters,
        Self::Coinage,
        Self::Cartography,
        Self::Mathematics,
        Self::Siegecraft,
        Self::FeudalHeraldry,
        Self::Quarantine,
        Self::SteelArms,
        Self::Engineering,
        Self::OceanNavigation,
        Self::GrandArchitecture,
        Self::BankingCredit,
        Self::PrintingLore,
        Self::Blackpowder,
        Self::PikeAndShot,
        Self::StarFortifications,
        Self::Galleons,
        Self::CharteredCompanies,
        Self::Universities,
        Self::Parliamentarism,
        Self::FieldArtillery,
        Self::StandingRegiments,
        Self::Broadsheets,
        Self::PublicHospitals,
        Self::GrandCanals,
        Self::Constitutionalism,
        Self::EnlightenmentThought,
        Self::TerraceFarming,
        Self::StirrupsAndCompositeBows,
        Self::ClinkerLongships,
        Self::DeepShaftMining,
        Self::CanalLocksAndDikes,
        Self::CharcoalCoppicing,
        Self::SaltPreservation,
        Self::DoubleEntryBookkeeping,
        Self::RoyalPostalRelays,
        Self::QuarantineLazarettos,
        Self::StarFortresses,
        Self::Manufactories,
        Self::DiplomaticCiphers,
        Self::LettersOfMarque,
        Self::PublicPamphlets,
    ];

    pub const fn era(self) -> Era {
        match self {
            Self::Agriculture
            | Self::AnimalHusbandry
            | Self::Pottery
            | Self::Carpentry
            | Self::Herbalism
            | Self::Sailing
            | Self::Palisades
            | Self::CharcoalCoppicing
            | Self::SaltPreservation => Era::Era1,
            Self::LegalCodes
            | Self::Metallurgy
            | Self::Masonry
            | Self::Writing
            | Self::CropRotation
            | Self::Shipbuilding
            | Self::Milling
            | Self::TerraceFarming
            | Self::StirrupsAndCompositeBows
            | Self::ClinkerLongships => Era::Era2,
            Self::GuildCharters
            | Self::Coinage
            | Self::Cartography
            | Self::Mathematics
            | Self::Siegecraft
            | Self::FeudalHeraldry
            | Self::Quarantine
            | Self::DeepShaftMining
            | Self::DoubleEntryBookkeeping => Era::Era3,
            Self::SteelArms
            | Self::Engineering
            | Self::OceanNavigation
            | Self::GrandArchitecture
            | Self::BankingCredit
            | Self::PrintingLore
            | Self::CanalLocksAndDikes
            | Self::RoyalPostalRelays
            | Self::QuarantineLazarettos => Era::Era4,
            Self::Blackpowder
            | Self::PikeAndShot
            | Self::StarFortifications
            | Self::Galleons
            | Self::CharteredCompanies
            | Self::Universities
            | Self::Parliamentarism
            | Self::StarFortresses
            | Self::DiplomaticCiphers
            | Self::LettersOfMarque => Era::Era5,
            Self::FieldArtillery
            | Self::StandingRegiments
            | Self::Broadsheets
            | Self::PublicHospitals
            | Self::GrandCanals
            | Self::Constitutionalism
            | Self::EnlightenmentThought
            | Self::Manufactories
            | Self::PublicPamphlets => Era::Era6,
        }
    }

    pub const fn origin_gate(self) -> TechOriginGate {
        match self {
            Self::TerraceFarming | Self::DeepShaftMining => TechOriginGate::Highland,
            Self::StirrupsAndCompositeBows => TechOriginGate::Steppe,
            Self::ClinkerLongships | Self::LettersOfMarque | Self::QuarantineLazarettos => {
                TechOriginGate::Coastal
            }
            Self::CharcoalCoppicing => TechOriginGate::Forest,
            Self::CanalLocksAndDikes => TechOriginGate::Floodplain,
            Self::SaltPreservation | Self::DoubleEntryBookkeeping => TechOriginGate::SaltOrTrade,
            _ => TechOriginGate::Any,
        }
    }

    pub const fn cost(self) -> u16 {
        match self.era() {
            Era::Era1 => 1000,
            Era::Era2 => 1400,
            Era::Era3 => 1900,
            Era::Era4 => 2500,
            Era::Era5 => 3200,
            Era::Era6 => 4000,
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Agriculture => "Agriculture",
            Self::AnimalHusbandry => "Animal Husbandry",
            Self::Pottery => "Pottery",
            Self::Carpentry => "Carpentry",
            Self::Herbalism => "Herbalism",
            Self::Sailing => "Sailing",
            Self::Palisades => "Palisades",
            Self::LegalCodes => "Legal Codes",
            Self::Metallurgy => "Metallurgy",
            Self::Masonry => "Masonry",
            Self::Writing => "Writing",
            Self::CropRotation => "Crop Rotation",
            Self::Shipbuilding => "Shipbuilding",
            Self::Milling => "Milling",
            Self::GuildCharters => "Guild Charters",
            Self::Coinage => "Coinage",
            Self::Cartography => "Cartography",
            Self::Mathematics => "Mathematics",
            Self::Siegecraft => "Siegecraft",
            Self::FeudalHeraldry => "Feudal Heraldry",
            Self::Quarantine => "Quarantine",
            Self::SteelArms => "Steel Arms",
            Self::Engineering => "Engineering",
            Self::OceanNavigation => "Ocean Navigation",
            Self::GrandArchitecture => "Grand Architecture",
            Self::BankingCredit => "Banking & Credit",
            Self::PrintingLore => "Printing & Lore",
            Self::Blackpowder => "Blackpowder",
            Self::PikeAndShot => "Pike & Shot",
            Self::StarFortifications => "Star Fortifications",
            Self::Galleons => "Galleons",
            Self::CharteredCompanies => "Chartered Companies",
            Self::Universities => "Universities",
            Self::Parliamentarism => "Parliamentarism",
            Self::FieldArtillery => "Field Artillery",
            Self::StandingRegiments => "Standing Regiments",
            Self::Broadsheets => "Broadsheets",
            Self::PublicHospitals => "Public Hospitals",
            Self::GrandCanals => "Grand Canals",
            Self::Constitutionalism => "Constitutionalism",
            Self::EnlightenmentThought => "Enlightenment Thought",
            Self::TerraceFarming => "Terrace Farming",
            Self::StirrupsAndCompositeBows => "Stirrups & Composite Bows",
            Self::ClinkerLongships => "Clinker Longships",
            Self::DeepShaftMining => "Deep-Shaft Mining",
            Self::CanalLocksAndDikes => "Canal Locks & Dikes",
            Self::CharcoalCoppicing => "Charcoal Coppicing",
            Self::SaltPreservation => "Salt Preservation",
            Self::DoubleEntryBookkeeping => "Double-Entry Bookkeeping",
            Self::RoyalPostalRelays => "Royal Postal Relays",
            Self::QuarantineLazarettos => "Quarantine Lazarettos",
            Self::StarFortresses => "Star Fortresses",
            Self::Manufactories => "Manufactories",
            Self::DiplomaticCiphers => "Diplomatic Ciphers",
            Self::LettersOfMarque => "Letters of Marque",
            Self::PublicPamphlets => "Public Pamphlets",
        }
    }

    pub const fn effect_summary(self) -> &'static str {
        match self {
            Self::Agriculture => "Unlocks Farm Plots (+25% grain yield)",
            Self::AnimalHusbandry => "Unlocks Pastures (wool, livestock & horses)",
            Self::Pottery => "Unlocks Kiln & Granary; cuts winter spoilage",
            Self::Carpentry => "Unlocks Timber Bridges & Timber Cottages",
            Self::Herbalism => "Unlocks Apothecary & plague remedies",
            Self::Sailing => "Unlocks Wooden Pier, Fishing Boats & Sea Explorers",
            Self::Palisades => "Unlocks Timber Palisades & Tier 1 Army Gear",
            Self::LegalCodes => "Cuts unrest drift & enables Feudal Contracts",
            Self::Metallurgy => "Unlocks Smithy & Tier 2 Iron Mail Army Gear",
            Self::Masonry => "Unlocks Stone Walls, Stone Arch Bridges & Stone Harbours",
            Self::Writing => "Unlocks Library (+20% tech discovery & diffusion)",
            Self::CropRotation => "Prevents soil exhaustion & boosts farm carrying capacity",
            Self::Shipbuilding => "Unlocks Trade Cogs & War Galleys",
            Self::Milling => "Unlocks Windmill (turns grain into abundant bread)",
            Self::GuildCharters => "Unlocks Guild Chapters & Free Chartered Cities",
            Self::Coinage => "Enables Coin Minting & +20% caravan/market profits",
            Self::Cartography => "+30% sea range, storm safety & empty-coast charting",
            Self::Mathematics => "Unlocks Market Exchange & precise taxation",
            Self::Siegecraft => "Unlocks Trebuchets & Siege Rams against Stone Walls",
            Self::FeudalHeraldry => "Unlocks De Jure Duchies, Tournaments & Retinue morale",
            Self::Quarantine => "Unlocks Port/Gate Quarantine cutting plague spread by 65%",
            Self::SteelArms => "Unlocks Tier 3 Steel Plate & Masterwork Arms (1.95x)",
            Self::Engineering => "Unlocks Paved Highways, Canals, Levees & Great Bridges",
            Self::OceanNavigation => "Unlocks Grand Ports, long-haul colonies & deep-sea navies",
            Self::GrandArchitecture => "Unlocks Grand Cathedrals & Imperial Citadels",
            Self::BankingCredit => "Expands Sovereign Debt markets & Maritime Republic loans",
            Self::PrintingLore => "Doubles tech diffusion & spreads rumors/reformations rapidly",
            Self::Blackpowder => "Unlocks early bombards, mines & +25% siege breach speed",
            Self::PikeAndShot => "Unlocks Tier 4 Pike & Shot formations (2.25x army gear)",
            Self::StarFortifications => "Trace italienne bastions resisting gunpowder sieges (+35% wall defense)",
            Self::Galleons => "Ocean-going armed galleons (+30% naval combat & colonial trade capacity)",
            Self::CharteredCompanies => "Overseas trading monopolies boosting colonial gold & ship traffic",
            Self::Universities => "+35% scholarly research speed & cross-realm academic diffusion",
            Self::Parliamentarism => "Establishes Estates/Senate assemblies stabilizing large multi-town realms",
            Self::FieldArtillery => "Unlocks Tier 5 Royal Artillery batteries (2.60x army gear & breach shock)",
            Self::StandingRegiments => "Professional drilled regiments with rapid rally & high morale",
            Self::Broadsheets => "Realm-wide civic press accelerating culture, reforms & intel",
            Self::PublicHospitals => "Civic infirmaries cutting urban plague mortality by 50%",
            Self::GrandCanals => "Great inland waterways boosting carrying capacity & regional trade",
            Self::Constitutionalism => "Codified charters slashing separatist unrest & decadence in empires",
            Self::EnlightenmentThought => "Peak civic scholarship, religious toleration & administrative mastery",
            Self::TerraceFarming => "Highland & hill farms yield +30% grain and resist slope erosion",
            Self::StirrupsAndCompositeBows => "Steppe & plains cavalry gain +25% shock and pursuit power",
            Self::ClinkerLongships => "Coastal raiders and explorers traverse rivers and shallow straits faster",
            Self::DeepShaftMining => "Halves ore depletion and boosts iron/stone extraction in highlands",
            Self::CanalLocksAndDikes => "Floodplains avoid flood devastation and gain +20% carrying capacity",
            Self::CharcoalCoppicing => "Sustainable woodland management reducing forest scarring & fuel costs",
            Self::SaltPreservation => "Cuts winter grain/fish spoilage and extends siege & voyage stores",
            Self::DoubleEntryBookkeeping => "Guilds and merchants gain +15% trade profit & lower debt interest",
            Self::RoyalPostalRelays => "Multi-town realms gain +15 administrative control & faster envoys",
            Self::QuarantineLazarettos => "Port infirmaries cut maritime plague entry by 75%",
            Self::StarFortresses => "Modern bastion earthworks neutralize Era V gunpowder siege bonuses",
            Self::Manufactories => "Guild workshops double cloth/tool/arms output in high-development towns",
            Self::DiplomaticCiphers => "Protects Spy Networks and doubles counter-espionage detection",
            Self::LettersOfMarque => "Authorizes privateer cogs to raid rival trade posts & sea lanes",
            Self::PublicPamphlets => "Accelerates reform movements, literacy & rumor spread across realms",
        }
    }
}

/// Single-source-of-truth Era check (guarantees `met < total` whenever `missing` is non-empty!).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct EraRequirementCheck {
    pub current_era: Era,
    pub next_era: Option<Era>,
    pub met_count: u8,
    pub total_count: u8,
    pub missing_clauses: Vec<String>,
}

impl EraRequirementCheck {
    pub fn format_summary(&self) -> String {
        match self.next_era {
            None => format!("{} ({} — highest era reached)", self.current_era.roman(), self.current_era.title()),
            Some(next) => {
                if self.missing_clauses.is_empty() {
                    format!(
                        "{}, {} ({}: ready to advance)",
                        self.current_era.roman(),
                        self.current_era.title(),
                        next.roman()
                    )
                } else {
                    format!(
                        "{}, {} ({}: {} of {} met; needs {})",
                        self.current_era.roman(),
                        self.current_era.title(),
                        next.roman(),
                        self.met_count,
                        self.total_count,
                        self.missing_clauses.join(", ")
                    )
                }
            }
        }
    }
}

// ============================================================================
// 7. Warfare, 3-Pillar Armies, 4 Gear Tiers, Sieges, Ships & Plagues
// ============================================================================

#[derive(Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash, Debug, Serialize, Deserialize)]
pub enum GearTier {
    Tier0 = 0,
    Tier1 = 1,
    Tier2 = 2,
    Tier3 = 3,
    T4PikeAndShot = 4,
    T5RoyalArtillery = 5,
}

impl GearTier {
    pub const ALL: [GearTier; 6] = [
        Self::Tier0,
        Self::Tier1,
        Self::Tier2,
        Self::Tier3,
        Self::T4PikeAndShot,
        Self::T5RoyalArtillery,
    ];

    #[inline]
    pub const fn tier_index(self) -> u8 {
        self as u8
    }

    /// Unified display label across Town Overview, Politics, and Last Battle (fixes QA Bug 2.10!).
    pub const fn label(self) -> &'static str {
        match self {
            Self::Tier0 => "Tier 0 - Levy Rabble (1.00x)",
            Self::Tier1 => "Tier 1 - Spears & Leather (1.25x)",
            Self::Tier2 => "Tier 2 - Iron Mail & Blades (1.55x)",
            Self::Tier3 => "Tier 3 - Steel Plate & Masterwork Arms (1.95x)",
            Self::T4PikeAndShot => "Tier 4 - Pike & Shot Formations (2.25x)",
            Self::T5RoyalArtillery => "Tier 5 - Royal Artillery & Regiments (2.60x)",
        }
    }

    pub const fn short_label(self) -> &'static str {
        match self {
            Self::Tier0 => "T0 Levy Rabble 1.00x",
            Self::Tier1 => "T1 Spears & Leather 1.25x",
            Self::Tier2 => "T2 Iron Mail 1.55x",
            Self::Tier3 => "T3 Steel Plate 1.95x",
            Self::T4PikeAndShot => "T4 Pike & Shot 2.25x",
            Self::T5RoyalArtillery => "T5 Royal Artillery 2.60x",
        }
    }

    pub const fn multiplier(self) -> f32 {
        match self {
            Self::Tier0 => 1.00,
            Self::Tier1 => 1.25,
            Self::Tier2 => 1.55,
            Self::Tier3 => 1.95,
            Self::T4PikeAndShot => 2.25,
            Self::T5RoyalArtillery => 2.60,
        }
    }
}

/// Ephemeral visual-only battle/civic/ceremony scene rendered at 1x–5x (excluded from `state_hash()`).
#[derive(Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash, Debug, Serialize, Deserialize)]
pub enum VisualSceneKind {
    FieldClash,
    RiotMob,
    RiotCrackdown,
    SiegeAssault,
    HonorDuel,
    TavernFaction,
    PublicExile,
    Coronation,
    StateFuneral,
    MiracleRing,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VisualScene {
    pub kind: VisualSceneKind,
    pub tile: (u16, u16),
    pub secondary_tile: Option<(u16, u16)>,
    pub realm_color: u8,
    pub participants: Vec<PersonId>,
    pub ttl_subticks: u8,
    pub label: String,
}

#[derive(Copy, Clone, Eq, PartialEq, Debug, Serialize, Deserialize)]
pub enum WarType {
    Conquest,
    DeJureReunification,
    Claimant,
    Independence,
    LibertyCharter,
    RegencyCoup,
    HolyWar,
    Coalition,
    ResourceChokepoint,
    ColonialIndependence,
    DebtWar,
    BorderRaid,
    MythicSiteWar,
}

impl WarType {
    pub fn label(self) -> &'static str {
        match self {
            Self::Conquest => "Conquest",
            Self::DeJureReunification => "De Jure Reunification",
            Self::Claimant => "Claimant War",
            Self::Independence => "Independence War",
            Self::LibertyCharter => "Liberty War",
            Self::RegencyCoup => "Regency Civil War",
            Self::HolyWar => "Holy War",
            Self::Coalition => "Coalition War",
            Self::ResourceChokepoint => "Resource War",
            Self::ColonialIndependence => "Colonial Independence",
            Self::DebtWar => "Debt War",
            Self::BorderRaid => "Border Raid",
            Self::MythicSiteWar => "War for a Site of Power",
        }
    }
}

#[derive(Copy, Clone, Eq, PartialEq, Debug, Serialize, Deserialize)]
pub enum WarOutcome {
    AttackerVictory,
    DefenderVictory,
    WhitePeace,
    Invalidated,
}

impl WarOutcome {
    pub const fn label(self) -> &'static str {
        match self {
            Self::AttackerVictory => "Attacker Victory",
            Self::DefenderVictory => "Defender Victory",
            Self::WhitePeace => "White Peace",
            Self::Invalidated => "Invalidated",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct BattleRecord {
    pub year: u32,
    pub season: Season,
    pub location: (u16, u16),
    pub town_id: Option<TownId>,
    pub attacker_name: String,
    pub defender_name: String,
    pub attacker_count: u16,
    pub defender_count: u16,
    #[serde(default)]
    pub attacker_inf: u16,
    #[serde(default)]
    pub attacker_cav: u16,
    #[serde(default)]
    pub attacker_arch: u16,
    #[serde(default)]
    pub defender_inf: u16,
    #[serde(default)]
    pub defender_cav: u16,
    #[serde(default)]
    pub defender_arch: u16,
    pub attacker_power_x10: u32,
    pub defender_power_x10: u32,
    pub attacker_gear: GearTier,
    pub defender_gear: GearTier,
    pub attacker_cmd_bonus_pct: i16,
    pub defender_cmd_bonus_pct: i16,
    pub wall_bonus_pct: i16,
    pub terrain_bonus_pct: i16,
    pub attacker_roll_pct: i16,
    pub defender_roll_pct: i16,
    pub attacker_casualties: u16,
    pub defender_casualties: u16,
    pub prisoners_taken: u16,
    pub attacker_won: bool,
    pub summary_line: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct War {
    pub id: WarId,
    pub name: String,
    pub war_type: WarType,
    pub attackers: Vec<TitleId>,
    pub defenders: Vec<TitleId>,
    #[serde(default)]
    pub allies_atk: Vec<TitleId>,
    #[serde(default)]
    pub allies_def: Vec<TitleId>,
    pub attacker_names_snapshot: Vec<String>,
    pub defender_names_snapshot: Vec<String>,
    pub target_town: Option<TownId>,
    pub claimant_id: Option<PersonId>,
    pub start_year: u32,
    pub start_season: Season,
    pub war_goal_score: i16,
    pub occupation_score: i16,
    pub battle_score: i16,
    pub blockade_score: i16,
    pub prisoner_score: i16,
    pub occupied_towns: BTreeSet<TownId>,
    #[serde(default)]
    pub occupied_by: BTreeMap<TownId, TitleId>,
    pub battles: Vec<BattleRecord>,
    pub war_exhaustion_atk: u8,
    pub war_exhaustion_def: u8,
    pub end_year: Option<u32>,
    pub outcome: Option<WarOutcome>,
    #[serde(default)]
    pub origin_chronicle_id: Option<ChronicleId>,
}

impl War {
    #[inline]
    pub fn is_attacker_side(&self, realm: TitleId) -> bool {
        self.attackers.contains(&realm) || self.allies_atk.contains(&realm)
    }

    #[inline]
    pub fn is_defender_side(&self, realm: TitleId) -> bool {
        self.defenders.contains(&realm) || self.allies_def.contains(&realm)
    }

    /// Single pure integer war score function (`-100..=100`, zero float `-0`, zero desync!).
    pub fn score_for(&self, realm: TitleId) -> i32 {
        let raw = (self.war_goal_score as i32
            + self.occupation_score as i32
            + self.battle_score as i32
            + self.blockade_score as i32
            + self.prisoner_score as i32)
            .clamp(-100, 100);
        if self.is_attacker_side(realm) {
            raw
        } else if self.is_defender_side(realm) {
            -raw
        } else {
            0
        }
    }

    pub fn involves(&self, realm: TitleId) -> bool {
        self.is_attacker_side(realm) || self.is_defender_side(realm)
    }

    pub fn is_opposing(&self, a: TitleId, b: TitleId) -> bool {
        (self.is_attacker_side(a) && self.is_defender_side(b))
            || (self.is_defender_side(a) && self.is_attacker_side(b))
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Truce {
    pub id: TruceId,
    pub realm_a: TitleId,
    pub realm_b: TitleId,
    pub start_year: u32,
    pub expires_year: u32,
    pub reason: String,
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
pub struct ArmyComposition {
    pub infantry: u16,
    pub cavalry: u16,
    pub archers_marines: u16,
}

impl ArmyComposition {
    pub fn total(self) -> u16 {
        self.infantry
            .saturating_add(self.cavalry)
            .saturating_add(self.archers_marines)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Army {
    pub id: ArmyId,
    pub realm_id: TitleId,
    pub war_id: WarId,
    pub commander: Option<PersonId>,
    pub soldiers: Vec<PersonId>, // Strictly living soldiers!
    pub source_towns: BTreeSet<TownId>,
    pub composition: ArmyComposition,
    pub gear_tier: GearTier,
    pub has_siege_engines: bool,
    pub tile: (u16, u16),
    #[serde(default)]
    pub prev_tile: (u16, u16),
    pub target_tile: (u16, u16),
    pub target_town: Option<TownId>,
    pub path: Vec<(u16, u16)>,
    pub embarked_ship: Option<ShipId>,
    pub morale: u8,         // 0..=100
    pub rations_days: u16,
    pub camped_tonight: bool,
    pub days_since_landing: u16,
    #[serde(default)]
    pub stuck_phases: u16,
    #[serde(default)]
    pub retreat_phases: u8,
    #[serde(default)]
    pub battle_cooldown_phases: u8,
    #[serde(default)]
    pub engaged_with: Option<ArmyId>,
    #[serde(default)]
    pub battle_phase: u8, // 0 = Marching, 1 = Skirmish, 2 = Main Clash, 3 = Rout/Pursuit
    #[serde(default)]
    pub horses_mounted: u16,
    pub active: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Siege {
    pub town_id: TownId,
    pub war_id: WarId,
    pub attacker_realm: TitleId,
    pub besieger_army: ArmyId,
    pub progress: u8, // 0..=100
    pub breach_level: u8, // 0..=3
    pub days_elapsed: u16,
    pub has_engines: bool,
    pub port_blockaded: bool,
    pub siege_plague_active: bool,
    pub bread_riot_pressure: u8,
    #[serde(default)]
    pub origin_chronicle_id: Option<ChronicleId>,
}

#[derive(Copy, Clone, Eq, PartialEq, Debug, Serialize, Deserialize)]
pub enum ShipKind {
    FishingBoat,
    TradeCog,
    ExplorerCaravel,
    WarGalley,
    TroopTransport,
    CorsairRaider,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Ship {
    pub id: ShipId,
    pub kind: ShipKind,
    pub owner_town: Option<TownId>,
    pub realm_id: Option<TitleId>,
    pub captain_id: Option<PersonId>,
    pub tile: (u16, u16),
    #[serde(default)]
    pub prev_tile: (u16, u16),
    pub target_tile: (u16, u16),
    pub path: Vec<(u16, u16)>,
    pub hull: u8, // 0..=100
    #[serde(default)]
    pub crew_count: u8,
    pub cargo_good: Option<GoodKind>,
    pub cargo_amount: u16,
    pub target_town: Option<TownId>,
    pub blockading_town: Option<TownId>,
    pub carrying_army: Option<ArmyId>,
    pub carrying_settlers: Vec<PersonId>,
    pub returning: bool,
    pub active: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Caravan {
    pub id: CaravanId,
    pub origin_town: TownId,
    pub target_town: TownId,
    pub merchant_id: Option<PersonId>,
    pub tile: (u16, u16),
    #[serde(default)]
    pub prev_tile: (u16, u16),
    pub path: Vec<(u16, u16)>,
    pub good: GoodKind,
    pub amount: u16,
    #[serde(default)]
    pub sold_good: Option<GoodKind>,
    #[serde(default)]
    pub sold_amount: u16,
    #[serde(default)]
    pub profit_earned: u32,
    #[serde(default)]
    pub starting_purse: u32,
    #[serde(default)]
    pub return_cargo_cost: u32,
    #[serde(default)]
    pub tolls_and_losses: u32,
    #[serde(default)]
    pub mounted: bool,
    #[serde(default)]
    pub escort_guards: u8,
    #[serde(default)]
    pub is_smuggler: bool,
    pub gold_carried: u32,
    pub returning: bool,
    pub active: bool,
    #[serde(skip)]
    pub vis_x: f32,
    #[serde(skip)]
    pub vis_y: f32,
    #[serde(skip)]
    pub vis_initialized: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PlagueWave {
    pub id: PlagueId,
    pub name: String,
    pub origin_town: TownId,
    pub started_year: u32,
    pub lethality: u8, // 1..=100
    pub infectivity: u8,
    pub active_towns: BTreeSet<TownId>,
    pub total_deaths: u32,
    pub active: bool,
    #[serde(default)]
    pub origin_chronicle_id: Option<ChronicleId>,
}

// ============================================================================
// 8. All 12 Mythic Sites, All 16 Unique Mythic Artifacts, Omens, Chronicle,
//    Peacetime Gatherings, God Mode & Inhabit Mode
// ============================================================================

#[derive(Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash, Debug, Serialize, Deserialize)]
pub enum SiteKind {
    FallenStar,
    HollowOak,
    SunlessBarrow,
    OraclesSpring,
    SunkenVault,
    LeviathansGraveyard,
    ObsidianForge,
    MirrorLake,
    GlassSpire,
    WeepingMonolith,
    EternalBeacon,
    CrownOfStones,
}

impl SiteKind {
    pub const ALL: [SiteKind; 12] = [
        Self::FallenStar,
        Self::HollowOak,
        Self::SunlessBarrow,
        Self::OraclesSpring,
        Self::SunkenVault,
        Self::LeviathansGraveyard,
        Self::ObsidianForge,
        Self::MirrorLake,
        Self::GlassSpire,
        Self::WeepingMonolith,
        Self::EternalBeacon,
        Self::CrownOfStones,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::FallenStar => "The Fallen Star",
            Self::HollowOak => "The Hollow Oak",
            Self::SunlessBarrow => "The Sunless Barrow",
            Self::OraclesSpring => "The Oracle's Spring",
            Self::SunkenVault => "The Sunken Vault",
            Self::LeviathansGraveyard => "The Leviathan's Graveyard",
            Self::ObsidianForge => "The Obsidian Forge",
            Self::MirrorLake => "The Mirror Lake",
            Self::GlassSpire => "The Glass Spire",
            Self::WeepingMonolith => "The Weeping Monolith",
            Self::EternalBeacon => "The Eternal Beacon",
            Self::CrownOfStones => "The Crown of Stones",
        }
    }

    pub fn effect_summary(self) -> &'static str {
        match self {
            Self::FallenStar => "Grants Star-Metal for Mythic blades and +20% scholarship; draws cults and rivals.",
            Self::HollowOak => "Strong plague firewall, +20% crop yield, and elder vitality; prized by Holy Wars.",
            Self::SunlessBarrow => "+15% enemy battle morale shock and +15% scheme power; +3 Stress/yr and -15 clergy opinion.",
            Self::OraclesSpring => "Issues World Omens and Prophecies, boosts diplomacy/scholarship, and draws rich pilgrims.",
            Self::SunkenVault => "Salvages 3 cut stone per season; perilous coastal delve rich in Mythic Artifacts.",
            Self::LeviathansGraveyard => "+20% warship combat strength, +25% sea-explorer sighting range, and sea-ivory trade.",
            Self::ObsidianForge => "+15% garrison & levy strength, seasonal arms output, and Obsidian Mythic weapon forging.",
            Self::MirrorLake => "+25% Spymaster secret discovery and scheme secrecy; +2 Stress/yr paranoia on schemers.",
            Self::GlassSpire => "+25% scholar tech speed and shields its town from Drought and Little Ice Age famine.",
            Self::WeepingMonolith => "Yields potent plague remedies and +20% poison-plot lethality; reckless delves risk curses.",
            Self::EternalBeacon => "+25% maritime trade income and shields friendly ships from corsairs and storms.",
            Self::CrownOfStones => "+15% ruler legitimacy, -8 vassal independence desire, and +15% clan/duel prowess.",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MythicSite {
    pub id: SiteId,
    pub kind: SiteKind,
    pub tile: (u16, u16),
    pub controlling_town: Option<TownId>,
    pub discovered: bool,
    pub delves_completed: u16,
    pub last_delved_year: Option<u32>,
    pub effect_ticks: u32,
    #[serde(default)]
    pub cooldown_until_year: u32,
    #[serde(default)]
    pub vault_era: u8,
}

#[derive(Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash, Debug, Serialize, Deserialize)]
pub enum ArtifactKind {
    // 16 Unique Consequential Mythic Artifacts
    StarforgedBlade,
    BladeOfMurmurs,
    HornOfTheOldKings,
    AegisOfTheFirstWall,
    CrownOfTheSunlessKing,
    DiademOfConcord,
    SceptreOfTheGoldenScale,
    ChaliceOfTheOracle,
    TomeOfUnmaking,
    VeilOfTheMirror,
    LoomOfOaths,
    BoughOfTheWorldTree,
    CompassOfTheDrownedStar,
    LanternOfTheDawn,
    HeartOfTheHearthStone,
    VialOfTheMire,
    // Ordinary Masterwork Heirlooms
    MasterworkBlade,
    MasterworkCodex,
    MasterworkLedger,
    MasterworkCrown,
}

impl ArtifactKind {
    pub const MYTHIC_SIXTEEN: [ArtifactKind; 16] = [
        Self::StarforgedBlade,
        Self::BladeOfMurmurs,
        Self::HornOfTheOldKings,
        Self::AegisOfTheFirstWall,
        Self::CrownOfTheSunlessKing,
        Self::DiademOfConcord,
        Self::SceptreOfTheGoldenScale,
        Self::ChaliceOfTheOracle,
        Self::TomeOfUnmaking,
        Self::VeilOfTheMirror,
        Self::LoomOfOaths,
        Self::BoughOfTheWorldTree,
        Self::CompassOfTheDrownedStar,
        Self::LanternOfTheDawn,
        Self::HeartOfTheHearthStone,
        Self::VialOfTheMire,
    ];

    pub fn is_mythic(self) -> bool {
        !matches!(
            self,
            Self::MasterworkBlade | Self::MasterworkCodex | Self::MasterworkLedger | Self::MasterworkCrown
        )
    }

    pub fn default_name(self) -> &'static str {
        match self {
            Self::StarforgedBlade => "Starforged Blade",
            Self::BladeOfMurmurs => "Blade of Murmurs",
            Self::HornOfTheOldKings => "Horn of the Old Kings",
            Self::AegisOfTheFirstWall => "Aegis of the First Wall",
            Self::CrownOfTheSunlessKing => "Crown of the Sunless King",
            Self::DiademOfConcord => "Diadem of Concord",
            Self::SceptreOfTheGoldenScale => "Sceptre of the Golden Scale",
            Self::ChaliceOfTheOracle => "Chalice of the Oracle",
            Self::TomeOfUnmaking => "Tome of Unmaking",
            Self::VeilOfTheMirror => "Veil of the Mirror",
            Self::LoomOfOaths => "Loom of Oaths",
            Self::BoughOfTheWorldTree => "Bough of the World-Tree",
            Self::CompassOfTheDrownedStar => "Compass of the Drowned Star",
            Self::LanternOfTheDawn => "Lantern of the Dawn",
            Self::HeartOfTheHearthStone => "Heart of the Hearth-Stone",
            Self::VialOfTheMire => "Vial of the Mire",
            Self::MasterworkBlade => "Masterwork Blade",
            Self::MasterworkCodex => "Illuminated Codex",
            Self::MasterworkLedger => "Gilded Ledger",
            Self::MasterworkCrown => "Iron Crown",
        }
    }

    pub fn power_and_tradeoff(self) -> (&'static str, &'static str) {
        match self {
            Self::StarforgedBlade => ("+25 Combat & +15% battle shock", "Draws rival duelists & theft schemes"),
            Self::BladeOfMurmurs => ("+20 Combat & +20% murder/scheme power", "+4 Stress/yr; Wrathful/Reclusive risk"),
            Self::HornOfTheOldKings => ("+20% levy morale & faster rallying", "-10 wary opinion from coveting neighbours"),
            Self::AegisOfTheFirstWall => ("+25% siege defense & garrison survival", "+2 martial upkeep strain on Cautious/Content"),
            Self::CrownOfTheSunlessKing => ("+25% scheme power, -10 faction desire, +15 legitimacy", "+5 Stress/yr & -20 clergy opinion"),
            Self::DiademOfConcord => ("+15 diplomacy/vassal opinion, +20% cultural acceptance", "+15 Stress on offensive war or execution"),
            Self::SceptreOfTheGoldenScale => ("+20% tax/trade yield & Senate/Guild sway", "Draws raiders, embezzlers & greedy wars"),
            Self::ChaliceOfTheOracle => ("+20 Scholarship/Diplomacy & faster Prophecies", "Fiercely coveted by scholars & Heads of Faith"),
            Self::TomeOfUnmaking => ("+30% hostile scheme & major Tech jumps", "+6 Stress/yr, madness risk, Excommunication cause"),
            Self::VeilOfTheMirror => ("+30% Spymaster discovery & +25% secrecy", "-10 general opinion & slower friendships"),
            Self::LoomOfOaths => ("Upgrades Weak->Strong Hooks & alliance strength", "Breaking an oath inflicts Oath-Cursed Bloodline"),
            Self::BoughOfTheWorldTree => ("+20% crop fertility & strong plague resistance", "Provokes jealous neighbours & Holy Wars"),
            Self::CompassOfTheDrownedStar => ("+35% ship speed, naval odds & coast charting", "Draws heavy corsair & pirate targeting"),
            Self::LanternOfTheDawn => ("+20% Faith fervor, curbs Plague & Siege Sickness", "-20 hostility from rival faiths & heresies"),
            Self::HeartOfTheHearthStone => ("Shields Winter/Ice Age famine & +20% Great Work speed", "Lowers offensive war appetite"),
            Self::VialOfTheMire => ("Cuts local plague mortality & +20% poison lethality", "-15 zealous scandal if caught plotting"),
            Self::MasterworkBlade => ("+12 Combat & duel prowess", "Coveted by rivals"),
            Self::MasterworkCodex => ("+12 Scholarship & tech insight", "Prized in siege loot"),
            Self::MasterworkLedger => ("+12 Trading & guild standing", "Attracts embezzlers"),
            Self::MasterworkCrown => ("+12 Diplomacy & legitimacy", "Coveted by claimants"),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Artifact {
    pub id: ArtifactId,
    pub kind: ArtifactKind,
    pub name: String,
    pub is_mythic: bool,
    pub creator_name: String,
    pub owner_id: Option<PersonId>,
    pub buried_in_ruin: Option<RuinId>,
    pub created_year: u32,
    pub times_changed_hands: u16,
    #[serde(default)]
    pub provenance: Vec<ProvenanceHop>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ProvenanceHop {
    pub year: u32,
    pub holder_name: String,
    pub town_name: String,
    pub reason: String,
}

#[derive(Copy, Clone, Eq, PartialEq, Debug, Serialize, Deserialize)]
pub enum OmenKind {
    GreatComet,
    BloodMoon,
    EclipseOfCrowns,
    OraclesPronouncement,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct WorldOmen {
    pub kind: OmenKind,
    pub year: u32,
    pub season: Season,
    pub prophecy_child: Option<PersonId>,
    pub description: String,
}

#[derive(Copy, Clone, Eq, PartialEq, Debug, Serialize, Deserialize)]
pub enum GatheringKind {
    GrandMarketFair,
    KnightlyTournament,
    HolyPilgrimage,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PeacetimeGathering {
    pub id: GatheringId,
    pub kind: GatheringKind,
    pub host_town: TownId,
    pub year: u32,
    pub season: Season,
    pub champion_or_guest: Option<PersonId>,
}

#[derive(Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash, Debug, Serialize, Deserialize)]
pub enum ChronicleCategory {
    Founding,
    War,
    Politics,
    Dynasty,
    Economy,
    Faith,
    Tech,
    Intrigue,
    Mystic,
    Climate,
    Culture,
    God,
}

impl ChronicleCategory {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Founding => "Founding",
            Self::War => "War",
            Self::Politics => "Politics",
            Self::Dynasty => "Dynasty",
            Self::Economy => "Economy",
            Self::Faith => "Faith",
            Self::Tech => "Tech",
            Self::Intrigue => "Intrigue",
            Self::Mystic => "Mystic",
            Self::Climate => "Climate",
            Self::Culture => "Culture",
            Self::God => "Divine",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ChronicleEntry {
    pub id: ChronicleId,
    pub year: u32,
    pub season: Season,
    pub category: ChronicleCategory,
    pub major: bool,
    pub headline: String,
    pub why: String,
    pub town_id: Option<TownId>,
    pub tile: Option<(u16, u16)>,
    pub actors: Vec<PersonId>,
    pub sparked_by: Option<ChronicleId>,
    pub led_to: Vec<ChronicleId>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct NamedAge {
    pub name: String,
    pub start_year: u32,
    pub end_year: Option<u32>,
    pub summary: String,
}

#[derive(Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash, Debug, Serialize, Deserialize)]
pub enum GodPower {
    Bless,
    Heal,
    Afflict,
    Genius,
    Rain,
    Drought,
    Plague,
    Deer,
    Wisdom,
    Migrate,
    Discord,
    Concord,
}

impl GodPower {
    pub const ALL: [GodPower; 12] = [
        Self::Bless,
        Self::Heal,
        Self::Afflict,
        Self::Genius,
        Self::Rain,
        Self::Drought,
        Self::Plague,
        Self::Deer,
        Self::Wisdom,
        Self::Migrate,
        Self::Discord,
        Self::Concord,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Bless => "Bless",
            Self::Heal => "Heal",
            Self::Afflict => "Afflict",
            Self::Genius => "Genius",
            Self::Rain => "Rain",
            Self::Drought => "Drought",
            Self::Plague => "Plague",
            Self::Deer => "Deer",
            Self::Wisdom => "Wisdom",
            Self::Migrate => "Migrate",
            Self::Discord => "Discord",
            Self::Concord => "Concord",
        }
    }
}

#[derive(Copy, Clone, Eq, PartialEq, Debug, Serialize, Deserialize)]
pub enum PrayerKind {
    RainForCrops,
    HealPlague,
    BlessHeir,
    VictoryInWar,
    InsightWisdom,
    SmiteTyrant,
}

impl PrayerKind {
    pub const fn label(self) -> &'static str {
        match self {
            Self::RainForCrops => "Rain for Crops",
            Self::HealPlague => "Heal Plague",
            Self::BlessHeir => "Bless Heir",
            Self::VictoryInWar => "Victory in War",
            Self::InsightWisdom => "Insight & Wisdom",
            Self::SmiteTyrant => "Smite Tyrant",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PrayerRequest {
    pub id: PrayerId,
    pub petitioner: PersonId,
    pub town_id: TownId,
    pub kind: PrayerKind,
    pub text: String,
    pub year: u32,
    pub favour_cost: u16,
    pub answered: Option<bool>,
}

#[derive(Copy, Clone, Eq, PartialEq, Debug, Serialize, Deserialize)]
pub enum DivineAspect {
    Merciful,
    Wrathful,
    Arcane,
}

impl DivineAspect {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Merciful => "Merciful",
            Self::Wrathful => "Wrathful",
            Self::Arcane => "Arcane",
        }
    }
}

#[derive(Copy, Clone, Eq, PartialEq, Debug, Serialize, Deserialize)]
pub enum RoleBarKind {
    ChildLocked,
    Ruler,
    Noble,
    Clergy,
    CommonerBurgher,
    LandlessCamp,
}

/// All 39 targeted click-any-NPC interactions in Inhabit Mode.
#[derive(Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash, Debug, Serialize, Deserialize)]
pub enum InteractionKind {
    // Social
    Sway,
    Befriend,
    Seduce,
    GiftGold,
    InviteToFeast,
    ChallengeDuel,
    InsultDenounce,
    SwearVengeance,
    // Craft / Property / Apprenticeship
    TradeGoods,
    AskToApprentice,
    TakeAsApprentice,
    BuyProperty,
    GiveArtifact,
    SponsorDelve,
    // Dynastic
    ProposeMarriage,
    ArrangeBetrothal,
    BreakBetrothal,
    AssignWard,
    LegitimizeBastard,
    DemandConversion,
    // Intrigue
    PrySecret,
    ExposeSecret,
    BlackmailForHook,
    StartMurderScheme,
    StartAbductScheme,
    StartFabricateClaim,
    StartPalaceCoup,
    StartStealArtifact,
    RecruitSchemeAgent,
    // Feudal / Civic / Diplomacy
    AppointCouncil,
    DismissCouncil,
    GrantTitle,
    RevokeTitle,
    ModifyFeudalContract,
    Imprison,
    Execute,
    BanishExile,
    Pardon,
    EnnobleOrKnight,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct InteractionOption {
    pub kind: InteractionKind,
    pub label: String,
    pub category: String,
    pub enabled: bool,
    pub disabled_reason: Option<String>,
    pub acceptance_pct: Option<i16>,
    pub acceptance_reasons: Vec<(String, i16)>,
    pub stress_delta: i16,
    pub stress_trait_tag: Option<String>,
    pub can_use_hook: Option<HookId>,
    pub gold_cost: u32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DilemmaChoice {
    pub id: String,
    pub label: String,
    pub description: String,
    pub trait_tag: Option<Trait>,
    pub stress_delta: i16,
    pub stress_trait_label: Option<String>, // Strictly matched to the option's trait!
    pub gold_delta: i32,
    pub effect_key: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DilemmaCard {
    pub id: u32,
    pub title: String,
    pub body: String,
    pub person_id: PersonId,
    pub other_person: Option<PersonId>,
    pub site_id: Option<SiteId>,
    pub scheme_id: Option<SchemeId>,
    pub choices: Vec<DilemmaChoice>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct HeirCandidate {
    pub person_id: PersonId,
    pub name: String,
    pub relation: String,
    pub age: u16,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SuccessionHandoff {
    pub deceased_id: PersonId,
    pub deceased_name: String,
    pub epitaph: String,
    pub years_lived: u16,
    pub cause: DeathCause,
    pub primary_heir: Option<PersonId>,
    pub candidates: Vec<HeirCandidate>,
}

#[derive(Copy, Clone, Eq, PartialEq, Debug, Serialize, Deserialize)]
pub enum AutoSlowFilter {
    MyHouse,
    MyRealmAndWars,
    MythicAndOmens,
    AllMajorWorld,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AutoSlowAlert {
    pub chronicle_id: ChronicleId,
    pub headline: String,
    pub tile: Option<(u16, u16)>,
}

#[derive(Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash, Debug, Serialize, Deserialize)]
pub enum WatchPin {
    Person(PersonId),
    House(HouseId),
    Town(TownId),
    Artifact(ArtifactId),
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DeerHerd {
    pub tile: (u16, u16),
    #[serde(skip)]
    pub prev_tile: (u16, u16),
    pub count: u8,
    #[serde(skip)]
    pub vis: DeerVisState,
}

#[derive(Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash, Debug, Serialize, Deserialize)]
pub enum SignatureOrderKind {
    SenateElectionBribe,
    CharterTradeEnclave,
    HirePrivateers,
    ClanRaidingExpedition,
    HonorDuelLeadership,
    ExcommunicateRuler,
    SponsorMissionaryVoyage,
}

impl SignatureOrderKind {
    pub const ALL: [SignatureOrderKind; 7] = [
        Self::SenateElectionBribe,
        Self::CharterTradeEnclave,
        Self::HirePrivateers,
        Self::ClanRaidingExpedition,
        Self::HonorDuelLeadership,
        Self::ExcommunicateRuler,
        Self::SponsorMissionaryVoyage,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::SenateElectionBribe => "Senate Election Bribe",
            Self::CharterTradeEnclave => "Charter Trade Enclave",
            Self::HirePrivateers => "Hire Privateers",
            Self::ClanRaidingExpedition => "Clan Raiding Expedition",
            Self::HonorDuelLeadership => "Honor Duel for Leadership",
            Self::ExcommunicateRuler => "Excommunicate Ruler",
            Self::SponsorMissionaryVoyage => "Sponsor Missionary Voyage",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum PlayerCommand {
    NewWorld {
        seed: u64,
        preset: WorldPreset,
        starting_camps: u8,
    },
    NewWorldWithRules {
        seed: u64,
        preset: WorldPreset,
        rules: WorldRules,
    },
    WalkToTile {
        x: u16,
        y: u16,
    },
    SetAutoSlow {
        enabled: bool,
        filter: AutoSlowFilter,
    },
    DismissAutoSlowAlert,
    Inhabit(PersonId),
    AscendToGodMode,
    SetDailyOrder(DailyOrder),
    SelectLifePath(LifePathKind),
    ToggleWatchPin(WatchPin),
    CastGodPower {
        power: GodPower,
        tile: (u16, u16),
        target_person: Option<PersonId>,
        target_town: Option<TownId>,
    },
    AnswerPrayer {
        prayer_id: PrayerId,
        accept: bool,
    },
    ExecuteInteraction {
        target: PersonId,
        kind: InteractionKind,
        use_hook: Option<HookId>,
    },
    ResolveDilemma {
        dilemma_id: u32,
        choice_id: String,
    },
    CompleteSuccessionHandoff {
        next_person: Option<PersonId>, // None => Ascend to God Mode
    },
    // Actionable Ruler & Governance Commands (with explicit targets — never blind auto-pick!)
    DeclareWar {
        target_realm: TitleId,
        war_type: WarType,
        target_town: Option<TownId>,
    },
    OfferPeace {
        war_id: WarId,
    },
    SendEnvoy {
        target_realm: TitleId,
        pact_kind: PactKind,
    },
    SetRealmLaws {
        realm_id: TitleId,
        tax: Option<ObligationLevel>,
        levy: Option<ObligationLevel>,
        authority: Option<AuthorityLevel>,
        succession: Option<SuccessionLaw>,
        zealous_policy: Option<bool>,
    },
    SetWarDirective {
        realm_id: TitleId,
        directive: WarDirective,
    },
    SetResearchFocus {
        town_id: TownId,
        tech: TechId,
    },
    StartGreatWork {
        town_id: TownId,
        kind: GreatWorkKind,
    },
    ToggleQuarantine {
        town_id: TownId,
        quarantined: bool,
    },
    CreateAndGrantDuchy {
        towns: Vec<TownId>,
        recipient: PersonId,
    },
    CreateAndGrantVassalKingdom {
        duchies: Vec<TitleId>,
        recipient: PersonId,
    },
    RequestOrIssueBankLoan {
        lender_town: TownId,
        borrower_town: TownId,
        principal: u32,
    },
    DelveSite {
        site_id: SiteId,
    },
    DelveRuin {
        ruin_id: RuinId,
    },
    FoundFrontierTown {
        origin: FoundingOrigin,
    },
    MoveCamp {
        target_tile: (u16, u16),
    },
    LaunchConquestAdventure {
        target_town: TownId,
    },
    PromoteCulturalAcceptance {
        target_culture: CultureId,
    },
    FormHybridCulture {
        target_culture: CultureId,
    },
    // v7 Property, Life Path, Inland Colony & Signature Realm Order Commands
    BuyOrCommissionProperty {
        town_id: TownId,
        kind: BuildingKind,
        existing_property: Option<PropertyId>,
    },
    BuyPersonalTradeShip {
        town_id: TownId,
    },
    EnlistInWatchOrCompany {
        town_id: TownId,
    },
    FoundAdventurerOrMercBand {
        kind: CampKind,
    },
    BuyMayorCharterOrEnnoblement {
        town_id: TownId,
    },
    GoOnPilgrimage {
        target_town: TownId,
    },
    TendPlagueOrPreach {
        town_id: TownId,
    },
    FoundOrJoinOrder {
        town_id: TownId,
    },
    FoundInlandColony {
        site: (u16, u16),
        origin: FoundingOrigin,
    },
    SignatureRealmOrder {
        order: SignatureOrderKind,
        target_town: Option<TownId>,
        target_person: Option<PersonId>,
    },
    GodToolBlessTown {
        town_id: TownId,
    },
    GodToolTriggerDrought {
        town_id: TownId,
    },
    GodToolInspireProphet {
        town_id: TownId,
    },
    GodToolSparkBorderFeud {
        town_a: TownId,
        town_b: TownId,
    },
    GodToolTriggerShock {
        card: ShockCard,
    },
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CommandResult {
    pub ok: bool,
    pub message: String,
    pub chronicle_id: Option<ChronicleId>,
}

impl CommandResult {
    pub fn ok(msg: impl Into<String>) -> Self {
        Self {
            ok: true,
            message: msg.into(),
            chronicle_id: None,
        }
    }

    pub fn err(msg: impl Into<String>) -> Self {
        Self {
            ok: false,
            message: msg.into(),
            chronicle_id: None,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SaveError {
    pub message: String,
}

impl std::fmt::Display for SaveError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "SaveError: {}", self.message)
    }
}

impl std::error::Error for SaveError {}

// ============================================================================
// 9. Authoritative SimDiagnostics (All 31 Forbidden Invariants + Liveness)
// ============================================================================

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct SimDiagnostics {
    // --- 31 Hard Forbidden Counters (ALL MUST == 0!) ---
    pub water_walking_entities: u32,
    pub ships_blocked_by_islands: u32,
    pub landlocked_trade_ports: u32,
    pub puddle_fishing_camps: u32,
    pub in_field_walk_home_aborts: u32,
    pub siege_breaches_by_civilians: u32,
    pub stone_walls_without_masonry: u32,
    pub unresearched_market_buildings: u32,
    pub unknown_cross_town_leaks: u32,
    pub wrong_known_world_denominator: u32,
    pub early_archetypes_before_y20: u32,
    pub close_or_young_divergences: u32,
    pub nameless_entities_or_cultures: u32,
    pub duplicate_hybrid_traditions: u32,
    pub colony_dumped_while_empty_islands_exist: u32,
    pub overseas_colony_zero_tech_or_no_pier: u32,
    pub amphibious_landed_inside_walls: u32,
    pub amphibious_siege_without_blockade: u32,
    pub decorative_only_mythic_sites: u32,
    pub duplicate_mythic_artifacts: u32,
    pub living_ashes_relics: u32,
    pub imprisoned_own_faith_leader: u32,
    pub self_vassal_or_stale_vassal_king_titles: u32,
    pub crown_domain_and_vassal_conflict: u32,
    pub archon_or_ruler_misclassified_bar: u32,
    pub ruler_or_priest_doing_tenant_labor: u32,
    pub exiled_inside_banishing_town: u32,
    pub boom_during_crisis_or_wrong_econ_cause: u32,
    pub war_score_desync_truce_overlap_or_revolt_12yr: u32,
    pub contradictory_era_gear_milestone_step_or_weather: u32,
    pub post_load_state_or_metadata_mismatch: u32,

    // Additional structural zero-counters
    pub orphaned_dangling_ids: u32,
    pub headless_realms: u32,
    pub dual_capital_rulers: u32,
    pub multi_faction_members: u32,
    pub child_illegal_actions: u32,
    pub bloodless_conquest_adventures: u32,
    pub truce_violations: u32,
    pub slain_and_captured_same_person: u32,
    pub bloodless_battle_logs: u32,
    pub zero_convert_chronicle_spam: u32,
    pub uninitialized_year1_zero_pop_towns: u32,

    // --- 7 Critical pp. 43-80 Forbidden Counters (ALL MUST == 0!) ---
    pub illegal_town_independence: u32,
    pub war_score_100_snapback: u32,
    pub siege_without_active_war: u32,
    pub adult_under_child_regent: u32,
    pub traitor_remains_heir: u32,
    pub peace_driver_while_at_war: u32,
    pub vassal_foreign_war_drift: u32,

    // --- Organic Liveness & Richness Metrics ---
    pub living_population: u32,
    pub living_towns: u32,
    pub historical_ruins: u32,
    pub starting_ancestral_cultures: u32,
    pub living_cultures: u32,
    pub living_faiths: u32,
    pub distinct_ways_of_life: u32,
    pub sacred_city_share_pct: u8,
    pub highest_era_reached: u8,
    pub de_jure_duchies_created: u32,
    pub de_jure_vassal_kingdoms_created: u32,
    pub de_jure_drifts_completed: u32,
    pub de_jure_empires_cemented: u32,
    pub ai_traitor_revocations: u32,
    pub personal_unions_formed: u32,
    pub active_ai_schemes: u32,
    pub total_schemes_started: u32,
    pub sieges_fallen: u32,
    pub army_field_camps: u32,
    pub army_forages: u32,
    pub overseas_colonies_founded: u32,
    pub naval_battles_fought: u32,
    pub active_ships: u32,
    pub mythic_sites_placed: u32,
    pub mythic_delves_completed: u32,
    pub mythic_artifacts_unearthed: u32,
    pub mythic_artifacts_changed_hands: u32,
    pub world_omens_fired: u32,
    pub children_of_prophecy: u32,
    pub bloodlines_founded: u32,
    pub peacetime_gatherings_held: u32,
    pub milestones_unlocked: u8,
    pub higher_gear_battles: u32,
    pub higher_gear_wins: u32,
    pub route_failure_rate_pct: u8,
    // Wave A Grand-Empire & Alliance Liveness Metrics
    pub alliance_calls_honoured: u32,
    pub allied_armies_fought: u32,
    pub allied_siege_reliefs: u32,
    pub intra_realm_relief_shipments: u32,
    pub crown_infra_grants: u32,
    pub new_world_intra_colony_trades: u32,
    pub archipelago_colonies_by_y100: u32,
    pub higher_power_battles: u32,
    pub higher_power_wins: u32,
    pub higher_power_win_rate: f32,

    // --- v4 Sprint 3-8 Forbidden Counters (ALL MUST == 0!) ---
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

    // --- v4 Sprint 3-8 Liveness Metrics ---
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

    // --- v5 Sprint 31-32 Forbidden Counters (ALL MUST == 0!) ---
    #[serde(default)]
    pub noble_land_without_fields: u32,
    #[serde(default)]
    pub lingering_battle_anims: u32,
    #[serde(default)]
    pub duplicate_or_malformed_realm_names: u32,
    #[serde(default)]
    pub contradictory_bloc_nature: u32,
    #[serde(default)]
    pub insult_card_spam: u32,
    #[serde(default)]
    pub fake_teleported_contacts: u32,

    // --- v5 Liveness Metrics ---
    #[serde(default)]
    pub physical_first_contacts: u32,

    // --- v6 Hard Forbidden Counters (ALL MUST == 0!) ---
    #[serde(default)]
    pub zero_cargo_outbound_caravans: u32,
    #[serde(default)]
    pub one_member_camps: u32,
    #[serde(default)]
    pub camp_inside_town_or_on_road: u32,
    #[serde(default)]
    pub outlaw_inside_town: u32,
    #[serde(default)]
    pub wall_on_mythic_site: u32,

    // --- v7 Hard Forbidden Counters (ALL MUST == 0!) ---
    #[serde(default)]
    pub stuck_armies: u32,
    #[serde(default)]
    pub disconnected_same_landmass_towns: u32,
    #[serde(default)]
    pub role_leaked_interactions: u32,

    // --- Wave 5 Hard Forbidden Counters (ALL MUST == 0!) ---
    #[serde(default)]
    pub duplicate_title_rulers: u32,
    #[serde(default)]
    pub outlaw_owned_properties: u32,
    #[serde(default)]
    pub hostage_outside_captor_realm: u32,
    #[serde(default)]
    pub commoner_royal_alliances: u32,
    #[serde(default)]
    pub ruler_living_outside_ruled_realm: u32,

    // --- Wave 6 Hard Forbidden Counters (16 new -> 89 total, ALL MUST == 0!) ---
    #[serde(default)]
    pub dangling_arc_actor_or_town: u32,
    #[serde(default)]
    pub dangling_struggle_or_shock_ref: u32,
    #[serde(default)]
    pub gold_conservation_drift: u32,
    #[serde(default)]
    pub memory_bank_slot_overflow: u32,
    #[serde(default)]
    pub landmark_mythic_or_wall_overlap: u32,
    #[serde(default)]
    pub biome_cap_or_precept_contradiction: u32,
    #[serde(default)]
    pub ore_reserve_underflow_or_negative_scar: u32,
    #[serde(default)]
    pub fracture_orphaned_vassal_or_army: u32,
    #[serde(default)]
    pub refugee_or_defector_water_walking: u32,
    #[serde(default)]
    pub stu_tracker_count_desync: u32,
    #[serde(default)]
    pub dangling_play_or_domicile_ref: u32,
    #[serde(default)]
    pub domicile_gold_conservation: u32,
    #[serde(default)]
    pub trade_post_landlocked_or_ruined: u32,
    #[serde(default)]
    pub timelapse_frame_monotonic: u32,
    #[serde(default)]
    pub persistent_inland_exclaves: u32,
    #[serde(default)]
    pub disconnected_peace_annexation: u32,

    // --- Wave 6B Closed-System Demographic Conservation (89 -> 91 total, ALL MUST == 0!) ---
    #[serde(default)]
    pub closed_population_violations: u32,
    #[serde(default)]
    pub orphaned_wanderer_or_refugee: u32,

    // --- Wave 6C Faith Head & Cultural Tradition Coherence (91 -> 92 total, ALL MUST == 0!) ---
    #[serde(default)]
    pub shared_head_of_faith_or_antagonistic_traditions: u32,

    // --- v7 Liveness Metrics ---
    #[serde(default)]
    pub inland_colonies_founded: u32,
}

impl SimDiagnostics {
    pub fn total_forbidden_violations(&self) -> u32 {
        self.water_walking_entities
            + self.ships_blocked_by_islands
            + self.landlocked_trade_ports
            + self.puddle_fishing_camps
            + self.in_field_walk_home_aborts
            + self.siege_breaches_by_civilians
            + self.stone_walls_without_masonry
            + self.unresearched_market_buildings
            + self.unknown_cross_town_leaks
            + self.wrong_known_world_denominator
            + self.early_archetypes_before_y20
            + self.close_or_young_divergences
            + self.nameless_entities_or_cultures
            + self.duplicate_hybrid_traditions
            + self.colony_dumped_while_empty_islands_exist
            + self.overseas_colony_zero_tech_or_no_pier
            + self.amphibious_landed_inside_walls
            + self.amphibious_siege_without_blockade
            + self.decorative_only_mythic_sites
            + self.duplicate_mythic_artifacts
            + self.living_ashes_relics
            + self.imprisoned_own_faith_leader
            + self.self_vassal_or_stale_vassal_king_titles
            + self.crown_domain_and_vassal_conflict
            + self.archon_or_ruler_misclassified_bar
            + self.ruler_or_priest_doing_tenant_labor
            + self.exiled_inside_banishing_town
            + self.boom_during_crisis_or_wrong_econ_cause
            + self.war_score_desync_truce_overlap_or_revolt_12yr
            + self.contradictory_era_gear_milestone_step_or_weather
            + self.post_load_state_or_metadata_mismatch
            + self.orphaned_dangling_ids
            + self.headless_realms
            + self.dual_capital_rulers
            + self.multi_faction_members
            + self.child_illegal_actions
            + self.bloodless_conquest_adventures
            + self.truce_violations
            + self.slain_and_captured_same_person
            + self.bloodless_battle_logs
            + self.zero_convert_chronicle_spam
            + self.uninitialized_year1_zero_pop_towns
            + self.illegal_town_independence
            + self.war_score_100_snapback
            + self.siege_without_active_war
            + self.adult_under_child_regent
            + self.traitor_remains_heir
            + self.peace_driver_while_at_war
            + self.vassal_foreign_war_drift
            + self.independent_newly_founded_colony
            + self.iron_producer_no_iron_bug
            + self.late_first_field_spam
            + self.besieged_or_revolting_towns_booming
            + self.indebted_town_booming
            + self.noble_land_without_fields
            + self.lingering_battle_anims
            + self.duplicate_or_malformed_realm_names
            + self.contradictory_bloc_nature
            + self.insult_card_spam
            + self.fake_teleported_contacts
            + self.zero_cargo_outbound_caravans
            + self.one_member_camps
            + self.camp_inside_town_or_on_road
            + self.outlaw_inside_town
            + self.wall_on_mythic_site
            + self.stuck_armies
            + self.disconnected_same_landmass_towns
            + self.role_leaked_interactions
            + self.duplicate_title_rulers
            + self.outlaw_owned_properties
            + self.hostage_outside_captor_realm
            + self.commoner_royal_alliances
            + self.ruler_living_outside_ruled_realm
            + self.dangling_arc_actor_or_town
            + self.dangling_struggle_or_shock_ref
            + self.gold_conservation_drift
            + self.memory_bank_slot_overflow
            + self.landmark_mythic_or_wall_overlap
            + self.biome_cap_or_precept_contradiction
            + self.ore_reserve_underflow_or_negative_scar
            + self.fracture_orphaned_vassal_or_army
            + self.refugee_or_defector_water_walking
            + self.stu_tracker_count_desync
            + self.dangling_play_or_domicile_ref
            + self.domicile_gold_conservation
            + self.trade_post_landlocked_or_ruined
            + self.timelapse_frame_monotonic
            + self.persistent_inland_exclaves
            + self.disconnected_peace_annexation
            + self.closed_population_violations
            + self.orphaned_wanderer_or_refugee
            + self.shared_head_of_faith_or_antagonistic_traditions
    }
}

// ============================================================================
// 10. Wave 6 Story Engine, Memory Banks, Geopolitics, Domiciles & Timelapse
// ============================================================================

#[derive(Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash, Debug, Default, Serialize, Deserialize)]
pub enum DirectorPacing {
    Calm,
    #[default]
    Normal,
    Dramatic,
}

#[derive(Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash, Debug, Default, Serialize, Deserialize)]
pub enum DirectorPhase {
    #[default]
    BuildUp,
    Peak,
    Relax,
    Recovery,
}

#[derive(Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash, Debug, Serialize, Deserialize)]
pub enum ShockCard {
    VolcanicWinter,
    RedDeath,
    GreatSteppeHorde,
    SchismCouncil,
}

impl ShockCard {
    pub const ALL: [ShockCard; 4] = [
        Self::VolcanicWinter,
        Self::RedDeath,
        Self::GreatSteppeHorde,
        Self::SchismCouncil,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::VolcanicWinter => "Volcanic Winter",
            Self::RedDeath => "The Red Death",
            Self::GreatSteppeHorde => "Great Steppe Horde",
            Self::SchismCouncil => "Great Schism Council",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ActiveWorldShock {
    pub card: ShockCard,
    pub started_year: u32,
    pub ends_year: u32,
    pub target_town: Option<TownId>,
    pub target_realm: Option<TitleId>,
    pub summary: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct HistoricalDirector {
    pub phase: DirectorPhase,
    pub phase_years_elapsed: u16,
    pub tension: u8,
    pub deck: Vec<ShockCard>,
    pub active_shocks: Vec<ActiveWorldShock>,
    pub total_shocks_triggered: u32,
    #[serde(default)]
    pub cooldown_until_year: u32,
}

impl HistoricalDirector {
    #[inline]
    pub fn has_volcanic_winter(&self) -> bool {
        self.active_shocks
            .iter()
            .any(|s| s.card == ShockCard::VolcanicWinter)
    }
}

#[derive(Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash, Debug, Serialize, Deserialize)]
pub enum MemoryGroup {
    Personal,
    World,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TimedMemory {
    pub year: u32,
    pub group: MemoryGroup,
    pub weight: u8,
    pub tag: String,
    pub text: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CoreMemory {
    pub year: u32,
    pub tag: String,
    pub text: String,
    pub origin_chronicle_id: Option<ChronicleId>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct NotableMemoryBank {
    pub personal: Vec<TimedMemory>, // MAX 6
    pub world: Vec<TimedMemory>,    // MAX 6
    pub core: Option<CoreMemory>,
}

#[derive(Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash, Debug, Default, Serialize, Deserialize)]
pub enum ArcStage {
    #[default]
    Seeded,
    Rising,
    Climax,
    Resolved,
    Failed,
}

#[derive(Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash, Debug, Serialize, Deserialize)]
pub enum StoryArcKind {
    ExiledPretender,
    MasterDefection,
    BloodFeud,
    ProphetSchism,
    MerchantMonopolist,
    BorderWarden,
    PeasantTribune,
    LostHeirloomQuest,
}

impl StoryArcKind {
    pub const ALL: [StoryArcKind; 8] = [
        Self::ExiledPretender,
        Self::MasterDefection,
        Self::BloodFeud,
        Self::ProphetSchism,
        Self::MerchantMonopolist,
        Self::BorderWarden,
        Self::PeasantTribune,
        Self::LostHeirloomQuest,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::ExiledPretender => "Exiled Pretender",
            Self::MasterDefection => "Master Defection",
            Self::BloodFeud => "Blood Feud",
            Self::ProphetSchism => "Prophet Schism",
            Self::MerchantMonopolist => "Merchant Monopolist",
            Self::BorderWarden => "Border Warden",
            Self::PeasantTribune => "Peasant Tribune",
            Self::LostHeirloomQuest => "Lost Heirloom Quest",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct StoryArc {
    pub id: u32,
    pub kind: StoryArcKind,
    pub stage: ArcStage,
    pub title: String,
    pub primary_actor: PersonId,
    pub secondary_actor: Option<PersonId>,
    pub town_id: TownId,
    pub target_town: Option<TownId>,
    pub started_year: u32,
    pub progress: u8,
    pub summary: String,
    #[serde(default)]
    pub event_log: Vec<String>,
}

#[derive(Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash, Debug, Default, Serialize, Deserialize)]
pub enum StrugglePhase {
    #[default]
    Opportunity,
    Hostility,
    Conciliation,
    Ended,
}

#[derive(Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash, Debug, Serialize, Deserialize)]
pub enum StruggleCatalyst {
    BorderSkirmish,
    SiegeFall,
    TradePact,
    RoyalMarriage,
    FaithConversion,
    Embargo,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RegionalStruggle {
    pub id: u32,
    pub name: String,
    pub region_id: RegionId,
    pub phase: StrugglePhase,
    pub hostility_pts: u16,
    pub conciliation_pts: u16,
    pub participating_realms: Vec<TitleId>,
    pub started_year: u32,
    pub ended_year: Option<u32>,
    pub ends_when: String,
    #[serde(default)]
    pub event_log: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct HistoricSite {
    pub id: u32,
    pub name: String,
    pub tile: (u16, u16),
    pub year: u32,
    pub casualties: u32,
    pub description: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct StUSurpriseTracker {
    pub seen_bits: u64,
    pub turning_point_count: u32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DiplomaticPlay {
    pub id: u32,
    pub initiator_realm: TitleId,
    pub target_realm: TitleId,
    pub target_town: Option<TownId>,
    pub demand_label: String,
    pub escalation: u8,
    pub supporters_atk: Vec<TitleId>,
    pub supporters_def: Vec<TitleId>,
    pub started_year: u32,
    pub resolves_year: u32,
    pub resolved: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ForeignTradePost {
    pub id: u32,
    pub owner_realm: TitleId,
    pub host_town: TownId,
    pub built_year: u32,
    pub active: bool,
    pub seasonal_revenue: u32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SpyNetwork {
    pub id: u32,
    pub owner_realm: TitleId,
    pub target_town: TownId,
    pub strength: u8,
    pub compromised: bool,
    #[serde(default)]
    pub last_operation: Option<String>,
    #[serde(default)]
    pub ops_completed: u16,
    #[serde(default)]
    pub operation_log: Vec<String>,
}

#[derive(Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash, Debug, Serialize, Deserialize)]
pub enum DomicileKind {
    AdventurerCamp,
    OutlawHideout,
    MonasticHermitage,
    MerchantCaravanserai,
}

#[derive(Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash, Debug, Serialize, Deserialize)]
pub enum CampPurpose {
    RelicDelving,
    MercenaryService,
    Raiding,
    Preaching,
    Trading,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LandlessDomicile {
    pub id: u32,
    pub name: String,
    pub kind: DomicileKind,
    pub purpose: CampPurpose,
    pub leader_id: PersonId,
    pub members: Vec<PersonId>,
    pub tile: (u16, u16),
    pub treasury: u32,
    pub provisions: u16,
    pub active: bool,
    pub founded_year: u32,
}

#[derive(Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash, Debug, Serialize, Deserialize)]
pub enum MilestoneTier {
    Bronze,
    Silver,
    Gold,
    Mythic,
}

#[derive(Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash, Debug, Serialize, Deserialize)]
pub enum MilestoneKind {
    FirstHearth,
    FirstFarm,
    FirstPier,
    FirstContact,
    FirstGuild,
    FirstDuchy,
    FirstKingdom,
    FirstEmpire,
    GreatCathedralBuilt,
    FirstOverseasColony,
    FirstInlandColony,
    ThousandSouls,
    TwoThousandSouls,
    FirstSchism,
    FirstReformation,
    FirstHybridCulture,
    FirstDivergentCulture,
    EraThreeReached,
    EraFourReached,
    EraFiveReached,
    EraSixReached,
    StruggleResolved,
    EmpireRestored,
    WorldShockSurvived,
    FirstTradeLeague,
    FirstSpyGateSabotage,
    MasterworkHoard,
    ThousandYears,
}

impl MilestoneKind {
    pub const ALL: [MilestoneKind; 28] = [
        Self::FirstHearth,
        Self::FirstFarm,
        Self::FirstPier,
        Self::FirstContact,
        Self::FirstGuild,
        Self::FirstDuchy,
        Self::FirstKingdom,
        Self::FirstEmpire,
        Self::GreatCathedralBuilt,
        Self::FirstOverseasColony,
        Self::FirstInlandColony,
        Self::ThousandSouls,
        Self::TwoThousandSouls,
        Self::FirstSchism,
        Self::FirstReformation,
        Self::FirstHybridCulture,
        Self::FirstDivergentCulture,
        Self::EraThreeReached,
        Self::EraFourReached,
        Self::EraFiveReached,
        Self::EraSixReached,
        Self::StruggleResolved,
        Self::EmpireRestored,
        Self::WorldShockSurvived,
        Self::FirstTradeLeague,
        Self::FirstSpyGateSabotage,
        Self::MasterworkHoard,
        Self::ThousandYears,
    ];

    pub const fn tier(self) -> MilestoneTier {
        match self {
            Self::FirstHearth
            | Self::FirstFarm
            | Self::FirstPier
            | Self::FirstContact
            | Self::FirstGuild
            | Self::FirstDuchy
            | Self::FirstInlandColony => MilestoneTier::Bronze,
            Self::FirstKingdom
            | Self::FirstOverseasColony
            | Self::ThousandSouls
            | Self::FirstSchism
            | Self::FirstHybridCulture
            | Self::EraThreeReached
            | Self::FirstTradeLeague => MilestoneTier::Silver,
            Self::FirstEmpire
            | Self::GreatCathedralBuilt
            | Self::TwoThousandSouls
            | Self::FirstReformation
            | Self::FirstDivergentCulture
            | Self::EraFourReached
            | Self::EraFiveReached
            | Self::FirstSpyGateSabotage
            | Self::MasterworkHoard => MilestoneTier::Gold,
            Self::EraSixReached
            | Self::StruggleResolved
            | Self::EmpireRestored
            | Self::WorldShockSurvived
            | Self::ThousandYears => MilestoneTier::Mythic,
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::FirstHearth => "First Hearth",
            Self::FirstFarm => "First Harvest",
            Self::FirstPier => "First Pier",
            Self::FirstContact => "First Contact",
            Self::FirstGuild => "Chartered Guild",
            Self::FirstDuchy => "First Duchy",
            Self::FirstKingdom => "First Kingdom",
            Self::FirstEmpire => "First Empire",
            Self::GreatCathedralBuilt => "Great Cathedral",
            Self::FirstOverseasColony => "Overseas Colony",
            Self::FirstInlandColony => "Inland Colony",
            Self::ThousandSouls => "1,000 Souls",
            Self::TwoThousandSouls => "2,000 Souls",
            Self::FirstSchism => "Great Schism",
            Self::FirstReformation => "Reformation",
            Self::FirstHybridCulture => "Hybrid Culture",
            Self::FirstDivergentCulture => "Divergent Culture",
            Self::EraThreeReached => "Era III: Guilds",
            Self::EraFourReached => "Era IV: Renaissance",
            Self::EraFiveReached => "Era V: Gunpowder",
            Self::EraSixReached => "Era VI: Enlightenment",
            Self::StruggleResolved => "Struggle Ended",
            Self::EmpireRestored => "Empire Restored",
            Self::WorldShockSurvived => "Black Swan Survived",
            Self::FirstTradeLeague => "Trade League",
            Self::FirstSpyGateSabotage => "Gates Betrayed",
            Self::MasterworkHoard => "Masterwork Hoard",
            Self::ThousandYears => "A Thousand Years",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MilestoneRecord {
    pub kind: MilestoneKind,
    pub unlocked_year: u32,
    pub description: String,
}

#[derive(Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash, Debug, Serialize, Deserialize)]
pub enum PinnedEntity {
    Person(PersonId),
    Town(TownId),
    Title(TitleId),
    Artifact(ArtifactId),
    Culture(CultureId),
    Faith(FaithId),
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TimelapseFrame {
    pub year: u32,
    pub total_pop: u32,
    pub town_owners: Vec<(TownId, Option<TitleId>, u8)>,
}
