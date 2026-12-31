//! Core `GenesisApp` state, fixed-budget 1x..100x simulation loop, Street-to-Atlas camera,
//! GPU `NEAREST` texture upload, hit-testing, hotkeys, and collision-free world-space banners.

use crate::dynasty_tree::{self, DynastyTreeState};
use crate::hud;
use crate::inspector;
use crate::modals::{self, NewWorldModalState, SaveModalState, TargetPickerState};
use crate::theme;
use eframe::egui::{self, Color32, ColorImage, CornerRadius, Pos2, Rect, Sense, Stroke, StrokeKind, TextureHandle, TextureOptions, Vec2};
use genesis_art::{ArtEngine, CameraView, MapMode as ArtMapMode, RenderOptions, RgbaBuffer};
use genesis_sim::{
    text, ActivityMode, CampId, CommandResult, CultureId, FaithId, GodPower, GuildId, HouseId,
    HookId, MysticismMode, PersonId, PinnedEntity, PlayerCommand, RuinId, SchemeId, SimWorld,
    SiteId, TitleId, TitleTier, TownId, WorldPreset, WorldRules, WorldSize,
};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::{Duration, Instant};

pub const MIN_ZOOM: f32 = 0.35;
pub const MAX_ZOOM: f32 = 4.50;
pub const TILE_BASE_PX: f32 = 16.0;
pub const MAX_SIM_BUDGET_MS: u64 = 8;

#[derive(Clone, Debug, Default)]
pub struct CliConfig {
    pub smoke_frames: Option<u32>,
    pub screenshot_path: Option<PathBuf>,
    pub seed: Option<u64>,
    pub preset: Option<WorldPreset>,
    pub map_size: Option<WorldSize>,
    pub mysticism: Option<MysticismMode>,
    pub advance_years: Option<u32>,
}

#[derive(Copy, Clone, Eq, PartialEq, Debug)]
pub enum WildlifeHit {
    Deer(usize),
    Livestock(usize),
    Predator(usize),
}

#[derive(Copy, Clone, Eq, PartialEq, Debug)]
pub enum SimSpeed {
    Paused,
    X1,
    X2,
    X5,
    X10,
    X100,
}

impl SimSpeed {
    pub fn phases_per_sec(self) -> f64 {
        match self {
            Self::Paused => 0.0,
            Self::X1 => 0.85,
            Self::X2 => 1.8,
            Self::X5 => 6.0,
            Self::X10 => 24.0,
            Self::X100 => 480.0,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Paused => "Pause",
            Self::X1 => "1x",
            Self::X2 => "2x",
            Self::X5 => "5x",
            Self::X10 => "10x",
            Self::X100 => "100x",
        }
    }
}

#[derive(Copy, Clone, Eq, PartialEq, Debug)]
pub enum Selection {
    None,
    Town(TownId),
    Person(PersonId),
    Culture(CultureId),
    Faith(FaithId),
    Landmark(u16),
    MythicSite(SiteId),
    HistoricSite(u32),
    Ruin(RuinId),
    Guild(GuildId),
    Domicile(u32),
    SpyNetwork(u32),
    Camp(CampId),
    TradePost(u32),
    Scheme(SchemeId),
}

#[derive(Copy, Clone, Eq, PartialEq, Debug)]
pub enum TownTab {
    Overview,
    People,
    Politics,
    Tech,
    History,
}

#[derive(Copy, Clone, Eq, PartialEq, Debug)]
pub enum CharTab {
    Sheet,
    Details,
    Mind,
}

#[derive(Copy, Clone, Eq, PartialEq, Debug)]
pub enum PlacesTab {
    Towns,
    Realms,
    Houses,
    Intrigue,
    Econ,
    Sites,
    NonState,
    Milestones,
}

#[derive(Copy, Clone, Eq, PartialEq, Debug)]
pub enum HistoryTab {
    Timeline,
    ArcsAndStruggles,
    Dynasties,
    RealmsAndAges,
    Wars,
    Faiths,
    Ruins,
    Relics,
}

#[derive(Copy, Clone, Eq, PartialEq, Debug)]
pub enum TargetPickerKind {
    WarAndPeace,
    SendEnvoy,
    VassalCharter,
    RealmLaws,
    CouncilAndResearch,
    WarDirective,
    SwayOrBribe,
    PlotOrChallenge,
    SwearVengeance,
    BuyOrUpgradeProperty,
    DelveSiteOrRuin,
    ConquestAdventure,
    LifePathSelect,
    CultureAction,
    SignatureOrders,
    FoundColonyOrOutpost,
}

#[derive(Copy, Clone, Eq, PartialEq, Debug)]
pub enum ActiveModal {
    None,
    Places(PlacesTab),
    History(HistoryTab),
    Prayers,
    SaveLoad,
    NewWorld,
    NewWorldConfirm {
        seed: u64,
        preset: WorldPreset,
        rules: WorldRules,
    },
    Help,
    QuickSearch,
    DynastyTree(HouseId),
    TargetPicker(TargetPickerKind),
}

#[derive(Clone, Debug)]
pub struct ToastMessage {
    pub text: String,
    pub ok: bool,
    pub expires_at: f64,
}

#[derive(Clone, Debug)]
pub struct PulsingPin {
    pub tile: (u16, u16),
    pub label: String,
    pub created_at: f64,
    pub expires_at: f64,
}

pub type MinimapCacheKey = (ArtMapMode, u8, u32, u32, usize, i32, i32, u16);

pub struct GenesisApp {
    pub world: SimWorld,
    pub art: ArtEngine,
    pub cam: CameraView,
    pub opts: RenderOptions,
    pub speed: SimSpeed,
    pub prev_speed: SimSpeed,
    pub phase_accum: f64,
    pub subtick_accum: f64,
    pub subtick_alpha: f32,
    pub last_frame_time: Instant,
    pub start_time: Instant,
    pub last_autosave_year: u32,

    // UI visibility & focus
    pub hud_hidden: bool,
    pub show_minimap: bool,
    pub show_auto_slow_popover: bool,
    pub ticker_expanded: bool,
    pub map_pin: Option<PulsingPin>,
    pub hovered_screen_pos: Option<Pos2>,
    pub map_hovered: bool,
    pub selection: Selection,
    pub town_tab: TownTab,
    pub char_tab: CharTab,
    pub people_filter: u8,
    pub people_search: String,
    pub follow_person: Option<PersonId>,
    pub active_god_power: Option<GodPower>,
    pub pending_move_camp_click: bool,
    pub pending_walk_click: bool,
    pub active_modal: ActiveModal,
    pub selected_chronicle: Option<genesis_sim::ChronicleId>,
    pub chronicle_category_filter: Option<genesis_sim::ChronicleCategory>,
    pub chronicle_search: String,
    pub chronicle_hide_minor: bool,
    pub chronicle_turning_points_only: bool,
    pub timelapse_idx: Option<usize>,
    pub nav_back: Vec<Selection>,
    pub nav_forward: Vec<Selection>,
    pub last_seen_chronicle_len: usize,
    pub quick_search_query: String,
    pub places_town_sort: u8,
    pub selected_hook_for_action: Option<HookId>,
    pub hovered_region_name: Option<String>,
    pub watchlist_collapsed: bool,
    pub history_page: usize,
    pub places_towns_page: usize,
    pub legend_rect: Option<Rect>,

    // Sub-states
    pub dynasty_view: DynastyTreeState,
    pub save_state: SaveModalState,
    pub new_world_state: NewWorldModalState,
    pub target_picker_state: TargetPickerState,

    // Cached GPU textures
    pub world_tex: Option<TextureHandle>,
    pub minimap_zoom: f32,
    pub minimap_tex: Option<TextureHandle>,
    pub minimap_cache_key: Option<MinimapCacheKey>,
    pub portrait_cache: BTreeMap<PersonId, (u32, TextureHandle)>,
    pub world_canvas_rect: Rect,
    pub last_world_buf_size: (u32, u32),
    pub world_frame_buf: RgbaBuffer,
    pub last_world_buf: Option<RgbaBuffer>,

    // Feedback toasts
    pub toasts: Vec<ToastMessage>,

    // CLI smoke-test & screenshot state
    pub cli: CliConfig,
    pub frames_rendered: u32,
    pub screenshot_requested: bool,
    pub screenshot_saved: bool,
    pub exit_requested: bool,
}

impl GenesisApp {
    pub fn new(_cc: &eframe::CreationContext<'_>, cli: CliConfig) -> Self {
        let seed = cli.seed.unwrap_or(314_159);
        let preset = cli.preset.unwrap_or(WorldPreset::OldWorldAndNewWorld);
        let rules = WorldRules {
            map_size: cli.map_size.unwrap_or(WorldSize::Grand),
            mysticism: cli.mysticism.unwrap_or(MysticismMode::Grounded),
            starting_camps: None,
            ..WorldRules::default()
        };
        let mut world = SimWorld::new_with_rules(seed, preset, rules);
        if let Some(years) = cli.advance_years {
            if years > 0 {
                world.step_years(years);
            }
        }

        let (start_x, start_y) = initial_camera_focus(&world);
        let now = Instant::now();
        let initial_speed = SimSpeed::X1;

        let mut app = Self {
            world,
            art: ArtEngine::new(),
            cam: CameraView {
                center_x: start_x,
                center_y: start_y,
                zoom: 1.65,
            },
            opts: RenderOptions::default(),
            speed: initial_speed,
            prev_speed: SimSpeed::X1,
            phase_accum: 0.0,
            subtick_accum: 0.0,
            subtick_alpha: 1.0,
            last_frame_time: now,
            start_time: now,
            last_autosave_year: 1,
            hud_hidden: false,
            show_minimap: true,
            show_auto_slow_popover: false,
            ticker_expanded: false,
            map_pin: None,
            hovered_screen_pos: None,
            map_hovered: false,
            selection: Selection::None,
            town_tab: TownTab::Overview,
            char_tab: CharTab::Sheet,
            people_filter: 0,
            people_search: String::new(),
            follow_person: None,
            active_god_power: None,
            pending_move_camp_click: false,
            pending_walk_click: false,
            active_modal: ActiveModal::None,
            selected_chronicle: None,
            chronicle_category_filter: None,
            chronicle_search: String::new(),
            chronicle_hide_minor: true,
            chronicle_turning_points_only: false,
            timelapse_idx: None,
            nav_back: Vec::new(),
            nav_forward: Vec::new(),
            last_seen_chronicle_len: 0,
            quick_search_query: String::new(),
            places_town_sort: 0,
            selected_hook_for_action: None,
            hovered_region_name: None,
            watchlist_collapsed: false,
            history_page: 0,
            places_towns_page: 0,
            legend_rect: None,
            dynasty_view: DynastyTreeState::default(),
            save_state: SaveModalState::default(),
            new_world_state: NewWorldModalState::new(seed, preset, rules),
            target_picker_state: TargetPickerState::default(),
            world_tex: None,
            minimap_zoom: rules.map_size.default_minimap_zoom(),
            minimap_tex: None,
            minimap_cache_key: None,
            portrait_cache: BTreeMap::new(),
            world_canvas_rect: Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 760.0)),
            last_world_buf_size: (1280, 760),
            world_frame_buf: RgbaBuffer::new(0, 0),
            last_world_buf: None,
            toasts: Vec::new(),
            cli,
            frames_rendered: 0,
            screenshot_requested: false,
            screenshot_saved: false,
            exit_requested: false,
        };

        // Select the first living town on launch during screenshot mode so HUD + Inspector look rich,
        // or keep map open in normal play (user can immediately click any town or villager).
        if app.cli.screenshot_path.is_some() {
            if let Some(first_town) = app.world.towns.iter().find(|t| t.alive) {
                app.selection = Selection::Town(first_town.id);
                app.cam.center_x = first_town.center.0 as f32 + 0.5;
                app.cam.center_y = first_town.center.1 as f32 + 0.5;
                app.cam.zoom = 1.9;
            }
        }
        app
    }

    pub fn elapsed_secs(&self) -> f64 {
        self.start_time.elapsed().as_secs_f64()
    }

    pub fn push_toast(&mut self, ok: bool, msg: impl Into<String>) {
        let expires_at = self.elapsed_secs() + 4.5;
        self.toasts.push(ToastMessage {
            text: msg.into(),
            ok,
            expires_at,
        });
        if self.toasts.len() > 5 {
            self.toasts.remove(0);
        }
    }

    pub fn execute_cmd(&mut self, cmd: PlayerCommand) -> CommandResult {
        let is_new_world = matches!(
            cmd,
            PlayerCommand::NewWorld { .. } | PlayerCommand::NewWorldWithRules { .. }
        );
        let is_inhabit = match &cmd {
            PlayerCommand::Inhabit(pid) => Some(*pid),
            _ => None,
        };
        let res = self.world.execute(cmd);
        if !res.message.is_empty() {
            self.push_toast(res.ok, res.message.clone());
        }
        if is_new_world && res.ok {
            self.selection = Selection::None;
            self.nav_back.clear();
            self.nav_forward.clear();
            self.last_seen_chronicle_len = self.world.chronicle.len();
            self.timelapse_idx = None;
            self.follow_person = None;
            self.active_god_power = None;
            self.pending_move_camp_click = false;
            self.pending_walk_click = false;
            self.active_modal = ActiveModal::None;
            self.portrait_cache.clear();
            self.minimap_zoom = self.world.rules.map_size.default_minimap_zoom();
            self.minimap_cache_key = None;
            let (cx, cy) = initial_camera_focus(&self.world);
            self.cam.center_x = cx;
            self.cam.center_y = cy;
            self.cam.zoom = 1.65;
            self.last_autosave_year = self.world.clock.year;
        }
        if let Some(pid) = is_inhabit {
            if res.ok {
                self.follow_person = Some(pid);
                self.active_god_power = None;
                self.select_person(pid, true);
            }
        }
        res
    }

    pub fn is_modal_blocking_overlays(&self) -> bool {
        self.active_modal != ActiveModal::None
            || self.world.pending_dilemma.is_some()
            || self.world.pending_handoff.is_some()
    }

    /// Dynamic minimum zoom allowing full-planet view even on Vast/Colossal/Titanic maps.
    pub fn effective_min_zoom(&self) -> f32 {
        let w = self.world.width.max(1) as f32;
        let h = self.world.height.max(1) as f32;
        let fit_x = self.world_canvas_rect.width().max(320.0) / (w * TILE_BASE_PX);
        let fit_y = self.world_canvas_rect.height().max(240.0) / (h * TILE_BASE_PX);
        fit_x.min(fit_y).min(MIN_ZOOM).clamp(0.025, MIN_ZOOM)
    }

    pub fn focus_tile(&mut self, tile: (u16, u16), min_zoom: Option<f32>) {
        self.cam.center_x = tile.0 as f32 + 0.5;
        self.cam.center_y = tile.1 as f32 + 0.5;
        if let Some(mz) = min_zoom {
            if self.cam.zoom < mz {
                self.cam.zoom = mz.clamp(self.effective_min_zoom(), MAX_ZOOM);
            }
        }
        self.clamp_camera();
    }

    /// Jumps camera to `tile` and drops a pulsing antique-gold pin visible on both map & minimap.
    pub fn drop_pin(&mut self, tile: (u16, u16), label: impl Into<String>) {
        let now = self.elapsed_secs();
        self.map_pin = Some(PulsingPin {
            tile,
            label: label.into(),
            created_at: now,
            expires_at: now + 8.5,
        });
        self.follow_person = None;
        self.focus_tile(tile, Some(1.65));
    }

    pub fn set_selection(&mut self, next: Selection) {
        if self.selection != next {
            if self.selection != Selection::None {
                self.nav_back.push(self.selection);
                if self.nav_back.len() > 32 {
                    self.nav_back.remove(0);
                }
            }
            self.nav_forward.clear();
            self.selection = next;
        }
        self.selected_hook_for_action = None;
    }

    pub fn nav_go_back(&mut self) {
        if let Some(prev) = self.nav_back.pop() {
            if self.selection != Selection::None {
                self.nav_forward.push(self.selection);
            }
            self.selection = prev;
            self.selected_hook_for_action = None;
        }
    }

    pub fn nav_go_forward(&mut self) {
        if let Some(next) = self.nav_forward.pop() {
            if self.selection != Selection::None {
                self.nav_back.push(self.selection);
            }
            self.selection = next;
            self.selected_hook_for_action = None;
        }
    }

    pub fn select_town(&mut self, id: TownId, jump: bool) {
        self.set_selection(Selection::Town(id));
        if jump {
            if let Some(t) = self.world.town(id) {
                let c = t.center;
                self.focus_tile(c, Some(1.6));
            }
        }
    }

    pub fn select_person(&mut self, id: PersonId, jump: bool) {
        self.set_selection(Selection::Person(id));
        if jump {
            if let Some(p) = self.world.person(id) {
                let tile = p.tile;
                self.focus_tile(tile, Some(2.0));
            }
        }
    }

    pub fn select_culture(&mut self, id: CultureId) {
        self.set_selection(Selection::Culture(id));
    }

    pub fn select_faith(&mut self, id: FaithId) {
        self.set_selection(Selection::Faith(id));
    }

    pub fn toggle_pinned_entity(&mut self, ent: PinnedEntity) {
        if self.world.pinned_entities.contains(&ent) {
            self.world.pinned_entities.remove(&ent);
            self.push_toast(true, "Unpinned from Pinboard.");
        } else {
            self.world.pinned_entities.insert(ent);
            self.push_toast(true, "Pinned to Pinboard.");
        }
    }

    pub fn pulse_hover_tile(&mut self, tile: (u16, u16), label: impl Into<String>) {
        let now = self.elapsed_secs();
        self.map_pin = Some(PulsingPin {
            tile,
            label: label.into(),
            created_at: now,
            expires_at: now + 1.2,
        });
    }

    pub fn check_pinned_entity_toasts(&mut self) {
        let cur_len = self.world.chronicle.len();
        if cur_len < self.last_seen_chronicle_len {
            self.last_seen_chronicle_len = cur_len;
            return;
        }
        if self.world.pinned_entities.is_empty() || cur_len == self.last_seen_chronicle_len {
            self.last_seen_chronicle_len = cur_len;
            return;
        }
        let start = self.last_seen_chronicle_len;
        self.last_seen_chronicle_len = cur_len;
        let pins: Vec<PinnedEntity> = self.world.pinned_entities.iter().copied().collect();
        let mut to_toast: Vec<String> = Vec::new();
        for entry in self.world.chronicle.iter().skip(start).take(16) {
            if !entry.major {
                continue;
            }
            let hit = pins.iter().any(|p| match *p {
                PinnedEntity::Town(tid) => entry.town_id == Some(tid),
                PinnedEntity::Person(pid) => entry.actors.contains(&pid),
                PinnedEntity::Title(rid) => {
                    entry.town_id.is_some_and(|tid| {
                        self.world
                            .town(tid)
                            .map(|t| genesis_sim::titles::top_liege(&self.world, t.barony_title) == rid)
                            .unwrap_or(false)
                    })
                }
                PinnedEntity::Culture(cid) => {
                    entry.town_id.is_some_and(|tid| {
                        self.world.town(tid).map(|t| t.culture_id) == Some(cid)
                    })
                }
                PinnedEntity::Faith(fid) => {
                    entry.town_id.is_some_and(|tid| {
                        self.world.town(tid).and_then(|t| t.faith_id) == Some(fid)
                    })
                }
                PinnedEntity::Artifact(_) => false,
            });
            if hit {
                to_toast.push(format!("[Pinned] Y{}: {}", entry.year, entry.headline));
            }
        }
        for msg in to_toast.into_iter().take(3) {
            self.push_toast(true, msg);
        }
    }

    pub fn open_dynasty_tree(&mut self, house_id: HouseId) {
        self.dynasty_view.reset_for_house(house_id);
        self.active_modal = ActiveModal::DynastyTree(house_id);
    }

    pub fn clamp_camera(&mut self) {
        let min_z = self.effective_min_zoom();
        self.cam.zoom = self.cam.zoom.clamp(min_z, MAX_ZOOM);
        let max_x = (self.world.width.max(1) as f32) - 0.5;
        let max_y = (self.world.height.max(1) as f32) - 0.5;
        self.cam.center_x = self.cam.center_x.clamp(0.5, max_x);
        self.cam.center_y = self.cam.center_y.clamp(0.5, max_y);
    }

    /// Converts world tile coordinates to screen coordinates inside `world_canvas_rect`.
    pub fn world_to_screen(&self, wx: f32, wy: f32) -> Pos2 {
        let tile_px = TILE_BASE_PX * self.cam.zoom;
        let center = self.world_canvas_rect.center();
        Pos2::new(
            center.x + (wx - self.cam.center_x) * tile_px,
            center.y + (wy - self.cam.center_y) * tile_px,
        )
    }

    /// Converts screen coordinates inside `world_canvas_rect` to world tile coordinates.
    pub fn screen_to_world(&self, pos: Pos2) -> (f32, f32) {
        let tile_px = (TILE_BASE_PX * self.cam.zoom).max(0.001);
        let center = self.world_canvas_rect.center();
        let wx = self.cam.center_x + (pos.x - center.x) / tile_px;
        let wy = self.cam.center_y + (pos.y - center.y) / tile_px;
        (wx, wy)
    }

    /// Lazily renders and caches a crisp 32x32 NEAREST portrait texture for `person_id`.
    pub fn get_portrait_texture(
        &mut self,
        ctx: &egui::Context,
        person_id: PersonId,
    ) -> egui::TextureId {
        let age_bucket = self
            .world
            .person(person_id)
            .map(|p| {
                let ruler_bit = if genesis_sim::titles::is_sitting_ruler(&self.world, person_id) {
                    1_000_000
                } else {
                    0
                };
                let alive_bit = if p.alive { 0 } else { 500_000 };
                ruler_bit + alive_bit + (p.age as u32 / 8)
            })
            .unwrap_or(0);

        if let Some((cached_key, handle)) = self.portrait_cache.get(&person_id) {
            if *cached_key == age_bucket {
                return handle.id();
            }
        }

        let buf = self.art.render_portrait(&self.world, person_id);
        let img = rgba_to_color_image(&buf);
        let handle = ctx.load_texture(
            format!("portrait_{}_{}", person_id.0, age_bucket),
            img,
            TextureOptions::NEAREST,
        );
        let id = handle.id();
        if self.portrait_cache.len() > 256 {
            self.portrait_cache.clear();
        }
        self.portrait_cache.insert(person_id, (age_bucket, handle));
        id
    }

    /// Steps simulation within a strict 8ms frame budget so 100x stays locked at 60 FPS.
    /// At `1x-5x`, steps `world.step_subtick_visual()` smoothly (~4 substeps per DayPhase)
    /// and drives `subtick_alpha` (0.0..1.0) so villagers visibly walk streets & fields in real time!
    /// At `10x-100x`, skips sub-ticks and sets `subtick_alpha = 1.0` for maximum LOD throughput.
    fn advance_simulation(&mut self, dt_secs: f64) {
        if self.speed == SimSpeed::Paused {
            self.subtick_alpha = 1.0;
            return;
        }
        // Pause simulation while blocking narrative modals are awaiting player choice.
        if self.world.pending_dilemma.is_some()
            || self.world.pending_handoff.is_some()
            || matches!(
                self.active_modal,
                ActiveModal::NewWorld | ActiveModal::NewWorldConfirm { .. } | ActiveModal::SaveLoad
            )
        {
            self.subtick_alpha = 1.0;
            return;
        }

        let rate = self.speed.phases_per_sec();
        let budget = Duration::from_millis(MAX_SIM_BUDGET_MS);
        let step_start = Instant::now();
        let prev_alert_id = self.world.auto_slow_alert.as_ref().map(|a| a.chronicle_id);

        if matches!(self.speed, SimSpeed::X1 | SimSpeed::X2 | SimSpeed::X5) {
            let speed_mult = match self.speed {
                SimSpeed::X1 => 1.0,
                SimSpeed::X2 => 1.85,
                SimSpeed::X5 => 3.4,
                _ => 1.0,
            };
            self.world.step_visual_kinematics(dt_secs as f32, speed_mult);
            // 4 visual sub-ticks per DayPhase for road wear & discrete scene FX
            self.subtick_accum = (self.subtick_accum + dt_secs * rate * 4.0).min(16.0);
            while self.subtick_accum >= 1.0 {
                self.subtick_accum -= 1.0;
                self.world.step_subtick_visual();
                self.phase_accum += 0.25;

                if self.phase_accum >= 1.0 {
                    self.phase_accum -= 1.0;
                    self.world.step_phase();

                    let new_alert_id = self.world.auto_slow_alert.as_ref().map(|a| a.chronicle_id);
                    if self.world.auto_slow_enabled && new_alert_id.is_some() && new_alert_id != prev_alert_id {
                        if self.speed == SimSpeed::X5 {
                            self.speed = SimSpeed::X1;
                        }
                        self.phase_accum = 0.0;
                        self.subtick_accum = 0.0;
                        break;
                    }
                    if self.world.pending_dilemma.is_some() || self.world.pending_handoff.is_some() {
                        self.phase_accum = 0.0;
                        self.subtick_accum = 0.0;
                        break;
                    }
                }
                if step_start.elapsed() >= budget {
                    self.subtick_accum = self.subtick_accum.min(1.0);
                    break;
                }
            }
            self.subtick_alpha = (self.subtick_accum as f32).clamp(0.0, 1.0);
        } else {
            // 10x-100x: skip sub-ticks & continuous steering for pure high-speed LOD simulation
            self.world.snap_visual_kinematics();
            self.subtick_accum = 0.0;
            self.subtick_alpha = 1.0;
            self.phase_accum = (self.phase_accum + dt_secs * rate).min(256.0);

            while self.phase_accum >= 1.0 {
                self.world.step_phase();
                self.phase_accum -= 1.0;

                // Check Auto-Slow trigger -> drop speed smoothly to 1x
                let new_alert_id = self.world.auto_slow_alert.as_ref().map(|a| a.chronicle_id);
                if self.world.auto_slow_enabled && new_alert_id.is_some() && new_alert_id != prev_alert_id
                {
                    if matches!(self.speed, SimSpeed::X5 | SimSpeed::X10 | SimSpeed::X100) {
                        self.speed = SimSpeed::X1;
                    }
                    self.phase_accum = 0.0;
                    break;
                }

                if self.world.pending_dilemma.is_some() || self.world.pending_handoff.is_some() {
                    self.phase_accum = 0.0;
                    break;
                }

                if step_start.elapsed() >= budget {
                    self.phase_accum = self.phase_accum.min(4.0);
                    break;
                }
            }
        }

        // Periodic quiet autosave every 25 years
        if self.world.clock.year >= self.last_autosave_year.saturating_add(25)
            && self.cli.smoke_frames.is_none()
            && self.cli.screenshot_path.is_none()
        {
            self.last_autosave_year = self.world.clock.year;
            let _ = modals::write_autosave(&self.world);
        }
    }

    fn handle_hotkeys(&mut self, ctx: &egui::Context, dt_secs: f32) {
        let typing = ctx.wants_keyboard_input();

        // Global Ctrl+F Quick-Jump Search palette (works anywhere except blocking dilemma/handoff!)
        let ctrl_f = ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::F));
        if ctrl_f && self.world.pending_dilemma.is_none() && self.world.pending_handoff.is_none() {
            if self.active_modal == ActiveModal::QuickSearch {
                self.active_modal = ActiveModal::None;
            } else {
                self.quick_search_query.clear();
                self.active_modal = ActiveModal::QuickSearch;
            }
            return;
        }

        if !typing {
            ctx.input(|i| {
                // Escape closes modal / cancels god brush / closes inspector / unfollows
                if i.key_pressed(egui::Key::Escape) {
                    let battle_key = egui::Id::new("genesis_battle_breakdown_modal");
                    let tree_key = egui::Id::new("genesis_realm_tree_modal");
                    let has_battle = ctx.data(|d| {
                        d.get_temp::<Option<genesis_sim::BattleRecord>>(battle_key)
                            .flatten()
                            .is_some()
                    });
                    let has_tree = ctx.data(|d| {
                        d.get_temp::<Option<genesis_sim::TitleId>>(tree_key)
                            .flatten()
                            .is_some()
                    });
                    if has_battle {
                        ctx.data_mut(|d| d.insert_temp::<Option<genesis_sim::BattleRecord>>(battle_key, None));
                    } else if has_tree {
                        ctx.data_mut(|d| d.insert_temp::<Option<genesis_sim::TitleId>>(tree_key, None));
                    } else if self.active_modal != ActiveModal::None {
                        self.active_modal = ActiveModal::None;
                    } else if self.show_auto_slow_popover {
                        self.show_auto_slow_popover = false;
                    } else if self.active_god_power.is_some() {
                        self.active_god_power = None;
                    } else if self.pending_move_camp_click {
                        self.pending_move_camp_click = false;
                    } else if self.pending_walk_click {
                        self.pending_walk_click = false;
                    } else if self.selection != Selection::None {
                        self.selection = Selection::None;
                    } else if self.follow_person.is_some() {
                        self.follow_person = None;
                    }
                }

                // Do not process map hotkeys while inside a full modal
                if self.is_modal_blocking_overlays() {
                    return;
                }

                if i.key_pressed(egui::Key::Space) {
                    if self.speed == SimSpeed::Paused {
                        self.speed = if self.prev_speed == SimSpeed::Paused {
                            SimSpeed::X1
                        } else {
                            self.prev_speed
                        };
                    } else {
                        self.prev_speed = self.speed;
                        self.speed = SimSpeed::Paused;
                    }
                }
                if i.key_pressed(egui::Key::Num1) {
                    self.speed = SimSpeed::X1;
                }
                if i.key_pressed(egui::Key::Num2) {
                    self.speed = SimSpeed::X2;
                }
                if i.key_pressed(egui::Key::Num3) {
                    self.speed = SimSpeed::X5;
                }
                if i.key_pressed(egui::Key::Num4) {
                    self.speed = SimSpeed::X10;
                }
                if i.key_pressed(egui::Key::Num5) {
                    self.speed = SimSpeed::X100;
                }
                if i.key_pressed(egui::Key::H) {
                    self.hud_hidden = !self.hud_hidden;
                }
                if i.key_pressed(egui::Key::C) {
                    self.active_modal = ActiveModal::History(HistoryTab::Timeline);
                }
                if i.key_pressed(egui::Key::M) {
                    self.show_minimap = !self.show_minimap;
                }
                if i.key_pressed(egui::Key::F) {
                    self.opts.show_fog_of_war = !self.opts.show_fog_of_war;
                }
                if i.key_pressed(egui::Key::B) {
                    self.opts.map_mode = next_map_mode(self.opts.map_mode);
                }

                // WASD / Arrow camera pan
                let pan_tiles_per_sec = (26.0 / self.cam.zoom.max(0.04)).clamp(8.0, 320.0);
                let mut dx = 0.0f32;
                let mut dy = 0.0f32;
                if i.key_down(egui::Key::W) || i.key_down(egui::Key::ArrowUp) {
                    dy -= 1.0;
                }
                if i.key_down(egui::Key::S) || i.key_down(egui::Key::ArrowDown) {
                    dy += 1.0;
                }
                if i.key_down(egui::Key::A) || i.key_down(egui::Key::ArrowLeft) {
                    dx -= 1.0;
                }
                if i.key_down(egui::Key::D) || i.key_down(egui::Key::ArrowRight) {
                    dx += 1.0;
                }
                if dx != 0.0 || dy != 0.0 {
                    self.follow_person = None;
                    let len = (dx * dx + dy * dy).sqrt().max(1.0);
                    self.cam.center_x += (dx / len) * pan_tiles_per_sec * dt_secs;
                    self.cam.center_y += (dy / len) * pan_tiles_per_sec * dt_secs;
                }

                // Q / E zoom
                if i.key_down(egui::Key::E) {
                    self.cam.zoom *= 1.0 + 1.4 * dt_secs;
                }
                if i.key_down(egui::Key::Q) {
                    self.cam.zoom /= 1.0 + 1.4 * dt_secs;
                }
            });
        }

        // Camera follow inhabited/selected character using smooth visual (vis.x, vis.y)
        if let Some(pid) = self.follow_person {
            if let Some(p) = self.world.person(pid) {
                if p.alive {
                    let (target_x, target_y) = if p.vis.initialized {
                        (p.vis.x, p.vis.y)
                    } else {
                        (p.tile.0 as f32 + 0.5, p.tile.1 as f32 + 0.5)
                    };
                    let lerp = (1.0 - (-8.0 * dt_secs).exp()).clamp(0.05, 1.0);
                    self.cam.center_x += (target_x - self.cam.center_x) * lerp;
                    self.cam.center_y += (target_y - self.cam.center_y) * lerp;
                } else {
                    self.follow_person = None;
                }
            } else {
                self.follow_person = None;
            }
        }

        self.clamp_camera();
    }

    fn sync_render_options(&mut self) {
        self.opts.selected_town = match self.selection {
            Selection::Town(tid) => Some(tid),
            _ => None,
        };
        self.opts.selected_person = match self.selection {
            Selection::Person(pid) => Some(pid),
            _ => None,
        };
        self.opts.inhabited_person = self.world.inhabited_person;
        self.opts.anim_time_secs = self.elapsed_secs() as f32;
        self.opts.subtick_alpha = self.subtick_alpha;
        let ff = matches!(self.speed, SimSpeed::X5 | SimSpeed::X10 | SimSpeed::X100);
        self.opts.fast_forward_mode = ff;
        if ff {
            self.opts.day_time_01 = 0.5;
        } else if self.speed != SimSpeed::Paused {
            let phase_idx = self.world.clock.phase as u8 as f32;
            let phase_progress = (self.phase_accum + self.subtick_alpha as f64 * 0.25).clamp(0.0, 1.0) as f32;
            self.opts.day_time_01 = ((phase_idx + phase_progress) / 4.0).fract();
        }
    }

    /// Interpolates a moving entity's world coordinate between `prev_tile` and `tile`.
    /// Snaps cleanly when distance > 3 tiles (teleports, embarks, fresh loads).
    #[inline]
    pub fn interp_tile_pos(&self, prev: (u16, u16), cur: (u16, u16)) -> (f32, f32) {
        let dx = (cur.0 as i32 - prev.0 as i32).abs();
        let dy = (cur.1 as i32 - prev.1 as i32).abs();
        if dx > 8 || dy > 8 {
            (cur.0 as f32 + 0.5, cur.1 as f32 + 0.5)
        } else {
            let a = self.subtick_alpha.clamp(0.0, 1.0);
            (
                prev.0 as f32 + (cur.0 as f32 - prev.0 as f32) * a + 0.5,
                prev.1 as f32 + (cur.1 as f32 - prev.1 as f32) * a + 0.5,
            )
        }
    }

    /// Finds the closest living person within a generous screen-space click/hover radius,
    /// using interpolated `(prev_tile -> tile, subtick_alpha)` positions.
    fn pick_person_at(&self, screen_pos: Pos2) -> Option<PersonId> {
        if self.cam.zoom < 0.80 {
            return None;
        }
        let max_radius = (11.0 * self.cam.zoom).clamp(13.0, 26.0);
        let max_r2 = max_radius * max_radius;
        let mut best: Option<(PersonId, f32)> = None;

        let p_start = self.world.first_alive_person.min(self.world.people.len());
        for p in &self.world.people[p_start..] {
            if !p.alive || matches!(p.activity, ActivityMode::Dead { .. }) {
                continue;
            }
            let (wx, wy) = if p.vis.initialized {
                (p.vis.x, p.vis.y)
            } else {
                self.interp_tile_pos(p.prev_tile, p.tile)
            };
            let sp = self.world_to_screen(wx, wy);
            if !self.world_canvas_rect.expand(32.0).contains(sp) {
                continue;
            }
            let d2 = sp.distance_sq(screen_pos);
            if d2 <= max_r2 && best.is_none_or(|(_, bd2)| d2 < bd2) {
                best = Some((p.id, d2));
            }
        }
        best.map(|(id, _)| id)
    }

    pub fn pick_caravan_at(&self, screen_pos: Pos2) -> Option<usize> {
        if self.cam.zoom < 0.55 {
            return None;
        }
        let max_r = (14.0 * self.cam.zoom).clamp(16.0, 28.0);
        for (idx, c) in self.world.caravans.iter().enumerate() {
            if !c.active {
                continue;
            }
            let (wx, wy) = if c.vis_initialized {
                (c.vis_x, c.vis_y)
            } else {
                self.interp_tile_pos(c.prev_tile, c.tile)
            };
            let sp = self.world_to_screen(wx, wy);
            if sp.distance(screen_pos) <= max_r {
                return Some(idx);
            }
        }
        None
    }

    pub fn pick_wildlife_at(&self, screen_pos: Pos2) -> Option<WildlifeHit> {
        if self.cam.zoom < 0.65 {
            return None;
        }
        let max_r = (13.0 * self.cam.zoom).clamp(13.0, 24.0);
        for (idx, herd) in self.world.deer_herds.iter().enumerate() {
            if herd.count == 0 {
                continue;
            }
            let (wx, wy) = if herd.vis.initialized {
                (herd.vis.x, herd.vis.y)
            } else {
                (herd.tile.0 as f32 + 0.5, herd.tile.1 as f32 + 0.5)
            };
            let sp = self.world_to_screen(wx, wy);
            if sp.distance(screen_pos) <= max_r {
                return Some(WildlifeHit::Deer(idx));
            }
        }
        for (idx, animal) in self.world.ambient_life.livestock.iter().enumerate() {
            let sp = self.world_to_screen(animal.x, animal.y);
            if sp.distance(screen_pos) <= max_r {
                return Some(WildlifeHit::Livestock(idx));
            }
        }
        for (idx, pred) in self.world.ambient_life.predators.iter().enumerate() {
            let sp = self.world_to_screen(pred.x, pred.y);
            if sp.distance(screen_pos) <= max_r {
                return Some(WildlifeHit::Predator(idx));
            }
        }
        None
    }

    pub fn pick_ship_at(&self, screen_pos: Pos2) -> Option<usize> {
        if self.cam.zoom < 0.50 {
            return None;
        }
        let max_r = (15.0 * self.cam.zoom).clamp(16.0, 30.0);
        let start = self.world.first_active_ship.min(self.world.ships.len());
        for (off, s) in self.world.ships[start..].iter().enumerate() {
            if !s.active {
                continue;
            }
            let (wx, wy) = self.interp_tile_pos(s.prev_tile, s.tile);
            let sp = self.world_to_screen(wx, wy);
            if sp.distance(screen_pos) <= max_r {
                return Some(start + off);
            }
        }
        None
    }

    pub fn pick_army_at(&self, screen_pos: Pos2) -> Option<usize> {
        let max_r = (16.0 * self.cam.zoom).clamp(18.0, 30.0);
        let start = self.world.first_active_army.min(self.world.armies.len());
        for (off, a) in self.world.armies[start..].iter().enumerate() {
            if !a.active {
                continue;
            }
            let (wx, wy) = self.interp_tile_pos(a.prev_tile, a.tile);
            let sp = self.world_to_screen(wx, wy);
            if sp.distance(screen_pos) <= max_r {
                return Some(start + off);
            }
        }
        None
    }

    pub fn pick_camp_at(&self, screen_pos: Pos2) -> Option<usize> {
        let max_r = (15.0 * self.cam.zoom).clamp(18.0, 28.0);
        let start = self.world.first_active_camp.min(self.world.camps.len());
        for (off, camp) in self.world.camps[start..].iter().enumerate() {
            if !camp.active {
                continue;
            }
            let sp = self.world_to_screen(camp.tile.0 as f32 + 0.5, camp.tile.1 as f32 + 0.5);
            if sp.distance(screen_pos) <= max_r {
                return Some(start + off);
            }
        }
        None
    }

    /// Finds a town whose center/footprint or owned buildings/walls contain `(tx, ty)`.
    fn pick_town_at(&self, tx: u16, ty: u16) -> Option<TownId> {
        // Direct building/wall hit first
        if let Some(bid) = self.world.tile(tx, ty).building {
            if let Some(b) = self.world.buildings.get(bid.index()) {
                if self.world.town(b.town_id).is_some_and(|t| t.alive) {
                    return Some(b.town_id);
                }
            }
        }
        if let Some(wt) = self.world.tile(tx, ty).wall_owner_town {
            if self.world.town(wt).is_some_and(|t| t.alive) {
                return Some(wt);
            }
        }
        // Proximity to town center (generous at Atlas zoom)
        let max_tile_dist = if self.cam.zoom < 0.85 { 9.0_f32 } else { 6.5_f32 };
        let mut best: Option<(TownId, f32)> = None;
        for t in &self.world.towns {
            if !t.alive {
                continue;
            }
            let dx = t.center.0 as f32 - tx as f32;
            let dy = t.center.1 as f32 - ty as f32;
            let dist = (dx * dx + dy * dy).sqrt();
            if dist <= max_tile_dist && best.is_none_or(|(_, bd)| dist < bd) {
                best = Some((t.id, dist));
            }
        }
        best.map(|(id, _)| id)
    }

    fn handle_map_pointer(
        &mut self,
        ctx: &egui::Context,
        response: &egui::Response,
        banner_clicked: bool,
    ) {
        // Right-click cancels active brush or move-camp/walk mode cleanly
        if response.secondary_clicked() {
            if self.active_god_power.is_some() {
                self.active_god_power = None;
                self.push_toast(true, "Cancelled God Power brush.");
            } else if self.pending_move_camp_click {
                self.pending_move_camp_click = false;
                self.push_toast(true, "Cancelled Move Camp.");
            } else if self.pending_walk_click {
                self.pending_walk_click = false;
                self.push_toast(true, "Cancelled Walk-to-Tile.");
            }
        }

        // Drag pan (left or middle button)
        if response.dragged_by(egui::PointerButton::Primary)
            || response.dragged_by(egui::PointerButton::Middle)
        {
            let delta = response.drag_delta();
            if delta.length_sq() > 0.0 {
                self.follow_person = None;
                let tile_px = (TILE_BASE_PX * self.cam.zoom).max(0.001);
                self.cam.center_x -= delta.x / tile_px;
                self.cam.center_y -= delta.y / tile_px;
                self.clamp_camera();
            }
        }

        // Scroll wheel zoom anchored around cursor position
        if response.hovered() {
            let scroll_y = ctx.input(|i| i.raw_scroll_delta.y);
            if scroll_y.abs() > 0.1 {
                if let Some(pointer_pos) = response.hover_pos() {
                    let (before_wx, before_wy) = self.screen_to_world(pointer_pos);
                    let factor = (1.0 + scroll_y * 0.0015).clamp(0.75, 1.35);
                    self.cam.zoom = (self.cam.zoom * factor).clamp(self.effective_min_zoom(), MAX_ZOOM);
                    let (after_wx, after_wy) = self.screen_to_world(pointer_pos);
                    self.cam.center_x += before_wx - after_wx;
                    self.cam.center_y += before_wy - after_wy;
                    self.clamp_camera();
                }
            }
        }

        // Hover tracking (tile, region name, villager hover ring, cursor screen pos)
        self.map_hovered = response.hovered();
        if let Some(pos) = response.hover_pos() {
            if self.map_hovered {
                self.hovered_screen_pos = Some(pos);
                let (wx, wy) = self.screen_to_world(pos);
                let ix = wx.floor() as i32;
                let iy = wy.floor() as i32;
                if self.world.in_bounds(ix, iy) {
                    let tx = ix as u16;
                    let ty = iy as u16;
                    self.opts.hovered_tile = Some((tx, ty));
                    let rid = self.world.tile(tx, ty).region_id;
                    self.hovered_region_name = self
                        .world
                        .regions
                        .get(rid.index())
                        .map(|r| r.name.clone())
                        .filter(|n| !n.is_empty());
                } else {
                    self.opts.hovered_tile = None;
                    self.hovered_region_name = None;
                }
                self.opts.hovered_person = self.pick_person_at(pos);
            } else {
                self.hovered_screen_pos = None;
                self.opts.hovered_tile = None;
                self.opts.hovered_person = None;
            }
        } else {
            self.hovered_screen_pos = None;
            self.opts.hovered_tile = None;
            self.opts.hovered_person = None;
            self.hovered_region_name = None;
        }

        // Clean left-click (respects Town/Realm/Army banner clicks first so villagers never swallow town clicks!)
        if !banner_clicked && response.clicked_by(egui::PointerButton::Primary) {
            if let Some(pos) = response.interact_pointer_pos() {
                let (wx, wy) = self.screen_to_world(pos);
                let ix = wx.floor() as i32;
                let iy = wy.floor() as i32;
                if !self.world.in_bounds(ix, iy) {
                    return;
                }
                let tile = (ix as u16, iy as u16);

                // 1. Move Camp click mode
                if self.pending_move_camp_click {
                    self.pending_move_camp_click = false;
                    self.execute_cmd(PlayerCommand::MoveCamp { target_tile: tile });
                    return;
                }

                // 1b. Inhabit Mode optional Click-to-Walk (armed Walk button OR Shift+Click)
                let shift_held = ctx.input(|i| i.modifiers.shift);
                if self.world.inhabited_person.is_some() && (self.pending_walk_click || shift_held) {
                    self.pending_walk_click = false;
                    self.execute_cmd(PlayerCommand::WalkToTile {
                        x: tile.0,
                        y: tile.1,
                    });
                    return;
                }

                // 2. Active God Power brush
                if let Some(power) = self.active_god_power {
                    let target_person = self.pick_person_at(pos);
                    let target_town = self.pick_town_at(tile.0, tile.1);
                    self.execute_cmd(PlayerCommand::CastGodPower {
                        power,
                        tile,
                        target_person,
                        target_town,
                    });
                    return;
                }

                // 2b. Prioritize Town Hall / Campfire core tile in crowded cities so villagers never swallow settlement clicks!
                if let Some(bid) = self.world.tile(tile.0, tile.1).building {
                    if let Some(b) = self.world.buildings.get(bid.index()) {
                        if matches!(
                            b.kind,
                            genesis_sim::BuildingKind::TownHall | genesis_sim::BuildingKind::Campfire
                        ) && self.world.town(b.town_id).is_some_and(|t| t.alive)
                        {
                            self.select_town(b.town_id, false);
                            return;
                        }
                    }
                }

                // 3. Click living villager (generous interpolated radius)
                if let Some(pid) = self.pick_person_at(pos) {
                    self.select_person(pid, false);
                    return;
                }

                // 3b. Click active Caravan -> select merchant_id or origin town
                if let Some(cidx) = self.pick_caravan_at(pos) {
                    let (merchant_id, origin_town) = {
                        let c = &self.world.caravans[cidx];
                        (c.merchant_id, c.origin_town)
                    };
                    if let Some(mid) = merchant_id {
                        self.select_person(mid, false);
                    } else {
                        self.select_town(origin_town, false);
                    }
                    return;
                }

                // 4. Click active army -> select commander or capital
                if let Some(aidx) = self.pick_army_at(pos) {
                    let (cmdr, realm_id) = {
                        let a = &self.world.armies[aidx];
                        (a.commander, a.realm_id)
                    };
                    if let Some(cid) = cmdr {
                        self.select_person(cid, false);
                        return;
                    }
                    if let Some(cap) = self.world.title(realm_id).and_then(|t| t.capital_town) {
                        self.select_town(cap, false);
                        return;
                    }
                }

                // 4b. Click active Ship -> select captain_id or owner town
                if let Some(sidx) = self.pick_ship_at(pos) {
                    let (captain_id, owner_town) = {
                        let s = &self.world.ships[sidx];
                        (s.captain_id, s.owner_town)
                    };
                    if let Some(cid) = captain_id {
                        self.select_person(cid, false);
                        return;
                    }
                    if let Some(tid) = owner_town {
                        self.select_town(tid, false);
                        return;
                    }
                }

                // 5. Click Landless Camp -> select leader
                if let Some(cidx) = self.pick_camp_at(pos) {
                    let leader_id = self.world.camps[cidx].leader_id;
                    self.select_person(leader_id, false);
                    return;
                }

                // 6. Click Mythic Site -> open dedicated MythicSite Inspector card
                if let Some(sid) = self.world.tile(tile.0, tile.1).site {
                    if self.world.mythic_sites.get(sid.index()).is_some() {
                        self.set_selection(Selection::MythicSite(sid));
                        return;
                    }
                }

                // 6b. Click World Landmark (within 2 tiles) -> dedicated Landmark Inspector card
                if let Some(lm_id) = self.world.landmarks.iter().find(|lm| {
                    let dx = (lm.tile.0 as i32 - tile.0 as i32).abs();
                    let dy = (lm.tile.1 as i32 - tile.1 as i32).abs();
                    dx <= 2 && dy <= 2
                }).map(|lm| lm.id) {
                    self.set_selection(Selection::Landmark(lm_id));
                    return;
                }

                // 6c. Click Historic Site (within 2 tiles) -> dedicated HistoricSite Inspector card
                if let Some(hs_id) = self.world.historic_sites.iter().find(|hs| {
                    let dx = (hs.tile.0 as i32 - tile.0 as i32).abs();
                    let dy = (hs.tile.1 as i32 - tile.1 as i32).abs();
                    dx <= 2 && dy <= 2
                }).map(|hs| hs.id) {
                    self.set_selection(Selection::HistoricSite(hs_id));
                    return;
                }

                // 7. Click Historical Ruin -> dedicated Ruin Inspector card
                if let Some(rid) = self.world.tile(tile.0, tile.1).ruin {
                    if self.world.ruins.get(rid.index()).is_some() {
                        self.set_selection(Selection::Ruin(rid));
                        return;
                    }
                }

                // 7b. Contextual Map-Mode click: Faiths mode -> Faith inspector; Peoples mode -> Culture inspector
                if self.opts.map_mode == ArtMapMode::Faiths {
                    let target_tid = self
                        .pick_town_at(tile.0, tile.1)
                        .or(self.world.tile(tile.0, tile.1).owner_town);
                    if let Some(fid) = target_tid.and_then(|tid| self.world.town(tid).and_then(|t| t.faith_id)) {
                        self.select_faith(fid);
                        return;
                    }
                } else if self.opts.map_mode == ArtMapMode::Peoples {
                    let target_tid = self
                        .pick_town_at(tile.0, tile.1)
                        .or(self.world.tile(tile.0, tile.1).owner_town);
                    if let Some(cid) = target_tid.and_then(|tid| self.world.town(tid).map(|t| t.culture_id)) {
                        self.select_culture(cid);
                        return;
                    }
                }

                // 8. Click Town
                if let Some(tid) = self.pick_town_at(tile.0, tile.1) {
                    self.select_town(tid, false);
                }
            }
        }
    }

    /// Renders collision-avoided Town / Realm / Army / Siege / Camp banners over the map canvas.
    /// Automatically hidden when overlapping modal dialogs or HUD is hidden.
    /// Caps off-screen clamped banners to at most 2 nearby same-landmass banners!
    fn draw_world_banners(&mut self, ui: &mut egui::Ui) -> bool {
        if self.hud_hidden || self.is_modal_blocking_overlays() {
            return false;
        }

        let painter = ui.painter().with_clip_rect(self.world_canvas_rect);
        let safe_rect = self.safe_banner_rect();
        // Pre-seed placed_rects with exact floating HUD exclusion zones (Chronicle Ticker,
        // Auto-Slow banner, Inhabit Strip, Minimap panel) so no banner or offscreen pointer
        // can ever overlap or clip behind HUD chrome!
        let mut placed_rects: Vec<Rect> = self.hud_exclusion_rects();
        let mut clicked_town: Option<TownId> = None;
        let mut clicked_person: Option<PersonId> = None;
        let pointer_click = ui.input(|i| {
            if i.pointer.primary_clicked() && !i.pointer.is_decidedly_dragging() {
                i.pointer.interact_pos()
            } else {
                None
            }
        });

        // --- Grand Strategy Atlas Zoom (< 0.85): Bold Collision-Free Realm Nameplates ---
        if self.cam.zoom < 0.85 {
            let mut realm_centers: BTreeMap<TitleId, (f32, f32, usize)> = BTreeMap::new();
            for town in &self.world.towns {
                if !town.alive {
                    continue;
                }
                let top = genesis_sim::titles::top_liege(&self.world, town.barony_title);
                let entry = realm_centers.entry(top).or_insert((0.0, 0.0, 0));
                entry.0 += town.center.0 as f32;
                entry.1 += town.center.1 as f32;
                entry.2 += 1;
            }
            for (realm_id, (sx, sy, count)) in realm_centers {
                if count == 0 {
                    continue;
                }
                let Some(title) = self.world.title(realm_id) else {
                    continue;
                };
                let cx = sx / count as f32;
                let cy = sy / count as f32;
                let pos = self.world_to_screen(cx, cy);
                if !safe_rect.contains(pos) {
                    continue;
                }
                let accent = theme::palette_color32(title.color_idx);
                let label = title.name.clone();
                let font_size = match title.tier {
                    TitleTier::Empire => 15.5,
                    TitleTier::Kingdom => 14.0,
                    TitleTier::Duchy => 12.5,
                    TitleTier::Barony => 11.5,
                };
                let galley = painter.layout_no_wrap(
                    label,
                    egui::FontId::proportional(font_size),
                    accent,
                );
                let pad = Vec2::new(10.0, 4.0);
                let mut rect = Rect::from_center_size(pos, galley.size() + pad * 2.0);
                if !nudge_non_overlapping(&mut rect, &placed_rects, safe_rect) {
                    continue;
                }
                placed_rects.push(rect);
                painter.rect(
                    rect,
                    CornerRadius::same(4),
                    Color32::from_rgba_unmultiplied(18, 22, 34, 215),
                    Stroke::new(1.2_f32, accent),
                    StrokeKind::Inside,
                );
                painter.galley(rect.min + pad, galley, accent);
                if let Some(cp) = pointer_click {
                    if rect.contains(cp) {
                        if let Some(cap) = title.capital_town {
                            clicked_town = Some(cap);
                        }
                    }
                }
            }
            if let Some(tid) = clicked_town {
                self.select_town(tid, false);
                return true;
            }
            return false;
        }

        // --- Town & Street Zoom (>= 0.85): Crisp Town, Siege, Army & Camp Banners ---
        let cam_tile_x = self.cam.center_x.clamp(0.0, (self.world.width.saturating_sub(1)) as f32) as u16;
        let cam_tile_y = self.cam.center_y.clamp(0.0, (self.world.height.saturating_sub(1)) as f32) as u16;
        let cam_landmass = self
            .world
            .topology
            .landmass_id
            .get(self.world.tile_idx(cam_tile_x, cam_tile_y))
            .copied()
            .unwrap_or(0);

        let mut offscreen_candidates: Vec<(f32, TownId, Pos2)> = Vec::new();

        for town in &self.world.towns {
            if !town.alive {
                continue;
            }
            let center_screen = self.world_to_screen(
                town.center.0 as f32 + 0.5,
                town.center.1 as f32 + 0.5,
            );
            let anchor = self.world_to_screen(
                town.center.0 as f32 + 0.5,
                town.center.1 as f32 - 1.2,
            );
            if !safe_rect.contains(anchor) {
                // NEVER draw an offscreen `> Town` pointer for a town already visible inside the viewport!
                if !self.world_canvas_rect.contains(center_screen) {
                    let dx = town.center.0 as f32 - self.cam.center_x;
                    let dy = town.center.1 as f32 - self.cam.center_y;
                    let tile_dist = (dx * dx + dy * dy).sqrt();
                    let same_landmass = cam_landmass == 0 || town.landmass_id == cam_landmass;
                    if same_landmass && tile_dist <= 42.0 {
                        offscreen_candidates.push((tile_dist, town.id, anchor));
                    }
                }
                continue;
            }

            let top_realm = genesis_sim::titles::top_liege(&self.world, town.barony_title);
            let accent = self
                .world
                .title(top_realm)
                .map(|t| theme::palette_color32(t.color_idx))
                .unwrap_or(theme::GOLD);

            // Title line + crisp status badge (Siege / Riot / Revolt / Plague)
            let mut status_tag = String::new();
            let mut status_color = theme::TEXT_PRIMARY;
            if let Some(war_id) = town.under_siege {
                if let Some(siege) = self.world.sieges.iter().find(|s| s.town_id == town.id && s.war_id == war_id) {
                    let is_liberation = self.world.active_wars.iter().any(|w| {
                        w.id == war_id
                            && w.occupied_by.get(&town.id).is_some_and(|&occ| occ != top_realm)
                            && genesis_sim::titles::top_liege(&self.world, siege.attacker_realm) == top_realm
                    });
                    if is_liberation {
                        status_tag = format!(" (LIBERATION {}%)", siege.progress);
                        status_color = theme::GOOD_GREEN;
                    } else {
                        status_tag = format!(" (SIEGE {}%)", siege.progress);
                        status_color = theme::BAD_RED;
                    }
                } else {
                    status_tag = " (SIEGE)".to_string();
                    status_color = theme::BAD_RED;
                }
            } else if town.in_revolt {
                status_tag = " (REVOLT)".to_string();
                status_color = theme::BAD_RED;
            } else if town.in_riot {
                status_tag = " (RIOT)".to_string();
                status_color = theme::WARN_AMBER;
            } else if town.plague_id.is_some() {
                status_tag = " (PLAGUE)".to_string();
                status_color = theme::FAITH_VIOLET;
            }

            let title_text = format!("{}{}", town.name, status_tag);

            // Subtitle line: Stage of N + war score + blockade
            let pop = town
                .residents
                .iter()
                .filter(|&&pid| self.world.person(pid).is_some_and(|p| p.alive))
                .count();
            let mut sub_parts = vec![format!("{} of {}", town.stage.label(), pop)];
            if let Some(war) = self.world.active_wars.iter().find(|w| w.involves(top_realm)) {
                let score = war.score_for(top_realm);
                sub_parts.push(format!("at war {}", text::format_signed_pct(score)));
            }
            if let Some(blk_realm) = town.blockaded_by {
                if let Some(bt) = self.world.title(blk_realm) {
                    sub_parts.push(format!("Port blockaded by {}", bt.name));
                }
            }
            let sub_text = sub_parts.join(" | ");

            let g_title = painter.layout_no_wrap(
                title_text,
                egui::FontId::proportional(12.5),
                if status_tag.is_empty() { theme::TEXT_PRIMARY } else { status_color },
            );
            let g_sub = painter.layout_no_wrap(
                sub_text,
                egui::FontId::proportional(10.5),
                theme::TEXT_MUTED,
            );
            let w = g_title.size().x.max(g_sub.size().x) + 14.0;
            let h = g_title.size().y + g_sub.size().y + 8.0;
            let mut rect = Rect::from_center_size(anchor, Vec2::new(w, h));
            // Keep town banners strictly inside left/right canvas margins (zero right-edge clipping!)
            if rect.max.x > safe_rect.max.x {
                rect = rect.translate(Vec2::new(safe_rect.max.x - rect.max.x, 0.0));
            }
            if rect.min.x < safe_rect.min.x {
                rect = rect.translate(Vec2::new(safe_rect.min.x - rect.min.x, 0.0));
            }
            if !nudge_non_overlapping(&mut rect, &placed_rects, safe_rect) {
                continue;
            }
            placed_rects.push(rect);

            let is_selected = self.selection == Selection::Town(town.id);
            let border = if is_selected {
                Stroke::new(1.8_f32, theme::GOLD_BRIGHT)
            } else {
                Stroke::new(1.1_f32, accent)
            };
            painter.rect(
                rect,
                CornerRadius::same(4),
                Color32::from_rgba_unmultiplied(24, 28, 40, 224),
                border,
                StrokeKind::Inside,
            );
            painter.galley(
                Pos2::new(rect.center().x - g_title.size().x * 0.5, rect.min.y + 3.0),
                g_title,
                status_color,
            );
            painter.galley(
                Pos2::new(rect.center().x - g_sub.size().x * 0.5, rect.min.y + 18.0),
                g_sub,
                theme::TEXT_MUTED,
            );

            if let Some(cp) = pointer_click {
                if rect.contains(cp) {
                    clicked_town = Some(town.id);
                }
            }
        }

        // Active Army Banners (offset +22px clear above nearby town banners!)
        let army_start = self.world.first_active_army.min(self.world.armies.len());
        for army in &self.world.armies[army_start..] {
            if !army.active || army.soldiers.is_empty() {
                continue;
            }
            let near_town = self.world.towns.iter().any(|t| {
                t.alive
                    && t.center.0.abs_diff(army.tile.0) <= 5
                    && t.center.1.abs_diff(army.tile.1) <= 5
            });
            let y_off = if near_town { -2.6 } else { -1.1 };
            let anchor = self.world_to_screen(
                army.tile.0 as f32 + 0.5,
                army.tile.1 as f32 + y_off,
            );
            if !safe_rect.contains(anchor) {
                continue;
            }
            let realm_name = self
                .world
                .title(army.realm_id)
                .map(|t| t.name.as_str())
                .unwrap_or("Host");
            let accent = self
                .world
                .title(army.realm_id)
                .map(|t| theme::palette_color32(t.color_idx))
                .unwrap_or(theme::BAD_RED);
            let label = if is_liberation_assault(&self.world, army) {
                format!(
                    "{} army {} [Liberation Assault] (from {})",
                    realm_name,
                    army.soldiers.len(),
                    text::plural(army.source_towns.len().max(1), "town", "towns")
                )
            } else {
                format!(
                    "{} army {} (from {})",
                    realm_name,
                    army.soldiers.len(),
                    text::plural(army.source_towns.len().max(1), "town", "towns")
                )
            };
            let galley = painter.layout_no_wrap(label, egui::FontId::proportional(11.0), theme::GOLD_BRIGHT);
            let mut rect = Rect::from_center_size(anchor, galley.size() + Vec2::new(12.0, 6.0));
            if !nudge_non_overlapping(&mut rect, &placed_rects, safe_rect) {
                continue;
            }
            placed_rects.push(rect);
            painter.rect(
                rect,
                CornerRadius::same(3),
                Color32::from_rgba_unmultiplied(44, 24, 28, 224),
                Stroke::new(1.1_f32, accent),
                StrokeKind::Inside,
            );
            painter.galley(rect.min + Vec2::new(6.0, 3.0), galley, theme::GOLD_BRIGHT);
            if let Some(cp) = pointer_click {
                if rect.contains(cp) {
                    if let Some(cmdr) = army.commander {
                        clicked_person = Some(cmdr);
                    }
                }
            }
        }

        // Active Landless Camp Banners
        let camp_start = self.world.first_active_camp.min(self.world.camps.len());
        for camp in &self.world.camps[camp_start..] {
            if !camp.active {
                continue;
            }
            let anchor = self.world_to_screen(camp.tile.0 as f32 + 0.5, camp.tile.1 as f32 - 0.9);
            if !safe_rect.contains(anchor) {
                continue;
            }
            let label = format!("{} ({})", camp.name, camp.members.len());
            let galley = painter.layout_no_wrap(label, egui::FontId::proportional(10.5), theme::WARN_AMBER);
            let mut rect = Rect::from_center_size(anchor, galley.size() + Vec2::new(10.0, 5.0));
            if !nudge_non_overlapping(&mut rect, &placed_rects, safe_rect) {
                continue;
            }
            placed_rects.push(rect);
            painter.rect(
                rect,
                CornerRadius::same(3),
                Color32::from_rgba_unmultiplied(32, 28, 22, 215),
                Stroke::new(1.0_f32, theme::WARN_AMBER),
                StrokeKind::Inside,
            );
            painter.galley(rect.min + Vec2::new(5.0, 2.5), galley, theme::WARN_AMBER);
            if let Some(cp) = pointer_click {
                if rect.contains(cp) {
                    clicked_person = Some(camp.leader_id);
                }
            }
        }

        // Strictly cap off-screen clamped banners to AT MOST 2 closest same-landmass towns!
        offscreen_candidates.sort_by(|a, b| a.0.total_cmp(&b.0));
        let clamp_inset = safe_rect.shrink2(Vec2::new(64.0, 26.0));
        if clamp_inset.is_positive() {
            for (_, tid, raw_pos) in offscreen_candidates.into_iter().take(2) {
                let Some(town) = self.world.town(tid) else {
                    continue;
                };
                let cx = raw_pos.x.clamp(clamp_inset.min.x, clamp_inset.max.x);
                let cy = raw_pos.y.clamp(clamp_inset.min.y, clamp_inset.max.y);
                let label = format!("> {}", town.name);
                let galley = painter.layout_no_wrap(label, egui::FontId::proportional(10.5), theme::TEXT_MUTED);
                let mut rect = Rect::from_center_size(Pos2::new(cx, cy), galley.size() + Vec2::new(10.0, 5.0));
                if !nudge_non_overlapping(&mut rect, &placed_rects, safe_rect) {
                    continue;
                }
                placed_rects.push(rect);
                painter.rect(
                    rect,
                    CornerRadius::same(3),
                    Color32::from_rgba_unmultiplied(24, 28, 40, 185),
                    Stroke::new(1.0_f32, theme::BORDER),
                    StrokeKind::Inside,
                );
                painter.galley(rect.min + Vec2::new(5.0, 2.5), galley, theme::TEXT_MUTED);
                if let Some(cp) = pointer_click {
                    if rect.contains(cp) {
                        clicked_town = Some(tid);
                    }
                }
            }
        }

        // Pulsing gold Chronicle Jump Pin on the main map canvas
        if let Some(pin) = &self.map_pin {
            let pos = self.world_to_screen(pin.tile.0 as f32 + 0.5, pin.tile.1 as f32 + 0.5);
            if self.world_canvas_rect.expand(48.0).contains(pos) {
                let age = (self.elapsed_secs() - pin.created_at) as f32;
                let pulse = (age * 2.4).fract();
                let r1 = 8.0 + pulse * 24.0;
                let a1 = ((1.0 - pulse) * 235.0) as u8;
                let pulse2 = (age * 2.4 + 0.5).fract();
                let r2 = 8.0 + pulse2 * 24.0;
                let a2 = ((1.0 - pulse2) * 190.0) as u8;
                painter.circle_stroke(
                    pos,
                    r1,
                    Stroke::new(2.2_f32, Color32::from_rgba_unmultiplied(240, 202, 108, a1)),
                );
                painter.circle_stroke(
                    pos,
                    r2,
                    Stroke::new(1.6_f32, Color32::from_rgba_unmultiplied(212, 168, 75, a2)),
                );
                painter.circle_filled(pos, 5.0, theme::GOLD_BRIGHT);
                painter.circle_stroke(pos, 5.0, Stroke::new(1.4_f32, theme::BG_DARK));

                if !pin.label.is_empty() {
                    let short: String = pin.label.chars().take(42).collect();
                    let galley = painter.layout_no_wrap(short, egui::FontId::proportional(11.0), theme::GOLD_BRIGHT);
                    let mut rect = Rect::from_center_size(
                        Pos2::new(pos.x, pos.y - 24.0),
                        galley.size() + Vec2::new(12.0, 6.0),
                    );
                    if nudge_non_overlapping(&mut rect, &placed_rects, safe_rect) {
                        placed_rects.push(rect);
                        painter.rect(
                            rect,
                            CornerRadius::same(4),
                            Color32::from_rgba_unmultiplied(30, 26, 16, 232),
                            Stroke::new(1.2_f32, theme::GOLD_BRIGHT),
                            StrokeKind::Inside,
                        );
                        painter.galley(rect.min + Vec2::new(6.0, 3.0), galley, theme::GOLD_BRIGHT);
                    }
                }
            }
        }

        // Subtle labels for active visual street scenes at 1x-5x zoomed in
        // (Suppress duplicate Siege/Battle/Raid labels near towns or active armies so banners NEVER stack!)
        if self.cam.zoom >= 1.25 && matches!(self.speed, SimSpeed::X1 | SimSpeed::X2 | SimSpeed::X5 | SimSpeed::Paused) {
            for sc in &self.world.active_scenes {
                if sc.label.is_empty() {
                    continue;
                }
                let lbl_lc = sc.label.to_ascii_lowercase();
                let is_war_scene = lbl_lc.contains("siege")
                    || lbl_lc.contains("battle")
                    || lbl_lc.contains("raid")
                    || lbl_lc.contains(" vs ");
                if is_war_scene {
                    let near_besieged_or_army = self.world.towns.iter().any(|t| {
                        t.alive
                            && t.under_siege.is_some()
                            && t.center.0.abs_diff(sc.tile.0) <= 6
                            && t.center.1.abs_diff(sc.tile.1) <= 6
                    }) || self.world.armies.iter().any(|a| {
                        a.active
                            && a.tile.0.abs_diff(sc.tile.0) <= 6
                            && a.tile.1.abs_diff(sc.tile.1) <= 6
                    });
                    if near_besieged_or_army {
                        continue;
                    }
                }
                let anchor = self.world_to_screen(sc.tile.0 as f32 + 0.5, sc.tile.1 as f32 - 0.85);
                if !safe_rect.contains(anchor) {
                    continue;
                }
                let galley = painter.layout_no_wrap(
                    sc.label.clone(),
                    egui::FontId::proportional(10.0),
                    theme::GOLD_BRIGHT,
                );
                let mut rect = Rect::from_center_size(anchor, galley.size() + Vec2::new(8.0, 4.0));
                if nudge_non_overlapping(&mut rect, &placed_rects, safe_rect) {
                    placed_rects.push(rect);
                    painter.rect(
                        rect,
                        CornerRadius::same(3),
                        Color32::from_rgba_unmultiplied(28, 22, 18, 200),
                        Stroke::new(1.0_f32, theme::BORDER_GOLD),
                        StrokeKind::Inside,
                    );
                    painter.galley(rect.min + Vec2::new(4.0, 2.0), galley, theme::GOLD_BRIGHT);
                }
            }
        }

        if let Some(pid) = clicked_person {
            self.select_person(pid, false);
            return true;
        } else if let Some(tid) = clicked_town {
            self.select_town(tid, false);
            return true;
        }
        false
    }

    /// Computes the free map rectangle clear of Top Bar, Auto-Slow, Ticker (3 or 10 lines), Inhabit Strip, Minimap, Bottom Bar & Inspector.
    fn safe_banner_rect(&self) -> Rect {
        let mut r = self.world_canvas_rect;
        let mut top_pad = 14.0_f32;
        if self.world.inhabited_person.is_some() {
            top_pad += 40.0;
        }
        if self.world.auto_slow_alert.is_some() {
            top_pad += 36.0;
        }
        if !self.world.chronicle.is_empty() {
            top_pad += if self.ticker_expanded { 216.0 } else { 84.0 };
        }
        r.min.y += top_pad;
        r.max.y -= 62.0;
        r.min.x += 10.0;
        r.max.x -= 10.0;
        r
    }

    /// Exact floating HUD exclusion rects (expanded by 8px) so banners, tooltips & offscreen pointers never clip behind HUD chrome.
    pub fn hud_exclusion_rects(&self) -> Vec<Rect> {
        let canvas = self.world_canvas_rect;
        let mut rects = Vec::with_capacity(4);

        // 1. Inhabit Mode Strip
        if self.world.inhabited_person.is_some() {
            let w = (canvas.width() - 16.0).clamp(320.0, 920.0);
            rects.push(
                Rect::from_min_size(Pos2::new(canvas.min.x + 8.0, canvas.min.y + 4.0), Vec2::new(w, 34.0))
                    .expand(6.0),
            );
        }

        // 2. Auto-Slow Alert Banner
        if self.world.auto_slow_alert.is_some() {
            let y = if self.world.inhabited_person.is_some() {
                canvas.min.y + 42.0
            } else {
                canvas.min.y + 6.0
            };
            rects.push(
                Rect::from_min_size(Pos2::new(canvas.min.x + 12.0, y), Vec2::new(460.0, 32.0))
                    .expand(8.0),
            );
        }

        // 3. Top-Center 3-Line or 10-Line Chronicle Ticker
        if !self.world.chronicle.is_empty() {
            let ticker_w = (canvas.width() - 28.0).clamp(240.0, 560.0);
            let ticker_x = canvas.center().x - ticker_w * 0.5;
            let mut ticker_y = canvas.min.y + 6.0;
            if self.world.inhabited_person.is_some() {
                ticker_y += 42.0;
            }
            if self.world.auto_slow_alert.is_some() {
                ticker_y += 38.0;
            }
            let ticker_h = if self.ticker_expanded { 206.0 } else { 76.0 };
            rects.push(
                Rect::from_min_size(Pos2::new(ticker_x, ticker_y), Vec2::new(ticker_w + 18.0, ticker_h))
                    .expand(8.0),
            );
        }

        // 4. Bottom-Left Map Modes + Minimap + Docked Legend above it
        let legend_extra = if self.opts.map_mode != ArtMapMode::Terrain {
            150.0
        } else {
            0.0
        };
        let mm_h = (if self.show_minimap { 236.0 } else { 70.0 }) + legend_extra;
        rects.push(
            Rect::from_min_size(
                Pos2::new(canvas.min.x + 4.0, canvas.max.y - mm_h - 10.0),
                Vec2::new(236.0, mm_h + 10.0),
            )
            .expand(6.0),
        );

        rects
    }

    fn handle_cli_smoke_and_screenshot(&mut self, ctx: &egui::Context) {
        // Check for incoming native Screenshot event first
        let mut captured_img: Option<std::sync::Arc<ColorImage>> = None;
        ctx.input(|i| {
            for ev in &i.events {
                if let egui::Event::Screenshot { image, .. } = ev {
                    captured_img = Some(image.clone());
                }
            }
        });

        if let (Some(img), Some(path)) = (captured_img, self.cli.screenshot_path.clone()) {
            let mut pixels = Vec::with_capacity(img.pixels.len() * 4);
            for c in &img.pixels {
                pixels.extend_from_slice(&c.to_array());
            }
            let buf = RgbaBuffer {
                width: img.width() as u32,
                height: img.height() as u32,
                pixels,
            };
            if let Some(parent) = path.parent() {
                if !parent.as_os_str().is_empty() {
                    let _ = std::fs::create_dir_all(parent);
                }
            }
            let _ = ArtEngine::export_png(&buf, &path);
            self.screenshot_saved = true;
        }

        self.frames_rendered += 1;

        let target_frames = self.cli.smoke_frames.unwrap_or(if self.cli.screenshot_path.is_some() {
            6
        } else {
            0
        });

        // Request full-window native screenshot once a couple frames have rendered
        if self.cli.screenshot_path.is_some()
            && !self.screenshot_requested
            && self.frames_rendered >= 3
        {
            self.screenshot_requested = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::UserData::default()));
        }

        // Fallback: if GPU screenshot event hasn't arrived after +6 frames, export the software world render
        if let Some(path) = self.cli.screenshot_path.clone() {
            if !self.screenshot_saved && self.frames_rendered >= target_frames.max(6) + 6 {
                if let Some(buf) = &self.last_world_buf {
                    if let Some(parent) = path.parent() {
                        if !parent.as_os_str().is_empty() {
                            let _ = std::fs::create_dir_all(parent);
                        }
                    }
                    let _ = ArtEngine::export_png(buf, &path);
                }
                self.screenshot_saved = true;
            }
        }

        // Clean exit when smoke test / screenshot capture is complete
        if target_frames > 0 && !self.exit_requested {
            let screenshot_done = self.cli.screenshot_path.is_none() || self.screenshot_saved;
            if self.frames_rendered >= target_frames && screenshot_done {
                self.exit_requested = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
    }
}

impl eframe::App for GenesisApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let now = Instant::now();
        let dt_secs = (now - self.last_frame_time).as_secs_f64().clamp(0.0001, 0.1);
        self.last_frame_time = now;

        // Expire old toasts, pulsing map pin, and stale Auto-Slow alerts (after 2 in-game years)
        let elapsed = self.elapsed_secs();
        self.toasts.retain(|t| t.expires_at > elapsed);
        if self.map_pin.as_ref().is_some_and(|p| elapsed >= p.expires_at) {
            self.map_pin = None;
        }
        if let Some(cid) = self.world.auto_slow_alert.as_ref().map(|a| a.chronicle_id) {
            let alert_year = self
                .world
                .chronicle
                .get(cid.index())
                .map(|e| e.year)
                .unwrap_or(self.world.clock.year);
            if self.world.clock.year >= alert_year.saturating_add(2) {
                let _ = self.world.execute(PlayerCommand::DismissAutoSlowAlert);
            }
        }

        // Input hotkeys & camera follow
        self.handle_hotkeys(ctx, dt_secs as f32);

        // Advance simulation within <= 8ms frame budget
        self.advance_simulation(dt_secs);

        // Push compact edge toasts when a pinned entity experiences a major event
        self.check_pinned_entity_toasts();

        // 1. Top Bar (docked top)
        if !self.hud_hidden {
            hud::draw_top_bar(self, ctx);
        }

        // 2. Right Docked Inspector (350px wide when town/person selected)
        if !self.hud_hidden && self.selection != Selection::None {
            inspector::draw_right_inspector(self, ctx);
        }

        // 3. Central Map Canvas (60 FPS NEAREST RGBA framebuffer + world banners)
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(theme::BG_DARK))
            .show(ctx, |ui| {
                let avail = ui.available_rect_before_wrap();
                self.world_canvas_rect = avail;

                let out_w = (avail.width().round() as u32).clamp(160, 1920);
                let out_h = (avail.height().round() as u32).clamp(120, 1200);
                self.last_world_buf_size = (out_w, out_h);

                self.sync_render_options();
                self.art.render_world_into(
                    &self.world,
                    &self.cam,
                    &self.opts,
                    out_w,
                    out_h,
                    &mut self.world_frame_buf,
                );
                let img = rgba_to_color_image(&self.world_frame_buf);
                if self.cli.screenshot_path.is_some() {
                    self.last_world_buf = Some(self.world_frame_buf.clone());
                }

                match &mut self.world_tex {
                    Some(handle) => handle.set(img, TextureOptions::NEAREST),
                    None => {
                        self.world_tex = Some(ctx.load_texture(
                            "world_canvas",
                            img,
                            TextureOptions::NEAREST,
                        ));
                    }
                }

                let response = ui.allocate_rect(avail, Sense::click_and_drag());
                if let Some(tex) = &self.world_tex {
                    ui.painter().image(
                        tex.id(),
                        avail,
                        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                        Color32::WHITE,
                    );
                }

                // Draw collision-free world banners over the pixel canvas (returns true if a banner was clicked!)
                let banner_clicked = self.draw_world_banners(ui);

                // Process map clicks, hover rings, drag pan, and scroll zoom
                self.handle_map_pointer(ctx, &response, banner_clicked);
            });

        // 4. Floating HUD Overlays (Inhabit Strip, Ticker, Watchlist, Minimap+Legend, Bottom Bar, Toasts)
        if !self.hud_hidden {
            hud::draw_floating_hud(self, ctx);
        } else {
            // Subtle hint pill to restore HUD
            egui::Area::new(egui::Id::new("hud_hidden_pill"))
                .anchor(egui::Align2::RIGHT_TOP, Vec2::new(-10.0, 10.0))
                .show(ctx, |ui| {
                    theme::hud_bar_frame().show(ui, |ui| {
                        if ui.button("HUD Hidden (Press H)").clicked() {
                            self.hud_hidden = false;
                        }
                    });
                });
        }

        // 5. Modals (Places, History, Prayers, Target Picker, Save/Load, New World + Confirm, Help, Dynasty Tree)
        if let ActiveModal::DynastyTree(house_id) = self.active_modal {
            dynasty_tree::draw_dynasty_tree_modal(self, ctx, house_id);
        } else if self.active_modal != ActiveModal::None {
            modals::draw_active_modal(self, ctx);
        }
        // Standalone popups (Battle Breakdown & Realm Hierarchy Tree) reachable from any view!
        modals::draw_standalone_popups(self, ctx);

        // 6. Highest-Priority Narrative Overlays (Dilemma Card & Succession Handoff)
        if self.world.pending_handoff.is_some() {
            modals::draw_succession_handoff(self, ctx);
        } else if self.world.pending_dilemma.is_some() {
            modals::draw_dilemma_card(self, ctx);
        }

        // 7. CLI Smoke-test & Screenshot handler
        self.handle_cli_smoke_and_screenshot(ctx);

        // Keep rendering smoothly at 60 FPS when simulating or animating
        if self.speed != SimSpeed::Paused
            || self.cli.smoke_frames.is_some()
            || self.cli.screenshot_path.is_some()
            || !self.toasts.is_empty()
            || self.map_pin.is_some()
        {
            ctx.request_repaint();
        }
    }
}

pub fn rgba_to_color_image(buf: &RgbaBuffer) -> ColorImage {
    let expected = (buf.width as usize) * (buf.height as usize) * 4;
    if buf.pixels.len() >= expected && buf.width > 0 && buf.height > 0 {
        ColorImage::from_rgba_unmultiplied(
            [buf.width as usize, buf.height as usize],
            &buf.pixels[..expected],
        )
    } else {
        ColorImage::new([1, 1], Color32::from_rgb(20, 24, 36))
    }
}

pub fn map_mode_label(mode: ArtMapMode) -> &'static str {
    match mode {
        ArtMapMode::Terrain => "Terrain",
        ArtMapMode::Realms => "Realms",
        ArtMapMode::Peoples => "Peoples",
        ArtMapMode::Faiths => "Faiths",
        ArtMapMode::Trade => "Trade",
        ArtMapMode::Unrest => "Unrest",
    }
}

pub fn next_map_mode(mode: ArtMapMode) -> ArtMapMode {
    match mode {
        ArtMapMode::Terrain => ArtMapMode::Realms,
        ArtMapMode::Realms => ArtMapMode::Peoples,
        ArtMapMode::Peoples => ArtMapMode::Faiths,
        ArtMapMode::Faiths => ArtMapMode::Trade,
        ArtMapMode::Trade => ArtMapMode::Unrest,
        ArtMapMode::Unrest => ArtMapMode::Terrain,
    }
}

pub const ALL_ART_MAP_MODES: [ArtMapMode; 6] = [
    ArtMapMode::Terrain,
    ArtMapMode::Realms,
    ArtMapMode::Peoples,
    ArtMapMode::Faiths,
    ArtMapMode::Trade,
    ArtMapMode::Unrest,
];

fn initial_camera_focus(world: &SimWorld) -> (f32, f32) {
    if let Some(first) = world.towns.iter().find(|t| t.alive) {
        (first.center.0 as f32 + 0.5, first.center.1 as f32 + 0.5)
    } else if let Some(band) = world.wanderer_bands.iter().find(|b| b.founded_town.is_none()) {
        (band.target_site.0 as f32 + 0.5, band.target_site.1 as f32 + 0.5)
    } else {
        (world.width as f32 * 0.5, world.height as f32 * 0.5)
    }
}

fn nudge_non_overlapping(rect: &mut Rect, placed: &[Rect], bounds: Rect) -> bool {
    for step in 0..6 {
        let mut hit = false;
        for other in placed {
            if rect.expand(2.0).intersects(*other) {
                hit = true;
                let dy = if step % 2 == 0 {
                    other.max.y - rect.min.y + 4.0
                } else {
                    -(rect.max.y - other.min.y + 4.0)
                };
                *rect = rect.translate(Vec2::new(0.0, dy));
                break;
            }
        }
        if !hit {
            return bounds.intersects(*rect);
        }
    }
    !placed.iter().any(|o| rect.expand(1.0).intersects(*o)) && bounds.intersects(*rect)
}

pub(crate) fn is_liberation_assault(
    world: &genesis_sim::SimWorld,
    army: &genesis_sim::Army,
) -> bool {
    let Some(tid) = army.target_town else {
        return false;
    };
    let Some(town) = world.town(tid) else {
        return false;
    };
    let army_top = genesis_sim::titles::top_liege(world, army.realm_id);
    let town_top = genesis_sim::titles::top_liege(world, town.barony_title);
    if army_top != town_top {
        return false;
    }
    world.active_wars.iter().any(|w| {
        w.id == army.war_id
            && w.occupied_by
                .get(&tid)
                .is_some_and(|&occ| occ != army_top)
    })
}
