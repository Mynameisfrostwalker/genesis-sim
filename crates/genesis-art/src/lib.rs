//! `genesis-art`: Procedural 16x16 medieval pixel-art tile/sprite atlas,
//! 32x32 procedural Character Portraits, fast viewport-culled software RGBA
//! framebuffer renderer, dynamic lighting & weather, minimap, and PNG exporter.

pub mod palette;
pub mod portraits;
pub mod renderer;
pub mod sprites;
pub mod tiles;

use genesis_sim::{PersonId, SimWorld, TownId};
use sprites::SpriteAtlas;
use std::path::Path;
use tiles::TileAtlas;

pub use renderer::{economy_heat_rgb, unrest_heat_rgb};

/// Owned RGBA8 software framebuffer (`width * height * 4` bytes).
#[derive(Clone, Debug)]
pub struct RgbaBuffer {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>, // width * height * 4 RGBA8
}

/// Interactive cartographic overlay modes matching the bottom-left 2x3 HUD grid.
#[derive(Copy, Clone, Eq, PartialEq, Debug, Default)]
pub enum MapMode {
    #[default]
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

impl From<genesis_sim::MapMode> for MapMode {
    fn from(m: genesis_sim::MapMode) -> Self {
        match m {
            genesis_sim::MapMode::Terrain => Self::Terrain,
            genesis_sim::MapMode::Realms => Self::Realms,
            genesis_sim::MapMode::Peoples => Self::Peoples,
            genesis_sim::MapMode::Faiths => Self::Faiths,
            genesis_sim::MapMode::Trade => Self::Trade,
            genesis_sim::MapMode::Unrest => Self::Unrest,
        }
    }
}

impl From<MapMode> for genesis_sim::MapMode {
    fn from(m: MapMode) -> Self {
        match m {
            MapMode::Terrain => Self::Terrain,
            MapMode::Realms => Self::Realms,
            MapMode::Peoples => Self::Peoples,
            MapMode::Faiths => Self::Faiths,
            MapMode::Trade => Self::Trade,
            MapMode::Unrest => Self::Unrest,
        }
    }
}

/// Viewport camera in world tile coordinates (`zoom 1.0 = 16 px/tile`, `0.35..=4.5`).
#[derive(Copy, Clone, Debug)]
pub struct CameraView {
    pub center_x: f32, // world tile coordinates (0..width)
    pub center_y: f32, // world tile coordinates (0..height)
    pub zoom: f32,     // 1.0 = 16 px per tile; range 0.35..=4.5
}

impl Default for CameraView {
    fn default() -> Self {
        Self {
            center_x: 112.0,
            center_y: 80.0,
            zoom: 1.5,
        }
    }
}

/// Per-frame rendering options & interactive selection state.
#[derive(Clone, Debug)]
pub struct RenderOptions {
    pub map_mode: MapMode,
    pub show_fog_of_war: bool,
    pub selected_town: Option<TownId>,
    pub selected_person: Option<PersonId>,
    pub hovered_tile: Option<(u16, u16)>,
    pub hovered_person: Option<PersonId>,
    pub inhabited_person: Option<PersonId>,
    pub anim_time_secs: f32,
    /// Smooth sub-tile walking interpolation factor in `[0.0, 1.0]` (defaults to `1.0`).
    pub subtick_alpha: f32,
    /// Continuous day-cycle position in `[0.0, 1.0)` (`0.0` Dawn, `0.33` Day, `0.62` Dusk, `0.85` Night).
    pub day_time_01: f32,
    /// When `true` (`10x`/`100x`), disables dynamic day/night tinting & torchlight to prevent strobing.
    pub fast_forward_mode: bool,
}

impl Default for RenderOptions {
    fn default() -> Self {
        Self {
            map_mode: MapMode::Terrain,
            show_fog_of_war: false,
            selected_town: None,
            selected_person: None,
            hovered_tile: None,
            hovered_person: None,
            inhabited_person: None,
            anim_time_secs: 0.0,
            subtick_alpha: 1.0,
            day_time_01: 0.35,
            fast_forward_mode: false,
        }
    }
}

/// Procedural pixel-art rendering engine with pre-baked zero-external-asset atlases.
pub struct ArtEngine {
    tile_atlas: TileAtlas,
    sprite_atlas: SpriteAtlas,
}

impl Default for ArtEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl ArtEngine {
    pub fn new() -> Self {
        Self {
            tile_atlas: TileAtlas::new(),
            sprite_atlas: SpriteAtlas::new(),
        }
    }

    pub fn render_world(
        &self,
        world: &SimWorld,
        cam: &CameraView,
        opts: &RenderOptions,
        out_w: u32,
        out_h: u32,
    ) -> RgbaBuffer {
        renderer::render_world(&self.tile_atlas, &self.sprite_atlas, world, cam, opts, out_w, out_h)
    }

    /// Zero-allocation world render into a caller-owned `RgbaBuffer` (`R-1`).
    #[allow(clippy::too_many_arguments)]
    pub fn render_world_into(
        &self,
        world: &SimWorld,
        cam: &CameraView,
        opts: &RenderOptions,
        out_w: u32,
        out_h: u32,
        dst: &mut RgbaBuffer,
    ) {
        renderer::render_world_into(
            &self.tile_atlas,
            &self.sprite_atlas,
            world,
            cam,
            opts,
            out_w,
            out_h,
            dst,
        );
    }

    #[allow(clippy::too_many_arguments)]
    pub fn render_minimap(
        &self,
        world: &SimWorld,
        map_mode: MapMode,
        cam: &CameraView,
        view_w: u32,
        view_h: u32,
        out_w: u32,
        out_h: u32,
    ) -> RgbaBuffer {
        renderer::render_minimap(world, map_mode, cam, view_w, view_h, out_w, out_h)
    }

    /// Renders the static minimap base (terrain, territory overlay, mythic sites, towns)
    /// WITHOUT the yellow camera viewport box so the UI can cache it and draw the camera box at 60 FPS.
    pub fn render_minimap_base(
        &self,
        world: &SimWorld,
        map_mode: MapMode,
        out_w: u32,
        out_h: u32,
    ) -> RgbaBuffer {
        renderer::render_minimap_base(world, map_mode, out_w, out_h)
    }

    /// Renders a zoomed/panned minimap region `(view_x0..view_x0+view_w, view_y0..view_y0+view_h)`.
    #[allow(clippy::too_many_arguments)]
    pub fn render_minimap_base_region(
        &self,
        world: &SimWorld,
        map_mode: MapMode,
        view_x0: f32,
        view_y0: f32,
        view_w_tiles: f32,
        view_h_tiles: f32,
        out_w: u32,
        out_h: u32,
    ) -> RgbaBuffer {
        renderer::render_minimap_base_region(
            world,
            map_mode,
            view_x0,
            view_y0,
            view_w_tiles,
            view_h_tiles,
            out_w,
            out_h,
        )
    }

    pub fn render_portrait(&self, world: &SimWorld, person: PersonId) -> RgbaBuffer {
        portraits::render_portrait(world, person)
    }

    /// Curated 24-color high-contrast RGB palette (WCAG relative luminance >= 0.35 against #1B202D).
    pub fn palette_color(color_idx: u8) -> [u8; 3] {
        palette::palette_color(color_idx)
    }

    /// Faith map-mode color (identical permutation used by Faiths map overlay & legend).
    pub fn faith_palette_color(color_idx: u8) -> [u8; 3] {
        palette::faith_palette_color(color_idx)
    }

    pub fn export_png(buf: &RgbaBuffer, path: &Path) -> Result<(), String> {
        renderer::export_png(buf, path)
    }

    /// Renders a showcase atlas PNG containing terrain, walls, all 19 buildings,
    /// all 12 glowing Mythic Sites, all 6 ships + harbor blockade chain, siege engines,
    /// atomic villagers, and the 24-color palette.
    pub fn render_atlas_preview(&self) -> RgbaBuffer {
        renderer::render_atlas_preview(&self.tile_atlas, &self.sprite_atlas)
    }
}

/// Convenience one-shot headless PNG world exporter for automated QA verification.
pub fn export_world_png(
    world: &SimWorld,
    cam: &CameraView,
    opts: &RenderOptions,
    out_w: u32,
    out_h: u32,
    path: &Path,
) -> Result<(), String> {
    let engine = ArtEngine::new();
    let buf = engine.render_world(world, cam, opts, out_w, out_h);
    ArtEngine::export_png(&buf, path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use genesis_sim::{
        ActivityMode, Building, BuildingId, BuildingKind, CampId, CampKind, CarryKind,
        CharacterAppearance, ClimateState, CraftKind, Culture, CultureId, DailyOrder, DayPhase,
        DeerHerd, Faith, FaithId, FoundingOrigin, Gender, GovernmentForm, GreatWorkKind, House,
        HouseId, LandlessCamp, MythicSite, Person, PersonId, PowerBlocs, PrayerId, PrayerKind,
        PrayerRequest, RegionId, RoadTier, Scaffold, ScaffoldId, Season, SettlementStage, Ship,
        ShipId, ShipKind, Siege, SimClock, SimRng, SiteId, SiteKind, SocialRole, SuccessionLaw,
        TerrainKind, Tile, Title, TitleId, TitleTier, Town, TownId, TownLockLedger, TownTask,
        Trait, VisualScene, VisualSceneKind, WallKind, WarDirective, WarId, WayOfLife, WeatherKind,
        WorldPreset, WorldRules, WorldTopology,
    };
    use std::collections::{BTreeMap, BTreeSet};

    /// Builds a compact deterministic synthetic SimWorld directly (zero dependency
    /// on worldgen internals) exercising terrains, walls, buildings, scaffolds,
    /// all 12 Mythic Sites, ships, blockades, sieges, camps, deer, and villagers.
    fn build_synthetic_test_world() -> SimWorld {
        let w = 48u16;
        let h = 36u16;
        let mut tiles = Vec::with_capacity((w as usize) * (h as usize));
        for y in 0..h {
            for x in 0..w {
                let terrain = if x < 5 || x >= w - 5 || y < 4 || y >= h - 4 {
                    TerrainKind::DeepOcean
                } else if x == 5 || x == w - 6 || y == 4 || y == h - 5 {
                    TerrainKind::ShallowWater
                } else if x == 6 || x == w - 7 {
                    TerrainKind::BeachSand
                } else if y == 18 && x > 6 && x < w - 7 {
                    TerrainKind::River
                } else if x > 32 && y < 12 {
                    TerrainKind::Mountain
                } else if x > 28 && y < 14 {
                    TerrainKind::Hills
                } else if x < 14 && y < 14 {
                    TerrainKind::DenseDeepwoods
                } else if y > 24 && x > 26 {
                    TerrainKind::Steppe
                } else {
                    TerrainKind::Plains
                };

                let owner_town = if (10..=26).contains(&x) && (10..=26).contains(&y) {
                    Some(TownId::new(0))
                } else {
                    None
                };

                tiles.push(Tile {
                    terrain,
                    elevation: 64,
                    fertility: 75,
                    forest_density: 40,
                    ore_richness: 20,
                    road: if (16..=20).contains(&x) && (15..=17).contains(&y) {
                        RoadTier::Cobble
                    } else if x == 18 && (11..=25).contains(&y) {
                        RoadTier::Dirt
                    } else {
                        RoadTier::None
                    },
                    road_traffic: 10,
                    wall: WallKind::None,
                    wall_owner_town: None,
                    bridge: if x == 18 && y == 18 {
                        genesis_sim::BridgeMaterial::StoneArch
                    } else {
                        genesis_sim::BridgeMaterial::None
                    },
                    has_canal: false,
                    has_levee: false,
                    building: None,
                    site: None,
                    ruin: None,
                    region_id: RegionId::new(0),
                    owner_town,
                });
            }
        }

        // Fortification ring around (14..=22, 13..=21)
        let idx = |x: u16, y: u16| (y as usize) * (w as usize) + (x as usize);
        for x in 14..=22 {
            tiles[idx(x, 13)].wall = if x == 18 { WallKind::Gatehouse } else { WallKind::StoneWall };
            tiles[idx(x, 13)].wall_owner_town = Some(TownId::new(0));
            tiles[idx(x, 21)].wall = if x == 18 { WallKind::Gatehouse } else { WallKind::StoneWall };
            tiles[idx(x, 21)].wall_owner_town = Some(TownId::new(0));
        }
        for y in 14..=20 {
            tiles[idx(14, y)].wall = if y == 18 { WallKind::WaterGate } else { WallKind::StoneWall };
            tiles[idx(14, y)].wall_owner_town = Some(TownId::new(0));
            tiles[idx(22, y)].wall = if y == 18 { WallKind::WaterGate } else { WallKind::StoneWall };
            tiles[idx(22, y)].wall_owner_town = Some(TownId::new(0));
        }
        for &(cx, cy) in &[(14, 13), (22, 13), (14, 21), (22, 21)] {
            tiles[idx(cx, cy)].wall = WallKind::Watchtower;
        }

        // Place sample buildings inside & outside the walls (incl. 4 crop stages, overgrown cottage, Great Work)
        type TestBldgDef = (BuildingKind, u8, (u16, u16), u8, u8, Option<GreatWorkKind>);
        let bldg_defs: [TestBldgDef; 18] = [
            (BuildingKind::TownHall, 4, (18, 16), 0, 0, None),
            (BuildingKind::Temple, 4, (16, 15), 0, 0, Some(GreatWorkKind::GreatCathedral)),
            (BuildingKind::Dwelling, 3, (15, 16), 0, 0, None),
            (BuildingKind::Dwelling, 2, (15, 14), 0, 5, None), // Overgrown abandoned cottage
            (BuildingKind::Dwelling, 4, (20, 16), 0, 0, None),
            (BuildingKind::TownHall, 3, (21, 15), 0, 0, Some(GreatWorkKind::GrandMonument)),
            (BuildingKind::Market, 1, (19, 17), 0, 0, None),
            (BuildingKind::Library, 1, (20, 15), 0, 0, None),
            (BuildingKind::Apothecary, 1, (15, 19), 0, 0, None),
            (BuildingKind::Windmill, 1, (16, 19), 0, 0, None),
            (BuildingKind::Smithy, 1, (19, 19), 0, 0, None),
            (BuildingKind::Kiln, 1, (20, 19), 0, 0, None),
            (BuildingKind::Tavern, 1, (17, 17), 0, 0, None),
            (BuildingKind::FarmPlot, 1, (12, 14), 10, 0, None), // Stage 0 tilled
            (BuildingKind::FarmPlot, 1, (12, 15), 40, 0, None), // Stage 1 sprouts
            (BuildingKind::FarmPlot, 1, (11, 15), 72, 0, None), // Stage 2 lush green
            (BuildingKind::FarmPlot, 1, (11, 14), 95, 0, None), // Stage 3 golden wheat
            (BuildingKind::Pasture, 1, (12, 16), 0, 0, None),
        ];
        let mut buildings = Vec::new();
        for (i, &(kind, tier, (bx, by), crop_growth, abandoned_years, great_work)) in
            bldg_defs.iter().enumerate()
        {
            let bid = BuildingId::new(i as u32);
            tiles[idx(bx, by)].building = Some(bid);
            buildings.push(Building {
                id: bid,
                town_id: TownId::new(0),
                kind,
                tier,
                tile: (bx, by),
                condition: 100,
                property_id: None,
                crop_growth,
                crop_kind: match i % 5 {
                    0 => genesis_sim::CropKind::Wheat,
                    1 => genesis_sim::CropKind::Flax,
                    2 => genesis_sim::CropKind::Barley,
                    3 => genesis_sim::CropKind::Rice,
                    _ => genesis_sim::CropKind::Rye,
                },
                soil_health: 95,
                abandoned_years,
                great_work,
            });
        }
        // Add coastal Stone Harbour dock
        let dock_id = BuildingId::new(buildings.len() as u32);
        tiles[idx(6, 18)].building = Some(dock_id);
        buildings.push(Building {
            id: dock_id,
            town_id: TownId::new(0),
            kind: BuildingKind::Dock,
            tier: 2,
            tile: (6, 18),
            condition: 100,
            property_id: None,
            crop_growth: 0,
            crop_kind: genesis_sim::CropKind::Wheat,
            soil_health: 100,
            abandoned_years: 0,
            great_work: None,
        });

        // Place 2 Mythic Sites (Obsidian Forge & Sunken Vault)
        let mythic_sites = vec![
            MythicSite {
                id: SiteId::new(0),
                kind: SiteKind::ObsidianForge,
                tile: (25, 14),
                controlling_town: Some(TownId::new(0)),
                discovered: true,
                delves_completed: 1,
                last_delved_year: Some(12),
                effect_ticks: 4,
            cooldown_until_year: 0,
            vault_era: 0,
            },
            MythicSite {
                id: SiteId::new(1),
                kind: SiteKind::SunkenVault,
                tile: (6, 14),
                controlling_town: Some(TownId::new(0)),
                discovered: true,
                delves_completed: 0,
                last_delved_year: None,
                effect_ticks: 2,
            cooldown_until_year: 0,
            vault_era: 0,
            },
        ];
        tiles[idx(25, 14)].site = Some(SiteId::new(0));
        tiles[idx(6, 14)].site = Some(SiteId::new(1));

        let titles = vec![Title {
            id: TitleId::new(0),
            tier: TitleTier::Kingdom,
            name: "Kingdom of Dramoor".to_string(),
            color_idx: 0,
            holder: Some(PersonId::new(0)),
            de_facto_liege: None,
            de_jure_liege: None,
            town_id: Some(TownId::new(0)),
            capital_town: Some(TownId::new(0)),
            government: GovernmentForm::FeudalMonarchy,
            succession_law: SuccessionLaw::Primogeniture,
            crown_authority: genesis_sim::AuthorityLevel::Medium,
            tax_law: genesis_sim::ObligationLevel::Normal,
            levy_law: genesis_sim::ObligationLevel::Normal,
            religious_policy_zealous: false,
            vassal_contract: None,
            de_jure_drift: None,
            tenure_years_under_liege: 10,
            crushed_rebellion_until_year: None,
            fealty_sworn_year: None,
            golden_age_years: 5,
            de_jure_cemented: false,
            legitimacy: 82,
            administrative_decadence: 0,
            regent: None,
            council: Default::default(),
            war_directive: WarDirective::Auto,
            created_year: 1,
            dissolved_year: None,
            founder_name: "Alaric".to_string(),
            peak_towns: 1,
            peak_tier: TitleTier::Kingdom,
            fall_cause: None,
            rally_cooldown_days: 0,
            last_law_change_year: 0,
            threat: 0,
            herd_strength: 0,
            vassal_obedience: 75,
        }];

        let people = vec![
            Person {
                id: PersonId::new(0),
                first_name: "Alaric".to_string(),
                house_id: HouseId::new(0),
                gender: Gender::Male,
                birth_year: 1,
                age: 38,
                alive: true,
                appearance: CharacterAppearance {
                    skin_tone_idx: 1,
                    hair_color_idx: 1,
                    hair_style_idx: 1,
                    tunic_color_idx: 0,
                },
                home_town: TownId::new(0),
                visited_towns: BTreeSet::from([TownId::new(0)]),
                tile: (18, 17),
                prev_tile: (17, 17),
                walk_target: None,
                walk_path: Vec::new(),
                carrying: CarryKind::None,
                vis: Default::default(),
                culture_id: CultureId::new(0),
                faith_id: Some(FaithId::new(0)),
                role: SocialRole::Ruler {
                    primary_title: TitleId::new(0),
                },
                occupation_locked: false,
            workplace: None,
                daily_order: DailyOrder::WorkFocus,
                activity: ActivityMode::InTown {
                    task: TownTask::Governing,
                },
                health: 95,
                hunger: 90,
                thirst: 90,
                energy: 90,
                company: 75,
                stress: 22,
                mind: Default::default(),
                traits: vec![Trait::Brave, Trait::Just],
                coping_traits: Vec::new(),
                skills: Default::default(),
                wealth: 450,
                prestige: 300,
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
            },
            Person {
                id: PersonId::new(1),
                first_name: "Elara".to_string(),
                house_id: HouseId::new(0),
                gender: Gender::Female,
                birth_year: 1,
                age: 64,
                alive: true,
                appearance: CharacterAppearance {
                    skin_tone_idx: 3,
                    hair_color_idx: 4,
                    hair_style_idx: 2,
                    tunic_color_idx: 4,
                },
                home_town: TownId::new(0),
                visited_towns: BTreeSet::from([TownId::new(0)]),
                tile: (17, 16),
                prev_tile: (17, 16),
                walk_target: None,
                walk_path: Vec::new(),
                carrying: CarryKind::Scroll,
                vis: Default::default(),
                culture_id: CultureId::new(0),
                faith_id: Some(FaithId::new(0)),
                role: SocialRole::Clergy {
                    faith: FaithId::new(0),
                    is_head: true,
                },
                occupation_locked: false,
            workplace: None,
                daily_order: DailyOrder::WorkFocus,
                activity: ActivityMode::InTown {
                    task: TownTask::Preaching,
                },
                health: 80,
                hunger: 85,
                thirst: 85,
                energy: 80,
                company: 70,
                stress: 76,
                mind: Default::default(),
                traits: vec![Trait::Zealous, Trait::Wrathful],
                coping_traits: Vec::new(),
                skills: Default::default(),
                wealth: 180,
                prestige: 220,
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
                blessed_until_year: Some(50),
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
            },
            Person {
                id: PersonId::new(2),
                first_name: "Pip".to_string(),
                house_id: HouseId::new(0),
                gender: Gender::Male,
                birth_year: 20,
                age: 11,
                alive: true,
                appearance: CharacterAppearance {
                    skin_tone_idx: 0,
                    hair_color_idx: 3,
                    hair_style_idx: 0,
                    tunic_color_idx: 2,
                },
                home_town: TownId::new(0),
                visited_towns: BTreeSet::from([TownId::new(0)]),
                tile: (19, 16),
                prev_tile: (19, 15),
                walk_target: None,
                walk_path: Vec::new(),
                carrying: CarryKind::Grain,
                vis: Default::default(),
                culture_id: CultureId::new(0),
                faith_id: None,
                role: SocialRole::Child,
                occupation_locked: false,
            workplace: None,
                daily_order: DailyOrder::RestRecover,
                activity: ActivityMode::InTown {
                    task: TownTask::Studying,
                },
                health: 100,
                hunger: 100,
                thirst: 100,
                energy: 100,
                company: 85,
                stress: 8,
                mind: Default::default(),
                traits: vec![Trait::Compassionate, Trait::Gregarious],
                coping_traits: Vec::new(),
                skills: Default::default(),
                wealth: 10,
                prestige: 5,
                gold_debt: 0,
                father: Some(PersonId::new(0)),
                mother: None,
                spouse: None,
                betrothal: None,
                children: Vec::new(),
                guardian: Some(PersonId::new(0)),
                wards: Vec::new(),
                is_diplomatic_hostage_of: None,
                is_bastard: false,
                is_knight: false,
                traitor_revocation_cause: false,
                exiled_from: None,
                child_of_prophecy: true,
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
            },
            Person {
                id: PersonId::new(3),
                first_name: "Garrick".to_string(),
                house_id: HouseId::new(0),
                gender: Gender::Male,
                birth_year: 5,
                age: 32,
                alive: true,
                appearance: CharacterAppearance {
                    skin_tone_idx: 5,
                    hair_color_idx: 0,
                    hair_style_idx: 3,
                    tunic_color_idx: 1,
                },
                home_town: TownId::new(0),
                visited_towns: BTreeSet::from([TownId::new(0)]),
                tile: (15, 17),
                prev_tile: (15, 18),
                walk_target: None,
                walk_path: Vec::new(),
                carrying: CarryKind::Timber,
                vis: Default::default(),
                culture_id: CultureId::new(0),
                faith_id: Some(FaithId::new(0)),
                role: SocialRole::Burgher {
                    craft: CraftKind::Blacksmith,
                    rank: genesis_sim::BurgherRank::Master,
                },
                occupation_locked: false,
            workplace: None,
                daily_order: DailyOrder::WorkFocus,
                activity: ActivityMode::InTown {
                    task: TownTask::TrainingAtArms,
                },
                health: 95,
                hunger: 90,
                thirst: 90,
                energy: 90,
                company: 75,
                stress: 30,
                mind: Default::default(),
                traits: vec![Trait::Diligent, Trait::Brave],
                coping_traits: Vec::new(),
                skills: Default::default(),
                wealth: 220,
                prestige: 60,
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
                is_knight: true,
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
            },
        ];

        let towns = vec![Town {
            id: TownId::new(0),
            name: "Dramoor".to_string(),
            alive: true,
            center: (18, 17),
            landmass_id: 1,
            barony_title: TitleId::new(0),
            culture_id: CultureId::new(0),
            faith_id: Some(FaithId::new(0)),
            founded_year: 1,
            founding_origin: FoundingOrigin::FirstSettlement,
            founded_by_town: None,
            colony_stage: genesis_sim::ColonyStage::Metropole,
            colonial_autonomy_desire: 0,
            stage: SettlementStage::City,
            camp_label: "Town".to_string(),
            way_of_life: WayOfLife::FeudalKingdom,
            way_of_life_adopted_year: Some(25),
            power_blocs: PowerBlocs {
                nobility: 40,
                burghers: 30,
                clergy: 20,
                folk: 10,
            },
            bloc_dominance_years: 10,
            residents: vec![PersonId::new(0), PersonId::new(1), PersonId::new(2), PersonId::new(3)],
            buildings: buildings.iter().map(|b| b.id).collect(),
            properties: Vec::new(),
            scaffolds: vec![ScaffoldId::new(0)],
            wall_tiles: Vec::new(),
            wall_tier: 2,
            wall_expanded_once: false,
            dock_tier: 2,
            port_tile: Some((6, 18)),
            has_ocean_access: true,
            has_fishing_water: true,
            bridges: Vec::new(),
            canals_count: 0,
            levees_count: 0,
            paved_roads: true,
            is_border_fortress: false,
            treasury: 1200,
            debt_total: 0,
            unpaid_garrison_seasons: 0,
            regional_goods: Vec::new(),
            stockpiles: [20; genesis_sim::GoodKind::COUNT],
            market_prices: [10; genesis_sim::GoodKind::COUNT],
            granary_food: 300,
            carrying_capacity: 120,
            development: 60,
            unrest: 18,
            in_riot: false,
            in_revolt: false,
            guild_strike_active: false,
            estate_share_bp: 4500,
            trade_trips_this_year: 6,
            trade_trips_last_year: 0,
            last_season_revenue: 0,
            last_season_upkeep: 0,
            iron_deficit_seasons: 0,
            economy: Default::default(),
            weather: WeatherKind::Clear,
            plague_id: None,
            plague_severity: 0,
            gates_quarantined: false,
            livestock_head: 24,
            active_great_work: None,
            completed_great_works: Vec::new(),
            mythic_site: Some(SiteId::new(0)),
            relics: Vec::new(),
            era: genesis_sim::Era::Era4,
            known_techs: BTreeSet::new(),
            tech_progress: BTreeMap::new(),
            active_research_focus: None,
            gear_tier: genesis_sim::GearTier::Tier3,
            garrison_strength: 25,
            under_siege: Some(WarId::new(0)),
            siege_stores_days: 30,
            blockaded_by: Some(TitleId::new(0)),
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
            fleet_roster: Default::default(),
            last_news_year: BTreeMap::new(),
            rumor_leads: Vec::new(),
            war_scar_seasons: 0,
            war_exhaustion: 0,
            transit_tolls_this_year: 0,
            transit_tolls_last_year: 0,
            seasonal_ledger: Default::default(),
            last_season_ledger: Default::default(),
            credit_frozen_until_year: 0,
            colonial_charter_vassal: false,
            food_price_bp: 120,
            dynamic_wage_bp: 100,
            buildings_rev: 0,
            shipyard_queue: Vec::new(),
            biome_archetype: genesis_sim::BiomeArchetype::Floodplain,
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
        wild_food_base: 10,
        sustainable_food_ema: 24,
        consecutive_starve_seasons: 0,
        crowding_bp: 5000,
        last_unrest_breakdown: Vec::new(),
        pacification_dread: 0,
        rebel_organization: 0,
        rebel_war_chest: 0,
            senate_last_vote: Some("Senate approved Granary expansion (5 yea, 1 nay)".to_string()),
        }];

        let territory_owner: Vec<Option<TownId>> = tiles.iter().map(|t| t.owner_town).collect();
        let road_wear = vec![0u8; tiles.len()];

        SimWorld {
            save_version: genesis_sim::save::SAVE_VERSION,
            first_alive_person: 0,
            first_active_ship: 0,
            first_active_army: 0,
            first_active_camp: 0,
            first_active_scheme: 0,
            first_active_faction: 0,
            town_anchors_cache: Vec::new(),
            field_traveler_cache: Vec::new(),
            field_cache_synced_day: None,
            seed: 42,
            requested_preset: WorldPreset::Classic,
            preset: WorldPreset::Classic,
            starting_camps: 1,
            rules: WorldRules::default(),
            town_locks: TownLockLedger::default(),
            rng: SimRng::from_seed(42),
            clock: SimClock {
                year: 88,
                season: Season::Spring,
                day_in_season: 3,
                phase: DayPhase::Night,
                total_days: 2800,
                total_phases: 11200,
            },
            width: w,
            height: h,
            tiles,
            territory_owner,
            discovered_terrains: BTreeSet::new(),
            road_wear,
            active_scenes: vec![
                VisualScene {
                    kind: VisualSceneKind::MiracleRing,
                    tile: (16, 15),
                    secondary_tile: None,
                    realm_color: 0,
                    participants: vec![PersonId::new(1)],
                    ttl_subticks: 8,
                    label: "Miracle".to_string(),
                },
                VisualScene {
                    kind: VisualSceneKind::TavernFaction,
                    tile: (17, 17),
                    secondary_tile: None,
                    realm_color: 4,
                    participants: vec![PersonId::new(3)],
                    ttl_subticks: 8,
                    label: "Faction".to_string(),
                },
                VisualScene {
                    kind: VisualSceneKind::SiegeAssault,
                    tile: (12, 17),
                    secondary_tile: Some((14, 17)),
                    realm_color: 1,
                    participants: Vec::new(),
                    ttl_subticks: 8,
                    label: "Siege".to_string(),
                },
            ],
            topology: WorldTopology::default(),
            regions: Vec::new(),
            climate: ClimateState::default(),
            deer_herds: vec![DeerHerd {
                tile: (10, 22),
                prev_tile: (10, 22),
                count: 3,
                vis: Default::default(),
            }],
            ambient_life: Default::default(),
            wanderer_bands: Vec::new(),
            titles,
            towns,
            people,
            houses: vec![House {
                id: HouseId::new(0),
                name: "Valen".to_string(),
                color_idx: 2,
                founder_id: PersonId::new(0),
                head_id: Some(PersonId::new(0)),
                parent_house: None,
                founded_year: 1,
                prestige: 200,
                bloodline: None,
                legacy_renown: BTreeMap::new(),
                unlocked_legacies: BTreeSet::new(),
                house_memories: Vec::new(),
                blood_feuds: BTreeSet::new(),
            }],
            bloodlines: Vec::new(),
            cultures: vec![Culture {
                id: CultureId::new(0),
                name: "Dramish".to_string(),
                color_idx: 3,
                homeland_town: TownId::new(0),
                parent_cultures: Vec::new(),
                traditions: Vec::new(),
                way_of_life: WayOfLife::FeudalKingdom,
                acceptance: BTreeMap::new(),
                created_year: 1,
            ethos: [0; 4],
            dialect_seed: 0,
            heritage_id: genesis_sim::HeritageId(0),
            formed_year: 0,
            prestige_gravity: 10,
            extinct_year: None,
            obsession: None,
            aesthetics: genesis_sim::CultureAesthetics::default(),
            phonetics: genesis_sim::PhoneticProfile::default(),
            }],
            faiths: vec![Faith {
                id: FaithId::new(0),
                name: "Solaris".to_string(),
                color_idx: 0,
                founder_id: Some(PersonId::new(1)),
                head_of_faith: Some(PersonId::new(1)),
                holy_site_town: Some(TownId::new(0)),
                parent_faith: None,
                is_heresy: false,
                is_syncretic: false,
                doctrines: Vec::new(),
                fervor: 80,
                founded_year: 5,
                clerical_decadence: 0,
                syncretic_with: BTreeSet::new(),
            organization: genesis_sim::FaithOrganization::Organized,
            formed_year: 0,
            liturgical_language_heritage: None,
            precepts: Vec::new(),
            }],
            relics: Vec::new(),
            buildings,
            properties: Vec::new(),
            scaffolds: vec![Scaffold {
                id: ScaffoldId::new(0),
                town_id: TownId::new(0),
                kind: BuildingKind::Dwelling,
                target_tier: 3,
                target_building: None,
                tile: (21, 17),
                timber_needed: 10,
                timber_delivered: 7,
                stone_needed: 5,
                stone_delivered: 4,
                progress: 68,
                is_wall: false,
                is_bridge: false,
            }],
            bridges: Vec::new(),
            ruins: Vec::new(),
            loans: Vec::new(),
            economy_ledger: Default::default(),
            factions: Vec::new(),
            pacts: Vec::new(),
            betrothals: Vec::new(),
            guilds: Vec::new(),
            orders: Vec::new(),
            camps: vec![LandlessCamp {
                id: CampId::new(0),
                name: "Iron Wolves".to_string(),
                kind: CampKind::MercenaryCompany,
                leader_id: PersonId::new(3),
                members: vec![PersonId::new(3)],
                tile: (11, 20),
                target_tile: (11, 20),
                treasury: 100,
                rations_days: 15,
                hired_by: None,
                unpaid_seasons: 0,
                active_contract: None,
                active: true,
            }],
            secrets: Vec::new(),
            hooks: Vec::new(),
            schemes: Vec::new(),
            active_wars: Vec::new(),
            past_wars: Vec::new(),
            truces: Vec::new(),
            armies: Vec::new(),
            sieges: vec![Siege {
                town_id: TownId::new(0),
                war_id: WarId::new(0),
                attacker_realm: TitleId::new(0),
                besieger_army: genesis_sim::ArmyId::new(0),
                progress: 40,
                breach_level: 1,
                days_elapsed: 12,
                has_engines: true,
                port_blockaded: true,
                siege_plague_active: false,
                bread_riot_pressure: 20,
                origin_chronicle_id: None,
            }],
            ships: vec![
                Ship {
                    id: ShipId::new(0),
                    kind: ShipKind::WarGalley,
                    owner_town: Some(TownId::new(0)),
                    realm_id: Some(TitleId::new(0)),
                    captain_id: None,
                    crew_count: 4,
                    tile: (4, 18),
                    prev_tile: (4, 18),
                    target_tile: (4, 18),
                    path: Vec::new(),
                    hull: 100,
                    cargo_good: None,
                    cargo_amount: 0,
                    target_town: None,
                    blockading_town: Some(TownId::new(0)),
                    carrying_army: None,
                    carrying_settlers: Vec::new(),
                    returning: false,
                    active: true,
                },
                Ship {
                    id: ShipId::new(1),
                    kind: ShipKind::TradeCog,
                    owner_town: Some(TownId::new(0)),
                    realm_id: Some(TitleId::new(0)),
                    captain_id: None,
                    crew_count: 4,
                    tile: (3, 15),
                    prev_tile: (3, 15),
                    target_tile: (6, 18),
                    path: Vec::new(),
                    hull: 100,
                    cargo_good: None,
                    cargo_amount: 0,
                    target_town: Some(TownId::new(0)),
                    blockading_town: None,
                    carrying_army: None,
                    carrying_settlers: Vec::new(),
                    returning: false,
                    active: true,
                },
            ],
            caravans: Vec::new(),
            plagues: Vec::new(),
            mythic_sites,
            artifacts: Vec::new(),
            omens: Vec::new(),
            gatherings: Vec::new(),
            chronicle: Vec::new(),
            named_ages: Vec::new(),
            seen_ages: BTreeSet::new(),
            prayers: vec![PrayerRequest {
                id: PrayerId::new(0),
                petitioner: PersonId::new(1),
                town_id: TownId::new(0),
                kind: PrayerKind::RainForCrops,
                text: "Send gentle rain for the harvest".to_string(),
                year: 88,
                favour_cost: 10,
                answered: None,
            }],
            milestones: [false; genesis_sim::TOTAL_MILESTONES],
            divine_favour: 100,
            divine_aspect: genesis_sim::DivineAspect::Merciful,
            inhabited_person: Some(PersonId::new(0)),
            pending_dilemma: None,
            pending_handoff: None,
            watch_pins: BTreeSet::new(),
            auto_slow_enabled: false,
            auto_slow_filter: genesis_sim::AutoSlowFilter::MyRealmAndWars,
            auto_slow_alert: None,
            counters: Default::default(),
        landmarks: Vec::new(),
        seed_quirks: Vec::new(),
        tile_ecology: Vec::new(),
        town_edges: Vec::new(),
        director: genesis_sim::HistoricalDirector::default(),
        story_arcs: Vec::new(),
        struggles: Vec::new(),
        historic_sites: Vec::new(),
        stu_tracker: genesis_sim::StUSurpriseTracker::default(),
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
        }
    }

    #[test]
    fn palette_luminance_and_contrast_meet_spec() {
        for idx in 0..24u8 {
            let rgb = ArtEngine::palette_color(idx);
            let lum = palette::relative_luminance(rgb);
            let cr = palette::contrast_ratio(rgb, palette::HUD_BG_RGB);
            assert!(
                lum >= 0.35,
                "Palette swatch {} {:?} luminance {:.4} < 0.35!",
                idx,
                rgb,
                lum
            );
            assert!(
                cr >= 5.5,
                "Palette swatch {} {:?} contrast ratio {:.2} against #1B202D is too low!",
                idx,
                rgb,
                cr
            );
        }
        // Wrapping beyond 23 stays valid
        assert_eq!(ArtEngine::palette_color(24), ArtEngine::palette_color(0));
    }

    #[test]
    fn render_world_all_modes_seasons_zooms_and_weathers() {
        let engine = ArtEngine::new();
        let mut world = build_synthetic_test_world();

        for &mode in &MapMode::ALL {
            let _ = genesis_sim::MapMode::from(mode).label();
            let cam = CameraView {
                center_x: 18.0,
                center_y: 17.0,
                zoom: 1.5,
            };
            let opts = RenderOptions {
                map_mode: mode,
                selected_town: Some(TownId::new(0)),
                selected_person: Some(PersonId::new(0)),
                hovered_tile: Some((18, 17)),
                hovered_person: Some(PersonId::new(1)),
                inhabited_person: Some(PersonId::new(0)),
                anim_time_secs: 1.25,
                ..Default::default()
            };
            let buf = engine.render_world(&world, &cam, &opts, 320, 200);
            assert_eq!(buf.width, 320);
            assert_eq!(buf.height, 200);
            assert_eq!(buf.pixels.len(), 320 * 200 * 4);
            assert!(buf.pixels.iter().any(|&b| b > 40));
        }

        // Exercise all 3 semantic zoom tiers + weather + seasons + phases
        for &(zoom, season, phase, weather) in &[
            (0.55f32, Season::Spring, DayPhase::Day, WeatherKind::SpringRain),
            (1.6f32, Season::Summer, DayPhase::Dusk, WeatherKind::SummerStorm),
            (3.2f32, Season::Autumn, DayPhase::Night, WeatherKind::AutumnGale),
            (2.0f32, Season::Winter, DayPhase::Dawn, WeatherKind::Blizzard),
        ] {
            world.clock.season = season;
            world.clock.phase = phase;
            world.climate.global_weather = weather;
            let cam = CameraView {
                center_x: 18.0,
                center_y: 17.0,
                zoom,
            };
            let opts = RenderOptions {
                show_fog_of_war: zoom < 1.0,
                selected_town: Some(TownId::new(0)),
                anim_time_secs: 2.4,
                ..Default::default()
            };
            let buf = engine.render_world(&world, &cam, &opts, 256, 192);
            assert_eq!(buf.pixels.len(), 256 * 192 * 4);
            assert!(buf.pixels.as_chunks::<4>().0.iter().all(|px| px[3] == 255));
        }
    }

    #[test]
    fn render_minimap_and_portraits_non_empty() {
        let engine = ArtEngine::new();
        let world = build_synthetic_test_world();
        let cam = CameraView {
            center_x: 18.0,
            center_y: 17.0,
            zoom: 1.5,
        };
        let mm = engine.render_minimap(&world, MapMode::Realms, &cam, 640, 400, 160, 120);
        assert_eq!(mm.width, 160);
        assert_eq!(mm.height, 120);
        assert_eq!(mm.pixels.len(), 160 * 120 * 4);
        // Verify yellow camera viewport rectangle pixels exist
        assert!(
            mm.pixels
                .as_chunks::<4>()
                .0
                .iter()
                .any(|px| px[0] >= 240 && px[1] >= 200 && px[2] <= 90),
            "Minimap must draw the yellow camera viewport box"
        );

        // Verify 32x32 procedural portraits for Ruler, Elder High Priest, Child of Prophecy, Knight
        for pid in 0..4u32 {
            let pbuf = engine.render_portrait(&world, PersonId::new(pid));
            assert_eq!(pbuf.width, 32);
            assert_eq!(pbuf.height, 32);
            assert_eq!(pbuf.pixels.len(), 32 * 32 * 4);
            assert!(pbuf.pixels.iter().any(|&b| b > 100));
        }
    }

    #[test]
    fn export_png_roundtrip_and_atlas_preview() {
        let engine = ArtEngine::new();
        let atlas = engine.render_atlas_preview();
        assert_eq!(atlas.width, 640);
        assert_eq!(atlas.height, 440);

        let out_path = std::env::temp_dir().join("genesis_art_test_atlas.png");
        ArtEngine::export_png(&atlas, &out_path).expect("export_png must succeed");

        // Decode PNG back to verify valid format & exact dimensions
        let file = std::fs::File::open(&out_path).expect("open exported PNG");
        let decoder = png::Decoder::new(file);
        let mut reader = decoder.read_info().expect("read PNG info");
        let mut decoded = vec![0u8; reader.output_buffer_size()];
        let info = reader.next_frame(&mut decoded).expect("decode PNG frame");
        assert_eq!(info.width, atlas.width);
        assert_eq!(info.height, atlas.height);
        assert_eq!(decoded, atlas.pixels);
        let _ = std::fs::remove_file(&out_path);
    }

    #[test]
    fn export_brain_visual_previews() {
        let Some(dir_os) = std::env::var_os("GENESIS_ART_PREVIEW_DIR") else {
            return;
        };
        let engine = ArtEngine::new();
        let world = build_synthetic_test_world();
        let brain_dir = Path::new(&dir_os);
        if brain_dir.exists() {
            let atlas = engine.render_atlas_preview();
            let atlas_path = brain_dir.join("atlas_preview.png");
            ArtEngine::export_png(&atlas, &atlas_path).expect("export atlas_preview.png");

            let cam = CameraView {
                center_x: 17.5,
                center_y: 16.5,
                zoom: 2.0,
            };
            let opts = RenderOptions {
                map_mode: MapMode::Terrain,
                selected_town: Some(TownId::new(0)),
                inhabited_person: Some(PersonId::new(0)),
                anim_time_secs: 0.6,
                ..Default::default()
            };
            let scene = engine.render_world(&world, &cam, &opts, 640, 400);
            let scene_path = brain_dir.join("scene_night_preview.png");
            ArtEngine::export_png(&scene, &scene_path).expect("export scene_night_preview.png");

            // Also compose a crisp 2x portrait strip (4 portraits = 256x64) for visual QA
            let mut pstrip = RgbaBuffer::filled(272, 76, [27, 32, 45, 255]);
            for pid in 0..4u32 {
                let pbuf = engine.render_portrait(&world, PersonId::new(pid));
                let sp = tiles::Sprite {
                    w: 32,
                    h: 32,
                    anchor_x: 0,
                    anchor_y: 0,
                    pixels: pbuf.pixels,
                };
                pstrip.blit_sprite_exact(&sp, 8 + (pid as i32) * 66, 6, 64, 64);
            }
            let portraits_path = brain_dir.join("portraits_preview.png");
            ArtEngine::export_png(&pstrip, &portraits_path).expect("export portraits_preview.png");
        }
    }

    #[test]
    fn v2_subtick_lerp_territory_crops_bundles_great_works_and_scenes() {
        let engine = ArtEngine::new();
        let mut world = build_synthetic_test_world();
        assert_eq!(RenderOptions::default().subtick_alpha, 1.0);

        // Exercise ALL 10 VisualSceneKind FX + all 5 CarryKind bundles + subtick_alpha lerp
        let all_scenes = [
            VisualSceneKind::FieldClash,
            VisualSceneKind::RiotMob,
            VisualSceneKind::RiotCrackdown,
            VisualSceneKind::SiegeAssault,
            VisualSceneKind::HonorDuel,
            VisualSceneKind::TavernFaction,
            VisualSceneKind::PublicExile,
            VisualSceneKind::Coronation,
            VisualSceneKind::StateFuneral,
            VisualSceneKind::MiracleRing,
        ];
        world.active_scenes = all_scenes
            .iter()
            .enumerate()
            .map(|(i, &kind)| VisualScene {
                kind,
                tile: (14 + (i as u16 % 5), 14 + (i as u16 / 5)),
                secondary_tile: Some((16, 16)),
                realm_color: i as u8,
                participants: vec![PersonId::new(0)],
                ttl_subticks: 6,
                label: format!("{:?}", kind),
            })
            .collect();
        world.people[0].carrying = CarryKind::Torch;
        world.people[0].prev_tile = (17, 17);
        world.people[0].tile = (18, 17);

        let cam = CameraView {
            center_x: 17.5,
            center_y: 16.5,
            zoom: 2.0,
        };
        let buf_a0 = engine.render_world(
            &world,
            &cam,
            &RenderOptions {
                subtick_alpha: 0.0,
                anim_time_secs: 0.4,
                ..Default::default()
            },
            320,
            240,
        );
        let buf_a1 = engine.render_world(
            &world,
            &cam,
            &RenderOptions {
                subtick_alpha: 1.0,
                anim_time_secs: 0.4,
                ..Default::default()
            },
            320,
            240,
        );
        assert_ne!(
            buf_a0.pixels, buf_a1.pixels,
            "subtick_alpha 0.0 vs 1.0 must visibly interpolate moving villagers!"
        );

        // Verify sweeping territory_owner works in Realms & Faiths modes + minimap
        for mode in [MapMode::Realms, MapMode::Faiths, MapMode::Peoples, MapMode::Unrest] {
            let b = engine.render_world(
                &world,
                &cam,
                &RenderOptions {
                    map_mode: mode,
                    ..Default::default()
                },
                240,
                160,
            );
            assert_eq!(b.pixels.len(), 240 * 160 * 4);
            let m = engine.render_minimap(&world, mode, &cam, 240, 160, 120, 80);
            assert_eq!(m.pixels.len(), 120 * 80 * 4);
        }
    }

    #[test]
    fn wave4_faith_palette_color_sync_contrast_and_wrapping() {
        let mut distinct = std::collections::BTreeSet::new();
        for idx in 0..24u8 {
            let rgb = ArtEngine::faith_palette_color(idx);
            let cr = palette::contrast_ratio(rgb, palette::HUD_BG_RGB);
            assert!(
                cr >= 3.0,
                "Faith palette idx {} ({:?}) contrast {:.2} below readable floor",
                idx,
                rgb,
                cr
            );
            distinct.insert(rgb);
        }
        assert_eq!(
            ArtEngine::faith_palette_color(24),
            ArtEngine::faith_palette_color(0)
        );
        assert!(
            distinct.len() >= 12,
            "Expected rich distinct faith palette colors, got {}",
            distinct.len()
        );

        let engine = ArtEngine::new();
        let world = build_synthetic_test_world();
        let cam = CameraView {
            center_x: 24.0,
            center_y: 18.0,
            zoom: 1.5,
        };
        let opts = RenderOptions {
            map_mode: MapMode::Faiths,
            ..Default::default()
        };
        let frame = engine.render_world(&world, &cam, &opts, 320, 240);
        assert_eq!(frame.width, 320);
        assert_eq!(frame.height, 240);
    }

    #[test]
    fn wave4_pasture_sheep_and_cow_sprites_baked_and_renderable() {
        let engine = ArtEngine::new();
        assert_eq!(engine.sprite_atlas.sheep.w, 10);
        assert_eq!(engine.sprite_atlas.sheep.h, 8);
        assert_eq!(engine.sprite_atlas.cow.w, 12);
        assert_eq!(engine.sprite_atlas.cow.h, 9);

        let world = build_synthetic_test_world();
        let cam = CameraView {
            center_x: 24.0,
            center_y: 18.0,
            zoom: 2.0,
        };
        let frame = engine.render_world(&world, &cam, &RenderOptions::default(), 320, 240);
        assert_eq!(frame.width, 320);
        assert_eq!(frame.height, 240);
    }


}
