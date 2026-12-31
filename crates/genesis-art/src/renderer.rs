//! High-performance viewport-culled software RGBA framebuffer renderer built for
//! Grand Empire (224x160+) at 60 FPS with pixel-snapped NEAREST scaling,
//! 3-tier semantic zoom, all 6 Map Modes, bold realm / thin vassal borders,
//! dynamic time-of-day lighting + additive circular night torchlight, clean
//! season-locked weather, minimap with yellow viewport box, and PNG export.

use crate::palette::{
    continuous_day_ambient, continuous_light_intensity, darken, faith_palette_color, lerp_rgb,
    lighten, mythic_site_glow, palette_color, rgb_to_rgba, tile_hash, SeasonPalette, HUD_BG_RGB,
    HUD_GOLD_RGB, OUTLINE_DARK, PALETTE_24,
};
use crate::sprites::{render_villager_atomic, render_villager_atomic_cultural, SpriteAtlas};
use crate::tiles::{Sprite, TileAtlas, MASK_E, MASK_N, MASK_S, MASK_W};
use crate::{CameraView, MapMode, RenderOptions, RgbaBuffer};
use genesis_sim::{
    ActivityMode, BannerShape, BuildingKind, CarryKind, CommonerWork, CraftKind, Gender, Person,
    RoadTier, SailStyle, Season, ShipKind, SimWorld, SiteKind, SocialRole, TerrainKind, TitleId,
    TownId, VisualScene, VisualSceneKind, WallKind, WeatherKind,
};
use std::cell::RefCell;
use std::fs::{self, File};
use std::io::BufWriter;
use std::path::Path;

const ABYSS_OCEAN_RGBA: [u8; 4] = [22, 39, 71, 255];

thread_local! {
    static LIGHT_SCRATCH: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
}

/// Lightweight per-town lookup snapshot computed once per frame (O(towns) ~ 2us).
#[derive(Clone, Copy)]
struct TownVisInfo {
    top_realm: Option<TitleId>,
    realm_rgb: [u8; 3],
    occupier_rgb: Option<[u8; 3]>,
    culture_rgb: [u8; 3],
    faith_rgb: Option<[u8; 3]>,
    econ_score: u8,
    unrest: u8,
    in_crisis: bool,
    has_plague: bool,
    besieged: bool,
    blockaded: bool,
    quarantined: bool,
    is_holy_site: bool,
    is_heresy_seat: bool,
    war_scar_seasons: u8,
    fleet_total: u16,
}

impl Default for TownVisInfo {
    fn default() -> Self {
        Self {
            top_realm: None,
            realm_rgb: [156, 164, 178],
            occupier_rgb: None,
            culture_rgb: [156, 164, 178],
            faith_rgb: None,
            econ_score: 50,
            unrest: 0,
            in_crisis: false,
            has_plague: false,
            besieged: false,
            blockaded: false,
            quarantined: false,
            is_holy_site: false,
            is_heresy_seat: false,
            war_scar_seasons: 0,
            fleet_total: 0,
        }
    }
}

/// Additive radial light emitter in screen pixel space.
struct LightEmitter {
    sx: i32,
    sy: i32,
    radius_px: f32,
    rgb: [u8; 3],
    intensity: f32,
}

/// Resolves the top-level sovereign TitleId for any title with cycle protection.
fn resolve_top_realm(world: &SimWorld, start: TitleId) -> TitleId {
    let mut cur = start;
    for _ in 0..8 {
        if let Some(t) = world.title(cur) {
            if let Some(liege) = t.de_facto_liege {
                if liege != cur {
                    cur = liege;
                    continue;
                }
            }
        }
        break;
    }
    cur
}

fn build_town_vis_table(world: &SimWorld) -> Vec<TownVisInfo> {
    let mut table = vec![TownVisInfo::default(); world.towns.len()];

    // Pre-mark holy sites & heresy seats from faiths
    for faith in &world.faiths {
        if let Some(tid) = faith.holy_site_town {
            if let Some(info) = table.get_mut(tid.index()) {
                info.is_holy_site = true;
                if faith.is_heresy {
                    info.is_heresy_seat = true;
                }
            }
        }
    }

    for war in &world.active_wars {
        for (&occ_tid, &occ_realm) in &war.occupied_by {
            if let Some(info) = table.get_mut(occ_tid.index()) {
                let top_occ = resolve_top_realm(world, occ_realm);
                info.occupier_rgb = world
                    .title(top_occ)
                    .map(|t| palette_color(t.color_idx))
                    .or(Some([238, 84, 78]));
            }
        }
    }

    for (idx, town) in world.towns.iter().enumerate() {
        if !town.alive {
            continue;
        }
        // Realm strictly derived from TitleGraph (ZERO army leaks!)
        let top = resolve_top_realm(world, town.barony_title);
        let realm_rgb = world
            .title(top)
            .map(|t| palette_color(t.color_idx))
            .unwrap_or([180, 186, 198]);

        let culture_rgb = world
            .culture(town.culture_id)
            .map(|c| palette_color(c.color_idx))
            .unwrap_or([166, 174, 186]);

        let faith_rgb = town
            .faith_id
            .and_then(|fid| world.faith(fid))
            .map(|f| faith_palette_color(f.color_idx));

        let info = &mut table[idx];
        info.top_realm = Some(top);
        info.realm_rgb = realm_rgb;
        info.culture_rgb = culture_rgb;
        info.faith_rgb = faith_rgb;
        info.econ_score = town.economy.score;
        info.unrest = town.unrest;
        info.in_crisis = town.in_riot || town.in_revolt || town.under_siege.is_some();
        info.has_plague = town.plague_id.is_some();
        info.besieged = town.under_siege.is_some();
        info.blockaded = town.blockaded_by.is_some();
        info.quarantined = town.gates_quarantined;
        info.war_scar_seasons = town.war_scar_seasons;
        info.fleet_total = town.fleet_roster.total();
    }
    table
}

/// Core world renderer invoked by `ArtEngine::render_world`.
pub fn render_world(
    tiles: &TileAtlas,
    sprites: &SpriteAtlas,
    world: &SimWorld,
    cam: &CameraView,
    opts: &RenderOptions,
    out_w: u32,
    out_h: u32,
) -> RgbaBuffer {
    let mut buf = RgbaBuffer::new(0, 0);
    render_world_into(tiles, sprites, world, cam, opts, out_w, out_h, &mut buf);
    buf
}

/// Zero-allocation world renderer reusing `dst.pixels` across 60-FPS frames (`R-1`).
#[allow(clippy::too_many_arguments)]
pub fn render_world_into(
    tiles: &TileAtlas,
    sprites: &SpriteAtlas,
    world: &SimWorld,
    cam: &CameraView,
    opts: &RenderOptions,
    out_w: u32,
    out_h: u32,
    dst: &mut RgbaBuffer,
) {
    let mut buf = std::mem::replace(dst, RgbaBuffer::new(0, 0));
    buf.reset_filled(out_w, out_h, ABYSS_OCEAN_RGBA);
    if out_w == 0 || out_h == 0 || world.width == 0 || world.height == 0 {
        *dst = buf;
        return;
    }

    let zoom = cam.zoom.clamp(0.02, 4.5);
    let tile_px = 16.0 * zoom;
    let half_w = out_w as f32 * 0.5;
    let half_h = out_h as f32 * 0.5;

    // Fast O(screen pixels) Planetary Atlas LOD whenever zoomed far out on Vast/Colossal/Titanic maps!
    if tile_px < 4.0 {
        render_world_planetary_atlas_into(world, cam, opts, out_w, out_h, tile_px, &mut buf);
        *dst = buf;
        return;
    }

    let is_atlas = zoom < 1.0;
    let is_intimate = zoom >= 2.5;
    let season = world.clock.season;
    let light_scale = continuous_light_intensity(opts.day_time_01, opts.fast_forward_mode);
    let lit = light_scale > 0.28;
    let water_frame = ((opts.anim_time_secs * 1.6).floor() as u32 & 1) as u8;
    let anim_frame = ((opts.anim_time_secs * 2.5).floor() as u32 & 1) as u8;

    let town_vis = build_town_vis_table(world);
    let has_territory_grid = world.territory_owner.len() == world.tiles.len();
    let fallback_towns: Vec<(TownId, i32, i32)> = if !has_territory_grid {
        world
            .towns
            .iter()
            .filter(|t| t.alive)
            .map(|t| (t.id, t.center.0 as i32, t.center.1 as i32))
            .collect()
    } else {
        Vec::new()
    };
    // Pre-collect Obsidian Forge coordinates for dark Volcanic Ash caldera tiles
    let obsidian_forges: Vec<(i32, i32)> = world
        .mythic_sites
        .iter()
        .filter(|s| s.kind == SiteKind::ObsidianForge)
        .map(|s| (s.tile.0 as i32, s.tile.1 as i32))
        .collect();

    // Compute visible tile bounds (strictly culled for 60 FPS on Grand 224x160!)
    let min_tx = ((cam.center_x - half_w / tile_px).floor() as i32 - 2).clamp(0, world.width as i32);
    let max_tx = ((cam.center_x + half_w / tile_px).ceil() as i32 + 2).clamp(0, world.width as i32);
    let min_ty = ((cam.center_y - half_h / tile_px).floor() as i32 - 2).clamp(0, world.height as i32);
    let max_ty = ((cam.center_y + half_h / tile_px).ceil() as i32 + 2).clamp(0, world.height as i32);

    let tile_screen_x = |tx: i32| -> i32 { ((tx as f32 - cam.center_x) * tile_px + half_w).floor() as i32 };
    let tile_screen_y = |ty: i32| -> i32 { ((ty as f32 - cam.center_y) * tile_px + half_h).floor() as i32 };

    // Optional perspective fog-of-war town
    let fog_town_id = if opts.show_fog_of_war {
        opts.selected_town.or_else(|| {
            opts.inhabited_person
                .and_then(|pid| world.person(pid))
                .map(|p| p.home_town)
        })
    } else {
        None
    };

    // ========================================================================
    // PASS 1: Base Terrain + Shoreline Accent + Canals/Levees + Roads + Bridges + Ruins
    // ========================================================================
    for ty in min_ty..max_ty {
        let sy0 = tile_screen_y(ty);
        let sy1 = tile_screen_y(ty + 1);
        if sy1 <= 0 || sy0 >= out_h as i32 {
            continue;
        }
        let sh = (sy1 - sy0).max(1);
        for tx in min_tx..max_tx {
            let sx0 = tile_screen_x(tx);
            let sx1 = tile_screen_x(tx + 1);
            if sx1 <= 0 || sx0 >= out_w as i32 {
                continue;
            }
            let sw = (sx1 - sx0).max(1);
            let tile = world.tile(tx as u16, ty as u16);
            let var = (tile_hash(tx as u32, ty as u32, 77) & 3) as u8;

            // 1a. Terrain base tile (with dark Volcanic Ash caldera ground around Obsidian Forge!)
            let in_volcanic_ash = !tile.terrain.is_water()
                && obsidian_forges.iter().any(|&(fx, fy)| {
                    let dx = tx - fx;
                    let dy = ty - fy;
                    dx * dx + dy * dy <= 10
                });
            let t_sprite = if in_volcanic_ash {
                &tiles.volcanic_ash[(var & 1) as usize]
            } else {
                tiles.get_terrain(season, water_frame, tile.terrain, var)
            };
            buf.blit_sprite_exact(t_sprite, sx0, sy0, sw, sh);

            // Make MountainPass unmistakable as a walkable pale-ochre saddle trail flanked by rocky shoulders
            if tile.terrain == TerrainKind::MountainPass && !in_volcanic_ash {
                let sh_w = (sw / 4).max(2);
                let rock_hi = [132, 126, 118, 230];
                let rock_dk = [78, 76, 82, 235];
                let trail_base = [212, 186, 134, 240];
                let trail_hi = [238, 218, 168, 230];
                // Pale ochre saddle corridor across the tile
                buf.fill_rect_blend(sx0, sy0, sw, sh, trail_base);
                let tw = (sw / 2).max(3);
                buf.fill_rect_blend(sx0 + (sw - tw) / 2, sy0, tw, sh, trail_hi);
                // Flanking rocky cliff shoulders so it reads as a pass carved through peaks
                buf.fill_rect_blend(sx0, sy0, sh_w, sh, rock_hi);
                buf.fill_rect_blend(sx0, sy0, (sh_w / 2).max(1), sh, rock_dk);
                buf.fill_rect_blend(sx1 - sh_w, sy0, sh_w, sh, rock_hi);
                buf.fill_rect_blend(sx1 - (sh_w / 2).max(1), sy0, (sh_w / 2).max(1), sh, rock_dk);
                // Stepping-stone trail pips
                if sw >= 6 {
                    buf.fill_rect_blend(sx0 + sw / 2 - 1, sy0 + sh / 4, 2, 2, [176, 148, 98, 220]);
                    buf.fill_rect_blend(sx0 + sw / 2, sy0 + sh * 3 / 4, 2, 2, [176, 148, 98, 220]);
                }
            }

            // 1b. Crisp coastal foam line along water edges touching land
            if tile.terrain.is_water() && zoom >= 0.7 {
                let foam = [152, 206, 238, 130];
                let edge_px = (zoom.round() as i32).max(1);
                if ty > 0 && !world.tile(tx as u16, (ty - 1) as u16).terrain.is_water() {
                    buf.fill_rect_blend(sx0, sy0, sw, edge_px, foam);
                }
                if ty + 1 < world.height as i32 && !world.tile(tx as u16, (ty + 1) as u16).terrain.is_water() {
                    buf.fill_rect_blend(sx0, sy1 - edge_px, sw, edge_px, foam);
                }
                if tx > 0 && !world.tile((tx - 1) as u16, ty as u16).terrain.is_water() {
                    buf.fill_rect_blend(sx0, sy0, edge_px, sh, foam);
                }
                if tx + 1 < world.width as i32 && !world.tile((tx + 1) as u16, ty as u16).terrain.is_water() {
                    buf.fill_rect_blend(sx1 - edge_px, sy0, edge_px, sh, foam);
                }
            }

            // 1c. Canals & Levees
            if tile.has_canal {
                buf.blit_sprite_exact(&tiles.canal, sx0, sy0, sw, sh);
            }
            if tile.has_levee {
                buf.blit_sprite_exact(&tiles.levee, sx0, sy0, sw, sh);
            }

            // 1d. Auto-tiled Roads (Dirt / Cobble / PavedHighway) or subtle dusty `road_wear` footpaths
            if tile.road != RoadTier::None {
                let mask = road_cardinal_mask(world, tx as u16, ty as u16);
                if let Some(rs) = tiles.get_road(tile.road, season, mask) {
                    buf.blit_sprite_exact(rs, sx0, sy0, sw, sh);
                }
            } else if !tile.terrain.is_water()
                && tile.bridge == genesis_sim::BridgeMaterial::None
                && world.road_wear.len() == world.tiles.len()
            {
                let wear = world.road_wear[world.tile_idx(tx as u16, ty as u16)];
                if wear >= 22 {
                    let alpha = (((wear.saturating_sub(20)) as u16 * 120) / 100).min(115) as u8;
                    let pad = (sw / 4).max(1);
                    let wcol = [166, 136, 96, alpha];
                    buf.fill_rect_blend(sx0 + pad, sy0 + pad, (sw - pad * 2).max(2), (sh - pad * 2).max(2), wcol);
                }
            }

            // 1e. Bridges spanning water
            if tile.bridge != genesis_sim::BridgeMaterial::None {
                let vertical = is_bridge_vertical(world, tx as u16, ty as u16);
                if let Some(bs) = tiles.get_bridge(tile.bridge, vertical) {
                    buf.blit_sprite_exact(bs, sx0, sy0, sw, sh);
                }
            }

            // 1f. Historical Ruins
            if tile.ruin.is_some() {
                let r_var = (tile_hash(tx as u32, ty as u32, 911) % 3) as usize;
                buf.blit_sprite_exact(&tiles.ruins[r_var], sx0, sy0, sw, sh);
            }

            // 1g. Ecological Scarring & VolcanicWinter Ash Wash
            if world.tile_ecology.len() == world.tiles.len() {
                let eco = world.tile_ecology[world.tile_idx(tx as u16, ty as u16)];
                if eco.soil_scar >= 20 {
                    let a = ((eco.soil_scar as u16 * 88) / 100).min(88) as u8;
                    buf.fill_rect_blend(sx0, sy0, sw, sh, [118, 92, 58, a]);
                }
                if eco.forest_scar >= 25 && sw >= 6 {
                    let a = ((eco.forest_scar as u16 * 120) / 100).min(130) as u8;
                    buf.fill_rect_blend(sx0 + sw / 3, sy0 + sh / 2, (sw / 4).max(2), (sh / 4).max(2), [92, 68, 44, a]);
                }
                if eco.ash_cover >= 10 {
                    let a = ((eco.ash_cover as u16 * 115) / 100).min(115) as u8;
                    buf.fill_rect_blend(sx0, sy0, sw, sh, [86, 82, 88, a]);
                }
            }
        }
    }

    // ========================================================================
    // PASS 2: Map Mode Overlays & Bold Outer Realm / Thin Vassal Borders
    // ========================================================================
    let draw_borders = matches!(
        opts.map_mode,
        MapMode::Realms | MapMode::Peoples | MapMode::Faiths
    ) || is_atlas;

    if opts.map_mode != MapMode::Terrain || draw_borders {
        let outer_thick = if zoom >= 1.5 { 3 } else { 2 };
        for ty in min_ty..max_ty {
            let sy0 = tile_screen_y(ty);
            let sy1 = tile_screen_y(ty + 1);
            if sy1 <= 0 || sy0 >= out_h as i32 {
                continue;
            }
            let sh = (sy1 - sy0).max(1);
            for tx in min_tx..max_tx {
                let sx0 = tile_screen_x(tx);
                let sx1 = tile_screen_x(tx + 1);
                if sx1 <= 0 || sx0 >= out_w as i32 {
                    continue;
                }
                let sw = (sx1 - sx0).max(1);
                let Some(owner_tid) =
                    resolve_tile_owner(world, tx as u16, ty as u16, has_territory_grid, &fallback_towns)
                else {
                    continue;
                };
                let Some(vis) = town_vis.get(owner_tid.index()) else {
                    continue;
                };

                // Map Mode translucent tint
                let tint: Option<[u8; 4]> = match opts.map_mode {
                    MapMode::Terrain => None,
                    MapMode::Realms => Some(rgb_to_rgba(vis.realm_rgb, 96)),
                    MapMode::Peoples => Some(rgb_to_rgba(vis.culture_rgb, 104)),
                    MapMode::Faiths => Some(match vis.faith_rgb {
                        Some(rgb) => rgb_to_rgba(rgb, 108),
                        None => [124, 130, 142, 72],
                    }),
                    MapMode::Trade => Some(rgb_to_rgba(economy_heat_rgb(vis.econ_score), 106)),
                    MapMode::Unrest => {
                        let col = unrest_heat_rgb_ext(vis.unrest, vis.in_crisis, vis.has_plague);
                        Some(rgb_to_rgba(col, if vis.in_crisis || vis.has_plague { 132 } else { 92 }))
                    }
                };
                if let Some(rgba) = tint {
                    buf.fill_rect_blend(sx0, sy0, sw, sh, rgba);
                }
                // Occupied Territory Crisscross Stripes on Realms Map Mode!
                if opts.map_mode == MapMode::Realms {
                    if let Some(occ_rgb) = vis.occupier_rgb {
                        let stripe_rgba = rgb_to_rgba(lighten(occ_rgb, 0.14), 195);
                        let x0 = sx0.max(0);
                        let y0 = sy0.max(0);
                        let x1 = (sx0 + sw).min(out_w as i32);
                        let y1 = (sy0 + sh).min(out_h as i32);
                        for py in y0..y1 {
                            for px in x0..x1 {
                                let m1 = (px + py).rem_euclid(7);
                                let m2 = (px - py).rem_euclid(7);
                                if m1 < 2 || m2 < 2 {
                                    buf.blend_pixel_i32(px, py, stripe_rgba);
                                }
                            }
                        }
                    }
                }

                // Bold Outer Realm Borders & Thin Internal Vassal Borders
                if draw_borders {
                    let border_col = match opts.map_mode {
                        MapMode::Peoples => vis.culture_rgb,
                        MapMode::Faiths => vis.faith_rgb.unwrap_or([166, 172, 184]),
                        _ => vis.realm_rgb,
                    };
                    let bold_rgba = rgb_to_rgba(lighten(border_col, 0.14), 240);
                    let shadow_rgba = rgb_to_rgba(darken(border_col, 0.42), 210);
                    let vassal_rgba = rgb_to_rgba(lighten(border_col, 0.35), 145);

                    let check_edge = |nx: i32, ny: i32| -> (bool, bool) {
                        if nx < 0 || ny < 0 || nx >= world.width as i32 || ny >= world.height as i32 {
                            return (true, false);
                        }
                        match resolve_tile_owner(
                            world,
                            nx as u16,
                            ny as u16,
                            has_territory_grid,
                            &fallback_towns,
                        ) {
                            None => (true, false),
                            Some(n_tid) if n_tid == owner_tid => (false, false),
                            Some(n_tid) => {
                                let n_vis = &town_vis[n_tid.index()];
                                let diff_outer = match opts.map_mode {
                                    MapMode::Peoples => n_vis.culture_rgb != vis.culture_rgb,
                                    MapMode::Faiths => n_vis.faith_rgb != vis.faith_rgb,
                                    _ => n_vis.top_realm != vis.top_realm,
                                };
                                if diff_outer {
                                    (true, false)
                                } else {
                                    (false, true) // Internal vassal / barony border
                                }
                            }
                        }
                    };

                    // North edge
                    let (out_n, vas_n) = check_edge(tx, ty - 1);
                    if out_n {
                        buf.fill_rect_blend(sx0, sy0, sw, outer_thick, bold_rgba);
                        buf.fill_rect_blend(sx0, sy0 + outer_thick, sw, 1, shadow_rgba);
                    } else if vas_n {
                        buf.fill_rect_blend(sx0, sy0, sw, 1, vassal_rgba);
                    }
                    // South edge
                    let (out_s, vas_s) = check_edge(tx, ty + 1);
                    if out_s {
                        buf.fill_rect_blend(sx0, sy1 - outer_thick, sw, outer_thick, bold_rgba);
                        buf.fill_rect_blend(sx0, sy1 - outer_thick - 1, sw, 1, shadow_rgba);
                    } else if vas_s {
                        buf.fill_rect_blend(sx0, sy1 - 1, sw, 1, vassal_rgba);
                    }
                    // West edge
                    let (out_w, vas_w) = check_edge(tx - 1, ty);
                    if out_w {
                        buf.fill_rect_blend(sx0, sy0, outer_thick, sh, bold_rgba);
                        buf.fill_rect_blend(sx0 + outer_thick, sy0, 1, sh, shadow_rgba);
                    } else if vas_w {
                        buf.fill_rect_blend(sx0, sy0, 1, sh, vassal_rgba);
                    }
                    // East edge
                    let (out_e, vas_e) = check_edge(tx + 1, ty);
                    if out_e {
                        buf.fill_rect_blend(sx1 - outer_thick, sy0, outer_thick, sh, bold_rgba);
                        buf.fill_rect_blend(sx1 - outer_thick - 1, sy0, 1, sh, shadow_rgba);
                    } else if vas_e {
                        buf.fill_rect_blend(sx1 - 1, sy0, 1, sh, vassal_rgba);
                    }
                }
            }
        }
    }

    // Trade Map Mode: Prosperity Halos + Bold Land & Sea Trade Route Lines with Directional Arrows!
    if opts.map_mode == MapMode::Trade {
        for town in &world.towns {
            if !town.alive {
                continue;
            }
            let vis = &town_vis[town.id.index()];
            let rgb = economy_heat_rgb(vis.econ_score);
            let r_tiles = 5 + ((vis.econ_score as i32) * 3) / 100; // radius 5..=8 tiles
            let cx = town.center.0 as i32;
            let cy = town.center.1 as i32;
            let r2 = r_tiles * r_tiles;
            for ty in (cy - r_tiles).max(min_ty)..=(cy + r_tiles).min(max_ty - 1) {
                let dy = ty - cy;
                let sy0 = tile_screen_y(ty);
                let sh = (tile_screen_y(ty + 1) - sy0).max(1);
                for tx in (cx - r_tiles).max(min_tx)..=(cx + r_tiles).min(max_tx - 1) {
                    let dx = tx - cx;
                    let d2 = dx * dx + dy * dy;
                    if d2 > r2 {
                        continue;
                    }
                    let sx0 = tile_screen_x(tx);
                    let sw = (tile_screen_x(tx + 1) - sx0).max(1);
                    let falloff = 1.0 - (d2 as f32 / r2 as f32);
                    let a = (falloff * 78.0).round() as u8;
                    if a >= 8 {
                        buf.fill_rect_blend(sx0, sy0, sw, sh, rgb_to_rgba(rgb, a));
                    }
                }
            }
        }
        draw_trade_routes_overlay(&mut buf, world, cam, out_w, out_h, opts.anim_time_secs);
    }

    // ========================================================================
    // PASS 3: Painter-Ordered Structures (Walls, Buildings, Scaffolds, 12 Mythic Sites)
    // ========================================================================
    let mut lights: Vec<LightEmitter> = Vec::with_capacity(64);
    let flicker = 0.94 + 0.06 * (opts.anim_time_secs * 5.2).sin();

    for ty in min_ty..max_ty {
        let sy0 = tile_screen_y(ty);
        let sy1 = tile_screen_y(ty + 1);
        let sh = (sy1 - sy0).max(1);
        for tx in min_tx..max_tx {
            let sx0 = tile_screen_x(tx);
            let sx1 = tile_screen_x(tx + 1);
            let sw = (sx1 - sx0).max(1);
            let tile = world.tile(tx as u16, ty as u16);

            // 3a. Auto-tiled Walls, Round Watchtowers (with realm flag!), Gatehouses & Water-Gates
            if tile.wall != WallKind::None {
                let wall_town = tile.wall_owner_town.or(tile.owner_town);
                let wall_vis = wall_town.and_then(|t| town_vis.get(t.index()));
                let locked = wall_vis.is_some_and(|v| v.besieged || v.quarantined);
                let flag_rgb = wall_vis.map(|v| v.realm_rgb).unwrap_or(HUD_GOLD_RGB);

                match tile.wall {
                    WallKind::None => {}
                    WallKind::TimberPalisade => {
                        let mask = wall_cardinal_mask(world, tx as u16, ty as u16);
                        buf.blit_sprite_exact(&tiles.palisades[mask as usize], sx0, sy0, sw, sh);
                        // Thicken vertical (N/S) palisade segments to solid 6–7px logs matching E/W walls!
                        if (mask & (MASK_N | MASK_S)) != 0 {
                            let lw = (6.5 * zoom).round().max(3.0) as i32;
                            let lx = sx0 + (sw - lw) / 2;
                            let ly0 = if (mask & MASK_N) != 0 { sy0 } else { sy0 + sh / 4 };
                            let ly1 = if (mask & MASK_S) != 0 { sy1 } else { sy1 - sh / 5 };
                            let lh = (ly1 - ly0).max(2);
                            buf.fill_rect_blend(lx - 1, ly0, lw + 2, lh, OUTLINE_DARK);
                            buf.fill_rect_blend(lx, ly0, lw, lh, [126, 84, 46, 255]);
                            if lw >= 3 {
                                buf.fill_rect_blend(lx + 1, ly0, 1, lh, [164, 116, 66, 255]);
                                buf.fill_rect_blend(lx + lw - 1, ly0, 1, lh, [86, 56, 32, 255]);
                            }
                            if lw >= 5 {
                                buf.fill_rect_blend(lx + lw / 2, ly0, 1, lh, [152, 106, 58, 255]);
                            }
                        }
                        // Wooden corner watchtower cap + realm-colored pennant on palisade corners!
                        let is_corner = (mask & (MASK_N | MASK_S)) != 0 && (mask & (MASK_E | MASK_W)) != 0;
                        if is_corner && !is_atlas {
                            let pad = (sw / 6).max(1);
                            let tw = (sw - pad * 2).max(4);
                            let th = (sh - pad * 2).max(4);
                            buf.fill_rect_blend(sx0 + pad, sy0 + pad, tw, th, [122, 82, 46, 255]);
                            buf.stroke_rect_blend(sx0 + pad, sy0 + pad, tw, th, OUTLINE_DARK);
                            buf.fill_rect_blend(sx0 + pad + 1, sy0 + pad + 1, (tw - 2).max(2), (th / 3).max(1), [168, 118, 68, 255]);
                            // Small waving realm pennant
                            let px = sx0 + sw / 2;
                            let py = sy0 + (2.0 * zoom).round() as i32;
                            let wave = if (anim_frame == 0) ^ ((tx + ty) & 1 == 0) { 0 } else { 1 };
                            buf.fill_rect_blend(px, py - 2, 1, (6.0 * zoom).round().max(3.0) as i32, OUTLINE_DARK);
                            buf.fill_rect_blend(px + 1, py - 2 + wave, (4.0 * zoom).round().max(2.0) as i32, (2.5 * zoom).round().max(1.0) as i32, rgb_to_rgba(flag_rgb, 255));
                        }
                    }
                    WallKind::TimberGate => {
                        let gs = if locked {
                            &sprites.timber_gate_locked
                        } else {
                            &sprites.timber_gate_open
                        };
                        buf.blit_sprite_exact(gs, sx0, sy0, sw, sh);
                        if lit {
                            lights.push(LightEmitter {
                                sx: sx0 + sw / 2,
                                sy: sy0 + sh / 2,
                                radius_px: tile_px * 1.9,
                                rgb: [255, 178, 76],
                                intensity: 0.52 * flicker,
                            });
                        }
                    }
                    WallKind::TimberTower => {
                        buf.blit_sprite_exact(&sprites.timber_tower, sx0, sy0, sw, sh);
                        // Waving realm pennant atop wooden watchtower mast
                        let fx = sx0 + ((9.0 * zoom).round() as i32);
                        let fy = sy0 + ((1.0 * zoom).round() as i32);
                        let fw = (4.0 * zoom).round().max(2.0) as i32;
                        let fh = (2.5 * zoom).round().max(1.0) as i32;
                        let wave = if (anim_frame == 0) ^ ((tx + ty) & 1 == 0) { 0 } else { 1 };
                        buf.fill_rect_blend(fx, fy + wave, fw, fh, rgb_to_rgba(flag_rgb, 255));
                        buf.fill_rect_blend(fx, fy + wave, fw, 1, rgb_to_rgba(lighten(flag_rgb, 0.25), 255));
                    }
                    WallKind::StoneWall => {
                        let mask = wall_cardinal_mask(world, tx as u16, ty as u16);
                        buf.blit_sprite_exact(&tiles.stone_walls[mask as usize], sx0, sy0, sw, sh);
                        // Thicken vertical (N/S) stone masonry segments to solid 6–7px matching E/W walls!
                        if (mask & (MASK_N | MASK_S)) != 0 {
                            let mw = (6.5 * zoom).round().max(3.0) as i32;
                            let mx = sx0 + (sw - mw) / 2;
                            let my0 = if (mask & MASK_N) != 0 { sy0 } else { sy0 + sh / 5 };
                            let my1 = if (mask & MASK_S) != 0 { sy1 } else { sy1 - sh / 5 };
                            let mh = (my1 - my0).max(2);
                            buf.fill_rect_blend(mx - 1, my0, mw + 2, mh, OUTLINE_DARK);
                            buf.fill_rect_blend(mx, my0, mw, mh, [154, 162, 174, 255]);
                            if mw >= 3 {
                                buf.fill_rect_blend(mx, my0, 1, mh, [196, 204, 214, 255]);
                                buf.fill_rect_blend(mx + mw - 1, my0, 1, mh, [104, 112, 126, 255]);
                            }
                            let course_step = (4.0 * zoom).round().max(3.0) as i32;
                            let mut cy_m = my0 + course_step;
                            while cy_m < my1 - 1 {
                                buf.fill_rect_blend(mx, cy_m, mw, 1, [96, 102, 114, 210]);
                                cy_m += course_step;
                            }
                        }
                    }
                    WallKind::Watchtower => {
                        buf.blit_sprite_exact(&tiles.watchtower, sx0, sy0, sw, sh);
                        // Paint crisp waving realm flag atop the circular watchtower mast!
                        let fx = sx0 + ((9.0 * zoom).round() as i32);
                        let fy = sy0 + ((2.0 * zoom).round() as i32);
                        let fw = (4.0 * zoom).round().max(2.0) as i32;
                        let fh = (2.5 * zoom).round().max(1.0) as i32;
                        let wave = if (anim_frame == 0) ^ ((tx + ty) & 1 == 0) { 0 } else { 1 };
                        buf.fill_rect_blend(fx, fy + wave, fw, fh, rgb_to_rgba(flag_rgb, 255));
                        buf.fill_rect_blend(fx, fy + wave, fw, 1, rgb_to_rgba(lighten(flag_rgb, 0.25), 255));
                    }
                    WallKind::Gatehouse => {
                        let gs = if locked {
                            &tiles.gatehouse_locked
                        } else {
                            &tiles.gatehouse_open
                        };
                        buf.blit_sprite_exact(gs, sx0, sy0, sw, sh);
                        if lit {
                            lights.push(LightEmitter {
                                sx: sx0 + sw / 2,
                                sy: sy0 + sh / 2,
                                radius_px: tile_px * 2.1,
                                rgb: [255, 178, 76],
                                intensity: 0.55 * flicker,
                            });
                        }
                    }
                    WallKind::WaterGate => {
                        buf.blit_sprite_exact(&tiles.water_gate, sx0, sy0, sw, sh);
                    }
                }
                // Subtle war-scar soot/scorch tinting on battered walls when town has active war scars
                if wall_vis.is_some_and(|v| v.war_scar_seasons > 0) {
                    buf.fill_rect_blend(sx0, sy0, sw, sh, [38, 28, 26, 62]);
                    if !is_atlas && tile_hash(tx as u32, ty as u32, 888).is_multiple_of(3) {
                        let ex = sx0 + (sw / 3);
                        let ey = sy0 + (sh / 2);
                        buf.fill_rect_blend(ex, ey, (2.0 * zoom).round().max(1.0) as i32, (2.0 * zoom).round().max(1.0) as i32, [238, 118, 42, 165]);
                    }
                }
            }

            // 3b. Buildings (all 19 kinds, 4 crop growth stages, abandoned cottages, & Great Works!)
            if let Some(bid) = tile.building {
                if let Some(bldg) = world.buildings.get(bid.index()) {
                    let b_var = (tile_hash(tx as u32, ty as u32, 333) & 1) as u8;
                    let is_abandoned =
                        bldg.kind == BuildingKind::Dwelling && bldg.abandoned_years > 0;
                    if bldg.kind == BuildingKind::Dock {
                        // Detect adjacent coastal water direction (0=N, 1=E, 2=S, 3=W) and draw a
                        // crisp directional pier extending out OVER the adjacent sea tile!
                        let dirs: [(i32, i32, u8); 4] = [(0, -1, 0), (1, 0, 1), (0, 1, 2), (-1, 0, 3)];
                        let water_dir = dirs.iter().copied().find(|&(dx, dy, _)| {
                            let nx = tx + dx;
                            let ny = ty + dy;
                            world.in_bounds(nx, ny)
                                && world.tile(nx as u16, ny as u16).terrain.is_water()
                        });
                        if let Some((dx, dy, dir_idx)) = water_dir {
                            let land_sp = sprites.get_building(bldg.kind, bldg.tier, season, lit, anim_frame, b_var);
                            buf.blit_sprite_anchored_nearest(land_sp, sx0, sy0, zoom);
                            let pier_sp = sprites.get_dock_pier_dir(dir_idx);
                            let wx0 = tile_screen_x(tx + dx);
                            let wy0 = tile_screen_y(ty + dy);
                            // Draw half-overlap pier jutting cleanly onto coastal water
                            let px0 = sx0 + (wx0 - sx0) * 3 / 4;
                            let py0 = sy0 + (wy0 - sy0) * 3 / 4;
                            buf.blit_sprite_exact(pier_sp, px0, py0, sw, sh);

                            // Subtle moored fleet indicator when town has docked `fleet_roster` vessels
                            if !is_atlas
                                && town_vis
                                    .get(bldg.town_id.index())
                                    .is_some_and(|v| v.fleet_total > 0)
                            {
                                let count = town_vis[bldg.town_id.index()].fleet_total.min(3) as i32;
                                for k in 0..count {
                                    let mx = px0 + (sw / 5) + k * ((sw / 4).max(3));
                                    let my = py0 + sh - (sh / 3).max(3);
                                    buf.fill_rect_blend(mx, my, (4.0 * zoom).round().max(3.0) as i32, 2, [132, 88, 48, 235]);
                                    buf.fill_rect_blend(mx + 1, my - (3.0 * zoom).round().max(2.0) as i32, 2, (3.0 * zoom).round().max(2.0) as i32, [244, 240, 224, 225]);
                                }
                            }
                        } else {
                            let sp = sprites.get_building(bldg.kind, bldg.tier, season, lit, anim_frame, b_var);
                            buf.blit_sprite_anchored_nearest(sp, sx0, sy0, zoom);
                        }
                    } else {
                        let sp = if let Some(gw) = bldg.great_work {
                            sprites.get_great_work(gw)
                        } else if bldg.kind == BuildingKind::FarmPlot {
                            sprites.get_farm_by_crop_and_growth(bldg.crop_kind, bldg.crop_growth, season)
                        } else if is_abandoned {
                            sprites.get_abandoned_dwelling(bldg.tier)
                        } else {
                            sprites.get_building(bldg.kind, bldg.tier, season, lit, anim_frame, b_var)
                        };
                        buf.blit_sprite_anchored_nearest(sp, sx0, sy0, zoom);
                    }

                    // Warm circular night torchlight around lit occupied buildings, Great Works, hearths & forges!
                    let emit_night = lit
                        && !is_abandoned
                        && (bldg.great_work.is_some()
                            || matches!(
                                bldg.kind,
                                BuildingKind::Dwelling
                                    | BuildingKind::TownHall
                                    | BuildingKind::Tavern
                                    | BuildingKind::Temple
                                    | BuildingKind::Library
                                    | BuildingKind::Guardhouse
                                    | BuildingKind::Market
                            ));
                    let emit_fire = matches!(
                        bldg.kind,
                        BuildingKind::Campfire | BuildingKind::Smithy | BuildingKind::Kiln
                    );
                    if emit_fire || emit_night {
                        let (r_tiles, mult) = if bldg.great_work.is_some() {
                            (3.2, 0.82)
                        } else {
                            match bldg.kind {
                                BuildingKind::Campfire => (2.4, if lit { 0.85 } else { 0.30 }),
                                BuildingKind::Smithy | BuildingKind::Kiln => {
                                    (2.2, if lit { 0.78 } else { 0.25 })
                                }
                                BuildingKind::TownHall | BuildingKind::Temple => (2.8, 0.70),
                                BuildingKind::Tavern => (2.5, 0.75),
                                _ => (1.8, 0.50),
                            }
                        };
                        lights.push(LightEmitter {
                            sx: sx0 + sw / 2,
                            sy: sy0 + sh / 2,
                            radius_px: tile_px * r_tiles,
                            rgb: if emit_fire { [255, 152, 56] } else { [255, 194, 92] },
                            intensity: mult * flicker,
                        });
                    }
                }
            }

            // 3c. All 12 Glowing Pixel-Snapped Mythic Sites!
            if let Some(sid) = tile.site {
                if let Some(site) = world.mythic_sites.get(sid.index()) {
                    let sp = sprites.get_mythic_site(site.kind, anim_frame);
                    buf.blit_sprite_anchored_nearest(sp, sx0, sy0, zoom);
                    let (glow_rgb, glow_r, glow_int) = mythic_site_glow(site.kind);
                    let phase_boost = if lit { 1.15 } else { 0.58 };
                    lights.push(LightEmitter {
                        sx: sx0 + sw / 2,
                        sy: sy0 + sh / 2,
                        radius_px: tile_px * glow_r,
                        rgb: glow_rgb,
                        intensity: glow_int * phase_boost * flicker,
                    });
                }
            }
        }
    }

    // 3c2. World Landmarks (8 distinct procedural landmarks)
    for lm in &world.landmarks {
        let (lx, ly) = (lm.tile.0 as i32, lm.tile.1 as i32);
        if lx < min_tx || lx >= max_tx || ly < min_ty || ly >= max_ty {
            continue;
        }
        let sx0 = tile_screen_x(lx);
        let sy0 = tile_screen_y(ly);
        let sp = sprites.get_landmark(lm.kind);
        buf.blit_sprite_anchored_nearest(sp, sx0, sy0, zoom);
    }

    // 3c3. Historic Site / Battlefield Markers
    for hs in &world.historic_sites {
        let (hx, hy) = (hs.tile.0 as i32, hs.tile.1 as i32);
        if hx < min_tx || hx >= max_tx || hy < min_ty || hy >= max_ty {
            continue;
        }
        let sx0 = tile_screen_x(hx);
        let sy0 = tile_screen_y(hy);
        buf.blit_sprite_anchored_nearest(&sprites.historic_marker, sx0, sy0, zoom);
    }

    // 3c4. Biome Building Palette Accents, Domestic Pride Trim & Festival Lanterns/Braziers
    for town in &world.towns {
        if !town.alive {
            continue;
        }
        let (tx, ty) = (town.center.0 as i32, town.center.1 as i32);
        if tx < min_tx - 1 || tx > max_tx || ty < min_ty - 1 || ty > max_ty {
            continue;
        }
        let sx0 = tile_screen_x(tx);
        let sy0 = tile_screen_y(ty);
        let sw = (tile_screen_x(tx + 1) - sx0).max(1);
        let sh = (tile_screen_y(ty + 1) - sy0).max(1);
        // Subtle Steppe felt-yurt / Tundra snow-longhouse / Highland slate-gable accent over town center
        match town.biome_archetype {
            genesis_sim::BiomeArchetype::Steppe => {
                buf.fill_rect_blend(sx0 + sw / 4, sy0 + sh / 6, (sw / 2).max(3), (sh / 5).max(2), [232, 218, 188, 110]);
            }
            genesis_sim::BiomeArchetype::Tundra => {
                buf.fill_rect_blend(sx0 + sw / 5, sy0 + sh / 8, (sw * 3 / 5).max(3), (sh / 5).max(2), [236, 242, 250, 128]);
            }
            genesis_sim::BiomeArchetype::Highland => {
                buf.fill_rect_blend(sx0 + sw / 5, sy0 + sh / 8, (sw * 3 / 5).max(3), (sh / 5).max(2), [176, 186, 200, 96]);
            }
            _ => {}
        }
        // High domestic_pride golden cornice trim
        if town.domestic_pride >= 70 && sw >= 6 {
            buf.fill_rect_blend(sx0 + 1, sy0, (sw - 2).max(2), 2, [242, 206, 86, 210]);
        }
        // Material Culture Plaza Prop + Town Hall Cultural Banner (5 BannerShapes)
        if !is_atlas {
            if let Some(cult) = world.culture(town.culture_id) {
                let ca = cult.aesthetics;
                let px_prop = tile_screen_x(tx + 1);
                let py_prop = sy0 + (sh / 8);
                let prop_sp = sprites.get_plaza_prop(ca.plaza_prop);
                let prop_w = (sw * 3 / 4).max(7);
                let prop_h = (sh * 3 / 4).max(7);
                buf.blit_sprite_exact(prop_sp, px_prop, py_prop, prop_w, prop_h);
                let bx = sx0 + sw - (2.0 * zoom).round().max(2.0) as i32;
                let by = sy0 - (7.0 * zoom).round().max(4.0) as i32;
                let pole_h = (11.0 * zoom).round().max(5.0) as i32;
                let bw = (7.0 * zoom).round().max(4.0) as i32;
                let bh = (5.0 * zoom).round().max(3.0) as i32;
                draw_cultural_banner(&mut buf, bx, by, pole_h, bw, bh, ca.banner, ca.primary_rgb, ca.accent_rgb, OUTLINE_DARK);
            }
        }
        // Active Festival lanterns (GrandFeast / HarvestJubilee) vs somber braziers (GrimFast / SolsticeVigil)
        if let Some(fest) = &town.active_festival {
            let (lrgb, lint) = match fest.mood {
                genesis_sim::FestivalMood::GrandFeast | genesis_sim::FestivalMood::HarvestJubilee => {
                    ([255, 208, 72], 0.88)
                }
                genesis_sim::FestivalMood::GrimFast | genesis_sim::FestivalMood::SolsticeVigil => {
                    ([232, 92, 62], 0.72)
                }
            };
            buf.fill_rect_blend(sx0 - 2, sy0 + sh / 3, 3, 3, rgb_to_rgba(lrgb, 240));
            buf.fill_rect_blend(sx0 + sw - 1, sy0 + sh / 3, 3, 3, rgb_to_rgba(lrgb, 240));
            lights.push(LightEmitter {
                sx: sx0 + sw / 2,
                sy: sy0 + sh / 2,
                radius_px: tile_px * 2.5,
                rgb: lrgb,
                intensity: lint * flicker,
            });
        }
    }

    // 3d. Visible Construction Scaffolds + Green Progress Bar (O(scaffolds))!
    for sc in &world.scaffolds {
        if sc.progress >= 100 {
            continue;
        }
        let (tx, ty) = (sc.tile.0 as i32, sc.tile.1 as i32);
        if tx < min_tx || tx >= max_tx || ty < min_ty || ty >= max_ty {
            continue;
        }
        let sx0 = tile_screen_x(tx);
        let sy0 = tile_screen_y(ty);
        let sx1 = tile_screen_x(tx + 1);
        let sy1 = tile_screen_y(ty + 1);
        let sw = (sx1 - sx0).max(1);
        let sh = (sy1 - sy0).max(1);
        buf.blit_sprite_exact(&sprites.scaffold, sx0, sy0, sw, sh);
        let bar_w = (sw - 2).max(4);
        let bar_h = (2.0 * zoom).round().max(2.0) as i32;
        let bx = sx0 + 1;
        let by = sy1 - bar_h - 1;
        buf.fill_rect_blend(bx - 1, by - 1, bar_w + 2, bar_h + 2, OUTLINE_DARK);
        let fill_w = ((bar_w as u32 * sc.progress.min(100) as u32) / 100) as i32;
        buf.fill_rect_blend(bx, by, fill_w.max(1), bar_h, [86, 224, 110, 255]);
    }

    // 3d2. Active un-founded Year-1 Wanderer Band Campfires & Nomadic Hide Tents!
    for band in &world.wanderer_bands {
        if band.founded_town.is_some() {
            continue;
        }
        if band.is_nomadic {
            let (nx, ny) = (band.tile.0 as i32, band.tile.1 as i32);
            if nx >= min_tx - 1 && nx < max_tx + 1 && ny >= min_ty - 1 && ny < max_ty + 1 {
                let sx0 = tile_screen_x(nx);
                let sy0 = tile_screen_y(ny);
                let sw = (tile_screen_x(nx + 1) - sx0).max(1);
                let sh = (tile_screen_y(ny + 1) - sy0).max(1);
                buf.blit_sprite_exact(&sprites.tent_adventurer, sx0, sy0, sw, sh);
                // Amber nomad banner pip so roaming bands read unmistakably on the frontier
                let bx = sx0 + sw / 2;
                let by = sy0 - (3.0 * zoom).round().max(2.0) as i32;
                buf.fill_rect_blend(bx - 3, by - 2, 7, 5, [27, 32, 45, 225]);
                buf.fill_rect_blend(bx - 2, by - 1, 5, 3, [246, 178, 66, 255]);
            }
        }
        if !band.campfire_lit {
            continue;
        }
        let (tx, ty) = (band.tile.0 as i32, band.tile.1 as i32);
        if tx < min_tx - 1 || tx > max_tx || ty < min_ty - 1 || ty > max_ty {
            continue;
        }
        let sx0 = tile_screen_x(tx);
        let sy0 = tile_screen_y(ty);
        let sw = (tile_screen_x(tx + 1) - sx0).max(1);
        let sh = (tile_screen_y(ty + 1) - sy0).max(1);
        let sp = sprites.get_building(BuildingKind::Campfire, 1, season, lit, anim_frame, 0);
        buf.blit_sprite_anchored_nearest(sp, sx0, sy0, zoom);
        lights.push(LightEmitter {
            sx: sx0 + sw / 2,
            sy: sy0 + sh / 2,
            radius_px: tile_px * 2.7,
            rgb: [255, 162, 62],
            intensity: (if lit { 0.92 } else { 0.36 }) * flicker,
        });
        // Spread un-founded band members organically in radial offsets around campfire
        if !is_atlas && !band.members.is_empty() {
            const NOMAD_OFFSETS: [(f32, f32); 10] = [
                (-0.85, -0.35), (0.85, -0.30), (-0.75, 0.55), (0.78, 0.50),
                (0.0, -0.92), (-1.15, 0.10), (1.12, 0.12), (-0.35, 0.88),
                (0.42, 0.86), (0.35, -0.82),
            ];
            let nw = ((sw as f32) * 0.72).round().max(6.0) as i32;
            let nh = ((sh as f32) * 0.72).round().max(6.0) as i32;
            for (mi, &mpid) in band.members.iter().take(10).enumerate() {
                if let Some(mp) = world.person(mpid) {
                    if !mp.alive {
                        continue;
                    }
                    let (ox, oy) = NOMAD_OFFSETS[mi];
                    let bob = (((opts.anim_time_secs * 3.8 + mpid.0 as f32).sin().abs()) * zoom * 0.8).round() as i32;
                    let mx = sx0 + (sw - nw) / 2 + (ox * tile_px).round() as i32;
                    let my = sy0 + (sh - nh) / 2 + (oy * tile_px).round() as i32 - bob;
                    let ca = world.culture(mp.culture_id).map(|c| c.aesthetics);
                    let atom = render_villager_atomic_cultural(
                        mp,
                        [214, 152, 68],
                        bob.min(1),
                        false,
                        ca,
                        season == Season::Winter,
                    );
                    buf.blit_atomic16_exact(&atom.pixels, mx, my, nw, nh);
                }
            }
        }
    }

    // 3e. Harbor Blockade Iron Chains + Offshore Red-Pennant Blockade Galley!
    for town in &world.towns {
        if !town.alive || town.blockaded_by.is_none() {
            continue;
        }
        let anchor = town.port_tile.unwrap_or(town.center);
        let (bx, by) = find_adjacent_water_tile(world, anchor.0, anchor.1).unwrap_or(anchor);
        if (bx as i32) >= min_tx && (bx as i32) < max_tx && (by as i32) >= min_ty && (by as i32) < max_ty {
            let sx0 = tile_screen_x(bx as i32);
            let sy0 = tile_screen_y(by as i32);
            let sw = (tile_screen_x(bx as i32 + 1) - sx0).max(1);
            let sh = (tile_screen_y(by as i32 + 1) - sy0).max(1);
            buf.blit_sprite_exact(&sprites.blockade_chain, sx0, sy0, sw, sh);

            // If no active WarGalley is already rendered within 2 tiles of the port, show a crisp offshore blockade ship!
            let has_ship_near = world.ships.iter().any(|s| {
                s.active
                    && matches!(s.kind, ShipKind::WarGalley | ShipKind::TroopTransport)
                    && s.tile.0.abs_diff(bx) <= 2
                    && s.tile.1.abs_diff(by) <= 2
            });
            if !has_ship_near {
                let (ox, oy) = find_adjacent_water_tile(world, bx, by).unwrap_or((bx, by));
                let bob = ((opts.anim_time_secs * 2.6).sin() * zoom).round() as i32;
                let gs_x = tile_screen_x(ox as i32);
                let gs_y = tile_screen_y(oy as i32) + bob;
                buf.blit_sprite_exact(sprites.get_ship(ShipKind::WarGalley), gs_x, gs_y, sw, sh);
            }
        }
    }

    // ========================================================================
    // PASS 4: Entities (Wildlife, Caravans, Camps, Ships, Sieges, Armies, Villagers)
    // ========================================================================

    // Helper: smooth sub-tile world-space lerp (snaps cleanly on teleports > 3 tiles or unset prev)
    let alpha = opts.subtick_alpha.clamp(0.0, 1.0);
    let lerp_pos = |prev: (u16, u16), cur: (u16, u16)| -> (f32, f32, bool) {
        let dx = (cur.0 as i32 - prev.0 as i32).abs();
        let dy = (cur.1 as i32 - prev.1 as i32).abs();
        if prev != (0, 0) && (dx > 0 || dy > 0) && dx <= 8 && dy <= 8 {
            (
                prev.0 as f32 + (cur.0 as f32 - prev.0 as f32) * alpha,
                prev.1 as f32 + (cur.1 as f32 - prev.1 as f32) * alpha,
                true,
            )
        } else {
            (cur.0 as f32, cur.1 as f32, false)
        }
    };

    // 4a. Wildlife (Multi-member roaming Deer herds, Pasture Livestock, Wolves, Water Ripples)
    if !is_atlas {
        // Shimmering water ripples in rivers, lakes & coastal shallows
        for rp in &world.ambient_life.water_ripples {
            let p = (rp.age / rp.max_age.max(0.1)).clamp(0.0, 1.0);
            let rx = ((rp.x - cam.center_x) * tile_px + half_w).round() as i32;
            let ry = ((rp.y - cam.center_y) * tile_px + half_h).round() as i32;
            if rx >= -16 && rx < out_w as i32 + 16 && ry >= -16 && ry < out_h as i32 + 16 {
                let rad = ((2.0 + p * 6.0) * zoom).round().max(2.0) as i32;
                let a = ((1.0 - p) * 165.0) as u8;
                buf.stroke_rect_blend(rx - rad, ry - (rad / 2).max(1), rad * 2, rad.max(2), [224, 246, 255, a]);
            }
        }

        // Grazing livestock (baked 10x8 sheep & 12x9 cow sprites, `R-3`) wandering inside Pasture tiles
        for an in &world.ambient_life.livestock {
            let ax = ((an.x - cam.center_x) * tile_px + half_w).round() as i32;
            let ay = ((an.y - cam.center_y) * tile_px + half_h).round() as i32;
            if ax >= -20 && ax < out_w as i32 + 20 && ay >= -20 && ay < out_h as i32 + 20 {
                let sp = if an.is_cow { &sprites.cow } else { &sprites.sheep };
                let aw = (sp.w as f32 * zoom * 0.72).round().max(6.0) as i32;
                let ah = (sp.h as f32 * zoom * 0.72).round().max(5.0) as i32;
                buf.blit_sprite_exact_flip(sp, ax - aw / 2, ay - ah / 2, aw, ah, an.facing_left);
            }
        }

        // Prowling forest wolves near deepwoods/tundra edges (crisp pixel-art Forest Wolf sprite!)
        for wolf in &world.ambient_life.predators {
            let wx_s = ((wolf.x - cam.center_x) * tile_px + half_w).round() as i32;
            let wy_s = ((wolf.y - cam.center_y) * tile_px + half_h).round() as i32;
            if wx_s >= -24 && wx_s < out_w as i32 + 24 && wy_s >= -24 && wy_s < out_h as i32 + 24 {
                let sz = (12.0 * zoom).round().max(8.0) as i32;
                buf.blit_sprite_exact_flip(
                    &sprites.wolf,
                    wx_s - sz / 2,
                    wy_s - sz * 2 / 3,
                    sz,
                    sz,
                    wolf.facing_left,
                );
            }
        }

        // Continuously roaming multi-member Deer herds (smooth floating-point positions!)
        for (hi, herd) in world.deer_herds.iter().enumerate() {
            let (wx, wy) = if herd.vis.initialized {
                (herd.vis.x - 0.5, herd.vis.y - 0.5)
            } else {
                let (lx, ly, _) = lerp_pos(herd.prev_tile, herd.tile);
                (lx, ly)
            };
            if (wx as i32) >= min_tx - 2 && (wx as i32) < max_tx + 2 && (wy as i32) >= min_ty - 2 && (wy as i32) < max_ty + 2 {
                let bob = (herd.vis.bob_phase.sin().abs() * zoom * 1.4).round() as i32;
                let sx0 = ((wx - cam.center_x) * tile_px + half_w).floor() as i32;
                let sy0 = ((wy - cam.center_y) * tile_px + half_h).floor() as i32 - bob;
                let sw = tile_px.round().max(1.0) as i32;
                let sh = tile_px.round().max(1.0) as i32;
                buf.blit_sprite_exact(&sprites.deer_herd, sx0, sy0, sw, sh);
                // Companion grazing fawns/does drifting subtly around herd center
                let extra = (herd.count as usize).saturating_sub(2).min(2);
                for k in 0..extra {
                    let ang = opts.anim_time_secs * 0.35 + hi as f32 * 1.9 + k as f32 * 2.4;
                    let ox = (ang.cos() * 0.45 * tile_px).round() as i32;
                    let oy = (ang.sin() * 0.32 * tile_px).round() as i32;
                    let fw = (sw * 3 / 5).max(4);
                    let fh = (sh * 3 / 5).max(4);
                    buf.blit_sprite_exact(&sprites.deer_herd, sx0 + ox + sw / 5, sy0 + oy + sh / 4, fw, fh);
                }
            }
        }
    }

    // 4b. Land Caravans — glitch-free floating-point `vis_x`/`vis_y` + visible Merchant driver!
    for caravan in &world.caravans {
        if !caravan.active {
            continue;
        }
        let (wx, wy) = if caravan.vis_initialized {
            (caravan.vis_x - 0.5, caravan.vis_y - 0.5)
        } else {
            (caravan.tile.0 as f32, caravan.tile.1 as f32)
        };
        if (wx as i32) >= min_tx - 2 && (wx as i32) < max_tx + 2 && (wy as i32) >= min_ty - 2 && (wy as i32) < max_ty + 2 {
            let sx0 = ((wx - cam.center_x) * tile_px + half_w).floor() as i32;
            let sy0 = ((wy - cam.center_y) * tile_px + half_h).floor() as i32;
            let sw = tile_px.round().max(1.0) as i32;
            let sh = tile_px.round().max(1.0) as i32;
            buf.blit_sprite_exact(&sprites.caravan_wagon, sx0, sy0, sw, sh);
            if caravan.is_smuggler && !is_atlas {
                // Dark indigo canopy tint + crimson contraband lantern pip so smugglers stand out!
                buf.fill_rect_blend(sx0 + (sw / 5), sy0 + (sh / 4), (sw * 3 / 5).max(3), (sh / 3).max(2), [46, 36, 68, 175]);
                buf.fill_rect_blend(sx0 + sw / 2 - 1, sy0 - 2, 3, 3, [224, 72, 138, 245]);
            }

            // Visible tiny Merchant driver walking smoothly beside/leading the wagon
            let tr_w = (sw / 2).max(4);
            let tr_h = (sh * 2 / 3).max(5);
            let tx_d = sx0 - (tr_w / 3);
            let bob = ((opts.anim_time_secs * 5.0 + caravan.id.0 as f32).sin().abs() * zoom * 0.9).round() as i32;
            let ty_d = sy0 + sh - tr_h - (sh / 8) - bob;
            let trader_tunic = caravan
                .merchant_id
                .and_then(|pid| world.person(pid))
                .map(|p| palette_color(p.appearance.tunic_color_idx))
                .unwrap_or([186, 92, 68]);
            // Cloak/tunic body + skin head + merchant travel hat
            buf.fill_rect_blend(tx_d - 1, ty_d - 1, tr_w + 2, tr_h + 2, OUTLINE_DARK);
            buf.fill_rect_blend(tx_d, ty_d + tr_h / 2, tr_w, tr_h - tr_h / 2, rgb_to_rgba(trader_tunic, 255));
            buf.fill_rect_blend(tx_d, ty_d + 1, tr_w, (tr_h / 2).max(2), [232, 188, 152, 255]);
            buf.fill_rect_blend(tx_d - 1, ty_d, tr_w + 2, (tr_h / 4).max(1), [154, 102, 54, 255]);

            // Visible crisp pixel-art horse for horse-drawn fast caravans
            if caravan.mounted && !is_atlas {
                let h_bob = ((opts.anim_time_secs * 6.5 + caravan.id.0 as f32).sin().abs() * zoom * 1.1).round() as i32;
                let hw = (sw * 3 / 4).max(7);
                let hh = (sh * 3 / 4).max(7);
                let hx = sx0 + sw - (sw / 3);
                let hy = sy0 + sh - hh - h_bob;
                buf.blit_sprite_exact(&sprites.caravan_horse, hx, hy, hw, hh);
            }
            // Visible armed mercenary/watch escort guard beside high-value caravans
            if caravan.escort_guards > 0 && !is_atlas {
                let gx = sx0 + sw + (1.0 * zoom).round() as i32;
                let gy = sy0 + sh - tr_h - bob;
                buf.fill_rect_blend(gx - 1, gy - 1, tr_w + 2, tr_h + 2, OUTLINE_DARK);
                buf.fill_rect_blend(gx, gy + tr_h / 2, tr_w, tr_h - tr_h / 2, [158, 170, 188, 255]);
                buf.fill_rect_blend(gx, gy, tr_w, (tr_h / 2).max(2), [204, 212, 224, 255]);
                buf.fill_rect_blend(gx + tr_w, gy - 2, 1, tr_h + 2, [224, 232, 244, 255]); // spear
            }
        }
    }

    // 4c. Landless Camps (Mercenary, Adventurer, Outlaw) + warm night campfires
    let camp_start = world.first_active_camp.min(world.camps.len());
    for camp in &world.camps[camp_start..] {
        if !camp.active {
            continue;
        }
        let (tx, ty) = (camp.tile.0 as i32, camp.tile.1 as i32);
        if tx >= min_tx && tx < max_tx && ty >= min_ty && ty < max_ty {
            let sx0 = tile_screen_x(tx);
            let sy0 = tile_screen_y(ty);
            let sw = (tile_screen_x(tx + 1) - sx0).max(1);
            let sh = (tile_screen_y(ty + 1) - sy0).max(1);
            buf.blit_sprite_exact(sprites.get_camp_tent(camp.kind), sx0, sy0, sw, sh);
            // Crisp crimson raid diamond badge above Outlaw/Clan camps so raids stand out at a glance
            if camp.kind == genesis_sim::CampKind::OutlawBand && !is_atlas {
                let bx = sx0 + sw / 2;
                let by = sy0 - (4.0 * zoom).round().max(3.0) as i32;
                buf.fill_rect_blend(bx - 3, by - 3, 7, 7, [27, 32, 45, 230]);
                buf.stroke_rect_blend(bx - 3, by - 3, 7, 7, [238, 72, 68, 255]);
                buf.fill_rect_blend(bx - 1, by - 1, 3, 3, [252, 118, 96, 255]);
            }
            if lit {
                lights.push(LightEmitter {
                    sx: sx0 + sw / 2,
                    sy: sy0 + sh / 2,
                    radius_px: tile_px * 2.2,
                    rgb: [255, 162, 62],
                    intensity: 0.72 * flicker,
                });
            }
        }
    }

    // 4d. Persistent Ships (all 6 classes, smoothly interpolated + gentle wave bob)
    let ship_start = world.first_active_ship.min(world.ships.len());
    for ship in &world.ships[ship_start..] {
        if !ship.active {
            continue;
        }
        let (wx, wy, _) = lerp_pos(ship.prev_tile, ship.tile);
        if (wx as i32) >= min_tx - 1 && (wx as i32) < max_tx + 1 && (wy as i32) >= min_ty - 1 && (wy as i32) < max_ty + 1 {
            let sx0 = ((wx - cam.center_x) * tile_px + half_w).floor() as i32;
            let bob = ((opts.anim_time_secs * 2.6 + ship.id.0 as f32).sin() * zoom).round() as i32;
            let sy0 = ((wy - cam.center_y) * tile_px + half_h).floor() as i32 + bob;
            let sw = tile_px.round().max(1.0) as i32;
            let sh = tile_px.round().max(1.0) as i32;
            buf.blit_sprite_exact(sprites.get_ship(ship.kind), sx0, sy0, sw, sh);
            // Material Culture SailStyle overlay (Square / Lateen / Junk) tinted by culture dye
            if !is_atlas && sw >= 6 {
                let ca_sail = ship
                    .owner_town
                    .and_then(|tid| world.town(tid))
                    .and_then(|t| world.culture(t.culture_id))
                    .map(|c| (c.aesthetics.sail, c.aesthetics.primary_rgb, c.aesthetics.accent_rgb));
                if let Some((sail_style, pri, acc)) = ca_sail {
                    let mast_x = sx0 + sw / 2;
                    let mast_top = sy0 + (sh / 8);
                    let s_w = (sw / 2).max(4);
                    let s_h = (sh * 2 / 5).max(3);
                    match sail_style {
                        SailStyle::Square => {
                            buf.fill_rect_blend(mast_x - s_w / 2, mast_top, s_w, s_h, rgb_to_rgba(pri, 215));
                            buf.fill_rect_blend(mast_x - s_w / 2, mast_top + s_h / 2, s_w, 1, rgb_to_rgba(acc, 235));
                        }
                        SailStyle::Lateen => {
                            // Swept triangular lateen sail
                            for r in 0..s_h {
                                let w = ((r + 1) * s_w / s_h.max(1)).max(1);
                                buf.fill_rect_blend(mast_x - w / 2 + 1, mast_top + r, w, 1, rgb_to_rgba(pri, 220));
                            }
                            buf.fill_rect_blend(mast_x, mast_top + s_h - 1, (s_w / 2).max(2), 1, rgb_to_rgba(acc, 235));
                        }
                        SailStyle::Junk => {
                            // Ribbed horizontal battens junk sail
                            buf.fill_rect_blend(mast_x - s_w / 2, mast_top, s_w, s_h + 1, rgb_to_rgba(pri, 220));
                            for b in (mast_top..=mast_top + s_h).step_by(2) {
                                buf.fill_rect_blend(mast_x - s_w / 2, b, s_w, 1, rgb_to_rgba(acc, 200));
                            }
                        }
                    }
                }
            }
            if ship.blockading_town.is_some() {
                // Highlight blockade chain right under warship if directly stationed
                buf.blit_sprite_exact(&sprites.blockade_chain, sx0, sy0, sw, sh);
            }
            // Subtle wake foam trail & naval skirmish flash/smoke when damaged or blockading
            if !is_atlas {
                let foam_x = if ship.tile.0 >= ship.prev_tile.0 { sx0 - 2 } else { sx0 + sw };
                buf.fill_rect_blend(foam_x, sy0 + sh - 3, (3.0 * zoom).round().max(2.0) as i32, 2, [212, 238, 252, 145]);
                if ship.hull < 85 {
                    let flash_on = ((opts.anim_time_secs * 6.0 + ship.id.0 as f32).sin()) > 0.55;
                    if flash_on {
                        buf.fill_rect_blend(sx0 + sw - 2, sy0 + sh / 3, (4.0 * zoom).round().max(3.0) as i32, (3.0 * zoom).round().max(2.0) as i32, [255, 212, 92, 230]);
                    }
                    buf.fill_rect_blend(sx0 + sw / 3, sy0 - (3.0 * zoom).round().max(2.0) as i32, (4.0 * zoom).round().max(3.0) as i32, (3.0 * zoom).round().max(2.0) as i32, [196, 200, 208, 130]);
                }
            }
        }
    }

    // 4e. Active Sieges (Trebuchets, Rams, Smoke Plumes & Siege Campfires outside the walls!)
    for siege in &world.sieges {
        let Some(town) = world.town(siege.town_id) else {
            continue;
        };
        // Position siege engines at the besieging army's actual outside-wall tile when available,
        // falling back cleanly outside the town's wall perimeter.
        let siege_tile = world
            .armies
            .get(siege.besieger_army.index())
            .filter(|a| a.active && a.embarked_ship.is_none())
            .map(|a| a.tile)
            .unwrap_or_else(|| {
                let cx = town.center.0 as i32;
                let cy = town.center.1 as i32;
                let offset = if town.wall_tier > 0 { 5 } else { 2 };
                ((cx - offset).max(0) as u16, cy as u16)
            });
        let (stx, sty) = (siege_tile.0 as i32, siege_tile.1 as i32);
        if stx + 3 >= min_tx && stx - 3 < max_tx && sty + 3 >= min_ty && sty - 3 < max_ty {
            let smx = tile_screen_x(stx);
            let smy = tile_screen_y(sty);
            let sw = (tile_screen_x(stx + 1) - smx).max(1);
            let sh = (tile_screen_y(sty + 1) - smy).max(1);

            // Siege camp tents flanking the besieging position outside the walls
            let tent_x = tile_screen_x((stx - 1).max(0));
            let tent_y = tile_screen_y((sty + 1).min(world.height as i32 - 1));
            buf.blit_sprite_exact(&sprites.tent_mercenary, tent_x, tent_y, sw, sh);
            if siege.has_engines {
                let trx = tile_screen_x((stx - 1).max(0));
                buf.blit_sprite_anchored_nearest(&sprites.siege_trebuchet, trx, smy, zoom);
                buf.blit_sprite_exact(&sprites.siege_ram, smx, smy, sw, sh);
            }
            // Render breach smoke on nearest wall tile once progress >= 20 or breach_level >= 1
            if siege.progress >= 20 || siege.breach_level >= 1 {
                let wall_pos = town
                    .wall_tiles
                    .iter()
                    .copied()
                    .min_by_key(|&(wx, wy)| {
                        let dx = wx as i32 - stx;
                        let dy = wy as i32 - sty;
                        dx * dx + dy * dy
                    })
                    .unwrap_or((stx as u16, sty as u16));
                let bwx = tile_screen_x(wall_pos.0 as i32);
                let bwy = tile_screen_y(wall_pos.1 as i32);
                buf.blit_sprite_exact(
                    &sprites.siege_smoke[anim_frame as usize],
                    bwx,
                    bwy - (sh / 3),
                    sw,
                    sh,
                );
            } else {
                buf.blit_sprite_exact(
                    &sprites.siege_smoke[anim_frame as usize],
                    smx,
                    smy - (sh / 3),
                    sw,
                    sh,
                );
            }

            lights.push(LightEmitter {
                sx: smx + sw / 2,
                sy: smy + sh / 2,
                radius_px: tile_px * 2.4,
                rgb: [255, 118, 42],
                intensity: (if lit { 0.72 } else { 0.30 }) * flicker,
            });
        }
    }

    // 4f. Field Armies (smoothly interpolated; banner tokens at Atlas zoom, camp tents/banners at Regional/Intimate)
    let army_start = world.first_active_army.min(world.armies.len());
    for army in &world.armies[army_start..] {
        if !army.active || army.embarked_ship.is_some() {
            continue;
        }
        let (wx, wy, _) = lerp_pos(army.prev_tile, army.tile);
        if (wx as i32) >= min_tx - 1 && (wx as i32) < max_tx + 1 && (wy as i32) >= min_ty - 1 && (wy as i32) < max_ty + 1 {
            let sx0 = ((wx - cam.center_x) * tile_px + half_w).floor() as i32;
            let sy0 = ((wy - cam.center_y) * tile_px + half_h).floor() as i32;
            let sw = tile_px.round().max(1.0) as i32;
            let sh = tile_px.round().max(1.0) as i32;
            let realm_rgb = world
                .title(army.realm_id)
                .map(|t| palette_color(t.color_idx))
                .unwrap_or([238, 102, 92]);

            if army.camped_tonight && !is_atlas {
                buf.blit_sprite_exact(&sprites.tent_mercenary, sx0, sy0, sw, sh);
                if lit {
                    lights.push(LightEmitter {
                        sx: sx0 + sw / 2,
                        sy: sy0 + sh / 2,
                        radius_px: tile_px * 2.4,
                        rgb: [255, 160, 58],
                        intensity: 0.78 * flicker,
                    });
                }
            }
            if is_atlas {
                draw_strategic_army_token(&mut buf, sx0 + sw / 2, sy0 + sh / 2, realm_rgb);
            } else {
                // Visible Lockstep Multi-Soldier Formation (actual marching soldiers + flanking mounted cavalry!)
                let base_phase = opts.anim_time_secs * 5.6 + army.id.0 as f32;
                let bob = (base_phase.sin().abs() * zoom * 1.1).round() as i32;
                let unit_w = ((sw as f32) * 0.78).round().max(6.0) as i32;
                let unit_h = ((sh as f32) * 0.78).round().max(6.0) as i32;

                // Up to 5 individual armored foot soldiers arranged in a clean 2-row lockstep formation
                let foot_total = (army.composition.infantry + army.composition.archers_marines) as usize;
                let foot_slots = foot_total.div_ceil(3).clamp(1, 5);
                const FORM_OFFSETS: [(f32, f32); 5] = [
                    (0.0, 0.0),
                    (-0.42, 0.22),
                    (0.42, 0.22),
                    (-0.24, -0.34),
                    (0.28, -0.34),
                ];
                let mut drawn_foot = 0usize;
                for &spid in &army.soldiers {
                    if drawn_foot >= foot_slots {
                        break;
                    }
                    if let Some(sp) = world.person(spid) {
                        if sp.alive {
                            let (ox, oy) = FORM_OFFSETS[drawn_foot];
                            let row_bob = ((base_phase + (drawn_foot as f32) * 0.7).sin().abs() * zoom * 1.1).round() as i32;
                            let fx = sx0 + (sw - unit_w) / 2 + (ox * tile_px).round() as i32;
                            let fy = sy0 + (sh - unit_h) / 2 + (oy * tile_px).round() as i32 - row_bob;
                            let atom = render_villager_atomic(sp, realm_rgb, row_bob.min(1), false);
                            buf.blit_atomic16_exact(&atom.pixels, fx, fy, unit_w, unit_h);
                            drawn_foot += 1;
                        }
                    }
                }
                if drawn_foot == 0 {
                    buf.blit_sprite_exact(&sprites.army_formation, sx0, sy0 - bob, sw, sh);
                }

                // Flanking Mounted Cavalry Riders moving in lockstep on the wings!
                let cav_slots = if army.composition.cavalry == 0 {
                    0
                } else {
                    (army.composition.cavalry as usize).div_ceil(3).clamp(1, 3)
                };
                const CAV_OFFSETS: [(f32, f32); 3] = [(-0.72, 0.08), (0.68, 0.08), (0.0, -0.68)];
                let cav_w = ((sw as f32) * 0.88).round().max(7.0) as i32;
                let cav_h = ((sh as f32) * 0.88).round().max(7.0) as i32;
                for (ci, &(ox, oy)) in CAV_OFFSETS.iter().enumerate().take(cav_slots) {
                    let cav_bob = ((base_phase * 1.15 + ci as f32 * 0.9).sin().abs() * zoom * 1.4).round() as i32;
                    let cx = sx0 + (sw - cav_w) / 2 + (ox * tile_px).round() as i32;
                    let cy = sy0 + (sh - cav_h) / 2 + (oy * tile_px).round() as i32 - cav_bob;
                    buf.blit_sprite_exact(&sprites.cavalry_rider, cx, cy, cav_w, cav_h);
                }

                // Waving Cultural Battle Standard (5 BannerShapes; crimson border when engaged!)
                let bx = sx0 + sw - (2.0 * zoom).round().max(2.0) as i32;
                let by = sy0 - (6.0 * zoom).round() as i32 - bob;
                let pole_h = (13.0 * zoom).round().max(6.0) as i32;
                let bw = (7.0 * zoom).round().max(4.0) as i32;
                let bh = (4.5 * zoom).round().max(3.0) as i32;
                let (b_shape, b_acc) = army
                    .commander
                    .and_then(|cid| world.person(cid))
                    .and_then(|p| world.culture(p.culture_id))
                    .map(|c| (c.aesthetics.banner, c.aesthetics.accent_rgb))
                    .unwrap_or((BannerShape::Pennant, [242, 206, 86]));
                let b_border = if army.engaged_with.is_some() { [248, 72, 68, 255] } else { OUTLINE_DARK };
                draw_cultural_banner(&mut buf, bx, by, pole_h, bw, bh, b_shape, realm_rgb, b_acc, b_border);
            }
        }
    }

    // 4g. Atomic Single-Pass 16x16 Villagers!
    // At Atlas zoom (< 1.0x), fade out tiny crowd villagers (keeping selected/inhabited person visible!).
    let person_start = world.first_alive_person.min(world.people.len());
    for person in &world.people[person_start..] {
        if !person.alive {
            continue;
        }
        if matches!(
            person.activity,
            ActivityMode::AtSea { .. } | ActivityMode::Imprisoned { .. } | ActivityMode::Dead { .. }
        ) {
            continue;
        }
        let is_featured =
            opts.selected_person == Some(person.id) || opts.inhabited_person == Some(person.id);
        if (is_atlas || matches!(person.activity, ActivityMode::InArmy { .. })) && !is_featured {
            continue;
        }
        let (tx, ty) = (person.tile.0 as i32, person.tile.1 as i32);
        if tx < min_tx - 2 || tx >= max_tx + 2 || ty < min_ty - 2 || ty >= max_ty + 2 {
            continue;
        }

        // Smooth continuous floating-point villager position (organic diagonal steering!)
        let (wx, wy, moving, step_bob) = if person.vis.initialized {
            let is_moving = !person.vis.waypoints.is_empty() && person.vis.pause_secs <= 0.0;
            let bob = if is_moving || (person.vis.bob_phase > 0.0 && person.vis.pause_secs > 0.0) {
                (person.vis.bob_phase.sin().abs() * 1.6 * zoom.clamp(0.8, 2.0)).round() as i32
            } else {
                0
            };
            (person.vis.x - 0.5, person.vis.y - 0.5, is_moving, bob)
        } else {
            let (px_prev, py_prev) = (person.prev_tile.0 as i32, person.prev_tile.1 as i32);
            let step_dx = (tx - px_prev).abs();
            let step_dy = (ty - py_prev).abs();
            let is_lerping =
                (step_dx > 0 || step_dy > 0) && step_dx <= 8 && step_dy <= 8 && person.prev_tile != (0, 0);
            let alpha = opts.subtick_alpha.clamp(0.0, 1.0);
            let (lx, ly) = if is_lerping {
                (
                    px_prev as f32 + (tx - px_prev) as f32 * alpha,
                    py_prev as f32 + (ty - py_prev) as f32 * alpha,
                )
            } else {
                (tx as f32, ty as f32)
            };
            let h = tile_hash(person.id.0, 555, 777);
            let ox = (((h & 7) as i32 - 3) as f32) * 0.04;
            let oy = ((((h >> 3) & 7) as i32 - 3) as f32) * 0.04;
            let mv = is_lerping
                || matches!(
                    person.activity,
                    ActivityMode::InFieldMission { .. } | ActivityMode::InArmy { .. }
                );
            let bob = if mv {
                (((opts.anim_time_secs * 4.5 + person.id.0 as f32) as u32) & 1) as i32
            } else {
                0
            };
            (lx + ox, ly + oy, mv, bob)
        };
        let _ = moving;

        let sx0 = ((wx - cam.center_x) * tile_px + half_w).floor() as i32;
        let sy0 = ((wy - cam.center_y) * tile_px + half_h).floor() as i32;
        let sw = tile_px.round().max(1.0) as i32;
        let sh = tile_px.round().max(1.0) as i32;

        let realm_rgb = town_vis
            .get(person.home_town.index())
            .map(|v| v.realm_rgb)
            .unwrap_or(HUD_GOLD_RGB);

        let is_mounted_traveler = !is_atlas
            && matches!(person.activity, ActivityMode::InFieldMission { .. })
            && person.cooldowns.contains_key("mounted_steed");
        if is_mounted_traveler {
            // Crisp anatomical riding horse beneath mounted scout/envoy/settler
            let hw = (sw * 7 / 8).max(7);
            let hh = (sh * 7 / 8).max(7);
            let hx = sx0 + (sw - hw) / 2;
            let hy = sy0 + sh - hh;
            buf.blit_sprite_exact(&sprites.caravan_horse, hx, hy, hw, hh);
        }
        let rider_y = if is_mounted_traveler {
            sy0 - (sh / 3).max(2)
        } else {
            sy0
        };
        let ca = world.culture(person.culture_id).map(|c| c.aesthetics);
        let atomic = render_villager_atomic_cultural(
            person,
            realm_rgb,
            step_bob,
            is_intimate,
            ca,
            season == Season::Winter,
        );
        buf.blit_atomic16_exact(&atomic.pixels, sx0, rider_y, sw, sh);

        // Subtle warm chat pip above villagers pausing to talk
        if person.vis.chat_timer > 0.0 && zoom >= 1.2 {
            let cx = sx0 + sw / 2;
            let cy = sy0 - (3.0 * zoom).round().max(2.0) as i32;
            buf.fill_rect_blend(cx - 2, cy - 2, 5, 4, [252, 248, 232, 225]);
            buf.blend_pixel_i32(cx - 1, cy, [82, 86, 104, 220]);
            buf.blend_pixel_i32(cx + 1, cy, [82, 86, 104, 220]);
        }

        // Warm torch glow for rioters or night walkers carrying CarryKind::Torch
        if person.carrying == CarryKind::Torch {
            lights.push(LightEmitter {
                sx: sx0 + sw / 2,
                sy: sy0 + sh / 3,
                radius_px: tile_px * 1.9,
                rgb: [255, 142, 46],
                intensity: (if lit { 0.85 } else { 0.45 }) * flicker,
            });
        }

        // Selection / Hover / Inhabit Rings underfoot!
        if opts.inhabited_person == Some(person.id) {
            draw_highlight_ring(&mut buf, sx0, sy0, sw, sh, [255, 226, 92, 255], [92, 232, 255, 255]);
        } else if opts.selected_person == Some(person.id) {
            draw_highlight_ring(&mut buf, sx0, sy0, sw, sh, [246, 204, 78, 255], OUTLINE_DARK);
        } else if opts.hovered_person == Some(person.id) {
            draw_highlight_ring(&mut buf, sx0, sy0, sw, sh, [242, 246, 255, 220], OUTLINE_DARK);
        }

        // Field camper wilderness tent + warm night campfire glow, plus travel cloak/pack pip & crisp mission badges
        if let ActivityMode::InFieldMission { mission } = &person.activity {
            if !is_atlas {
                // Distinct tiny travel pack / scroll accent on shoulder
                let pack_x = sx0 + sw - (4.0 * zoom).round().max(2.0) as i32;
                let pack_y = sy0 + (sh / 2);
                let pack_col = match mission.kind {
                    genesis_sim::FieldMissionKind::DiplomaticEnvoy => [244, 232, 192, 255],
                    genesis_sim::FieldMissionKind::Pilgrimage(_) => [246, 208, 86, 255],
                    genesis_sim::FieldMissionKind::SettlerExpedition => [98, 206, 118, 255],
                    _ => [138, 92, 52, 255],
                };
                buf.fill_rect_blend(pack_x, pack_y, (3.0 * zoom).round().max(2.0) as i32, (4.0 * zoom).round().max(2.0) as i32, pack_col);

                // Crisp overhead mission badge for key player/world actions
                let bx = sx0 + sw / 2;
                let by = sy0 - (5.0 * zoom).round().max(4.0) as i32;
                match mission.kind {
                    genesis_sim::FieldMissionKind::SettlerExpedition => {
                        // Emerald & gold settlement banner badge
                        buf.fill_rect_blend(bx - 4, by - 3, 9, 7, [27, 32, 45, 235]);
                        buf.stroke_rect_blend(bx - 4, by - 3, 9, 7, [104, 218, 128, 255]);
                        buf.fill_rect_blend(bx - 2, by, 5, 3, [238, 208, 128, 255]);
                        buf.fill_rect_blend(bx - 3, by - 1, 7, 1, [104, 218, 128, 255]);
                    }
                    genesis_sim::FieldMissionKind::Pilgrimage(_) => {
                        // Radiant golden pilgrim cross/sun badge
                        buf.fill_rect_blend(bx - 3, by - 3, 7, 7, [27, 32, 45, 235]);
                        buf.stroke_rect_blend(bx - 3, by - 3, 7, 7, [246, 212, 82, 255]);
                        buf.fill_rect_blend(bx, by - 2, 1, 5, [255, 236, 132, 255]);
                        buf.fill_rect_blend(bx - 2, by, 5, 1, [255, 236, 132, 255]);
                    }
                    genesis_sim::FieldMissionKind::DiplomaticEnvoy => {
                        if world.economy_ledger.scholar_manuscripts.contains_key(&person.id) {
                            // Glowing cyan open-manuscript badge for Physical Traveling Scholars!
                            buf.fill_rect_blend(bx - 5, by - 3, 11, 7, [20, 32, 48, 240]);
                            buf.stroke_rect_blend(bx - 5, by - 3, 11, 7, [98, 224, 248, 255]);
                            buf.fill_rect_blend(bx - 3, by - 2, 3, 5, [238, 246, 255, 255]);
                            buf.fill_rect_blend(bx + 1, by - 2, 3, 5, [238, 246, 255, 255]);
                        } else {
                            // Ivory wax-sealed envoy scroll badge
                            buf.fill_rect_blend(bx - 4, by - 3, 9, 7, [27, 32, 45, 235]);
                            buf.fill_rect_blend(bx - 3, by - 2, 7, 5, [244, 234, 202, 255]);
                            buf.fill_rect_blend(bx - 1, by, 2, 2, [216, 62, 62, 255]);
                        }
                    }
                    genesis_sim::FieldMissionKind::CampMarch(_) => {
                        if matches!(
                            person.role,
                            genesis_sim::SocialRole::Outcast {
                                kind: genesis_sim::OutcastKind::Outlaw
                            }
                        ) {
                            // Crimson outlaw/clan raid badge
                            buf.fill_rect_blend(bx - 3, by - 3, 7, 7, [27, 32, 45, 235]);
                            buf.stroke_rect_blend(bx - 3, by - 3, 7, 7, [238, 72, 68, 255]);
                            buf.fill_rect_blend(bx - 1, by - 1, 3, 3, [252, 118, 96, 255]);
                        }
                    }
                    _ => {}
                }
            }
            if mission.camped_tonight {
                if !is_atlas {
                    let tent_x = sx0 + sw / 2;
                    let tent_y = sy0 - (sh / 6);
                    buf.blit_sprite_exact(&sprites.tent_adventurer, tent_x, tent_y, (sw * 3 / 4).max(6), (sh * 3 / 4).max(6));
                }
                if lit {
                    lights.push(LightEmitter {
                        sx: sx0 + sw / 2,
                        sy: sy0 + sh / 2,
                        radius_px: tile_px * 2.0,
                        rgb: [255, 166, 62],
                        intensity: 0.68 * flicker,
                    });
                }
            }
        }

        // Soft golden Blessed Halo aura on divinely blessed characters
        if person.blessed_until_year.is_some() && zoom >= 0.8 {
            let hx = sx0 + sw / 2;
            let hy = sy0 - (1.5 * zoom).round().max(1.0) as i32;
            let hw = (5.0 * zoom).round().max(4.0) as i32;
            buf.fill_rect_blend(hx - hw / 2, hy, hw, (2.0 * zoom).round().max(1.0) as i32, [255, 228, 102, 225]);
            buf.stroke_rect_blend(hx - hw / 2 - 1, hy - 1, hw + 2, (2.0 * zoom).round().max(1.0) as i32 + 2, [255, 238, 148, 120]);
        }
    }

    // 4h. Rising atmospheric smoke puffs & soaring bird silhouettes
    if !is_atlas {
        for sp in &world.ambient_life.smoke_puffs {
            let p = (sp.age / sp.max_age.max(0.1)).clamp(0.0, 1.0);
            let sx = ((sp.x - cam.center_x) * tile_px + half_w).round() as i32;
            let sy = ((sp.y - cam.center_y) * tile_px + half_h).round() as i32;
            if sx >= -16 && sx < out_w as i32 + 16 && sy >= -16 && sy < out_h as i32 + 16 {
                let sz = ((2.5 + p * 4.5) * zoom).round().max(2.0) as i32;
                let a = ((1.0 - p) * 110.0) as u8;
                let rgb = if sp.warm && p < 0.28 {
                    [246, 198, 128, a]
                } else {
                    [216, 222, 232, a]
                };
                buf.fill_rect_blend(sx - sz / 2, sy - sz / 2, sz, sz, rgb);
            }
        }
        for bird in &world.ambient_life.birds {
            let bx = ((bird.x - cam.center_x) * tile_px + half_w).round() as i32;
            let by = ((bird.y - cam.center_y) * tile_px + half_h).round() as i32;
            if bx >= -16 && bx < out_w as i32 + 16 && by >= -16 && by < out_h as i32 + 16 {
                let wing = if bird.flap_phase.sin() > 0.0 { -1 } else { 1 };
                let col = [28, 34, 46, 185];
                buf.blend_pixel_i32(bx, by, col);
                buf.blend_pixel_i32(bx - 2, by + wing, col);
                buf.blend_pixel_i32(bx - 1, by, col);
                buf.blend_pixel_i32(bx + 1, by, col);
                buf.blend_pixel_i32(bx + 2, by + wing, col);
            }
        }
    }

    // 4h2. Strategic Atlas Icons (Town shields, Faith Holy Stars, Mythic Beacons)
    if is_atlas || opts.map_mode == MapMode::Faiths {
        for town in &world.towns {
            if !town.alive {
                continue;
            }
            let (tx, ty) = (town.center.0 as i32, town.center.1 as i32);
            if tx < min_tx || tx >= max_tx || ty < min_ty || ty >= max_ty {
                continue;
            }
            let cx = tile_screen_x(tx) + (tile_px * 0.5) as i32;
            let cy = tile_screen_y(ty) + (tile_px * 0.5) as i32;
            let vis = &town_vis[town.id.index()];

            if is_atlas {
                draw_strategic_town_shield(&mut buf, cx, cy, vis.realm_rgb, vis.besieged || vis.in_crisis);
            }
            if opts.map_mode == MapMode::Faiths && vis.is_holy_site {
                draw_holy_star(&mut buf, cx, cy - 4, vis.is_heresy_seat);
            }
        }
    }

    // 4i. Live `[PRAYER]` Map Markers pulsing softly over towns with unanswered prayers!
    let mut prayed_towns: Vec<TownId> = Vec::new();
    for prayer in &world.prayers {
        if prayer.answered.is_none() && !prayed_towns.contains(&prayer.town_id) {
            prayed_towns.push(prayer.town_id);
        }
    }
    for tid in prayed_towns {
        if let Some(town) = world.town(tid) {
            if !town.alive {
                continue;
            }
            let (tx, ty) = (town.center.0 as i32, town.center.1 as i32);
            if tx + 2 >= min_tx && tx - 2 < max_tx && ty + 2 >= min_ty && ty - 2 < max_ty {
                let cx = tile_screen_x(tx) + (tile_px * 0.5) as i32;
                let cy = tile_screen_y(ty) - (tile_px * 0.65) as i32;
                draw_prayer_beacon(&mut buf, cx, cy, zoom, opts.anim_time_secs);
                lights.push(LightEmitter {
                    sx: cx,
                    sy: cy,
                    radius_px: tile_px * 2.2,
                    rgb: [255, 232, 134],
                    intensity: 0.58 * (0.75 + 0.25 * (opts.anim_time_secs * 3.2).sin()),
                });
            }
        }
    }

    // 4i2. Active Peacetime Gatherings (Fairs, Knightly Tournaments, Holy Pilgrimages)!
    if !is_atlas {
        for gathering in &world.gatherings {
            if gathering.year + 1 < world.clock.year {
                continue;
            }
            let Some(town) = world.town(gathering.host_town) else {
                continue;
            };
            if !town.alive {
                continue;
            }
            let (tx, ty) = (town.center.0 as i32, town.center.1 as i32);
            if tx + 2 < min_tx || tx - 2 >= max_tx || ty + 2 < min_ty || ty - 2 >= max_ty {
                continue;
            }
            let cx = tile_screen_x(tx) + (tile_px * 0.5) as i32;
            let cy = tile_screen_y(ty) + (tile_px * 0.5) as i32;
            let off = (tile_px * 0.85).round() as i32;
            let s = zoom.clamp(0.8, 2.2);
            match gathering.kind {
                genesis_sim::GatheringKind::GrandMarketFair => {
                    // Colorful striped market bunting dots framing the square
                    let cols: [[u8; 4]; 3] = [
                        [238, 86, 78, 235],
                        [248, 214, 82, 235],
                        [98, 198, 242, 235],
                    ];
                    for (i, c) in cols.iter().enumerate() {
                        let px = cx - off + (i as i32 * (off));
                        buf.fill_rect_blend(px - 2, cy - off, (4.0 * s).round() as i32, (3.0 * s).round() as i32, *c);
                    }
                }
                genesis_sim::GatheringKind::KnightlyTournament => {
                    // Crisp scarlet-and-gold tournament pennant banners
                    let bx = cx + off - 2;
                    let by = cy - off;
                    buf.fill_rect_blend(bx, by, 2, (9.0 * s).round() as i32, OUTLINE_DARK);
                    buf.fill_rect_blend(bx + 2, by, (6.0 * s).round() as i32, (4.0 * s).round() as i32, [224, 64, 68, 245]);
                    buf.fill_rect_blend(bx + 2, by + 2, (6.0 * s).round() as i32, (2.0 * s).round() as i32, [248, 214, 84, 245]);
                }
                genesis_sim::GatheringKind::HolyPilgrimage => {
                    // Warm glowing golden pilgrimage lanterns + gentle light halo
                    let lx = cx - off;
                    let ly = cy - (off / 2);
                    buf.fill_rect_blend(lx - 2, ly - 2, (4.0 * s).round() as i32, (5.0 * s).round() as i32, [255, 224, 112, 235]);
                    lights.push(LightEmitter {
                        sx: lx,
                        sy: ly,
                        radius_px: tile_px * 1.9,
                        rgb: [255, 222, 116],
                        intensity: 0.48 * flicker,
                    });
                }
            }
        }
    }

    // 4j. Visual Street Scene FX (`world.active_scenes`: Clashes, Riots, Sieges, Duels, Miracles!)
    for scene in &world.active_scenes {
        if scene.ttl_subticks == 0 {
            continue;
        }
        if scene.kind == VisualSceneKind::FieldClash {
            // Stop FieldClash battle cloud VFX immediately when an army battle has ended.
            let mut has_army_context = false;
            let mut any_army_engaged = false;
            for &pid in &scene.participants {
                if let Some(p) = world.person(pid) {
                    if let ActivityMode::InArmy { army_id } = p.activity {
                        has_army_context = true;
                        if world
                            .armies
                            .get(army_id.index())
                            .is_some_and(|a| a.active && a.engaged_with.is_some())
                        {
                            any_army_engaged = true;
                            break;
                        }
                    }
                }
            }
            if !any_army_engaged {
                let army_start = world.first_active_army.min(world.armies.len());
                for army in &world.armies[army_start..] {
                    if !army.active {
                        continue;
                    }
                    if army.tile.0.abs_diff(scene.tile.0) <= 2 && army.tile.1.abs_diff(scene.tile.1) <= 2 {
                        has_army_context = true;
                        if army.engaged_with.is_some() {
                            any_army_engaged = true;
                            break;
                        }
                    }
                }
            }
            if has_army_context && !any_army_engaged {
                continue;
            }
        }
        let (tx, ty) = (scene.tile.0 as i32, scene.tile.1 as i32);
        if tx + 4 < min_tx || tx - 4 >= max_tx || ty + 4 < min_ty || ty - 4 >= max_ty {
            continue;
        }
        draw_visual_scene_fx(
            &mut buf,
            sprites,
            scene,
            cam,
            tile_px,
            zoom,
            opts.anim_time_secs,
            &mut lights,
        );
    }

    // 4k. Environmental Hazard Overlays: Shimmering Blue River Floodwater & Green Plague Miasma
    if !is_atlas {
        // Active RiverFlood shimmering blue floodwater along riverbanks in affected regions/towns
        for hazard in &world.climate.active_hazards {
            if hazard.kind != genesis_sim::HazardKind::RiverFlood {
                continue;
            }
            let shimmer = ((opts.anim_time_secs * 3.0).sin() * 14.0).round() as i32;
            let flood_a = (84 + shimmer).clamp(58, 118) as u8;
            for ty in min_ty..max_ty {
                let sy0 = tile_screen_y(ty);
                let sh = (tile_screen_y(ty + 1) - sy0).max(1);
                for tx in min_tx..max_tx {
                    let tile = world.tile(tx as u16, ty as u16);
                    if tile.terrain.is_water() || tile.has_levee {
                        continue;
                    }
                    let matches_loc = tile.region_id == hazard.region_id
                        || hazard.town_id.is_some_and(|tid| tile.owner_town == Some(tid));
                    if !matches_loc {
                        continue;
                    }
                    let adj_river = [(-1, 0), (1, 0), (0, -1), (0, 1)].iter().any(|&(dx, dy)| {
                        world.in_bounds(tx + dx, ty + dy)
                            && world.tile((tx + dx) as u16, (ty + dy) as u16).terrain == TerrainKind::River
                    });
                    if adj_river {
                        let sx0 = tile_screen_x(tx);
                        let sw = (tile_screen_x(tx + 1) - sx0).max(1);
                        buf.fill_rect_blend(sx0, sy0, sw, sh, [64, 152, 232, flood_a]);
                        let wy = sy0 + (((opts.anim_time_secs * 10.0) as i32 + tx * 3) % sh.max(1));
                        buf.fill_rect_blend(sx0 + sw / 5, wy, (sw * 3 / 5).max(2), 1, [192, 232, 255, 160]);
                    }
                }
            }
        }

        // Subtle green plague miasma puffs drifting over plagued towns
        for town in &world.towns {
            if !town.alive || town.plague_id.is_none() {
                continue;
            }
            let (tcx, tcy) = (town.center.0 as i32, town.center.1 as i32);
            if tcx + 5 < min_tx || tcx - 5 >= max_tx || tcy + 5 < min_ty || tcy - 5 >= max_ty {
                continue;
            }
            let base_x = tile_screen_x(tcx) + (tile_px * 0.5).round() as i32;
            let base_y = tile_screen_y(tcy) + (tile_px * 0.5).round() as i32;
            for k in 0..5 {
                let ang = opts.anim_time_secs * 0.7 + k as f32 * 1.256;
                let drift_r = tile_px * (1.2 + (k % 2) as f32 * 0.9);
                let mx = base_x + (ang.cos() * drift_r).round() as i32;
                let my = base_y + (ang.sin() * drift_r * 0.7).round() as i32
                    - (((opts.anim_time_secs * 8.0 + k as f32 * 9.0) as i32) % (12.0 * zoom).round().max(4.0) as i32);
                let sz = (7.0 * zoom).round().max(4.0) as i32;
                buf.fill_rect_blend(mx - sz / 2, my - sz / 2, sz, sz, [104, 198, 92, 76]);
            }
        }
    }

    // ========================================================================
    // PASS 5: Optional Fog of War + Time-of-Day Ambient Tint + Additive Circular Torchlight
    // ========================================================================
    if let Some(ftid) = fog_town_id {
        apply_fog_of_war(&mut buf, world, ftid, cam, min_tx, max_tx, min_ty, max_ty, tile_px);
    }

    let ambient = continuous_day_ambient(opts.day_time_01, opts.fast_forward_mode);
    apply_ambient_tint(&mut buf, ambient);

    if !lights.is_empty() && light_scale > 0.01 {
        apply_lights_capped(&mut buf, &lights, light_scale);
    }

    // ========================================================================
    // PASS 6: Clean Season-Locked Full-Viewport Weather (ZERO Horizontal Strip Glitch!)
    // ========================================================================
    apply_weather_pass(&mut buf, world.climate.global_weather, season, opts.anim_time_secs);

    // ========================================================================
    // PASS 7: Hovered Tile & Selected Town Highlights
    // ========================================================================
    if let Some((hx, hy)) = opts.hovered_tile {
        let sx0 = tile_screen_x(hx as i32);
        let sy0 = tile_screen_y(hy as i32);
        let sw = (tile_screen_x(hx as i32 + 1) - sx0).max(1);
        let sh = (tile_screen_y(hy as i32 + 1) - sy0).max(1);
        draw_corner_brackets(&mut buf, sx0, sy0, sw, sh, [248, 248, 255, 225]);
    }
    if let Some(sel_tid) = opts.selected_town {
        if let Some(town) = world.town(sel_tid) {
            let (tx, ty) = (town.center.0 as i32, town.center.1 as i32);
            let sx0 = tile_screen_x(tx - 1);
            let sy0 = tile_screen_y(ty - 1);
            let sx1 = tile_screen_x(tx + 2);
            let sy1 = tile_screen_y(ty + 2);
            draw_corner_brackets(&mut buf, sx0, sy0, (sx1 - sx0).max(4), (sy1 - sy0).max(4), [244, 206, 82, 245]);
        }
    }

    *dst = buf;
}

/// 60-FPS screen-pixel-space renderer for wide planetary zoom (`tile_px < 4.0`, e.g. 2000x2000 full view).
fn render_world_planetary_atlas_into(
    world: &SimWorld,
    cam: &CameraView,
    opts: &RenderOptions,
    out_w: u32,
    out_h: u32,
    tile_px: f32,
    buf: &mut RgbaBuffer,
) {
    let pal = SeasonPalette::for_season(world.clock.season);
    let town_vis = build_town_vis_table(world);
    let has_territory_grid = world.territory_owner.len() == world.tiles.len();
    let half_w = out_w as f32 * 0.5;
    let half_h = out_h as f32 * 0.5;
    let inv_tile_px = 1.0 / tile_px.max(0.001);

    let fog_centers: Vec<(i32, i32)> = if opts.show_fog_of_war {
        let fog_tid = opts.selected_town.or_else(|| {
            opts.inhabited_person
                .and_then(|pid| world.person(pid))
                .map(|p| p.home_town)
        });
        fog_tid
            .and_then(|tid| world.town(tid))
            .map(|t| {
                let mut v = Vec::with_capacity(t.known_towns.len() + 1);
                v.push((t.center.0 as i32, t.center.1 as i32));
                for &kid in &t.known_towns {
                    if let Some(kt) = world.town(kid) {
                        if kt.alive {
                            v.push((kt.center.0 as i32, kt.center.1 as i32));
                        }
                    }
                }
                v
            })
            .unwrap_or_default()
    } else {
        Vec::new()
    };

    let sample_owner = |tx: u16, ty: u16| -> Option<TownId> {
        if has_territory_grid {
            world.territory_owner[world.tile_idx(tx, ty)]
        } else {
            world.tile(tx, ty).owner_town
        }
    };
    let owner_group_key = |o: Option<TownId>| -> Option<u32> {
        let tid = o?;
        let vis = town_vis.get(tid.index())?;
        Some(match opts.map_mode {
            MapMode::Peoples => {
                (vis.culture_rgb[0] as u32) << 16
                    | (vis.culture_rgb[1] as u32) << 8
                    | vis.culture_rgb[2] as u32
            }
            MapMode::Faiths => {
                let c = vis.faith_rgb.unwrap_or([132, 138, 150]);
                (c[0] as u32) << 16 | (c[1] as u32) << 8 | c[2] as u32
            }
            _ => vis.top_realm.map(|r| r.0).unwrap_or(tid.0),
        })
    };

    let cols = (out_w as usize).div_ceil(2);
    let mut prev_row_group: Vec<Option<u32>> = vec![None; cols];
    let mut py = 0u32;
    while py < out_h {
        let wy = cam.center_y + ((py as f32 + 0.5) - half_h) * inv_tile_px;
        let iy = wy.floor() as i32;
        if iy >= 0 && iy < world.height as i32 {
            let ty = iy as u16;
            let mut left_group: Option<u32> = None;
            let mut px = 0u32;
            while px < out_w {
                let col_idx = (px / 2) as usize;
                let wx = cam.center_x + ((px as f32 + 0.5) - half_w) * inv_tile_px;
                let ix = wx.floor() as i32;
                let mut cur_group: Option<u32> = None;
                if ix >= 0 && ix < world.width as i32 {
                    let tx = ix as u16;
                    let tile = world.tile(tx, ty);
                    let mut rgb = minimap_terrain_rgb(tile.terrain, &pal);
                    if world.clock.season == Season::Winter
                        && !tile.terrain.is_water()
                        && tile.terrain != TerrainKind::Desert
                        && tile.terrain != TerrainKind::SaltFlat
                    {
                        rgb = lerp_rgb(rgb, [226, 236, 246], 0.44);
                    }
                    let owner = sample_owner(tx, ty);
                    cur_group = owner_group_key(owner);
                    if let Some(tid) = owner {
                        if let Some(vis) = town_vis.get(tid.index()) {
                            let overlay = match opts.map_mode {
                                MapMode::Terrain => Some((vis.realm_rgb, 0.22)),
                                MapMode::Realms => Some((vis.realm_rgb, 0.58)),
                                MapMode::Peoples => Some((vis.culture_rgb, 0.62)),
                                MapMode::Faiths => {
                                    Some((vis.faith_rgb.unwrap_or([132, 138, 150]), 0.62))
                                }
                                MapMode::Trade => Some((economy_heat_rgb(vis.econ_score), 0.62)),
                                MapMode::Unrest => Some((
                                    unrest_heat_rgb_ext(vis.unrest, vis.in_crisis, vis.has_plague),
                                    if vis.in_crisis { 0.72 } else { 0.55 },
                                )),
                            };
                            if let Some((oc, t)) = overlay {
                                rgb = lerp_rgb(rgb, oc, t);
                            }
                            // Occupied territory diagonal stripes on Realms mode
                            if opts.map_mode == MapMode::Realms {
                                if let Some(occ_rgb) = vis.occupier_rgb {
                                    if ((px + py) / 2).is_multiple_of(3) {
                                        rgb = lerp_rgb(rgb, lighten(occ_rgb, 0.14), 0.78);
                                    }
                                }
                            }
                            // Crisp outer border highlight on Planetary Atlas LOD (`R-3`)
                            let is_border = (px > 0 && cur_group != left_group)
                                || (py > 0 && cur_group != prev_row_group[col_idx]);
                            if is_border {
                                let bcol = match opts.map_mode {
                                    MapMode::Peoples => vis.culture_rgb,
                                    MapMode::Faiths => vis.faith_rgb.unwrap_or([166, 172, 184]),
                                    _ => vis.realm_rgb,
                                };
                                rgb = lighten(bcol, 0.22);
                            }
                        }
                    }
                    // Fog of war dimming on Planetary Atlas LOD (`R-3`)
                    if !fog_centers.is_empty() {
                        let visible = fog_centers.iter().any(|&(cx, cy)| {
                            let dx = ix - cx;
                            let dy = iy - cy;
                            dx * dx + dy * dy <= 22 * 22
                        });
                        if !visible {
                            rgb = lerp_rgb(rgb, [18, 22, 34], 0.55);
                        }
                    }
                    buf.fill_rect_blend(px as i32, py as i32, 2, 2, rgb_to_rgba(rgb, 255));
                }
                left_group = cur_group;
                prev_row_group[col_idx] = cur_group;
                px += 2;
            }
        }
        py += 2;
    }

    if opts.map_mode == MapMode::Trade {
        draw_trade_routes_overlay(buf, world, cam, out_w, out_h, opts.anim_time_secs);
    }

    for town in &world.towns {
        if !town.alive {
            continue;
        }
        let cx = ((town.center.0 as f32 + 0.5 - cam.center_x) * tile_px + half_w).round() as i32;
        let cy = ((town.center.1 as f32 + 0.5 - cam.center_y) * tile_px + half_h).round() as i32;
        if cx >= -8 && cx < out_w as i32 + 8 && cy >= -8 && cy < out_h as i32 + 8 {
            let vis = &town_vis[town.id.index()];
            draw_strategic_town_shield(buf, cx, cy, vis.realm_rgb, vis.besieged || vis.in_crisis);
        }
    }
    let army_start = world.first_active_army.min(world.armies.len());
    for army in &world.armies[army_start..] {
        if !army.active || army.embarked_ship.is_some() {
            continue;
        }
        let cx = ((army.tile.0 as f32 + 0.5 - cam.center_x) * tile_px + half_w).round() as i32;
        let cy = ((army.tile.1 as f32 + 0.5 - cam.center_y) * tile_px + half_h).round() as i32;
        if cx >= -8 && cx < out_w as i32 + 8 && cy >= -8 && cy < out_h as i32 + 8 {
            let rgb = world
                .title(army.realm_id)
                .map(|t| palette_color(t.color_idx))
                .unwrap_or([238, 102, 92]);
            draw_strategic_army_token(buf, cx, cy, rgb);
        }
    }
}

/// Renders the static minimap base (terrain, territory overlay, mythic sites, towns)
/// WITHOUT the yellow camera viewport box so callers can cache the texture at 60 FPS.
pub fn render_minimap_base(
    world: &SimWorld,
    map_mode: MapMode,
    out_w: u32,
    out_h: u32,
) -> RgbaBuffer {
    let mut buf = RgbaBuffer::filled(out_w, out_h, [20, 34, 62, 255]);
    if out_w == 0 || out_h == 0 || world.width == 0 || world.height == 0 {
        return buf;
    }

    let pal = SeasonPalette::for_season(world.clock.season);
    let town_vis = build_town_vis_table(world);
    let has_territory_grid = world.territory_owner.len() == world.tiles.len();
    let fallback_towns: Vec<(TownId, i32, i32)> = if !has_territory_grid {
        world
            .towns
            .iter()
            .filter(|t| t.alive)
            .map(|t| (t.id, t.center.0 as i32, t.center.1 as i32))
            .collect()
    } else {
        Vec::new()
    };

    for py in 0..out_h {
        let ty = ((py as u64 * world.height as u64) / out_h as u64).min(world.height as u64 - 1) as u16;
        for px in 0..out_w {
            let tx = ((px as u64 * world.width as u64) / out_w as u64).min(world.width as u64 - 1) as u16;
            let tile = world.tile(tx, ty);
            let mut rgb = minimap_terrain_rgb(tile.terrain, &pal);

            // Seasonal snow cover across non-desert land on the terrain minimap in Winter!
            if world.clock.season == Season::Winter
                && !tile.terrain.is_water()
                && tile.terrain != TerrainKind::Desert
                && tile.terrain != TerrainKind::SaltFlat
            {
                let snow_t = match tile.terrain {
                    TerrainKind::Mountain | TerrainKind::Tundra => 0.72,
                    TerrainKind::DenseDeepwoods | TerrainKind::Forest => 0.36,
                    _ => 0.48,
                };
                rgb = lerp_rgb(rgb, [228, 238, 248], snow_t);
            }

            if let Some(owner_tid) =
                resolve_tile_owner(world, tx, ty, has_territory_grid, &fallback_towns)
            {
                if let Some(vis) = town_vis.get(owner_tid.index()) {
                    let overlay = match map_mode {
                        MapMode::Terrain => None,
                        MapMode::Realms => Some((vis.realm_rgb, 0.58)),
                        MapMode::Peoples => Some((vis.culture_rgb, 0.62)),
                        MapMode::Faiths => Some((vis.faith_rgb.unwrap_or([132, 138, 150]), 0.62)),
                        MapMode::Trade => Some((economy_heat_rgb(vis.econ_score), 0.62)),
                        MapMode::Unrest => Some((
                            unrest_heat_rgb_ext(vis.unrest, vis.in_crisis, vis.has_plague),
                            if vis.in_crisis { 0.72 } else { 0.55 },
                        )),
                    };
                    if let Some((oc, t)) = overlay {
                        rgb = lerp_rgb(rgb, oc, t);
                    }
                }
            }

            buf.set_pixel_rgb(px, py, rgb);
        }
    }

    // Minimap Trade Mode: Prosperity halos + bold gold land / cyan sea trade route lines!
    if map_mode == MapMode::Trade && world.width > 0 && world.height > 0 {
        let to_mm = |tx: u16, ty: u16| -> (i32, i32) {
            (
                ((tx as u32 * out_w) / world.width.max(1) as u32).min(out_w - 1) as i32,
                ((ty as u32 * out_h) / world.height.max(1) as u32).min(out_h - 1) as i32,
            )
        };
        for town in &world.towns {
            if !town.alive {
                continue;
            }
            let vis = &town_vis[town.id.index()];
            let rgb = economy_heat_rgb(vis.econ_score);
            let (mx, my) = to_mm(town.center.0, town.center.1);
            let r = (3 + (vis.econ_score as i32) / 30).max(3);
            buf.fill_rect_blend(mx - r, my - r, r * 2 + 1, r * 2 + 1, rgb_to_rgba(rgb, 88));
        }
        let draw_mm_dash = |buf: &mut RgbaBuffer, x0: i32, y0: i32, x1: i32, y1: i32, col: [u8; 4]| {
            let dx = (x1 - x0) as f32;
            let dy = (y1 - y0) as f32;
            let d = (dx * dx + dy * dy).sqrt();
            if d < 1.0 {
                return;
            }
            let steps = d.ceil() as i32;
            for i in 0..=steps {
                if (i % 5) < 3 {
                    let px = (x0 as f32 + dx * (i as f32 / d)).round() as i32;
                    let py = (y0 as f32 + dy * (i as f32 / d)).round() as i32;
                    buf.fill_rect_blend(px, py, 2, 2, col);
                }
            }
        };
        for town in &world.towns {
            if !town.alive {
                continue;
            }
            let (x0, y0) = to_mm(town.center.0, town.center.1);
            for &partner_id in &town.trade_partners {
                if partner_id.0 <= town.id.0 {
                    continue;
                }
                if let Some(other) = world.town(partner_id) {
                    if !other.alive {
                        continue;
                    }
                    let (x1, y1) = to_mm(other.center.0, other.center.1);
                    let col = if town.landmass_id == other.landmass_id {
                        [248, 210, 84, 220]
                    } else {
                        [112, 232, 250, 220]
                    };
                    draw_mm_dash(&mut buf, x0, y0, x1, y1, col);
                }
            }
        }
        for car in &world.caravans {
            if !car.active {
                continue;
            }
            if let Some(dst) = world.town(if car.returning { car.origin_town } else { car.target_town }) {
                let (x0, y0) = to_mm(car.tile.0, car.tile.1);
                let (x1, y1) = to_mm(dst.center.0, dst.center.1);
                draw_mm_dash(&mut buf, x0, y0, x1, y1, [255, 226, 98, 235]);
            }
        }
        for ship in &world.ships {
            if !ship.active || ship.kind != ShipKind::TradeCog {
                continue;
            }
            if let Some(dst) = ship.target_town.and_then(|id| world.town(id)) {
                let (x0, y0) = to_mm(ship.tile.0, ship.tile.1);
                let (x1, y1) = to_mm(dst.center.0, dst.center.1);
                draw_mm_dash(&mut buf, x0, y0, x1, y1, [124, 240, 255, 235]);
            }
        }
    }

    // Highlight living towns & Mythic Sites on minimap
    for site in &world.mythic_sites {
        let mx = ((site.tile.0 as u32 * out_w) / world.width.max(1) as u32).min(out_w - 1) as i32;
        let my = ((site.tile.1 as u32 * out_h) / world.height.max(1) as u32).min(out_h - 1) as i32;
        let (glow_rgb, _, _) = mythic_site_glow(site.kind);
        buf.fill_rect_blend(mx - 1, my - 1, 2, 2, rgb_to_rgba(glow_rgb, 240));
    }

    for town in &world.towns {
        if !town.alive {
            continue;
        }
        let mx = ((town.center.0 as u32 * out_w) / world.width.max(1) as u32).min(out_w - 1) as i32;
        let my = ((town.center.1 as u32 * out_h) / world.height.max(1) as u32).min(out_h - 1) as i32;
        let vis = &town_vis[town.id.index()];
        let dot_rgb = if vis.besieged || vis.in_crisis {
            [246, 72, 68]
        } else {
            vis.realm_rgb
        };
        buf.fill_rect_blend(mx - 2, my - 2, 4, 4, OUTLINE_DARK);
        buf.fill_rect_blend(mx - 1, my - 1, 2, 2, rgb_to_rgba(dot_rgb, 255));
    }

    buf
}

/// Renders a cropped/zoomed window `(view_x0..view_x1, view_y0..view_y1)` of the world into the minimap!
#[allow(clippy::too_many_arguments)]
pub fn render_minimap_base_region(
    world: &SimWorld,
    map_mode: MapMode,
    view_x0: f32,
    view_y0: f32,
    view_w_tiles: f32,
    view_h_tiles: f32,
    out_w: u32,
    out_h: u32,
) -> RgbaBuffer {
    let mut buf = RgbaBuffer::filled(out_w, out_h, [20, 34, 62, 255]);
    if out_w == 0 || out_h == 0 || world.width == 0 || world.height == 0 {
        return buf;
    }

    let pal = SeasonPalette::for_season(world.clock.season);
    let town_vis = build_town_vis_table(world);
    let has_territory_grid = world.territory_owner.len() == world.tiles.len();
    let vw = view_w_tiles.max(1.0);
    let vh = view_h_tiles.max(1.0);
    let max_x = world.width - 1;
    let max_y = world.height - 1;

    for py in 0..out_h {
        let wy = view_y0 + (py as f32 + 0.5) * (vh / out_h as f32);
        let ty = (wy.floor() as i32).clamp(0, max_y as i32) as u16;
        for px in 0..out_w {
            let wx = view_x0 + (px as f32 + 0.5) * (vw / out_w as f32);
            let tx = (wx.floor() as i32).clamp(0, max_x as i32) as u16;
            let tile = world.tile(tx, ty);
            let mut rgb = minimap_terrain_rgb(tile.terrain, &pal);

            if world.clock.season == Season::Winter
                && !tile.terrain.is_water()
                && tile.terrain != TerrainKind::Desert
                && tile.terrain != TerrainKind::SaltFlat
            {
                rgb = lerp_rgb(rgb, [228, 238, 248], 0.45);
            }

            let owner = if has_territory_grid {
                world.territory_owner[world.tile_idx(tx, ty)]
            } else {
                tile.owner_town
            };
            if let Some(owner_tid) = owner {
                if let Some(vis) = town_vis.get(owner_tid.index()) {
                    let overlay = match map_mode {
                        MapMode::Terrain => None,
                        MapMode::Realms => Some((vis.realm_rgb, 0.58)),
                        MapMode::Peoples => Some((vis.culture_rgb, 0.62)),
                        MapMode::Faiths => Some((vis.faith_rgb.unwrap_or([132, 138, 150]), 0.62)),
                        MapMode::Trade => Some((economy_heat_rgb(vis.econ_score), 0.62)),
                        MapMode::Unrest => Some((
                            unrest_heat_rgb_ext(vis.unrest, vis.in_crisis, vis.has_plague),
                            if vis.in_crisis { 0.72 } else { 0.55 },
                        )),
                    };
                    if let Some((oc, t)) = overlay {
                        rgb = lerp_rgb(rgb, oc, t);
                    }
                }
            }
            buf.set_pixel_rgb(px, py, rgb);
        }
    }

    let to_mm = |tx: u16, ty: u16| -> Option<(i32, i32)> {
        let nx = (tx as f32 + 0.5 - view_x0) / vw;
        let ny = (ty as f32 + 0.5 - view_y0) / vh;
        if (-0.05..=1.05).contains(&nx) && (-0.05..=1.05).contains(&ny) {
            Some(((nx * out_w as f32).round() as i32, (ny * out_h as f32).round() as i32))
        } else {
            None
        }
    };

    for site in &world.mythic_sites {
        if let Some((mx, my)) = to_mm(site.tile.0, site.tile.1) {
            let (glow_rgb, _, _) = mythic_site_glow(site.kind);
            buf.fill_rect_blend(mx - 1, my - 1, 2, 2, rgb_to_rgba(glow_rgb, 240));
        }
    }

    for town in &world.towns {
        if !town.alive {
            continue;
        }
        if let Some((mx, my)) = to_mm(town.center.0, town.center.1) {
            let vis = &town_vis[town.id.index()];
            let dot_rgb = if vis.besieged || vis.in_crisis {
                [246, 72, 68]
            } else {
                vis.realm_rgb
            };
            buf.fill_rect_blend(mx - 2, my - 2, 4, 4, OUTLINE_DARK);
            buf.fill_rect_blend(mx - 1, my - 1, 2, 2, rgb_to_rgba(dot_rgb, 255));
        }
    }
    buf
}

/// Renders the full world minimap with the crisp yellow camera viewport rectangle.
pub fn render_minimap(
    world: &SimWorld,
    map_mode: MapMode,
    cam: &CameraView,
    view_w: u32,
    view_h: u32,
    out_w: u32,
    out_h: u32,
) -> RgbaBuffer {
    let mut buf = render_minimap_base(world, map_mode, out_w, out_h);
    if out_w == 0 || out_h == 0 || world.width == 0 || world.height == 0 {
        return buf;
    }

    // Crisp Yellow Camera Viewport Rectangle!
    let tile_px = 16.0 * cam.zoom.clamp(0.02, 4.5);
    let span_x = (view_w as f32 / tile_px).max(1.0);
    let span_y = (view_h as f32 / tile_px).max(1.0);
    let left_t = (cam.center_x - span_x * 0.5).clamp(0.0, world.width as f32);
    let right_t = (cam.center_x + span_x * 0.5).clamp(0.0, world.width as f32);
    let top_t = (cam.center_y - span_y * 0.5).clamp(0.0, world.height as f32);
    let bot_t = (cam.center_y + span_y * 0.5).clamp(0.0, world.height as f32);

    let rx0 = ((left_t / world.width as f32) * out_w as f32).round() as i32;
    let rx1 = ((right_t / world.width as f32) * out_w as f32).round() as i32;
    let ry0 = ((top_t / world.height as f32) * out_h as f32).round() as i32;
    let ry1 = ((bot_t / world.height as f32) * out_h as f32).round() as i32;

    let rx0 = rx0.clamp(1, (out_w as i32 - 3).max(1));
    let ry0 = ry0.clamp(1, (out_h as i32 - 3).max(1));
    let rw = (rx1 - rx0).max(4).min(out_w as i32 - rx0 - 1);
    let rh = (ry1 - ry0).max(4).min(out_h as i32 - ry0 - 1);

    // Outer dark shadow + crisp bright yellow camera rectangle
    buf.stroke_rect_blend(rx0 - 1, ry0 - 1, rw + 2, rh + 2, [20, 22, 30, 220]);
    buf.stroke_rect_blend(rx0, ry0, rw, rh, [248, 218, 76, 255]);
    if rw > 6 && rh > 6 {
        buf.stroke_rect_blend(rx0 + 1, ry0 + 1, rw - 2, rh - 2, [248, 218, 76, 175]);
    }

    buf
}

/// Losslessly writes an `RgbaBuffer` to disk as an RGBA8 PNG via `png = "0.17"`.
pub fn export_png(buf: &RgbaBuffer, path: &Path) -> Result<(), String> {
    let expected = (buf.width as usize) * (buf.height as usize) * 4;
    if buf.width == 0 || buf.height == 0 {
        return Err("Cannot export empty 0x0 RgbaBuffer to PNG".to_string());
    }
    if buf.pixels.len() != expected {
        return Err(format!(
            "RgbaBuffer pixel byte count mismatch: got {}, expected {} ({}x{}x4)",
            buf.pixels.len(),
            expected,
            buf.width,
            buf.height
        ));
    }
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("Failed creating parent directory {:?}: {}", parent, e))?;
        }
    }
    let file = File::create(path)
        .map_err(|e| format!("Failed creating PNG file {:?}: {}", path, e))?;
    let w = BufWriter::new(file);
    let mut encoder = png::Encoder::new(w, buf.width, buf.height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder
        .write_header()
        .map_err(|e| format!("Failed writing PNG header: {}", e))?;
    writer
        .write_image_data(&buf.pixels)
        .map_err(|e| format!("Failed writing PNG image data: {}", e))?;
    Ok(())
}

/// Renders a crisp visual showcase sheet of our procedural terrain tiles,
/// auto-tiled walls/towers/gates, all 19 buildings (day & lit night),
/// all 12 glowing Mythic Sites, all 6 ships + harbor blockade chain,
/// siege engines, atomic villagers, and the 24-color high-contrast palette!
pub fn render_atlas_preview(tiles: &TileAtlas, sprites: &SpriteAtlas) -> RgbaBuffer {
    let w = 640u32;
    let h = 440u32;
    let mut buf = RgbaBuffer::filled(w, h, rgb_to_rgba(HUD_BG_RGB, 255));

    // Subtle dark panel frame
    buf.stroke_rect_blend(0, 0, w as i32, h as i32, [68, 78, 102, 255]);
    buf.stroke_rect_blend(2, 2, w as i32 - 4, h as i32 - 4, rgb_to_rgba(HUD_GOLD_RGB, 190));

    let scale = 2.0f32; // Crisp 2x pixel-snapped NEAREST display (32x32 per 16x16 tile!)

    // Row 1 (y=12): 18 Spring Terrains (16x16 at 2x = 32px each, 18 * 34 = 612px!)
    let all_terrains = [
        TerrainKind::DeepOcean,
        TerrainKind::ShallowWater,
        TerrainKind::River,
        TerrainKind::Lake,
        TerrainKind::BeachSand,
        TerrainKind::Plains,
        TerrainKind::FertileFloodplain,
        TerrainKind::Forest,
        TerrainKind::DenseDeepwoods,
        TerrainKind::Hills,
        TerrainKind::Mountain,
        TerrainKind::MountainPass,
        TerrainKind::Marsh,
        TerrainKind::Steppe,
        TerrainKind::Desert,
        TerrainKind::Oasis,
        TerrainKind::Tundra,
        TerrainKind::SaltFlat,
    ];
    for (i, &tk) in all_terrains.iter().enumerate() {
        let x = 14 + (i as i32) * 34;
        let sp = tiles.get_terrain(Season::Spring, 0, tk, (i & 3) as u8);
        buf.blit_sprite_exact(sp, x, 14, 32, 32);
    }

    // Row 2 (y=52): Autumn/Winter Terrains + Roads + Bridges + Ruins + Walls/Towers/Gates
    let winter_samples = [
        (Season::Autumn, TerrainKind::Plains),
        (Season::Autumn, TerrainKind::DenseDeepwoods),
        (Season::Winter, TerrainKind::Plains),
        (Season::Winter, TerrainKind::DenseDeepwoods),
        (Season::Winter, TerrainKind::Mountain),
    ];
    for (i, &(s, tk)) in winter_samples.iter().enumerate() {
        let x = 14 + (i as i32) * 34;
        buf.blit_sprite_exact(tiles.get_terrain(s, 0, tk, 0), x, 54, 32, 32);
    }
    // Roads, Bridges, Ruin, Palisade, Stone Wall, Watchtower, Gate Open/Locked, Water-Gate
    let grass = tiles.get_terrain(Season::Spring, 0, TerrainKind::Plains, 0);
    let river = tiles.get_terrain(Season::Spring, 0, TerrainKind::River, 0);
    let infra_x0 = 14 + 5 * 34;
    // Dirt road, Cobble plaza, Paved road
    for (i, tier) in [RoadTier::Dirt, RoadTier::Cobble, RoadTier::PavedHighway].iter().enumerate() {
        let x = infra_x0 + (i as i32) * 34;
        buf.blit_sprite_exact(grass, x, 54, 32, 32);
        if let Some(rs) = tiles.get_road(*tier, Season::Spring, MASK_N | MASK_E | MASK_S | MASK_W) {
            buf.blit_sprite_exact(rs, x, 54, 32, 32);
        }
    }
    // Bridges (Timber, Stone Arch, Burned)
    for (i, bs) in [&tiles.bridge_timber[0], &tiles.bridge_stone[0], &tiles.bridge_burned[0]].iter().enumerate() {
        let x = infra_x0 + (3 + i as i32) * 34;
        buf.blit_sprite_exact(river, x, 54, 32, 32);
        buf.blit_sprite_exact(bs, x, 54, 32, 32);
    }
    // Ruin, Palisade, Stone Wall, Watchtower, Gate Open, Gate Locked, Water-Gate
    let fort_x0 = infra_x0 + 6 * 34;
    let fort_items: [(&Sprite, &Sprite); 7] = [
        (grass, &tiles.ruins[0]),
        (grass, &tiles.palisades[(MASK_E | MASK_W) as usize]),
        (grass, &tiles.stone_walls[(MASK_E | MASK_W) as usize]),
        (grass, &tiles.watchtower),
        (grass, &tiles.gatehouse_open),
        (grass, &tiles.gatehouse_locked),
        (river, &tiles.water_gate),
    ];
    for (i, &(bg, sp)) in fort_items.iter().enumerate() {
        let x = fort_x0 + (i as i32) * 34;
        buf.blit_sprite_exact(bg, x, 54, 32, 32);
        buf.blit_sprite_exact(sp, x, 54, 32, 32);
        if i == 3 {
            // Paint crisp gold realm flag on watchtower preview!
            buf.fill_rect_blend(x + 18, 54 + 4, 8, 5, rgb_to_rgba(PALETTE_24[1], 255));
        }
    }

    // Row 3 (y=110): All 19 Buildings (lit Dusk/Night warm windows!) + Scaffold
    let buildings: [(BuildingKind, u8); 18] = [
        (BuildingKind::Dwelling, 1),
        (BuildingKind::Dwelling, 2),
        (BuildingKind::Dwelling, 3),
        (BuildingKind::Dwelling, 4),
        (BuildingKind::FarmPlot, 1),
        (BuildingKind::Pasture, 1),
        (BuildingKind::Campfire, 1),
        (BuildingKind::Granary, 1),
        (BuildingKind::Well, 1),
        (BuildingKind::Kiln, 1),
        (BuildingKind::Smithy, 1),
        (BuildingKind::Weaver, 1),
        (BuildingKind::Windmill, 1),
        (BuildingKind::Market, 1),
        (BuildingKind::Tavern, 1),
        (BuildingKind::Library, 1),
        (BuildingKind::Apothecary, 1),
        (BuildingKind::Guardhouse, 1),
    ];
    let cobble = tiles.get_road(RoadTier::Cobble, Season::Spring, 15).unwrap();
    for (i, &(kind, tier)) in buildings.iter().enumerate() {
        let x = 14 + (i as i32) * 34;
        buf.blit_sprite_exact(grass, x, 108, 32, 32);
        if matches!(kind, BuildingKind::Market | BuildingKind::Library | BuildingKind::Tavern) {
            buf.blit_sprite_exact(cobble, x, 108, 32, 32);
        }
        let sp = sprites.get_building(kind, tier, Season::Autumn, true, 0, 0);
        buf.blit_sprite_anchored_nearest(sp, x, 108, scale);
    }

    // Row 4 (y=168): Multi-tile Grand Monuments (TownHall T1-T4 Citadel, Temple T1-T4 Cathedral, Dock T1-T3, Graveyard, Scaffold)
    let monuments: [(BuildingKind, u8, bool); 11] = [
        (BuildingKind::TownHall, 1, false),
        (BuildingKind::TownHall, 2, false),
        (BuildingKind::TownHall, 3, false),
        (BuildingKind::TownHall, 4, false),
        (BuildingKind::Temple, 1, false),
        (BuildingKind::Temple, 2, false),
        (BuildingKind::Temple, 3, false),
        (BuildingKind::Temple, 4, false),
        (BuildingKind::Dock, 1, true),
        (BuildingKind::Dock, 2, true),
        (BuildingKind::Dock, 3, true),
    ];
    let shallow = tiles.get_terrain(Season::Spring, 0, TerrainKind::ShallowWater, 0);
    let mut mx = 16;
    for &(kind, tier, on_water) in &monuments {
        let bg = if on_water { shallow } else { cobble };
        buf.blit_sprite_exact(bg, mx, 174, 32, 32);
        let sp = sprites.get_building(kind, tier, Season::Spring, true, 0, 0);
        buf.blit_sprite_anchored_nearest(sp, mx, 174, scale);
        mx += if tier == 4 { 52 } else { 40 };
    }
    // Graveyard & Scaffold with progress bar
    buf.blit_sprite_exact(grass, mx, 174, 32, 32);
    buf.blit_sprite_exact(&sprites.graveyard, mx, 174, 32, 32);
    mx += 40;
    buf.blit_sprite_exact(grass, mx, 174, 32, 32);
    buf.blit_sprite_exact(&sprites.scaffold, mx, 174, 32, 32);
    buf.fill_rect_blend(mx + 2, 174 + 26, 28, 4, OUTLINE_DARK);
    buf.fill_rect_blend(mx + 3, 174 + 27, 19, 2, [86, 224, 110, 255]);

    // Row 5 (y=236): ALL 12 Glowing Mythic Sites (with additive glow halos!)
    buf.fill_rect_blend(10, 220, w as i32 - 20, 68, [20, 25, 38, 255]);
    let mut mythic_lights: Vec<LightEmitter> = Vec::with_capacity(12);
    for (i, &kind) in SiteKind::ALL.iter().enumerate() {
        let x = 22 + (i as i32) * 50;
        let y = 248;
        let sp = sprites.get_mythic_site(kind, (i & 1) as u8);
        buf.blit_sprite_anchored_nearest(sp, x, y, scale);
        let (glow_rgb, _, glow_int) = mythic_site_glow(kind);
        mythic_lights.push(LightEmitter {
            sx: x + 16,
            sy: y + 12,
            radius_px: 34.0,
            rgb: glow_rgb,
            intensity: glow_int * 0.65,
        });
    }
    for l in &mythic_lights {
        apply_additive_light(&mut buf, l);
    }

    // Row 6 (y=302): All 6 Ships + Blockade Chain + Siege Trebuchet/Ram/Smoke + Tents + Caravan + Deer
    let deep = tiles.get_terrain(Season::Spring, 0, TerrainKind::DeepOcean, 0);
    let ship_kinds = [
        ShipKind::FishingBoat,
        ShipKind::TradeCog,
        ShipKind::ExplorerCaravel,
        ShipKind::WarGalley,
        ShipKind::TroopTransport,
        ShipKind::CorsairRaider,
    ];
    for (i, &sk) in ship_kinds.iter().enumerate() {
        let x = 14 + (i as i32) * 36;
        buf.blit_sprite_exact(deep, x, 300, 32, 32);
        buf.blit_sprite_exact(sprites.get_ship(sk), x, 300, 32, 32);
    }
    // Harbor Blockade Chain & Crimson Anchor Pennant
    let bx = 14 + 6 * 36;
    buf.blit_sprite_exact(shallow, bx, 300, 32, 32);
    buf.blit_sprite_exact(&sprites.blockade_chain, bx, 300, 32, 32);

    // Siege engines, smoke, camp tents, caravan, deer
    let field_items: [&Sprite; 8] = [
        &sprites.siege_trebuchet,
        &sprites.siege_ram,
        &sprites.siege_smoke[0],
        &sprites.tent_mercenary,
        &sprites.tent_adventurer,
        &sprites.tent_outlaw,
        &sprites.caravan_wagon,
        &sprites.deer_herd,
    ];
    for (i, sp) in field_items.iter().enumerate() {
        let x = bx + 42 + (i as i32) * 42;
        buf.blit_sprite_exact(grass, x, 300, 32, 32);
        buf.blit_sprite_anchored_nearest(sp, x, 300, scale);
    }

    // Row 7 (y=348): Atomic Villagers across all social roles!
    let sample_roles: [(SocialRole, bool, u16, u8, u8); 10] = [
        (SocialRole::Ruler { primary_title: genesis_sim::TitleId::new(0) }, false, 36, 1, 0),
        (SocialRole::LandedNoble { house: genesis_sim::HouseId::new(0) }, true, 30, 2, 1),
        (SocialRole::Clergy { faith: genesis_sim::FaithId::new(0), is_head: true }, false, 62, 0, 4),
        (SocialRole::Clergy { faith: genesis_sim::FaithId::new(0), is_head: false }, false, 40, 3, 2),
        (SocialRole::LandedNoble { house: genesis_sim::HouseId::new(0) }, false, 28, 1, 7),
        (SocialRole::Burgher { craft: CraftKind::Blacksmith, rank: genesis_sim::BurgherRank::Master }, false, 34, 4, 5),
        (SocialRole::Burgher { craft: CraftKind::Merchant, rank: genesis_sim::BurgherRank::Guildmaster }, false, 42, 2, 6),
        (SocialRole::Burgher { craft: CraftKind::Scholar, rank: genesis_sim::BurgherRank::Master }, false, 58, 0, 9),
        (SocialRole::Commoner { work: CommonerWork::FreeholderFarmer }, false, 26, 3, 3),
        (SocialRole::Child, false, 10, 1, 8),
    ];
    for (i, &(role, knight, age, skin, col)) in sample_roles.iter().enumerate() {
        let x = 14 + (i as i32) * 38;
        buf.blit_sprite_exact(cobble, x, 348, 32, 32);
        let dummy = make_preview_person(i as u32, role, knight, age, skin, col);
        let atom = render_villager_atomic(&dummy, palette_color(col), 0, i == 0);
        buf.blit_atomic16_exact(&atom.pixels, x, 348, 32, 32);
    }

    // Row 8 (y=396): Curated 24-Color High-Contrast Palette Swatches (all luminance >= 0.35!)
    for (i, &rgb) in PALETTE_24.iter().enumerate() {
        let sx = 14 + (i as i32) * 25;
        buf.fill_rect_blend(sx, 396, 22, 28, OUTLINE_DARK);
        buf.fill_rect_blend(sx + 1, 397, 20, 26, rgb_to_rgba(rgb, 255));
    }

    buf
}

fn make_preview_person(
    id: u32,
    role: SocialRole,
    is_knight: bool,
    age: u16,
    skin_tone_idx: u8,
    tunic_color_idx: u8,
) -> Person {
    Person {
        id: genesis_sim::PersonId::new(id),
        first_name: "Preview".to_string(),
        house_id: genesis_sim::HouseId::new(0),
        gender: if id.is_multiple_of(2) { Gender::Male } else { Gender::Female },
        birth_year: 1,
        age,
        alive: true,
        appearance: genesis_sim::CharacterAppearance {
            skin_tone_idx,
            hair_color_idx: (id % 8) as u8,
            hair_style_idx: (id % 4) as u8,
            tunic_color_idx,
        },
        home_town: TownId::new(0),
        visited_towns: Default::default(),
        tile: (0, 0),
        prev_tile: (0, 0),
        walk_target: None,
        walk_path: Vec::new(),
        carrying: match id {
            5 => CarryKind::Timber,
            6 => CarryKind::Grain,
            7 => CarryKind::Scroll,
            8 => CarryKind::Stone,
            9 => CarryKind::Torch,
            _ => CarryKind::None,
        },
        vis: Default::default(),
        culture_id: genesis_sim::CultureId::new(0),
        faith_id: None,
        role,
        occupation_locked: false,
            workplace: None,
        daily_order: genesis_sim::DailyOrder::WorkFocus,
        activity: ActivityMode::InTown {
            task: genesis_sim::TownTask::Governing,
        },
        health: 100,
        hunger: 100,
        thirst: 100,
        energy: 100,
        company: 75,
        stress: 10,
        mind: Default::default(),
        traits: Vec::new(),
        coping_traits: Vec::new(),
        skills: Default::default(),
        wealth: 100,
        prestige: 50,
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
        is_knight,
        traitor_revocation_cause: false,
        exiled_from: None,
        child_of_prophecy: id == 0,
        blessed_until_year: None,
        plague_immune: Default::default(),
        bloodline: None,
        relations: Default::default(),
        opinion_modifiers: Default::default(),
        claims: Vec::new(),
        owned_properties: Vec::new(),
        home_property: None,
        artifacts: Vec::new(),
        life_path: None,
        ambition: None,
        ambition_progress: 0,
        memories: Vec::new(),
        epitaph: None,
        cooldowns: Default::default(),
        memory_bank: None,
        conqueror_until_year: None,
        immune_strains_mask: 0,
    }
}

// ============================================================================
// Internal Helper Passes (Connectivity, Overlays, Lighting, Weather, Primitives)
// ============================================================================

fn road_cardinal_mask(world: &SimWorld, x: u16, y: u16) -> u8 {
    let mut m = 0u8;
    let has = |nx: i32, ny: i32| -> bool {
        world.in_bounds(nx, ny) && world.tile(nx as u16, ny as u16).road != RoadTier::None
    };
    if has(x as i32, y as i32 - 1) { m |= MASK_N; }
    if has(x as i32 + 1, y as i32) { m |= MASK_E; }
    if has(x as i32, y as i32 + 1) { m |= MASK_S; }
    if has(x as i32 - 1, y as i32) { m |= MASK_W; }
    m
}

fn wall_cardinal_mask(world: &SimWorld, x: u16, y: u16) -> u8 {
    let mut m = 0u8;
    let has = |nx: i32, ny: i32| -> bool {
        world.in_bounds(nx, ny) && world.tile(nx as u16, ny as u16).wall != WallKind::None
    };
    if has(x as i32, y as i32 - 1) { m |= MASK_N; }
    if has(x as i32 + 1, y as i32) { m |= MASK_E; }
    if has(x as i32, y as i32 + 1) { m |= MASK_S; }
    if has(x as i32 - 1, y as i32) { m |= MASK_W; }
    m
}

fn is_bridge_vertical(world: &SimWorld, x: u16, y: u16) -> bool {
    let n_land = y > 0 && !world.tile(x, y - 1).terrain.is_water();
    let s_land = y + 1 < world.height && !world.tile(x, y + 1).terrain.is_water();
    let w_water = x > 0 && world.tile(x - 1, y).terrain.is_water();
    let e_water = x + 1 < world.width && world.tile(x + 1, y).terrain.is_water();
    (n_land || s_land) && (w_water || e_water)
}

fn find_adjacent_water_tile(world: &SimWorld, x: u16, y: u16) -> Option<(u16, u16)> {
    if world.tile(x, y).terrain.is_water() {
        return Some((x, y));
    }
    for (dx, dy) in [(0, 1), (1, 0), (0, -1), (-1, 0), (1, 1), (-1, 1), (1, -1), (-1, -1)] {
        let nx = x as i32 + dx;
        let ny = y as i32 + dy;
        if world.in_bounds(nx, ny) && world.tile(nx as u16, ny as u16).terrain.is_water() {
            return Some((nx as u16, ny as u16));
        }
    }
    None
}

/// Shared exact RGB ramp for Trade / Economy prosperity heat (used by Main Map, Minimap, and HUD Legend!).
pub fn economy_heat_rgb(econ_score: u8) -> [u8; 3] {
    match econ_score {
        0..=19 => [210, 56, 60],   // Ruined crimson
        20..=34 => [232, 98, 64],  // Crisis orange-red
        35..=49 => [234, 174, 72], // Struggling amber
        50..=69 => [94, 186, 176], // Steady teal
        70..=84 => [96, 214, 126], // Prosperous emerald
        _ => [246, 218, 86],       // Booming radiant gold
    }
}

/// Shared exact RGB ramp for Unrest & Plague heat (used by Main Map, Minimap, and HUD Legend!).
pub fn unrest_heat_rgb(unrest: u8, has_plague: bool) -> [u8; 3] {
    unrest_heat_rgb_ext(unrest, unrest >= 65, has_plague)
}

#[inline]
fn unrest_heat_rgb_ext(unrest: u8, in_crisis: bool, has_plague: bool) -> [u8; 3] {
    if has_plague {
        return [168, 92, 224]; // Plague violet-purple alert
    }
    if in_crisis || unrest >= 65 {
        return [238, 64, 68]; // Riot / Siege / Revolt crimson
    }
    if unrest >= 35 {
        return [242, 168, 66]; // Elevated unrest amber
    }
    [82, 168, 122] // Calm peace green
}

#[allow(clippy::too_many_arguments)]
fn draw_cultural_banner(
    buf: &mut RgbaBuffer,
    bx: i32,
    by: i32,
    pole_h: i32,
    bw: i32,
    bh: i32,
    shape: BannerShape,
    primary: [u8; 3],
    accent: [u8; 3],
    border: [u8; 4],
) {
    buf.fill_rect_blend(bx, by, 1, pole_h, OUTLINE_DARK);
    let p_rgba = rgb_to_rgba(primary, 255);
    let a_rgba = rgb_to_rgba(accent, 255);
    match shape {
        BannerShape::Pennant => {
            // Tapered triangular pennant
            for c in 0..bw {
                let h = ((bh * (bw - c)) / bw.max(1)).max(1);
                let y_off = (bh - h) / 2;
                buf.fill_rect_blend(bx + 1 + c, by + y_off, 1, h, p_rgba);
            }
            buf.fill_rect_blend(bx + 1, by + bh / 2, (bw / 2).max(2), 1, a_rgba);
        }
        BannerShape::Swallowtail => {
            // Forked swallowtail banner
            buf.fill_rect_blend(bx + 1, by, (bw - 2).max(2), bh, p_rgba);
            buf.fill_rect_blend(bx + bw - 1, by, 2, (bh / 3).max(1), p_rgba);
            buf.fill_rect_blend(bx + bw - 1, by + bh - (bh / 3).max(1), 2, (bh / 3).max(1), p_rgba);
            buf.fill_rect_blend(bx + 2, by + bh / 2, (bw / 2).max(2), 1, a_rgba);
        }
        BannerShape::SquareStandard => {
            // Heraldic square standard with bordered accent trim
            buf.fill_rect_blend(bx + 1, by, bw, bh, p_rgba);
            buf.stroke_rect_blend(bx + 1, by, bw, bh, border);
            buf.fill_rect_blend(bx + 2, by + 1, (bw - 2).max(1), 1, a_rgba);
        }
        BannerShape::Gonfalon => {
            // Vertical hanging gonfalon with twin tails
            let gw = (bw * 2 / 3).max(3);
            let gh = (bh + 2).max(4);
            buf.fill_rect_blend(bx + 1, by, gw, gh, p_rgba);
            buf.fill_rect_blend(bx + 1, by + gh, 1, 2, a_rgba);
            buf.fill_rect_blend(bx + gw, by + gh, 1, 2, a_rgba);
            buf.stroke_rect_blend(bx + 1, by, gw, gh, border);
        }
        BannerShape::Horsetail => {
            // Steppe horsetail standard tuft + iron crossbar
            buf.fill_rect_blend(bx - 1, by, 3, 1, a_rgba);
            buf.fill_rect_blend(bx + 1, by + 1, 2, (bh + 1).max(3), rgb_to_rgba([224, 212, 188], 255));
            buf.fill_rect_blend(bx + 2, by + 2, 2, (bh + 1).max(3), p_rgba);
        }
    }
}

fn minimap_terrain_rgb(kind: TerrainKind, pal: &SeasonPalette) -> [u8; 3] {
    match kind {
        TerrainKind::DeepOcean => pal.deep_ocean,
        TerrainKind::ShallowWater => pal.shallow_water,
        TerrainKind::River => pal.river_water,
        TerrainKind::Lake => pal.lake_water,
        TerrainKind::BeachSand => pal.beach_sand,
        TerrainKind::Plains => pal.plains_base,
        TerrainKind::FertileFloodplain => pal.floodplain_base,
        TerrainKind::Forest => pal.canopy_mid,
        TerrainKind::DenseDeepwoods => pal.canopy_dark,
        TerrainKind::Hills => pal.hills_ground,
        TerrainKind::Mountain => pal.snow_cap,
        TerrainKind::MountainPass => [206, 180, 132],
        TerrainKind::Marsh => pal.marsh_base,
        TerrainKind::Steppe => pal.steppe_base,
        TerrainKind::Desert => pal.desert_base,
        TerrainKind::Oasis => pal.oasis_water,
        TerrainKind::Tundra => pal.tundra_base,
        TerrainKind::SaltFlat => pal.salt_base,
        TerrainKind::Jungle => [26, 98, 46],
        TerrainKind::Savanna => [194, 162, 78],
        TerrainKind::Taiga => [44, 84, 74],
        TerrainKind::SnowPeak => [244, 248, 254],
    }
}

fn draw_trade_routes_overlay(
    buf: &mut RgbaBuffer,
    world: &SimWorld,
    cam: &CameraView,
    out_w: u32,
    out_h: u32,
    anim_time: f32,
) {
    let tile_px = 16.0 * cam.zoom.clamp(0.02, 4.5);
    let half_w = out_w as f32 * 0.5;
    let half_h = out_h as f32 * 0.5;
    let to_screen = |tx: u16, ty: u16| -> (i32, i32) {
        (
            ((tx as f32 + 0.5 - cam.center_x) * tile_px + half_w).round() as i32,
            ((ty as f32 + 0.5 - cam.center_y) * tile_px + half_h).round() as i32,
        )
    };
    let dash_phase = (anim_time * 18.0) as i32;

    // 1. Cached land & sea trade routes
    for path in world.topology.route_cache.land_routes.values() {
        draw_polyline_with_arrows(buf, path, &to_screen, [248, 210, 84, 215], dash_phase);
    }
    for path in world.topology.route_cache.sea_routes.values() {
        draw_polyline_with_arrows(buf, path, &to_screen, [112, 232, 250, 215], dash_phase);
    }

    // 2. Active trade partner direct links (ensures visible routes even before cache populates)
    for town in &world.towns {
        if !town.alive {
            continue;
        }
        let (x0, y0) = to_screen(town.center.0, town.center.1);
        for &partner_id in &town.trade_partners {
            if partner_id.0 <= town.id.0 {
                continue;
            }
            if let Some(other) = world.town(partner_id) {
                if !other.alive {
                    continue;
                }
                let (x1, y1) = to_screen(other.center.0, other.center.1);
                let col = if town.landmass_id == other.landmass_id {
                    [248, 210, 84, 195]
                } else {
                    [112, 232, 250, 195]
                };
                draw_dashed_arrow_segment(buf, x0, y0, x1, y1, col, dash_phase);
            }
        }
    }

    // 3. Active Caravans & Trade Cogs live arrows
    for car in &world.caravans {
        if !car.active {
            continue;
        }
        if let Some(dst) = world.town(if car.returning { car.origin_town } else { car.target_town }) {
            let (x0, y0) = to_screen(car.tile.0, car.tile.1);
            let (x1, y1) = to_screen(dst.center.0, dst.center.1);
            draw_dashed_arrow_segment(buf, x0, y0, x1, y1, [255, 226, 98, 230], dash_phase);
        }
    }
    for ship in &world.ships {
        if !ship.active || ship.kind != ShipKind::TradeCog {
            continue;
        }
        if let Some(dst_id) = ship.target_town {
            if let Some(dst) = world.town(dst_id) {
                let (x0, y0) = to_screen(ship.tile.0, ship.tile.1);
                let (x1, y1) = to_screen(dst.center.0, dst.center.1);
                draw_dashed_arrow_segment(buf, x0, y0, x1, y1, [124, 240, 255, 230], dash_phase);
            }
        }
    }
}

fn draw_polyline_with_arrows<F: Fn(u16, u16) -> (i32, i32)>(
    buf: &mut RgbaBuffer,
    path: &[(u16, u16)],
    to_screen: &F,
    rgba: [u8; 4],
    dash_phase: i32,
) {
    if path.len() < 2 {
        return;
    }
    for w in path.windows(2) {
        let (x0, y0) = to_screen(w[0].0, w[0].1);
        let (x1, y1) = to_screen(w[1].0, w[1].1);
        draw_dashed_arrow_segment(buf, x0, y0, x1, y1, rgba, dash_phase);
    }
}

fn draw_dashed_arrow_segment(
    buf: &mut RgbaBuffer,
    x0: i32,
    y0: i32,
    x1: i32,
    y1: i32,
    rgba: [u8; 4],
    dash_phase: i32,
) {
    let dx = (x1 - x0) as f32;
    let dy = (y1 - y0) as f32;
    let dist = (dx * dx + dy * dy).sqrt();
    if dist < 2.0 || dist > 4000.0 {
        return;
    }
    // Coarse viewport reject
    let w = buf.width as i32;
    let h = buf.height as i32;
    if (x0 < -16 && x1 < -16) || (x0 > w + 16 && x1 > w + 16) || (y0 < -16 && y1 < -16) || (y0 > h + 16 && y1 > h + 16) {
        return;
    }
    let steps = dist.ceil() as i32;
    let ux = dx / dist;
    let uy = dy / dist;
    for i in 0..=steps {
        if ((i - dash_phase).rem_euclid(10)) < 6 {
            let px = (x0 as f32 + ux * i as f32).round() as i32;
            let py = (y0 as f32 + uy * i as f32).round() as i32;
            buf.fill_rect_blend(px - 1, py - 1, 3, 3, rgba);
        }
    }
    // Draw crisp directional chevron arrowhead at midpoint
    if dist >= 18.0 {
        let mx = (x0 + x1) as f32 * 0.5;
        let my = (y0 + y1) as f32 * 0.5;
        let px_n = -uy;
        let py_n = ux;
        for s in 1..=4 {
            let sf = s as f32;
            let ax = (mx - ux * sf + px_n * sf * 0.85).round() as i32;
            let ay = (my - uy * sf + py_n * sf * 0.85).round() as i32;
            let bx = (mx - ux * sf - px_n * sf * 0.85).round() as i32;
            let by = (my - uy * sf - py_n * sf * 0.85).round() as i32;
            buf.fill_rect_blend(ax, ay, 2, 2, rgba);
            buf.fill_rect_blend(bx, by, 2, 2, rgba);
        }
    }
}

fn draw_strategic_town_shield(buf: &mut RgbaBuffer, cx: i32, cy: i32, rgb: [u8; 3], in_crisis: bool) {
    buf.fill_rect_blend(cx - 5, cy - 5, 11, 10, OUTLINE_DARK);
    buf.fill_rect_blend(cx - 4, cy - 4, 9, 8, rgb_to_rgba(rgb, 255));
    buf.fill_rect_blend(cx - 3, cy + 4, 7, 2, rgb_to_rgba(rgb, 255));
    buf.fill_rect_blend(cx - 1, cy + 6, 3, 1, OUTLINE_DARK);
    // Gold crown rim or crimson siege alert dot
    let top_col = if in_crisis { [248, 62, 62, 255] } else { [248, 214, 82, 255] };
    buf.fill_rect_blend(cx - 4, cy - 5, 9, 2, top_col);
}

fn draw_strategic_army_token(buf: &mut RgbaBuffer, cx: i32, cy: i32, rgb: [u8; 3]) {
    buf.fill_rect_blend(cx - 4, cy - 4, 9, 9, OUTLINE_DARK);
    buf.fill_rect_blend(cx - 3, cy - 3, 7, 7, rgb_to_rgba(rgb, 255));
    // Crisp tiny crossed-swords white pip
    buf.blend_pixel_i32(cx - 1, cy - 1, [250, 250, 255, 255]);
    buf.blend_pixel_i32(cx + 1, cy - 1, [250, 250, 255, 255]);
    buf.blend_pixel_i32(cx, cy, [250, 250, 255, 255]);
    buf.blend_pixel_i32(cx - 1, cy + 1, [250, 250, 255, 255]);
    buf.blend_pixel_i32(cx + 1, cy + 1, [250, 250, 255, 255]);
}

fn draw_holy_star(buf: &mut RgbaBuffer, cx: i32, cy: i32, is_heresy: bool) {
    let col = if is_heresy { [252, 92, 114, 255] } else { [255, 224, 92, 255] };
    buf.fill_rect_blend(cx - 1, cy - 4, 3, 9, OUTLINE_DARK);
    buf.fill_rect_blend(cx - 4, cy - 1, 9, 3, OUTLINE_DARK);
    buf.fill_rect_blend(cx, cy - 3, 1, 7, col);
    buf.fill_rect_blend(cx - 3, cy, 7, 1, col);
    buf.fill_rect_blend(cx - 1, cy - 1, 3, 3, [255, 248, 198, 255]);
}

/// Resolves sweeping contiguous tile ownership: prefers `world.territory_owner` BFS grid,
/// falls back to `tile.owner_town`, and gracefully falls back to nearest town radius on legacy worlds.
#[inline]
fn resolve_tile_owner(
    world: &SimWorld,
    tx: u16,
    ty: u16,
    has_territory_grid: bool,
    fallback_towns: &[(TownId, i32, i32)],
) -> Option<TownId> {
    if has_territory_grid {
        let idx = world.tile_idx(tx, ty);
        if let Some(tid) = world.territory_owner[idx] {
            return Some(tid);
        }
    }
    let tile = world.tile(tx, ty);
    if let Some(tid) = tile.owner_town {
        return Some(tid);
    }
    if !has_territory_grid && !tile.terrain.is_water() && tile.terrain != TerrainKind::Mountain {
        let mut best: Option<(TownId, i32)> = None;
        for &(tid, cx, cy) in fallback_towns {
            let dx = tx as i32 - cx;
            let dy = ty as i32 - cy;
            let d2 = dx * dx + dy * dy;
            if d2 <= 14 * 14 && best.is_none_or(|(_, bd)| d2 < bd) {
                best = Some((tid, d2));
            }
        }
        return best.map(|(tid, _)| tid);
    }
    None
}

/// Softly pulsing golden `[PRAYER]` beacon over towns with unanswered mortal petitions.
fn draw_prayer_beacon(buf: &mut RgbaBuffer, cx: i32, cy: i32, zoom: f32, anim_time: f32) {
    let bob = ((anim_time * 3.5).sin() * 2.5 * zoom.min(2.0)).round() as i32;
    let py = cy + bob;
    let r = (5.0 * zoom.clamp(0.7, 2.0)).round() as i32;
    buf.stroke_rect_blend(cx - r - 1, py - r - 1, r * 2 + 2, r * 2 + 2, [255, 224, 102, 130]);
    buf.fill_rect_blend(cx - r, py - r, r * 2, r * 2, [27, 32, 45, 235]);
    buf.stroke_rect_blend(cx - r, py - r, r * 2, r * 2, [246, 206, 78, 255]);
    buf.fill_rect_blend(cx - 1, py - (r - 2).max(1), 2, ((r - 2).max(1)) * 2, [255, 236, 134, 255]);
    buf.fill_rect_blend(cx - (r - 2).max(1), py - 1, ((r - 2).max(1)) * 2, 2, [255, 236, 134, 255]);
}

/// Renders all 10 live street-level `VisualScene` FX cleanly in world space!
#[allow(clippy::too_many_arguments)]
fn draw_visual_scene_fx(
    buf: &mut RgbaBuffer,
    sprites: &SpriteAtlas,
    scene: &VisualScene,
    cam: &CameraView,
    tile_px: f32,
    zoom: f32,
    anim_time: f32,
    lights: &mut Vec<LightEmitter>,
) {
    let half_w = buf.width as f32 * 0.5;
    let half_h = buf.height as f32 * 0.5;
    let to_screen = |t: (u16, u16)| -> (i32, i32) {
        (
            ((t.0 as f32 + 0.5 - cam.center_x) * tile_px + half_w).round() as i32,
            ((t.1 as f32 + 0.5 - cam.center_y) * tile_px + half_h).round() as i32,
        )
    };
    let (cx, cy) = to_screen(scene.tile);
    let s = zoom.clamp(0.6, 2.8);
    let phase = anim_time * 6.0 + (scene.tile.0 as f32 * 0.7);
    let realm_rgb = palette_color(scene.realm_color);

    match scene.kind {
        VisualSceneKind::FieldClash => {
            // Pulsing battle ring (clearly visible on both land AND sea tiles for naval clashes!)
            let pulse_r = ((8.5 + (phase * 0.8).sin().abs() * 3.0) * s).round() as i32;
            buf.stroke_rect_blend(cx - pulse_r, cy - pulse_r, pulse_r * 2, pulse_r * 2, [248, 86, 72, 210]);
            buf.stroke_rect_blend(cx - pulse_r + 1, cy - pulse_r + 1, pulse_r * 2 - 2, pulse_r * 2 - 2, [255, 224, 96, 175]);

            let puff_r = (6.0 * s).round() as i32;
            let dx = (phase.sin() * 3.0 * s).round() as i32;
            buf.fill_rect_blend(cx - puff_r + dx, cy - 2, puff_r, puff_r / 2 + 2, [196, 184, 158, 135]);
            buf.fill_rect_blend(cx - dx, cy - puff_r / 2, puff_r, puff_r / 2 + 2, [168, 158, 138, 125]);
            // Bright clash sparks
            for k in 0..6 {
                let ang = phase + (k as f32) * 1.047;
                let spx = cx + (ang.cos() * 7.5 * s).round() as i32;
                let spy = cy + (ang.sin() * 6.0 * s).round() as i32;
                buf.fill_rect_blend(spx, spy, 2, 2, [255, 234, 122, 245]);
            }
            // Bold crossed golden-steel swords emblem above the clash
            let by = cy - (11.0 * s).round() as i32;
            buf.fill_rect_blend(cx - 7, by - 6, 15, 13, [27, 32, 45, 235]);
            buf.stroke_rect_blend(cx - 7, by - 6, 15, 13, [246, 198, 76, 255]);
            for i in -4..=4 {
                buf.fill_rect_blend(cx + i, by + i, 2, 2, [242, 246, 255, 255]);
                buf.fill_rect_blend(cx + i, by - i, 2, 2, [242, 246, 255, 255]);
            }
            // Golden hilts
            buf.fill_rect_blend(cx - 5, by + 3, 3, 2, [248, 206, 72, 255]);
            buf.fill_rect_blend(cx + 3, by + 3, 3, 2, [248, 206, 72, 255]);
        }
        VisualSceneKind::SiegeAssault => {
            let sx0 = cx - (tile_px * 0.5).round() as i32;
            let sy0 = cy - (tile_px * 0.5).round() as i32;
            let sz = tile_px.round().max(1.0) as i32;
            buf.blit_sprite_exact(&sprites.tent_mercenary, sx0, sy0, sz, sz);
            buf.fill_rect_blend(cx, sy0 - 2, (5.0 * s).round() as i32, 3, rgb_to_rgba(realm_rgb, 255));
            let target = scene
                .secondary_tile
                .unwrap_or((scene.tile.0.saturating_add(2), scene.tile.1));
            let (tx, ty) = to_screen(target);
            for k in 0..3 {
                let u = ((anim_time * 1.1 + k as f32 * 0.33) % 1.0).clamp(0.0, 1.0);
                let ax = (cx as f32 + (tx - cx) as f32 * u).round() as i32;
                let arc_h = (18.0 * s) * (4.0 * u * (1.0 - u));
                let ay = (cy as f32 + (ty - cy) as f32 * u - arc_h).round() as i32;
                buf.fill_rect_blend(ax - 1, ay - 1, 3, 3, [255, 232, 128, 240]);
            }
        }
        VisualSceneKind::RiotMob | VisualSceneKind::RiotCrackdown => {
            let is_crackdown = scene.kind == VisualSceneKind::RiotCrackdown;
            let by = cy - (9.0 * s).round() as i32;
            let flick = ((phase * 2.0).sin() * 2.0).round() as i32;
            buf.fill_rect_blend(cx - 5, by - 5, 11, 10, [34, 22, 24, 220]);
            buf.stroke_rect_blend(cx - 5, by - 5, 11, 10, [250, 128, 48, 255]);
            buf.fill_rect_blend(cx - 2, by - 2 + flick / 2, 5, 5, [246, 98, 36, 255]);
            buf.fill_rect_blend(cx - 1, by - 3 + flick / 2, 3, 3, [255, 226, 92, 255]);
            for k in 0..3 {
                let spx = cx + (((phase + k as f32 * 2.1).cos() * 7.0 * s).round() as i32);
                let spy = cy - ((anim_time * 24.0 + k as f32 * 7.0) as i32 % (12.0 * s).round().max(4.0) as i32);
                buf.fill_rect_blend(spx, spy, 2, 2, [255, 178, 62, 235]);
            }
            if is_crackdown {
                buf.fill_rect_blend(cx + 4, by - 3, 5, 6, [186, 198, 216, 255]);
                buf.stroke_rect_blend(cx + 4, by - 3, 5, 6, OUTLINE_DARK);
            }
            lights.push(LightEmitter {
                sx: cx,
                sy: cy,
                radius_px: tile_px * 2.5,
                rgb: [255, 128, 44],
                intensity: 0.78,
            });
        }
        VisualSceneKind::TavernFaction => {
            let by = cy - (11.0 * s).round() as i32;
            buf.fill_rect_blend(cx - 6, by - 4, 13, 8, [54, 34, 78, 235]);
            buf.stroke_rect_blend(cx - 6, by - 4, 13, 8, [238, 194, 78, 255]);
            buf.fill_rect_blend(cx - 1, by + 4, 3, 2, [54, 34, 78, 235]);
            buf.fill_rect_blend(cx - 4, by - 1, 2, 2, [242, 206, 92, 255]);
            buf.fill_rect_blend(cx - 1, by - 1, 2, 2, [214, 148, 248, 255]);
            buf.fill_rect_blend(cx + 2, by - 1, 2, 2, [242, 206, 92, 255]);
        }
        VisualSceneKind::HonorDuel => {
            let by = cy - (10.0 * s).round() as i32;
            buf.fill_rect_blend(cx - 5, by - 4, 11, 9, [27, 32, 45, 230]);
            buf.stroke_rect_blend(cx - 5, by - 4, 11, 9, [246, 208, 82, 255]);
            for i in -3..=3 {
                buf.blend_pixel_i32(cx + i, by + i / 2, [236, 244, 255, 255]);
                buf.blend_pixel_i32(cx + i, by - i / 2, [252, 222, 108, 255]);
            }
        }
        VisualSceneKind::PublicExile => {
            let by = cy - (10.0 * s).round() as i32;
            buf.fill_rect_blend(cx - 6, by - 4, 13, 8, [44, 22, 26, 230]);
            buf.stroke_rect_blend(cx - 6, by - 4, 13, 8, [238, 82, 82, 255]);
            buf.fill_rect_blend(cx - 4, by - 1, 7, 2, [248, 128, 118, 255]);
            buf.fill_rect_blend(cx + 2, by - 2, 2, 4, [248, 128, 118, 255]);
        }
        VisualSceneKind::Coronation => {
            let bob = (phase.sin() * 2.0).round() as i32;
            let by = cy - (12.0 * s).round() as i32 + bob;
            buf.fill_rect_blend(cx - 5, by, 11, 4, [242, 198, 66, 255]);
            buf.fill_rect_blend(cx - 5, by - 3, 2, 3, [255, 232, 118, 255]);
            buf.fill_rect_blend(cx - 1, by - 4, 3, 4, [255, 242, 152, 255]);
            buf.fill_rect_blend(cx + 4, by - 3, 2, 3, [255, 232, 118, 255]);
            buf.stroke_rect_blend(cx - 6, by - 4, 13, 9, [255, 236, 134, 120]);
            lights.push(LightEmitter {
                sx: cx,
                sy: by,
                radius_px: tile_px * 2.2,
                rgb: [255, 224, 96],
                intensity: 0.65,
            });
        }
        VisualSceneKind::StateFuneral => {
            let by = cy - (11.0 * s).round() as i32;
            buf.fill_rect_blend(cx - 4, by - 5, 9, 10, [26, 28, 38, 240]);
            buf.stroke_rect_blend(cx - 4, by - 5, 9, 10, [196, 204, 218, 255]);
            buf.fill_rect_blend(cx - 1, by - 1, 3, 5, [224, 228, 236, 255]);
            buf.fill_rect_blend(cx, by - 3, 1, 2, [255, 224, 118, 255]);
        }
        VisualSceneKind::MiracleRing => {
            let t = (anim_time * 1.2) % 1.0;
            for ring in 0..2 {
                let u = (t + ring as f32 * 0.5) % 1.0;
                let r = ((0.4 + u * 2.1) * tile_px).round() as i32;
                let alpha = ((1.0 - u) * 230.0) as u8;
                let col = if ring == 0 {
                    [255, 228, 106, alpha]
                } else {
                    [138, 234, 255, alpha]
                };
                draw_circle_outline_blend(buf, cx, cy, r.max(2), col);
                draw_circle_outline_blend(buf, cx, cy, (r - 1).max(1), col);
            }
            lights.push(LightEmitter {
                sx: cx,
                sy: cy,
                radius_px: tile_px * 3.0,
                rgb: [255, 232, 134],
                intensity: 0.82,
            });
        }
    }
}

fn draw_circle_outline_blend(buf: &mut RgbaBuffer, cx: i32, cy: i32, r: i32, rgba: [u8; 4]) {
    let steps = (r * 6).clamp(16, 160);
    for i in 0..steps {
        let ang = (i as f32 / steps as f32) * std::f32::consts::TAU;
        let x = cx + (ang.cos() * r as f32).round() as i32;
        let y = cy + (ang.sin() * r as f32).round() as i32;
        buf.blend_pixel_i32(x, y, rgba);
    }
}

fn draw_highlight_ring(
    buf: &mut RgbaBuffer,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    inner: [u8; 4],
    outer: [u8; 4],
) {
    buf.stroke_rect_blend(x - 1, y - 1, w + 2, h + 2, outer);
    buf.stroke_rect_blend(x, y, w, h, inner);
}

fn draw_corner_brackets(buf: &mut RgbaBuffer, x: i32, y: i32, w: i32, h: i32, rgba: [u8; 4]) {
    let arm = (w / 4).clamp(3, 8);
    // Top-left
    buf.fill_rect_blend(x, y, arm, 2, rgba);
    buf.fill_rect_blend(x, y, 2, arm, rgba);
    // Top-right
    buf.fill_rect_blend(x + w - arm, y, arm, 2, rgba);
    buf.fill_rect_blend(x + w - 2, y, 2, arm, rgba);
    // Bottom-left
    buf.fill_rect_blend(x, y + h - 2, arm, 2, rgba);
    buf.fill_rect_blend(x, y + h - arm, 2, arm, rgba);
    // Bottom-right
    buf.fill_rect_blend(x + w - arm, y + h - 2, arm, 2, rgba);
    buf.fill_rect_blend(x + w - 2, y + h - arm, 2, arm, rgba);
}

#[allow(clippy::too_many_arguments)]
fn apply_fog_of_war(
    buf: &mut RgbaBuffer,
    world: &SimWorld,
    town_id: TownId,
    cam: &CameraView,
    min_tx: i32,
    max_tx: i32,
    min_ty: i32,
    max_ty: i32,
    tile_px: f32,
) {
    let Some(town) = world.town(town_id) else {
        return;
    };
    let half_w = buf.width as f32 * 0.5;
    let half_h = buf.height as f32 * 0.5;
    // Collect visible centers (own town + known towns)
    let mut centers: Vec<(i32, i32)> = Vec::with_capacity(town.known_towns.len() + 1);
    centers.push((town.center.0 as i32, town.center.1 as i32));
    for &kid in &town.known_towns {
        if let Some(kt) = world.town(kid) {
            if kt.alive {
                centers.push((kt.center.0 as i32, kt.center.1 as i32));
            }
        }
    }
    let vis_r2 = 22 * 22;
    for ty in min_ty..max_ty {
        let sy0 = ((ty as f32 - cam.center_y) * tile_px + half_h).floor() as i32;
        let sy1 = (((ty + 1) as f32 - cam.center_y) * tile_px + half_h).floor() as i32;
        for tx in min_tx..max_tx {
            let visible = centers.iter().any(|&(cx, cy)| {
                let dx = tx - cx;
                let dy = ty - cy;
                dx * dx + dy * dy <= vis_r2
            });
            if !visible {
                let sx0 = ((tx as f32 - cam.center_x) * tile_px + half_w).floor() as i32;
                let sx1 = (((tx + 1) as f32 - cam.center_x) * tile_px + half_w).floor() as i32;
                buf.fill_rect_blend(sx0, sy0, (sx1 - sx0).max(1), (sy1 - sy0).max(1), [18, 22, 34, 140]);
            }
        }
    }
}

fn apply_ambient_tint(buf: &mut RgbaBuffer, ambient: [f32; 3]) {
    if (ambient[0] - 1.0).abs() < 0.005
        && (ambient[1] - 1.0).abs() < 0.005
        && (ambient[2] - 1.0).abs() < 0.005
    {
        return;
    }
    let mr = (ambient[0] * 256.0).round() as u32;
    let mg = (ambient[1] * 256.0).round() as u32;
    let mb = (ambient[2] * 256.0).round() as u32;
    for px in buf.pixels.as_chunks_mut::<4>().0 {
        px[0] = ((px[0] as u32 * mr) >> 8).min(255) as u8;
        px[1] = ((px[1] as u32 * mg) >> 8).min(255) as u8;
        px[2] = ((px[2] as u32 * mb) >> 8).min(255) as u8;
    }
}

/// Accumulates all lights using per-pixel channel-wise maximum so dense cities
/// with 40+ overlapping lanterns never blow out to pure white-yellow, then
/// applies a single gentle screen-like soft-cap blend scaled by `phase_scale`.
fn apply_lights_capped(buf: &mut RgbaBuffer, lights: &[LightEmitter], phase_scale: f32) {
    let w = buf.width as usize;
    let h = buf.height as usize;
    if w == 0 || h == 0 || phase_scale <= 0.01 {
        return;
    }
    let needed = w * h * 3;
    LIGHT_SCRATCH.with(|cell| {
        let mut light_buf = cell.borrow_mut();
        if light_buf.len() < needed {
            light_buf.resize(needed, 0);
        } else {
            light_buf[..needed].fill(0);
        }
        let light_buf = &mut light_buf[..needed];
    for light in lights {
        let r = light.radius_px.ceil() as i32;
        if r <= 1 {
            continue;
        }
        let x0 = (light.sx - r).max(0);
        let y0 = (light.sy - r).max(0);
        let x1 = (light.sx + r).min(w as i32 - 1);
        let y1 = (light.sy + r).min(h as i32 - 1);
        if x0 > x1 || y0 > y1 {
            continue;
        }

        let inv_r2 = 1.0 / (light.radius_px * light.radius_px).max(1.0);
        let scale = (light.intensity * phase_scale * 0.42).clamp(0.0, 0.72);
        let lr = light.rgb[0] as f32 * scale;
        let lg = light.rgb[1] as f32 * scale;
        let lb = light.rgb[2] as f32 * scale;

        for y in y0..=y1 {
            let dy = (y - light.sy) as f32;
            let dy2 = dy * dy;
            let row_off = (y as usize) * w;
            for x in x0..=x1 {
                let dx = (x - light.sx) as f32;
                let norm = (dx * dx + dy2) * inv_r2;
                if norm >= 1.0 {
                    continue;
                }
                let falloff = (1.0 - norm) * (1.0 - norm);
                let lidx = (row_off + x as usize) * 3;
                let ar = (lr * falloff) as u8;
                let ag = (lg * falloff) as u8;
                let ab = (lb * falloff) as u8;
                if ar > light_buf[lidx] {
                    light_buf[lidx] = ar;
                }
                if ag > light_buf[lidx + 1] {
                    light_buf[lidx + 1] = ag;
                }
                if ab > light_buf[lidx + 2] {
                    light_buf[lidx + 2] = ab;
                }
            }
        }
    }

    for (lpx, px) in light_buf
        .as_chunks::<3>()
        .0
        .iter()
        .zip(buf.pixels.as_chunks_mut::<4>().0.iter_mut())
    {
        if (lpx[0] | lpx[1] | lpx[2]) == 0 {
            continue;
        }
        // Soft screen-like blend: dst + ((255 - dst) * add_ratio)
        px[0] = (px[0] as u32 + ((255 - px[0] as u32) * lpx[0] as u32) / 255).min(255) as u8;
        px[1] = (px[1] as u32 + ((255 - px[1] as u32) * lpx[1] as u32) / 255).min(255) as u8;
        px[2] = (px[2] as u32 + ((255 - px[2] as u32) * lpx[2] as u32) / 255).min(255) as u8;
    }
    });
}

fn apply_additive_light(buf: &mut RgbaBuffer, light: &LightEmitter) {
    let r = light.radius_px.ceil() as i32;
    if r <= 1 {
        return;
    }
    let x0 = (light.sx - r).max(0);
    let y0 = (light.sy - r).max(0);
    let x1 = (light.sx + r).min(buf.width as i32 - 1);
    let y1 = (light.sy + r).min(buf.height as i32 - 1);
    if x0 > x1 || y0 > y1 {
        return;
    }

    let inv_r2 = 1.0 / (light.radius_px * light.radius_px).max(1.0);
    let scale = (light.intensity * 0.34).clamp(0.0, 0.55);
    let lr = light.rgb[0] as f32 * scale;
    let lg = light.rgb[1] as f32 * scale;
    let lb = light.rgb[2] as f32 * scale;
    let w = buf.width as usize;

    for y in y0..=y1 {
        let dy = (y - light.sy) as f32;
        let dy2 = dy * dy;
        let row_off = (y as usize) * w;
        for x in x0..=x1 {
            let dx = (x - light.sx) as f32;
            let norm = (dx * dx + dy2) * inv_r2;
            if norm >= 1.0 {
                continue;
            }
            let falloff = (1.0 - norm) * (1.0 - norm);
            let idx = (row_off + x as usize) * 4;
            let ar = (lr * falloff) as u32;
            let ag = (lg * falloff) as u32;
            let ab = (lb * falloff) as u32;
            buf.pixels[idx] =
                (buf.pixels[idx] as u32 + ((255 - buf.pixels[idx] as u32) * ar) / 255).min(255) as u8;
            buf.pixels[idx + 1] = (buf.pixels[idx + 1] as u32
                + ((255 - buf.pixels[idx + 1] as u32) * ag) / 255)
                .min(255) as u8;
            buf.pixels[idx + 2] = (buf.pixels[idx + 2] as u32
                + ((255 - buf.pixels[idx + 2] as u32) * ab) / 255)
                .min(255) as u8;
        }
    }
}

/// Clean full-viewport screen-space precipitation strictly matching `Season`
/// with ZERO horizontal ocean strip glitch!
fn apply_weather_pass(buf: &mut RgbaBuffer, weather: WeatherKind, season: Season, anim_time: f32) {
    // Enforce strict season-locked visual consistency
    let effective = match (weather, season) {
        (WeatherKind::Clear, _) => WeatherKind::Clear,
        (WeatherKind::WinterSnow | WeatherKind::Blizzard, Season::Winter) => weather,
        (WeatherKind::WinterSnow | WeatherKind::Blizzard, _) => WeatherKind::SpringRain,
        (WeatherKind::SpringRain | WeatherKind::SummerStorm | WeatherKind::AutumnGale, Season::Winter) => {
            WeatherKind::WinterSnow
        }
        (WeatherKind::DroughtHeat, Season::Winter) => WeatherKind::Clear,
        _ => weather,
    };

    let w = buf.width as i32;
    let h = buf.height as i32;
    if w == 0 || h == 0 {
        return;
    }

    match effective {
        WeatherKind::Clear => {}
        WeatherKind::DroughtHeat => {
            // Warm golden sunlight haze
            buf.fill_rect_blend(0, 0, w, h, [255, 198, 92, 18]);
        }
        WeatherKind::SpringRain | WeatherKind::SummerStorm | WeatherKind::AutumnGale => {
            let heavy = matches!(effective, WeatherKind::SummerStorm | WeatherKind::AutumnGale);
            if heavy {
                buf.fill_rect_blend(0, 0, w, h, [28, 38, 56, 36]);
            }
            let drop_count = ((w * h) / if heavy { 2600 } else { 4200 }).clamp(35, 360);
            let fall_px = (anim_time * if heavy { 260.0 } else { 190.0 }) as i32;
            let wind_px = (anim_time * if heavy { -85.0 } else { -45.0 }) as i32;
            let streak_len = if heavy { 11 } else { 7 };
            let streak_col = if heavy { [176, 204, 236, 138] } else { [172, 206, 238, 110] };

            for i in 0..drop_count {
                let hx = tile_hash(i as u32, 17, 9001);
                let hy = tile_hash(i as u32, 31, 9002);
                let x = ((hx as i32).wrapping_add(wind_px)).rem_euclid(w);
                let y = ((hy as i32).wrapping_add(fall_px)).rem_euclid(h);
                for s in 0..streak_len {
                    let sx = x - (s / 3);
                    let sy = y + s;
                    buf.blend_pixel_i32(sx, sy, streak_col);
                }
            }
        }
        WeatherKind::WinterSnow | WeatherKind::Blizzard => {
            let blizzard = effective == WeatherKind::Blizzard;
            if blizzard {
                buf.fill_rect_blend(0, 0, w, h, [196, 214, 236, 28]);
            }
            let flake_count = ((w * h) / if blizzard { 1800 } else { 3200 }).clamp(45, 480);
            let fall_px = (anim_time * if blizzard { 92.0 } else { 44.0 }) as i32;
            let drift_px = (anim_time * if blizzard { -74.0 } else { -18.0 }) as i32;

            for i in 0..flake_count {
                let hx = tile_hash(i as u32, 53, 9101);
                let hy = tile_hash(i as u32, 79, 9102);
                let sway = ((anim_time * 2.2 + (i as f32) * 0.7).sin() * 4.0).round() as i32;
                let x = ((hx as i32).wrapping_add(drift_px + sway)).rem_euclid(w);
                let y = ((hy as i32).wrapping_add(fall_px)).rem_euclid(h);
                let big = (hx & 3) == 0;
                if big {
                    buf.fill_rect_blend(x, y, 2, 2, [242, 248, 255, 205]);
                } else {
                    buf.blend_pixel_i32(x, y, [232, 242, 255, 185]);
                }
            }
        }
    }
}

// ============================================================================
// Fast RgbaBuffer Blitting & Drawing Primitives
// ============================================================================

impl RgbaBuffer {
    pub fn new(width: u32, height: u32) -> Self {
        Self {
            width,
            height,
            pixels: vec![0u8; (width as usize) * (height as usize) * 4],
        }
    }

    pub fn filled(width: u32, height: u32, rgba: [u8; 4]) -> Self {
        let mut buf = Self::new(0, 0);
        buf.reset_filled(width, height, rgba);
        buf
    }

    /// Reuses the underlying pixel buffer across frames without reallocating when dimensions match (`R-1`).
    pub fn reset_filled(&mut self, width: u32, height: u32, rgba: [u8; 4]) {
        self.width = width;
        self.height = height;
        let bytes = (width as usize) * (height as usize) * 4;
        self.pixels.resize(bytes, 0);
        for px in self.pixels.as_chunks_mut::<4>().0 {
            px.copy_from_slice(&rgba);
        }
    }

    #[inline]
    pub fn set_pixel_rgb(&mut self, x: u32, y: u32, rgb: [u8; 3]) {
        if x < self.width && y < self.height {
            let idx = ((y as usize) * (self.width as usize) + (x as usize)) * 4;
            self.pixels[idx] = rgb[0];
            self.pixels[idx + 1] = rgb[1];
            self.pixels[idx + 2] = rgb[2];
            self.pixels[idx + 3] = 255;
        }
    }

    #[inline]
    pub fn blend_pixel_i32(&mut self, x: i32, y: i32, src: [u8; 4]) {
        if src[3] == 0 || x < 0 || y < 0 || x >= self.width as i32 || y >= self.height as i32 {
            return;
        }
        let idx = ((y as usize) * (self.width as usize) + (x as usize)) * 4;
        if src[3] == 255 {
            self.pixels[idx..idx + 4].copy_from_slice(&src);
            return;
        }
        let sa = src[3] as u32;
        let inv = 255 - sa;
        self.pixels[idx] = ((src[0] as u32 * sa + self.pixels[idx] as u32 * inv) / 255) as u8;
        self.pixels[idx + 1] = ((src[1] as u32 * sa + self.pixels[idx + 1] as u32 * inv) / 255) as u8;
        self.pixels[idx + 2] = ((src[2] as u32 * sa + self.pixels[idx + 2] as u32 * inv) / 255) as u8;
        self.pixels[idx + 3] = 255;
    }

    pub fn fill_rect_blend(&mut self, x: i32, y: i32, w: i32, h: i32, rgba: [u8; 4]) {
        if w <= 0 || h <= 0 || rgba[3] == 0 {
            return;
        }
        let x0 = x.max(0);
        let y0 = y.max(0);
        let x1 = (x + w).min(self.width as i32);
        let y1 = (y + h).min(self.height as i32);
        if x0 >= x1 || y0 >= y1 {
            return;
        }
        let stride = self.width as usize;
        if rgba[3] == 255 {
            for py in y0..y1 {
                let row = (py as usize) * stride;
                for px in x0..x1 {
                    let idx = (row + px as usize) * 4;
                    self.pixels[idx..idx + 4].copy_from_slice(&rgba);
                }
            }
        } else {
            let sa = rgba[3] as u32;
            let inv = 255 - sa;
            let sr = rgba[0] as u32 * sa;
            let sg = rgba[1] as u32 * sa;
            let sb = rgba[2] as u32 * sa;
            for py in y0..y1 {
                let row = (py as usize) * stride;
                for px in x0..x1 {
                    let idx = (row + px as usize) * 4;
                    self.pixels[idx] = ((sr + self.pixels[idx] as u32 * inv) / 255) as u8;
                    self.pixels[idx + 1] = ((sg + self.pixels[idx + 1] as u32 * inv) / 255) as u8;
                    self.pixels[idx + 2] = ((sb + self.pixels[idx + 2] as u32 * inv) / 255) as u8;
                    self.pixels[idx + 3] = 255;
                }
            }
        }
    }

    pub fn stroke_rect_blend(&mut self, x: i32, y: i32, w: i32, h: i32, rgba: [u8; 4]) {
        self.fill_rect_blend(x, y, w, 1, rgba);
        self.fill_rect_blend(x, y + h - 1, w, 1, rgba);
        self.fill_rect_blend(x, y, 1, h, rgba);
        self.fill_rect_blend(x + w - 1, y, 1, h, rgba);
    }

    /// Blits a `Sprite` using exact pixel-snapped nearest-neighbor scaling into `(dx, dy, dw, dh)`.
    pub fn blit_sprite_exact(&mut self, sp: &Sprite, dx: i32, dy: i32, dw: i32, dh: i32) {
        self.blit_raw_nearest(&sp.pixels, sp.w as i32, sp.h as i32, dx, dy, dw, dh);
    }

    /// Blits a `Sprite` with optional horizontal flip into `(dx, dy, dw, dh)`.
    pub fn blit_sprite_exact_flip(
        &mut self,
        sp: &Sprite,
        dx: i32,
        dy: i32,
        dw: i32,
        dh: i32,
        flip_x: bool,
    ) {
        if !flip_x {
            self.blit_raw_nearest(&sp.pixels, sp.w as i32, sp.h as i32, dx, dy, dw, dh);
            return;
        }
        let sw = sp.w as i32;
        let sh = sp.h as i32;
        if dw <= 0 || dh <= 0 || sw <= 0 || sh <= 0 {
            return;
        }
        let x0 = dx.max(0);
        let y0 = dy.max(0);
        let x1 = (dx + dw).min(self.width as i32);
        let y1 = (dy + dh).min(self.height as i32);
        if x0 >= x1 || y0 >= y1 {
            return;
        }
        let dst_stride = self.width as usize;
        let src_stride = sw as usize;
        for py in y0..y1 {
            let sy = (((py - dy) * sh) / dh).clamp(0, sh - 1) as usize;
            let src_row = sy * src_stride;
            let dst_row = (py as usize) * dst_stride;
            for px in x0..x1 {
                let raw_sx = (((px - dx) * sw) / dw).clamp(0, sw - 1);
                let sx = (sw - 1 - raw_sx) as usize;
                let s_idx = (src_row + sx) * 4;
                let sa = sp.pixels[s_idx + 3];
                if sa == 0 {
                    continue;
                }
                let d_idx = (dst_row + px as usize) * 4;
                if sa == 255 {
                    self.pixels[d_idx..d_idx + 4].copy_from_slice(&sp.pixels[s_idx..s_idx + 4]);
                } else {
                    let a = sa as u32;
                    let ia = 255 - a;
                    self.pixels[d_idx] = ((sp.pixels[s_idx] as u32 * a + self.pixels[d_idx] as u32 * ia) / 255) as u8;
                    self.pixels[d_idx + 1] = ((sp.pixels[s_idx + 1] as u32 * a + self.pixels[d_idx + 1] as u32 * ia) / 255) as u8;
                    self.pixels[d_idx + 2] = ((sp.pixels[s_idx + 2] as u32 * a + self.pixels[d_idx + 2] as u32 * ia) / 255) as u8;
                    self.pixels[d_idx + 3] = 255;
                }
            }
        }
    }

    /// Blits an anchored sprite (including multi-tile Grand Monuments & Mythic Sites!)
    /// with crisp pixel-snapped NEAREST scaling relative to tile top-left `(tile_sx, tile_sy)`.
    pub fn blit_sprite_anchored_nearest(&mut self, sp: &Sprite, tile_sx: i32, tile_sy: i32, zoom: f32) {
        let dx = tile_sx + (sp.anchor_x as f32 * zoom).round() as i32;
        let dy = tile_sy + (sp.anchor_y as f32 * zoom).round() as i32;
        let dw = (sp.w as f32 * zoom).round().max(1.0) as i32;
        let dh = (sp.h as f32 * zoom).round().max(1.0) as i32;
        self.blit_raw_nearest(&sp.pixels, sp.w as i32, sp.h as i32, dx, dy, dw, dh);
    }

    #[inline]
    pub fn blit_atomic16_exact(&mut self, pixels: &[u8; 16 * 16 * 4], dx: i32, dy: i32, dw: i32, dh: i32) {
        self.blit_raw_nearest(pixels, 16, 16, dx, dy, dw, dh);
    }

    #[allow(clippy::too_many_arguments)]
    fn blit_raw_nearest(&mut self, src: &[u8], sw: i32, sh: i32, dx: i32, dy: i32, dw: i32, dh: i32) {
        if dw <= 0 || dh <= 0 || sw <= 0 || sh <= 0 {
            return;
        }
        let x0 = dx.max(0);
        let y0 = dy.max(0);
        let x1 = (dx + dw).min(self.width as i32);
        let y1 = (dy + dh).min(self.height as i32);
        if x0 >= x1 || y0 >= y1 {
            return;
        }

        let dst_stride = self.width as usize;
        let src_stride = sw as usize;

        for py in y0..y1 {
            let sy = (((py - dy) * sh) / dh).clamp(0, sh - 1) as usize;
            let src_row = sy * src_stride;
            let dst_row = (py as usize) * dst_stride;
            for px in x0..x1 {
                let sx = (((px - dx) * sw) / dw).clamp(0, sw - 1) as usize;
                let s_idx = (src_row + sx) * 4;
                let sa = src[s_idx + 3];
                if sa == 0 {
                    continue;
                }
                let d_idx = (dst_row + px as usize) * 4;
                if sa == 255 {
                    self.pixels[d_idx..d_idx + 4].copy_from_slice(&src[s_idx..s_idx + 4]);
                } else {
                    let sa32 = sa as u32;
                    let inv = 255 - sa32;
                    self.pixels[d_idx] =
                        ((src[s_idx] as u32 * sa32 + self.pixels[d_idx] as u32 * inv) / 255) as u8;
                    self.pixels[d_idx + 1] =
                        ((src[s_idx + 1] as u32 * sa32 + self.pixels[d_idx + 1] as u32 * inv) / 255) as u8;
                    self.pixels[d_idx + 2] =
                        ((src[s_idx + 2] as u32 * sa32 + self.pixels[d_idx + 2] as u32 * inv) / 255) as u8;
                    self.pixels[d_idx + 3] = 255;
                }
            }
        }
    }
}
