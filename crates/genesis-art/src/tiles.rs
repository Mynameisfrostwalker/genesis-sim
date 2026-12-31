//! Procedural 16x16 terrain tiles, auto-tiled roads, bridges, canals/levees,
//! historical ruins, and 4-bit cardinal auto-tiled fortifications.

use crate::palette::{
    darken, lerp_rgb, lighten, rgb_to_rgba, tile_hash, SeasonPalette, OUTLINE_DARK,
    VOLCANIC_ASH_DARK, VOLCANIC_ASH_EMBER, VOLCANIC_ASH_MID, VOLCANIC_ASH_SPECK,
};
use genesis_sim::{BridgeMaterial, RoadTier, Season, TerrainKind};

/// Pre-baked procedural RGBA sprite with optional anchor offset (in source pixels)
/// relative to the tile's top-left corner so tall landmarks/roofs can overhang cleanly.
#[derive(Clone, Debug)]
pub struct Sprite {
    pub w: u16,
    pub h: u16,
    pub anchor_x: i16,
    pub anchor_y: i16,
    pub pixels: Vec<u8>, // w * h * 4 RGBA8
}

impl Sprite {
    pub fn new(w: u16, h: u16) -> Self {
        Self {
            w,
            h,
            anchor_x: 0,
            anchor_y: 0,
            pixels: vec![0u8; (w as usize) * (h as usize) * 4],
        }
    }

    pub fn with_anchor(w: u16, h: u16, anchor_x: i16, anchor_y: i16) -> Self {
        Self {
            w,
            h,
            anchor_x,
            anchor_y,
            pixels: vec![0u8; (w as usize) * (h as usize) * 4],
        }
    }

    pub fn filled(w: u16, h: u16, rgb: [u8; 3]) -> Self {
        let mut s = Self::new(w, h);
        s.fill_rect(0, 0, w as i32, h as i32, rgb_to_rgba(rgb, 255));
        s
    }

    #[inline]
    pub fn set(&mut self, x: i32, y: i32, rgba: [u8; 4]) {
        if x < 0 || y < 0 || x >= self.w as i32 || y >= self.h as i32 {
            return;
        }
        let idx = ((y as usize) * (self.w as usize) + (x as usize)) * 4;
        self.pixels[idx..idx + 4].copy_from_slice(&rgba);
    }

    #[inline]
    pub fn set_rgb(&mut self, x: i32, y: i32, rgb: [u8; 3]) {
        self.set(x, y, [rgb[0], rgb[1], rgb[2], 255]);
    }

    #[inline]
    pub fn get(&self, x: i32, y: i32) -> [u8; 4] {
        if x < 0 || y < 0 || x >= self.w as i32 || y >= self.h as i32 {
            return [0, 0, 0, 0];
        }
        let idx = ((y as usize) * (self.w as usize) + (x as usize)) * 4;
        [
            self.pixels[idx],
            self.pixels[idx + 1],
            self.pixels[idx + 2],
            self.pixels[idx + 3],
        ]
    }

    #[inline]
    pub fn blend(&mut self, x: i32, y: i32, src: [u8; 4]) {
        if src[3] == 0 || x < 0 || y < 0 || x >= self.w as i32 || y >= self.h as i32 {
            return;
        }
        let idx = ((y as usize) * (self.w as usize) + (x as usize)) * 4;
        if src[3] == 255 {
            self.pixels[idx..idx + 4].copy_from_slice(&src);
            return;
        }
        let sa = src[3] as u32;
        let da = 255 - sa;
        let dst_a = self.pixels[idx + 3] as u32;
        let out_a = sa + (dst_a * da) / 255;
        if out_a == 0 {
            return;
        }
        for c in 0..3 {
            let num = src[c] as u32 * sa + (self.pixels[idx + c] as u32 * dst_a * da) / 255;
            self.pixels[idx + c] = (num / out_a).min(255) as u8;
        }
        self.pixels[idx + 3] = out_a.min(255) as u8;
    }

    pub fn fill_rect(&mut self, x: i32, y: i32, w: i32, h: i32, rgba: [u8; 4]) {
        for py in y..(y + h) {
            for px in x..(x + w) {
                self.blend(px, py, rgba);
            }
        }
    }

    pub fn stroke_rect(&mut self, x: i32, y: i32, w: i32, h: i32, rgba: [u8; 4]) {
        self.hline(x, x + w - 1, y, rgba);
        self.hline(x, x + w - 1, y + h - 1, rgba);
        self.vline(x, y, y + h - 1, rgba);
        self.vline(x + w - 1, y, y + h - 1, rgba);
    }

    pub fn hline(&mut self, x0: i32, x1: i32, y: i32, rgba: [u8; 4]) {
        let (a, b) = if x0 <= x1 { (x0, x1) } else { (x1, x0) };
        for x in a..=b {
            self.blend(x, y, rgba);
        }
    }

    pub fn vline(&mut self, x: i32, y0: i32, y1: i32, rgba: [u8; 4]) {
        let (a, b) = if y0 <= y1 { (y0, y1) } else { (y1, y0) };
        for y in a..=b {
            self.blend(x, y, rgba);
        }
    }

    pub fn line(&mut self, x0: i32, y0: i32, x1: i32, y1: i32, rgba: [u8; 4]) {
        let mut x = x0;
        let mut y = y0;
        let dx = (x1 - x0).abs();
        let dy = -(y1 - y0).abs();
        let sx = if x0 < x1 { 1 } else { -1 };
        let sy = if y0 < y1 { 1 } else { -1 };
        let mut err = dx + dy;
        loop {
            self.blend(x, y, rgba);
            if x == x1 && y == y1 {
                break;
            }
            let e2 = 2 * err;
            if e2 >= dy {
                err += dy;
                x += sx;
            }
            if e2 <= dx {
                err += dx;
                y += sy;
            }
        }
    }

    pub fn fill_circle(&mut self, cx: i32, cy: i32, r: i32, rgba: [u8; 4]) {
        let r2 = r * r;
        for dy in -r..=r {
            for dx in -r..=r {
                if dx * dx + dy * dy <= r2 {
                    self.blend(cx + dx, cy + dy, rgba);
                }
            }
        }
    }

    pub fn fill_circle_f(&mut self, cx: f32, cy: f32, r: f32, rgba: [u8; 4]) {
        let r2 = r * r;
        let min_x = (cx - r).floor() as i32;
        let max_x = (cx + r).ceil() as i32;
        let min_y = (cy - r).floor() as i32;
        let max_y = (cy + r).ceil() as i32;
        for py in min_y..=max_y {
            for px in min_x..=max_x {
                let dx = px as f32 + 0.5 - cx;
                let dy = py as f32 + 0.5 - cy;
                if dx * dx + dy * dy <= r2 {
                    self.blend(px, py, rgba);
                }
            }
        }
    }

    /// Adds a crisp 1px dark outline around non-transparent pixels in-place.
    pub fn add_outline(&mut self, outline_rgba: [u8; 4]) {
        let orig = self.pixels.clone();
        let w = self.w as i32;
        let h = self.h as i32;
        let alpha_at = |x: i32, y: i32| -> u8 {
            if x < 0 || y < 0 || x >= w || y >= h {
                0
            } else {
                orig[((y * w + x) * 4 + 3) as usize]
            }
        };
        for y in 0..h {
            for x in 0..w {
                if alpha_at(x, y) == 0
                    && (alpha_at(x - 1, y) > 128
                        || alpha_at(x + 1, y) > 128
                        || alpha_at(x, y - 1) > 128
                        || alpha_at(x, y + 1) > 128)
                {
                    self.set(x, y, outline_rgba);
                }
            }
        }
    }
}

pub const TERRAIN_COUNT: usize = 22;

#[inline]
pub const fn terrain_index(kind: TerrainKind) -> usize {
    match kind {
        TerrainKind::DeepOcean => 0,
        TerrainKind::ShallowWater => 1,
        TerrainKind::River => 2,
        TerrainKind::Lake => 3,
        TerrainKind::BeachSand => 4,
        TerrainKind::Plains => 5,
        TerrainKind::FertileFloodplain => 6,
        TerrainKind::Forest => 7,
        TerrainKind::DenseDeepwoods => 8,
        TerrainKind::Hills => 9,
        TerrainKind::Mountain => 10,
        TerrainKind::MountainPass => 11,
        TerrainKind::Marsh => 12,
        TerrainKind::Steppe => 13,
        TerrainKind::Desert => 14,
        TerrainKind::Oasis => 15,
        TerrainKind::Tundra => 16,
        TerrainKind::SaltFlat => 17,
        TerrainKind::Jungle => 18,
        TerrainKind::Savanna => 19,
        TerrainKind::Taiga => 20,
        TerrainKind::SnowPeak => 21,
    }
}

#[inline]
pub const fn season_index(season: Season) -> usize {
    match season {
        Season::Spring => 0,
        Season::Summer => 1,
        Season::Autumn => 2,
        Season::Winter => 3,
    }
}

/// Cardinal 4-bit connectivity masks (`N=1, E=2, S=4, W=8`).
pub const MASK_N: u8 = 1;
pub const MASK_E: u8 = 2;
pub const MASK_S: u8 = 4;
pub const MASK_W: u8 = 8;

/// Cached procedural tile, road, bridge, ruin, and auto-tiled fortification atlas.
pub struct TileAtlas {
    /// `[season 0..4][water_frame 0..2][terrain 0..22][variant 0..4]`
    pub terrain: Vec<Sprite>,
    /// `[season 0..4][mask 0..16]` for Dirt, Cobble, PavedHighway
    pub dirt_roads: Vec<Sprite>,
    pub cobble_roads: Vec<Sprite>,
    pub paved_roads: Vec<Sprite>,
    /// Bridges: `[horizontal, vertical]`
    pub bridge_timber: [Sprite; 2],
    pub bridge_burned: [Sprite; 2],
    pub bridge_stone: [Sprite; 2],
    /// Infrastructure overlays
    pub canal: Sprite,
    pub levee: Sprite,
    /// Historical ruins (3 stone-rubble variants)
    pub ruins: [Sprite; 3],
    /// Volcanic Ash caldera tiles surrounding `ObsidianForge` (2 variants)
    pub volcanic_ash: [Sprite; 2],
    /// 4-bit auto-tiled fortifications
    pub palisades: [Sprite; 16],
    pub stone_walls: [Sprite; 16],
    pub watchtower: Sprite,
    pub gatehouse_open: Sprite,
    pub gatehouse_locked: Sprite,
    pub water_gate: Sprite,
}

impl TileAtlas {
    pub fn new() -> Self {
        let mut terrain = Vec::with_capacity(4 * 2 * TERRAIN_COUNT * 4);
        let seasons = [Season::Spring, Season::Summer, Season::Autumn, Season::Winter];
        let terrains = [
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
            TerrainKind::Jungle,
            TerrainKind::Savanna,
            TerrainKind::Taiga,
            TerrainKind::SnowPeak,
        ];

        for &season in &seasons {
            let pal = SeasonPalette::for_season(season);
            for frame in 0..2u8 {
                for &tk in &terrains {
                    for variant in 0..4u8 {
                        terrain.push(bake_terrain_tile(tk, &pal, variant, frame));
                    }
                }
            }
        }

        let mut dirt_roads = Vec::with_capacity(4 * 16);
        let mut cobble_roads = Vec::with_capacity(4 * 16);
        let mut paved_roads = Vec::with_capacity(4 * 16);
        for &season in &seasons {
            let pal = SeasonPalette::for_season(season);
            for mask in 0..16u8 {
                dirt_roads.push(bake_road_tile(RoadTier::Dirt, mask, &pal));
                cobble_roads.push(bake_road_tile(RoadTier::Cobble, mask, &pal));
                paved_roads.push(bake_road_tile(RoadTier::PavedHighway, mask, &pal));
            }
        }

        let palisades = std::array::from_fn(|m| bake_palisade_tile(m as u8));
        let stone_walls = std::array::from_fn(|m| bake_stone_wall_tile(m as u8));

        Self {
            terrain,
            dirt_roads,
            cobble_roads,
            paved_roads,
            bridge_timber: [bake_bridge(BridgeMaterial::Timber, false), bake_bridge(BridgeMaterial::Timber, true)],
            bridge_burned: [bake_bridge(BridgeMaterial::TimberBurned, false), bake_bridge(BridgeMaterial::TimberBurned, true)],
            bridge_stone: [bake_bridge(BridgeMaterial::StoneArch, false), bake_bridge(BridgeMaterial::StoneArch, true)],
            canal: bake_canal_overlay(),
            levee: bake_levee_overlay(),
            ruins: [bake_ruin_tile(0), bake_ruin_tile(1), bake_ruin_tile(2)],
            volcanic_ash: [bake_volcanic_ash_tile(0), bake_volcanic_ash_tile(1)],
            palisades,
            stone_walls,
            watchtower: bake_watchtower_tile(),
            gatehouse_open: bake_gatehouse_tile(false),
            gatehouse_locked: bake_gatehouse_tile(true),
            water_gate: bake_water_gate_tile(),
        }
    }

    #[inline]
    pub fn get_terrain(&self, season: Season, frame: u8, kind: TerrainKind, variant: u8) -> &Sprite {
        let s = season_index(season);
        let f = (frame & 1) as usize;
        let t = terrain_index(kind);
        let v = (variant & 3) as usize;
        let idx = (((s * 2 + f) * TERRAIN_COUNT + t) * 4) + v;
        &self.terrain[idx]
    }

    #[inline]
    pub fn get_road(&self, tier: RoadTier, season: Season, mask: u8) -> Option<&Sprite> {
        let idx = season_index(season) * 16 + ((mask & 15) as usize);
        match tier {
            RoadTier::None => None,
            RoadTier::Dirt => Some(&self.dirt_roads[idx]),
            RoadTier::Cobble => Some(&self.cobble_roads[idx]),
            RoadTier::PavedHighway => Some(&self.paved_roads[idx]),
        }
    }

    #[inline]
    pub fn get_bridge(&self, material: BridgeMaterial, vertical: bool) -> Option<&Sprite> {
        let i = if vertical { 1 } else { 0 };
        match material {
            BridgeMaterial::None => None,
            BridgeMaterial::Timber => Some(&self.bridge_timber[i]),
            BridgeMaterial::TimberBurned => Some(&self.bridge_burned[i]),
            BridgeMaterial::StoneArch => Some(&self.bridge_stone[i]),
        }
    }
}

impl Default for TileAtlas {
    fn default() -> Self {
        Self::new()
    }
}

fn bake_terrain_tile(kind: TerrainKind, pal: &SeasonPalette, variant: u8, frame: u8) -> Sprite {
    let v = variant as u32;
    let shift = if frame == 0 { 0i32 } else { 2i32 };
    match kind {
        TerrainKind::DeepOcean => {
            let mut s = Sprite::filled(16, 16, pal.deep_ocean);
            let darker = darken(pal.deep_ocean, 0.90);
            for y in 0..16 {
                for x in 0..16 {
                    if tile_hash(x, y, 101 + v).is_multiple_of(7) {
                        s.set_rgb(x as i32, y as i32, darker);
                    }
                }
            }
            // Crisp horizontal wave dashes like the reference screenshots
            let wy1 = 3 + ((v as i32 * 3) % 5);
            let wx1 = (2 + (v as i32 * 5) + shift) % 12;
            s.hline(wx1, wx1 + 2, wy1, rgb_to_rgba(pal.deep_ocean_wave, 255));
            let wy2 = 10 + ((v as i32 * 2) % 4);
            let wx2 = (8 + (v as i32 * 3) + shift) % 12;
            s.hline(wx2, wx2 + 3, wy2, rgb_to_rgba(pal.deep_ocean_wave, 255));
            if variant.is_multiple_of(2) {
                let wx3 = (1 + (v as i32 * 7) + shift) % 13;
                s.hline(wx3, wx3 + 1, 7, rgb_to_rgba(lighten(pal.deep_ocean_wave, 0.18), 255));
            }
            s
        }
        TerrainKind::ShallowWater => {
            let mut s = Sprite::filled(16, 16, pal.shallow_water);
            let deep_tint = darken(pal.shallow_water, 0.92);
            for y in 0..16 {
                for x in 0..16 {
                    if tile_hash(x, y, 202 + v).is_multiple_of(8) {
                        s.set_rgb(x as i32, y as i32, deep_tint);
                    }
                }
            }
            let wx1 = (2 + (v as i32 * 4) + shift) % 11;
            let wy1 = 4 + (v as i32 % 3);
            s.hline(wx1, wx1 + 3, wy1, rgb_to_rgba(pal.shallow_wave, 255));
            let wx2 = (7 + (v as i32 * 3) + shift) % 11;
            let wy2 = 11 + ((v as i32 + 1) % 3);
            s.hline(wx2, wx2 + 2, wy2, rgb_to_rgba(pal.shallow_wave, 255));
            s
        }
        TerrainKind::River => {
            let mut s = Sprite::filled(16, 16, pal.river_water);
            let wx1 = (1 + (v as i32 * 3) + shift) % 11;
            let wx2 = (6 + (v as i32 * 5) + shift) % 10;
            let wx3 = (3 + (v as i32 * 7) + shift) % 12;
            s.hline(wx1, wx1 + 3, 3, rgb_to_rgba(pal.river_ripple, 255));
            s.hline(wx2, wx2 + 4, 8, rgb_to_rgba(pal.river_ripple, 255));
            s.hline(wx3, wx3 + 2, 13, rgb_to_rgba(lighten(pal.river_ripple, 0.2), 255));
            s
        }
        TerrainKind::Lake => {
            let mut s = Sprite::filled(16, 16, pal.lake_water);
            let wx1 = (3 + (v as i32 * 4) + shift) % 11;
            let wx2 = (8 + (v as i32 * 2) + shift) % 11;
            s.hline(wx1, wx1 + 2, 5, rgb_to_rgba(pal.shallow_wave, 255));
            s.hline(wx2, wx2 + 2, 11, rgb_to_rgba(pal.shallow_wave, 255));
            s
        }
        TerrainKind::BeachSand => {
            let mut s = Sprite::filled(16, 16, pal.beach_sand);
            let light = lighten(pal.beach_sand, 0.16);
            for y in 0..16u32 {
                for x in 0..16u32 {
                    let h = tile_hash(x, y, 303 + v);
                    if h.is_multiple_of(13) {
                        s.set_rgb(x as i32, y as i32, pal.beach_speck);
                        if h.is_multiple_of(26) && x < 15 {
                            s.set_rgb(x as i32 + 1, y as i32, pal.beach_speck);
                        }
                    } else if h.is_multiple_of(19) {
                        s.set_rgb(x as i32, y as i32, light);
                    }
                }
            }
            s
        }
        TerrainKind::Plains => {
            let mut s = Sprite::filled(16, 16, pal.plains_base);
            for y in 0..16u32 {
                for x in 0..16u32 {
                    let h = tile_hash(x, y, 404 + v);
                    if h.is_multiple_of(7) {
                        s.set_rgb(x as i32, y as i32, pal.plains_alt);
                    } else if h.is_multiple_of(11) {
                        s.set_rgb(x as i32, y as i32, pal.plains_tuft);
                    }
                }
            }
            // Delicate wildflowers (matching screenshots' charming meadow pixel dots!)
            let f1x = (2 + (tile_hash(v, 1, 411) % 12)) as i32;
            let f1y = (2 + (tile_hash(v, 2, 412) % 12)) as i32;
            s.set_rgb(f1x, f1y, pal.flower_a);
            if variant.is_multiple_of(2) {
                let f2x = (2 + (tile_hash(v, 3, 413) % 12)) as i32;
                let f2y = (2 + (tile_hash(v, 4, 414) % 12)) as i32;
                s.set_rgb(f2x, f2y, pal.flower_b);
            } else {
                let f3x = (2 + (tile_hash(v, 5, 415) % 12)) as i32;
                let f3y = (2 + (tile_hash(v, 6, 416) % 12)) as i32;
                s.set_rgb(f3x, f3y, pal.flower_c);
            }
            // Gentle Winter snow speckles across open plains
            if pal.snow_dusted {
                for k in 0..4u32 {
                    let sx = (1 + tile_hash(v, k, 490) % 14) as i32;
                    let sy = (1 + tile_hash(v, k, 495) % 14) as i32;
                    s.set_rgb(sx, sy, pal.snow_cap);
                }
            }
            s
        }
        TerrainKind::FertileFloodplain => {
            let mut s = Sprite::filled(16, 16, pal.floodplain_base);
            for y in 0..16u32 {
                for x in 0..16u32 {
                    let h = tile_hash(x, y, 505 + v);
                    if h.is_multiple_of(5) {
                        s.set_rgb(x as i32, y as i32, pal.floodplain_alt);
                    } else if h.is_multiple_of(17) {
                        s.set_rgb(x as i32, y as i32, pal.plains_tuft);
                    }
                }
            }
            // Extra lush meadow blossoms
            for k in 0..3u32 {
                let fx = (1 + tile_hash(v, k, 520) % 14) as i32;
                let fy = (1 + tile_hash(v, k, 530) % 14) as i32;
                let col = match k {
                    0 => pal.flower_a,
                    1 => pal.flower_c,
                    _ => pal.flower_b,
                };
                s.set_rgb(fx, fy, col);
            }
            s
        }
        TerrainKind::Forest => {
            let mut s = Sprite::filled(16, 16, pal.forest_ground);
            for y in 0..16u32 {
                for x in 0..16u32 {
                    if tile_hash(x, y, 601 + v).is_multiple_of(6) {
                        s.set_rgb(x as i32, y as i32, pal.plains_alt);
                    }
                }
            }
            let offsets: [(i32, i32); 2] = match variant {
                0 => [(4, 6), (11, 11)],
                1 => [(11, 5), (5, 11)],
                2 => [(5, 5), (10, 10)],
                _ => [(10, 6), (4, 11)],
            };
            for &(cx, cy) in &offsets {
                draw_tree_canopy(&mut s, cx, cy, pal, false);
            }
            s
        }
        TerrainKind::DenseDeepwoods => {
            let mut s = Sprite::filled(16, 16, darken(pal.forest_ground, 0.85));
            // Rich layered pine/oak canopies matching Ancient Deepwoods
            let trees: [(i32, i32); 4] = match variant {
                0 => [(3, 4), (11, 4), (7, 9), (12, 12)],
                1 => [(4, 3), (12, 5), (4, 11), (10, 12)],
                2 => [(3, 5), (10, 3), (6, 10), (12, 11)],
                _ => [(5, 4), (12, 4), (3, 11), (10, 11)],
            };
            for &(cx, cy) in &trees {
                draw_tree_canopy(&mut s, cx, cy, pal, true);
            }
            s
        }
        TerrainKind::Hills => {
            let mut s = Sprite::filled(16, 16, pal.hills_ground);
            for y in 0..16u32 {
                for x in 0..16u32 {
                    if tile_hash(x, y, 701 + v).is_multiple_of(8) {
                        s.set_rgb(x as i32, y as i32, pal.plains_alt);
                    }
                }
            }
            // Twin craggy hill mounds
            let shift_x = (variant as i32 % 2) * 2 - 1;
            draw_hill_mound(&mut s, 5 + shift_x, 9, 4, pal);
            draw_hill_mound(&mut s, 11 - shift_x, 12, 4, pal);
            s
        }
        TerrainKind::Mountain => {
            let mut s = Sprite::filled(16, 16, darken(pal.hills_ground, 0.78));
            // Back peak + main craggy snow-capped peak (just like screenshots!)
            let ox = (variant as i32 % 3) - 1;
            draw_mountain_peak(&mut s, 11 + ox, 13, 6, 9, pal, true);
            draw_mountain_peak(&mut s, 6 - ox, 14, 7, 11, pal, true);
            s
        }
        TerrainKind::MountainPass => {
            let mut s = Sprite::filled(16, 16, pal.dirt_road);
            // Winding packed pass track
            for y in 0..16 {
                let cx = 7 + ((y + variant as i32) / 5 % 2);
                s.fill_rect(cx - 2, y, 5, 1, rgb_to_rgba(pal.dirt_road, 255));
                s.set_rgb(cx - 3, y, pal.dirt_edge);
                s.set_rgb(cx + 3, y, pal.dirt_edge);
            }
            // Steep cliffs framing left and right
            draw_mountain_peak(&mut s, 2, 14, 4, 10, pal, true);
            draw_mountain_peak(&mut s, 13, 14, 4, 10, pal, true);
            s
        }
        TerrainKind::Marsh => {
            let mut s = Sprite::filled(16, 16, pal.marsh_base);
            // Murky dark pools
            let px = 4 + (variant as i32 * 2) % 5;
            let py = 5 + (variant as i32 * 3) % 5;
            s.fill_rect(px, py, 6, 3, rgb_to_rgba(pal.marsh_pool, 255));
            s.fill_rect(px + 1, py - 1, 4, 1, rgb_to_rgba(pal.marsh_pool, 255));
            s.hline(px + 1, px + 3, py + 1, rgb_to_rgba(lighten(pal.marsh_pool, 0.25), 255));
            // Reeds / cattails
            for &(rx, ry) in &[(2, 12), (3, 13), (12, 4), (13, 5), (11, 13)] {
                s.vline(rx, ry - 2, ry, rgb_to_rgba(pal.marsh_reed, 255));
                s.set_rgb(rx, ry - 2, darken(pal.trunk, 0.9));
            }
            s
        }
        TerrainKind::Steppe => {
            let mut s = Sprite::filled(16, 16, pal.steppe_base);
            let light = lighten(pal.steppe_base, 0.14);
            for y in 0..16u32 {
                for x in 0..16u32 {
                    let h = tile_hash(x, y, 808 + v);
                    if h.is_multiple_of(9) {
                        s.set_rgb(x as i32, y as i32, pal.steppe_speck);
                    } else if h.is_multiple_of(15) {
                        s.set_rgb(x as i32, y as i32, light);
                    }
                }
            }
            // Dry grass wind strokes
            let gx = 2 + (variant as i32 * 3) % 8;
            s.hline(gx, gx + 2, 5, rgb_to_rgba(pal.steppe_speck, 255));
            s.hline((gx + 5) % 12, (gx + 5) % 12 + 2, 11, rgb_to_rgba(pal.steppe_speck, 255));
            s
        }
        TerrainKind::Desert => {
            let mut s = Sprite::filled(16, 16, pal.desert_base);
            let light = lighten(pal.desert_base, 0.15);
            // Sweeping dune ripples
            let dy = (variant as i32 * 3) % 6;
            for x in 0..16 {
                let wave = ((x + variant as i32 * 2) / 4) % 2;
                s.set_rgb(x, (3 + dy + wave) % 16, pal.desert_dune);
                s.set_rgb(x, (4 + dy + wave) % 16, light);
                s.set_rgb(x, (10 + dy + wave) % 16, pal.desert_dune);
            }
            s
        }
        TerrainKind::Oasis => {
            // Natural asymmetric desert spring: warm sand banks, irregular shallow turquoise pool,
            // sparse mossy tufts and 1-2 delicate off-center date palms (no giant repeated circles!).
            let mut s = Sprite::filled(16, 16, pal.desert_base);
            let light_sand = lighten(pal.desert_base, 0.14);
            for y in 0..16u32 {
                for x in 0..16u32 {
                    let h = tile_hash(x, y, 741 + v);
                    if h.is_multiple_of(8) {
                        s.set_rgb(x as i32, y as i32, pal.desert_dune);
                    } else if h.is_multiple_of(13) {
                        s.set_rgb(x as i32, y as i32, light_sand);
                    }
                }
            }
            let ox = (variant as i32 % 3) - 1;
            let oy = ((variant as i32 / 2) % 2) * 2 - 1;
            let deep_pool = darken(pal.oasis_water, 0.80);
            let glint = lighten(pal.oasis_water, 0.38);
            // Soft damp shoreline moss tufts (irregular cluster, not a full disk)
            let moss_pts = [
                (5 + ox, 9 + oy),
                (6 + ox, 10 + oy),
                (9 + ox, 7 + oy),
                (10 + ox, 9 + oy),
                (8 + ox, 11 + oy),
                (6 + ox, 7 + oy),
            ];
            for &(mx, my) in &moss_pts {
                s.set_rgb(mx, my, pal.oasis_grass);
                s.set_rgb(mx + 1, my, pal.oasis_grass);
            }
            // Small kidney-shaped spring pool
            s.hline(6 + ox, 9 + ox, 8 + oy, rgb_to_rgba(pal.oasis_water, 255));
            s.hline(5 + ox, 10 + ox, 9 + oy, rgb_to_rgba(pal.oasis_water, 255));
            s.hline(6 + ox, 9 + ox, 10 + oy, rgb_to_rgba(deep_pool, 255));
            s.set_rgb(7 + ox, 8 + oy, glint);
            s.set_rgb(8 + ox, 9 + oy, glint);
            // One main tall date palm + optional smaller second palm on alternating variants
            let palms: &[(i32, i32)] = if variant.is_multiple_of(2) {
                &[(4 + ox, 6 + oy), (11 + ox, 8 + oy)]
            } else {
                &[(10 + ox, 6 + oy)]
            };
            for &(px, py) in palms {
                s.set_rgb(px, py + 3, darken(pal.trunk, 0.82));
                s.set_rgb(px, py + 2, pal.trunk);
                s.set_rgb(px, py + 1, pal.trunk);
                // Delicate arching fronds
                s.hline(px - 2, px + 2, py, rgb_to_rgba(pal.canopy_mid, 255));
                s.set_rgb(px - 2, py + 1, pal.canopy_dark);
                s.set_rgb(px + 2, py + 1, pal.canopy_dark);
                s.set_rgb(px - 1, py - 1, pal.canopy_light);
                s.set_rgb(px + 1, py - 1, pal.canopy_light);
            }
            s
        }
        TerrainKind::Tundra => {
            let mut s = Sprite::filled(16, 16, pal.tundra_base);
            for y in 0..16u32 {
                for x in 0..16u32 {
                    let h = tile_hash(x, y, 909 + v);
                    if h.is_multiple_of(6) {
                        s.set_rgb(x as i32, y as i32, pal.tundra_speck);
                    } else if h.is_multiple_of(19) {
                        s.set_rgb(x as i32, y as i32, pal.rock_dark);
                    }
                }
            }
            // Frost drift streak
            let sx = 2 + (variant as i32 * 3) % 7;
            s.hline(sx, sx + 4, 6 + (variant as i32 % 4), rgb_to_rgba(pal.snow_cap, 255));
            s
        }
        TerrainKind::SaltFlat => {
            let mut s = Sprite::filled(16, 16, pal.salt_base);
            let crack = darken(pal.salt_base, 0.84);
            // Cracked salt crust lines + bright glints
            s.hline(1, 7, 5, rgb_to_rgba(crack, 255));
            s.vline(7, 5, 11, rgb_to_rgba(crack, 255));
            s.hline(7, 14, 11, rgb_to_rgba(crack, 255));
            let gx = (3 + variant as i32 * 4) % 13;
            s.set_rgb(gx, 3, pal.salt_glint);
            s.set_rgb((gx + 6) % 14, 13, pal.salt_glint);
            s
        }
        TerrainKind::Jungle => {
            // Lush tropical canopy stays vivid emerald even in Winter (tropical evergreen).
            let floor = lerp_rgb([24, 58, 32], darken(pal.forest_ground, 0.72), 0.25);
            let deep_leaf = lerp_rgb([18, 72, 34], darken(pal.canopy_dark, 0.85), 0.20);
            let mid_leaf = lerp_rgb([36, 118, 52], pal.canopy_mid, 0.20);
            let bright_leaf = lerp_rgb([74, 168, 72], pal.canopy_light, 0.15);
            let vine = [48, 134, 62];
            let bloom = match variant {
                0 => [246, 108, 118], // hibiscus red-pink
                1 => [252, 198, 66],  // golden orchid
                2 => [168, 128, 246], // tropical violet
                _ => [248, 152, 86],  // bird-of-paradise orange
            };
            let mut s = Sprite::filled(16, 16, floor);
            for y in 0..16u32 {
                for x in 0..16u32 {
                    let h = tile_hash(x, y, 1201 + v);
                    if h.is_multiple_of(5) {
                        s.set_rgb(x as i32, y as i32, deep_leaf);
                    }
                }
            }
            // Overlapping multi-layer broadleaf tropical crowns
            let crowns: [(i32, i32, i32); 4] = match variant {
                0 => [(4, 5, 4), (12, 4, 3), (6, 11, 3), (12, 12, 3)],
                1 => [(3, 4, 3), (11, 5, 4), (5, 12, 3), (12, 11, 3)],
                2 => [(5, 4, 3), (12, 6, 3), (4, 10, 4), (11, 12, 3)],
                _ => [(4, 6, 3), (11, 4, 4), (8, 11, 3), (13, 12, 2)],
            };
            for &(cx, cy, r) in &crowns {
                s.fill_circle(cx, cy, r, rgb_to_rgba(deep_leaf, 255));
                s.fill_circle(cx, cy - 1, (r - 1).max(1), rgb_to_rgba(mid_leaf, 255));
                s.set_rgb(cx - 1, cy - 2, bright_leaf);
                s.set_rgb(cx, cy - 2, bright_leaf);
            }
            // Hanging jungle vines
            let vx = (3 + (variant as i32 * 4)) % 12 + 1;
            s.vline(vx, 6, 11, rgb_to_rgba(vine, 255));
            s.vline((vx + 7) % 13 + 1, 7, 13, rgb_to_rgba(vine, 255));
            // Subtle exotic blossom pops
            let bx = (2 + tile_hash(v, 3, 1230) % 12) as i32;
            let by = (2 + tile_hash(v, 7, 1240) % 11) as i32;
            s.set_rgb(bx, by, bloom);
            s.set_rgb((bx + 6) % 13 + 1, (by + 5) % 12 + 1, [248, 224, 96]);
            s
        }
        TerrainKind::Savanna => {
            // Warm golden-ochre grassland with signature flat-top acacia tree
            let base = lerp_rgb([188, 158, 76], lighten(pal.steppe_base, 0.14), 0.32);
            let warm_alt = lerp_rgb([166, 134, 62], pal.steppe_speck, 0.30);
            let gold_tuft = lerp_rgb([214, 186, 98], lighten(pal.steppe_base, 0.25), 0.30);
            let mut s = Sprite::filled(16, 16, base);
            for y in 0..16u32 {
                for x in 0..16u32 {
                    let h = tile_hash(x, y, 1301 + v);
                    if h.is_multiple_of(6) {
                        s.set_rgb(x as i32, y as i32, warm_alt);
                    } else if h.is_multiple_of(11) {
                        s.set_rgb(x as i32, y as i32, gold_tuft);
                    }
                }
            }
            // Swept golden grass blades
            let gx = 2 + (variant as i32 * 3) % 7;
            s.hline(gx, gx + 3, 12, rgb_to_rgba(gold_tuft, 255));
            s.hline((gx + 6) % 11 + 1, (gx + 6) % 11 + 3, 4, rgb_to_rgba(warm_alt, 255));
            // Signature flat-top umbrella acacia (varied position)
            let (ax, ay) = match variant {
                0 => (8, 7),
                1 => (6, 8),
                2 => (10, 7),
                _ => (8, 9),
            };
            let acacia_dark = lerp_rgb([56, 88, 42], pal.canopy_dark, 0.25);
            let acacia_mid = lerp_rgb([84, 122, 52], pal.canopy_mid, 0.25);
            let acacia_light = lerp_rgb([124, 152, 68], pal.canopy_light, 0.25);
            // Ground shadow + curved slender trunk
            s.hline(ax - 3, ax + 3, ay + 4, rgb_to_rgba(darken(base, 0.72), 255));
            s.vline(ax, ay + 1, ay + 4, rgb_to_rgba(darken(pal.trunk, 0.85), 255));
            s.set_rgb(ax - 1, ay + 1, pal.trunk);
            s.set_rgb(ax + 1, ay + 1, pal.trunk);
            // Flat umbrella canopy
            s.hline(ax - 4, ax + 4, ay, rgb_to_rgba(acacia_dark, 255));
            s.hline(ax - 5, ax + 5, ay - 1, rgb_to_rgba(acacia_mid, 255));
            s.hline(ax - 3, ax + 3, ay - 2, rgb_to_rgba(acacia_light, 255));
            if pal.snow_dusted {
                s.set_rgb(ax - 2, ay - 2, lighten(acacia_light, 0.35));
            }
            s
        }
        TerrainKind::Taiga => {
            // Boreal mossy/frosted floor with tall dark blue-green spruces & snow dust
            let ground = if pal.snow_dusted {
                lerp_rgb([116, 134, 128], pal.tundra_base, 0.45)
            } else {
                lerp_rgb([64, 92, 74], pal.forest_ground, 0.35)
            };
            let pine_dark = lerp_rgb([26, 56, 52], pal.canopy_dark, 0.25);
            let pine_mid = lerp_rgb([38, 78, 70], pal.canopy_mid, 0.25);
            let pine_light = lerp_rgb([58, 108, 94], pal.canopy_light, 0.20);
            let mut s = Sprite::filled(16, 16, ground);
            for y in 0..16u32 {
                for x in 0..16u32 {
                    let h = tile_hash(x, y, 1401 + v);
                    if h.is_multiple_of(7) {
                        s.set_rgb(x as i32, y as i32, darken(ground, 0.86));
                    } else if pal.snow_dusted && h.is_multiple_of(9) {
                        s.set_rgb(x as i32, y as i32, pal.snow_shade);
                    }
                }
            }
            let pines: [(i32, i32); 3] = match variant {
                0 => [(4, 6), (11, 5), (8, 11)],
                1 => [(3, 5), (12, 7), (7, 12)],
                2 => [(5, 5), (11, 11), (4, 12)],
                _ => [(4, 7), (10, 5), (12, 12)],
            };
            for &(cx, cy) in &pines {
                s.set_rgb(cx, cy + 3, darken(pal.trunk, 0.82));
                s.set_rgb(cx, cy + 2, pal.trunk);
                s.hline(cx - 2, cx + 2, cy + 1, rgb_to_rgba(pine_dark, 255));
                s.hline(cx - 2, cx + 2, cy, rgb_to_rgba(pine_mid, 255));
                s.hline(cx - 1, cx + 1, cy - 1, rgb_to_rgba(pine_mid, 255));
                s.hline(cx - 1, cx + 1, cy - 2, rgb_to_rgba(pine_light, 255));
                s.set_rgb(cx, cy - 3, pine_light);
                // Crisp boreal snow dust (lighter in warm seasons, heavier in winter)
                if pal.snow_dusted {
                    s.set_rgb(cx, cy - 3, pal.snow_cap);
                    s.set_rgb(cx - 1, cy - 2, pal.snow_cap);
                    s.set_rgb(cx + 1, cy - 1, pal.snow_shade);
                    s.set_rgb(cx - 2, cy, pal.snow_shade);
                } else {
                    s.set_rgb(cx, cy - 3, lighten(pine_light, 0.45));
                }
            }
            s
        }
        TerrainKind::SnowPeak => {
            // Dramatic white-capped alpine summit towering over dark slate rocky base
            let base = lerp_rgb([96, 108, 126], darken(pal.rock_mid, 0.86), 0.35);
            let mut s = Sprite::filled(16, 16, base);
            let ox = (variant as i32 % 3) - 1;
            // Subtle alpine snow drift at base
            for x in 0..16u32 {
                if tile_hash(x, v, 1501).is_multiple_of(3) {
                    s.set_rgb(x as i32, 14, pal.snow_shade);
                }
            }
            // Flanking secondary icy ridge
            draw_mountain_peak(&mut s, 12 + ox, 14, 5, 10, pal, true);
            // Main towering white-capped alpine peak
            draw_mountain_peak(&mut s, 7 - ox, 15, 8, 14, pal, true);
            // Extra gleaming sunlit snow crest & blue-grey shadow facet
            let px = 7 - ox;
            s.hline(px - 2, px + 1, 4, rgb_to_rgba(pal.snow_cap, 255));
            s.hline(px - 3, px, 5, rgb_to_rgba(pal.snow_cap, 255));
            s.hline(px + 1, px + 3, 5, rgb_to_rgba(pal.snow_shade, 255));
            s.hline(px + 1, px + 4, 7, rgb_to_rgba(pal.snow_shade, 255));
            s.set_rgb(px, 2, [252, 254, 255]);
            s.set_rgb(px - 1, 3, [248, 250, 255]);
            s
        }
    }
}

fn draw_tree_canopy(s: &mut Sprite, cx: i32, cy: i32, pal: &SeasonPalette, conifer: bool) {
    // Ground shadow + brown trunk
    s.hline(cx - 2, cx + 2, cy + 3, rgb_to_rgba(darken(pal.forest_ground, 0.65), 255));
    s.set_rgb(cx, cy + 2, pal.trunk);
    s.set_rgb(cx, cy + 3, darken(pal.trunk, 0.82));

    if conifer {
        // Layered triangular evergreen pine
        s.hline(cx - 3, cx + 3, cy + 1, rgb_to_rgba(pal.canopy_dark, 255));
        s.hline(cx - 2, cx + 2, cy, rgb_to_rgba(pal.canopy_mid, 255));
        s.hline(cx - 2, cx + 2, cy - 1, rgb_to_rgba(pal.canopy_mid, 255));
        s.hline(cx - 1, cx + 1, cy - 2, rgb_to_rgba(pal.canopy_light, 255));
        s.set_rgb(cx, cy - 3, pal.canopy_accent);
        if pal.snow_dusted {
            s.set_rgb(cx - 1, cy - 2, pal.snow_cap);
            s.set_rgb(cx, cy - 3, pal.snow_cap);
            s.set_rgb(cx + 1, cy - 1, pal.snow_shade);
        }
    } else {
        // Lush rounded oak canopy
        s.fill_circle(cx, cy, 3, rgb_to_rgba(pal.canopy_dark, 255));
        s.fill_circle(cx, cy - 1, 2, rgb_to_rgba(pal.canopy_mid, 255));
        s.set_rgb(cx - 1, cy - 2, pal.canopy_light);
        s.set_rgb(cx, cy - 2, pal.canopy_accent);
        s.set_rgb(cx - 1, cy - 1, pal.canopy_light);
        if pal.snow_dusted {
            s.set_rgb(cx, cy - 2, pal.snow_cap);
            s.set_rgb(cx - 1, cy - 2, pal.snow_cap);
        }
    }
}

fn draw_hill_mound(s: &mut Sprite, cx: i32, base_y: i32, half_w: i32, pal: &SeasonPalette) {
    for row in 0..=half_w {
        let y = base_y - row;
        let span = half_w - row;
        for dx in -span..=span {
            let col = if dx < 0 {
                pal.rock_light
            } else if dx == 0 && row >= half_w - 1 {
                if pal.snow_dusted { pal.snow_cap } else { pal.rock_light }
            } else if dx > span / 2 {
                pal.rock_dark
            } else {
                pal.rock_mid
            };
            s.set_rgb(cx + dx, y, col);
        }
    }
}

fn draw_mountain_peak(
    s: &mut Sprite,
    cx: i32,
    base_y: i32,
    half_w: i32,
    height: i32,
    pal: &SeasonPalette,
    snow_cap: bool,
) {
    let snow_rows = (height / 3).max(2);
    for row in 0..height {
        let y = base_y - row;
        let span = ((height - 1 - row) * half_w) / height.max(1);
        let in_snow = snow_cap && row >= height - snow_rows;
        for dx in -span..=span {
            let col = if in_snow {
                if dx <= 0 { pal.snow_cap } else { pal.snow_shade }
            } else if dx == -span || dx == span {
                pal.rock_dark
            } else if dx < 0 {
                pal.rock_light
            } else if dx == 0 {
                pal.rock_mid
            } else {
                darken(pal.rock_mid, 0.80)
            };
            s.set_rgb(cx + dx, y, col);
        }
    }
}

fn bake_road_tile(tier: RoadTier, mask: u8, pal: &SeasonPalette) -> Sprite {
    let mut s = Sprite::new(16, 16);
    let n = mask & MASK_N != 0;
    let e = mask & MASK_E != 0;
    let so = mask & MASK_S != 0;
    let w = mask & MASK_W != 0;
    let degree = (n as u8) + (e as u8) + (so as u8) + (w as u8);

    match tier {
        RoadTier::None => s,
        RoadTier::Dirt => {
            let base = rgb_to_rgba(pal.dirt_road, 235);
            let edge = rgb_to_rgba(pal.dirt_edge, 210);
            let speck = rgb_to_rgba(lighten(pal.dirt_road, 0.16), 220);
            // Center hub
            s.fill_rect(4, 4, 8, 8, base);
            if n { s.fill_rect(5, 0, 6, 5, base); }
            if so { s.fill_rect(5, 11, 6, 5, base); }
            if w { s.fill_rect(0, 5, 5, 6, base); }
            if e { s.fill_rect(11, 5, 5, 6, base); }
            // Subtle worn pebble edges
            for y in 0..16 {
                for x in 0..16 {
                    if s.get(x, y)[3] > 0 {
                        let is_border = s.get(x - 1, y)[3] == 0
                            || s.get(x + 1, y)[3] == 0
                            || s.get(x, y - 1)[3] == 0
                            || s.get(x, y + 1)[3] == 0;
                        if is_border {
                            s.set(x, y, edge);
                        } else if tile_hash(x as u32, y as u32, 1200 + mask as u32).is_multiple_of(9) {
                            s.set(x, y, speck);
                        }
                    }
                }
            }
            s
        }
        RoadTier::Cobble | RoadTier::PavedHighway => {
            let is_highway = tier == RoadTier::PavedHighway;
            let (base_c, light_c, dark_c) = if is_highway {
                (
                    lighten(pal.cobble_base, 0.18),
                    lighten(pal.cobble_light, 0.22),
                    darken(pal.cobble_dark, 0.90),
                )
            } else {
                (pal.cobble_base, pal.cobble_light, pal.cobble_dark)
            };
            // Cobblestone plazas fill the tile generously when connected on 2+ sides
            let full_plaza = degree >= 2 || mask == 0;
            if full_plaza {
                s.fill_rect(1, 1, 14, 14, rgb_to_rgba(base_c, 255));
                if n { s.fill_rect(1, 0, 14, 2, rgb_to_rgba(base_c, 255)); }
                if so { s.fill_rect(1, 14, 14, 2, rgb_to_rgba(base_c, 255)); }
                if w { s.fill_rect(0, 1, 2, 14, rgb_to_rgba(base_c, 255)); }
                if e { s.fill_rect(14, 1, 2, 14, rgb_to_rgba(base_c, 255)); }
            } else {
                s.fill_rect(3, 3, 10, 10, rgb_to_rgba(base_c, 255));
                if n { s.fill_rect(3, 0, 10, 4, rgb_to_rgba(base_c, 255)); }
                if so { s.fill_rect(3, 12, 10, 4, rgb_to_rgba(base_c, 255)); }
                if w { s.fill_rect(0, 3, 4, 10, rgb_to_rgba(base_c, 255)); }
                if e { s.fill_rect(12, 3, 4, 10, rgb_to_rgba(base_c, 255)); }
            }
            // Crisp dressed-stone paver grid (matching Dramoor/Elvale town squares!)
            for y in 0..16 {
                for x in 0..16 {
                    if s.get(x, y)[3] == 0 {
                        continue;
                    }
                    let row = y / 4;
                    let sx = (x + (row % 2) * 4) % 8;
                    let sy = y % 4;
                    if sx == 0 || sy == 0 {
                        s.set_rgb(x, y, dark_c);
                    } else if sy == 1 && sx > 0 && sx < 7 {
                        s.set_rgb(x, y, light_c);
                    }
                }
            }
            // PavedHighway: crisp beveled curb border edges + subtle warm center crown strip
            if is_highway {
                let curb_dk = darken(pal.cobble_dark, 0.72);
                let curb_hi = [232, 224, 198];
                if !n {
                    s.hline(1, 14, 1, rgb_to_rgba(curb_dk, 255));
                    s.hline(1, 14, 2, rgb_to_rgba(curb_hi, 255));
                }
                if !so {
                    s.hline(1, 14, 14, rgb_to_rgba(curb_dk, 255));
                    s.hline(1, 14, 13, rgb_to_rgba(curb_hi, 255));
                }
                if !w {
                    s.vline(1, 1, 14, rgb_to_rgba(curb_dk, 255));
                    s.vline(2, 1, 14, rgb_to_rgba(curb_hi, 255));
                }
                if !e {
                    s.vline(14, 1, 14, rgb_to_rgba(curb_dk, 255));
                    s.vline(13, 1, 14, rgb_to_rgba(curb_hi, 255));
                }
                // Warm sandy-gold royal highway center guide dots
                if e || w {
                    for x in (3..=12).step_by(4) {
                        s.set_rgb(x, 7, curb_hi);
                        s.set_rgb(x + 1, 8, curb_hi);
                    }
                } else if n || so {
                    for y in (3..=12).step_by(4) {
                        s.set_rgb(7, y, curb_hi);
                        s.set_rgb(8, y + 1, curb_hi);
                    }
                }
            }
            s
        }
    }
}

fn bake_bridge(material: BridgeMaterial, vertical: bool) -> Sprite {
    let mut s = Sprite::new(16, 16);
    match material {
        BridgeMaterial::None => {}
        BridgeMaterial::Timber => {
            let wood_mid = [142, 98, 56];
            let wood_light = [170, 122, 74];
            let wood_dark = [92, 60, 34];
            let rail = [72, 46, 26];
            if !vertical {
                s.fill_rect(0, 3, 16, 10, rgb_to_rgba(wood_mid, 255));
                s.hline(0, 15, 2, rgb_to_rgba(rail, 255));
                s.hline(0, 15, 3, rgb_to_rgba(wood_light, 255));
                s.hline(0, 15, 13, rgb_to_rgba(rail, 255));
                for x in (0..16).step_by(3) {
                    s.vline(x, 4, 12, rgb_to_rgba(wood_dark, 255));
                }
            } else {
                s.fill_rect(3, 0, 10, 16, rgb_to_rgba(wood_mid, 255));
                s.vline(2, 0, 15, rgb_to_rgba(rail, 255));
                s.vline(3, 0, 15, rgb_to_rgba(wood_light, 255));
                s.vline(13, 0, 15, rgb_to_rgba(rail, 255));
                for y in (0..16).step_by(3) {
                    s.hline(4, 12, y, rgb_to_rgba(wood_dark, 255));
                }
            }
        }
        BridgeMaterial::TimberBurned => {
            let soot = [46, 40, 38];
            let char_mid = [74, 58, 48];
            let ember = [240, 118, 38];
            if !vertical {
                s.fill_rect(0, 3, 5, 10, rgb_to_rgba(soot, 255));
                s.fill_rect(11, 3, 5, 10, rgb_to_rgba(soot, 255));
                s.fill_rect(4, 4, 2, 3, rgb_to_rgba(char_mid, 255));
                s.fill_rect(10, 9, 2, 3, rgb_to_rgba(char_mid, 255));
                s.set_rgb(5, 5, ember);
                s.set_rgb(10, 10, ember);
                s.set_rgb(4, 11, ember);
            } else {
                s.fill_rect(3, 0, 10, 5, rgb_to_rgba(soot, 255));
                s.fill_rect(3, 11, 10, 5, rgb_to_rgba(soot, 255));
                s.fill_rect(4, 4, 3, 2, rgb_to_rgba(char_mid, 255));
                s.fill_rect(9, 10, 3, 2, rgb_to_rgba(char_mid, 255));
                s.set_rgb(5, 5, ember);
                s.set_rgb(10, 10, ember);
            }
        }
        BridgeMaterial::StoneArch => {
            let stone_top = [194, 200, 208];
            let stone_mid = [164, 170, 180];
            let stone_dark = [108, 114, 126];
            if !vertical {
                s.fill_rect(0, 3, 16, 10, rgb_to_rgba(stone_mid, 255));
                s.hline(0, 15, 2, OUTLINE_DARK);
                s.hline(0, 15, 3, rgb_to_rgba(stone_top, 255));
                s.hline(0, 15, 12, rgb_to_rgba(stone_dark, 255));
                s.hline(0, 15, 13, OUTLINE_DARK);
                // Arch shadow indentations
                s.hline(3, 6, 14, rgb_to_rgba([46, 56, 76], 180));
                s.hline(9, 12, 14, rgb_to_rgba([46, 56, 76], 180));
                for x in (2..16).step_by(4) {
                    s.set_rgb(x, 3, stone_dark);
                    s.set_rgb(x, 12, OUTLINE_DARK_RGB);
                }
            } else {
                s.fill_rect(3, 0, 10, 16, rgb_to_rgba(stone_mid, 255));
                s.vline(2, 0, 15, OUTLINE_DARK);
                s.vline(3, 0, 15, rgb_to_rgba(stone_top, 255));
                s.vline(12, 0, 15, rgb_to_rgba(stone_dark, 255));
                s.vline(13, 0, 15, OUTLINE_DARK);
                for y in (2..16).step_by(4) {
                    s.set_rgb(3, y, stone_dark);
                    s.set_rgb(12, y, OUTLINE_DARK_RGB);
                }
            }
        }
    }
    s
}

const OUTLINE_DARK_RGB: [u8; 3] = [28, 30, 38];

fn bake_canal_overlay() -> Sprite {
    let mut s = Sprite::new(16, 16);
    s.fill_rect(0, 6, 16, 4, [72, 140, 194, 240]);
    s.hline(0, 15, 5, [138, 144, 154, 220]);
    s.hline(0, 15, 10, [118, 124, 134, 220]);
    s.hline(2, 5, 7, [146, 206, 240, 235]);
    s.hline(9, 13, 8, [146, 206, 240, 235]);
    s
}

fn bake_levee_overlay() -> Sprite {
    let mut s = Sprite::new(16, 16);
    s.fill_rect(1, 12, 14, 3, [144, 148, 154, 235]);
    s.hline(1, 14, 12, [182, 186, 192, 240]);
    s.hline(1, 14, 14, [96, 100, 108, 240]);
    s
}

fn bake_ruin_tile(variant: u8) -> Sprite {
    let mut s = Sprite::new(16, 16);
    let stone_hi = [174, 178, 172];
    let stone_mid = [128, 132, 126];
    let stone_dk = [78, 82, 78];
    let moss = [84, 126, 68];

    // Broken foundation & tumbled masonry
    s.fill_rect(2, 10, 12, 4, rgb_to_rgba(stone_dk, 230));
    s.fill_rect(3, 5, 3, 8, rgb_to_rgba(stone_mid, 255));
    s.vline(3, 5, 12, rgb_to_rgba(stone_hi, 255));
    s.fill_rect(10, 6 + (variant as i32 % 2), 3, 7 - (variant as i32 % 2), rgb_to_rgba(stone_mid, 255));
    s.vline(10, 6, 12, rgb_to_rgba(stone_hi, 255));
    // Partial lintel arch on variant 0/2
    if variant != 1 {
        s.fill_rect(3, 4, 7, 2, rgb_to_rgba(stone_hi, 255));
        s.set_rgb(9, 5, stone_dk);
    }
    // Fallen rubble stones & creeping moss
    s.fill_rect(6, 11, 3, 2, rgb_to_rgba(stone_hi, 255));
    s.set_rgb(4, 6, moss);
    s.set_rgb(11, 8, moss);
    s.set_rgb(7, 12, moss);
    s.set_rgb(12, 12, [218, 198, 126]); // faint buried glint
    s.add_outline(OUTLINE_DARK);
    s
}

fn bake_volcanic_ash_tile(variant: u8) -> Sprite {
    let mut s = Sprite::filled(16, 16, VOLCANIC_ASH_MID);
    let v = variant as u32;
    for y in 0..16u32 {
        for x in 0..16u32 {
            let h = tile_hash(x, y, 1666 + v);
            if h.is_multiple_of(5) {
                s.set_rgb(x as i32, y as i32, VOLCANIC_ASH_DARK);
            } else if h.is_multiple_of(11) {
                s.set_rgb(x as i32, y as i32, VOLCANIC_ASH_SPECK);
            }
        }
    }
    // Subtle dark basalt fissures & tiny glowing magma ember vein
    let cx = 4 + (variant as i32) * 5;
    let cy = 5 + (variant as i32) * 4;
    s.line(cx, cy, cx + 3, cy + 2, rgb_to_rgba(VOLCANIC_ASH_DARK, 255));
    s.set_rgb(cx + 1, cy + 1, VOLCANIC_ASH_EMBER);
    s.set_rgb(cx + 2, cy + 1, [252, 168, 56]);
    s
}

fn bake_palisade_tile(mask: u8) -> Sprite {
    let mut s = Sprite::new(16, 16);
    let n = mask & MASK_N != 0;
    let e = mask & MASK_E != 0;
    let so = mask & MASK_S != 0;
    let w = mask & MASK_W != 0;

    let log_hi = [166, 118, 70];
    let log_mid = [128, 86, 48];
    let log_dk = [82, 52, 28];

    // Helper to stamp a sharpened wooden stake
    let draw_stake = |sp: &mut Sprite, x: i32, y: i32| {
        sp.set_rgb(x, y - 2, log_hi);
        sp.fill_rect(x - 1, y - 1, 3, 5, rgb_to_rgba(log_mid, 255));
        sp.vline(x - 1, y - 1, y + 3, rgb_to_rgba(log_hi, 255));
        sp.vline(x + 1, y - 1, y + 3, rgb_to_rgba(log_dk, 255));
        sp.hline(x - 1, x + 1, y + 1, rgb_to_rgba(log_dk, 255));
    };

    // Center post
    draw_stake(&mut s, 8, 7);
    if w {
        draw_stake(&mut s, 2, 7);
        draw_stake(&mut s, 5, 7);
        s.hline(0, 7, 8, rgb_to_rgba(log_dk, 255));
    }
    if e {
        draw_stake(&mut s, 11, 7);
        draw_stake(&mut s, 14, 7);
        s.hline(8, 15, 8, rgb_to_rgba(log_dk, 255));
    }
    if n {
        draw_stake(&mut s, 8, 2);
        draw_stake(&mut s, 8, 4);
    }
    if so {
        draw_stake(&mut s, 8, 10);
        draw_stake(&mut s, 8, 13);
    }
    s.add_outline(OUTLINE_DARK);
    s
}

fn bake_stone_wall_tile(mask: u8) -> Sprite {
    let mut s = Sprite::new(16, 16);
    let n = mask & MASK_N != 0;
    let e = mask & MASK_E != 0;
    let so = mask & MASK_S != 0;
    let w = mask & MASK_W != 0;

    let top_hi = [218, 224, 232];
    let face = [184, 192, 204];
    let bevel_dk = [132, 140, 154];
    let seam = [110, 118, 132];

    // Core bastion block (matches crisp beveled stone walls in Dramoor/Elvale/Raburg!)
    let horiz = e || w || (!n && !so);
    let vert = n || so;

    if horiz && !vert {
        // Horizontal curtain wall with top battlements
        let x0 = if w { 0 } else { 2 };
        let x1 = if e { 15 } else { 13 };
        s.fill_rect(x0, 4, x1 - x0 + 1, 9, rgb_to_rgba(face, 255));
        s.hline(x0, x1, 4, rgb_to_rgba(top_hi, 255));
        s.hline(x0, x1, 11, rgb_to_rgba(bevel_dk, 255));
        s.hline(x0, x1, 12, rgb_to_rgba(bevel_dk, 255));
        // Crenellation teeth along top
        for x in (x0..=x1).step_by(4) {
            s.fill_rect(x, 2, 2, 2, rgb_to_rgba(top_hi, 255));
        }
        // Subtle ashlar stone seams
        s.hline(x0, x1, 8, rgb_to_rgba(seam, 255));
        for x in (x0 + 3..x1).step_by(5) {
            s.vline(x, 5, 7, rgb_to_rgba(seam, 255));
        }
        for x in (x0 + 1..x1).step_by(5) {
            s.vline(x, 9, 10, rgb_to_rgba(seam, 255));
        }
        s.hline(x0, x1, 13, OUTLINE_DARK);
        // Subtle warm ground shadow under horizontal curtain wall
        s.hline(x0, x1, 14, [34, 28, 26, 95]);
        s.hline(x0, x1, 15, [34, 28, 26, 48]);
    } else {
        // Vertical wall or corner/junction block — robust square dressed stone rampart
        s.fill_rect(2, 2, 12, 12, rgb_to_rgba(face, 255));
        if n { s.fill_rect(3, 0, 10, 4, rgb_to_rgba(face, 255)); }
        if so { s.fill_rect(3, 12, 10, 4, rgb_to_rgba(face, 255)); }
        if w { s.fill_rect(0, 3, 4, 10, rgb_to_rgba(face, 255)); }
        if e { s.fill_rect(12, 3, 4, 10, rgb_to_rgba(face, 255)); }

        // Crisp beveled top/left highlights & bottom/right shading
        s.hline(3, 12, 3, rgb_to_rgba(top_hi, 255));
        s.vline(3, 3, 12, rgb_to_rgba(top_hi, 255));
        s.hline(3, 12, 12, rgb_to_rgba(bevel_dk, 255));
        s.vline(12, 3, 12, rgb_to_rgba(bevel_dk, 255));

        // Masonry block lines
        s.hline(4, 11, 7, rgb_to_rgba(seam, 255));
        s.vline(7, 4, 6, rgb_to_rgba(seam, 255));
        s.vline(9, 8, 11, rgb_to_rgba(seam, 255));
    }

    s.add_outline(OUTLINE_DARK);
    s
}

/// Iconic circular corner Watchtower (realm flag painted dynamically on top of mast).
fn bake_watchtower_tile() -> Sprite {
    let mut s = Sprite::new(16, 16);
    let stone_hi = [222, 228, 236];
    let stone_mid = [184, 192, 204];
    let stone_dk = [126, 134, 148];

    // Circular masonry turret (radius 6.8 centered at 8,8)
    s.fill_circle_f(8.0, 8.0, 7.2, OUTLINE_DARK);
    s.fill_circle_f(8.0, 8.0, 6.2, rgb_to_rgba(stone_dk, 255));
    s.fill_circle_f(7.7, 7.7, 5.6, rgb_to_rgba(stone_mid, 255));
    s.fill_circle_f(7.3, 7.2, 4.3, rgb_to_rgba(stone_hi, 255));
    // Inner recessed roof ring
    s.fill_circle_f(8.0, 8.0, 3.0, rgb_to_rgba(stone_mid, 255));
    // Central flagpole mast (flag banner rendered dynamically in realm color!)
    s.vline(8, 2, 8, OUTLINE_DARK);
    s.set_rgb(8, 2, [238, 198, 86]); // Gold finial tip
    s
}

fn bake_gatehouse_tile(locked: bool) -> Sprite {
    let mut s = Sprite::new(16, 16);
    let stone_hi = [220, 226, 234];
    let stone_mid = [182, 190, 202];
    let stone_dk = [124, 132, 146];
    let wood = [118, 76, 44];
    let iron = [56, 62, 74];

    // Twin heavy stone gate turrets
    s.fill_rect(1, 2, 4, 12, rgb_to_rgba(stone_mid, 255));
    s.fill_rect(11, 2, 4, 12, rgb_to_rgba(stone_mid, 255));
    // Upper bridge parapet connecting towers
    s.fill_rect(4, 2, 8, 5, rgb_to_rgba(stone_mid, 255));
    s.hline(1, 14, 2, rgb_to_rgba(stone_hi, 255));
    s.vline(1, 2, 13, rgb_to_rgba(stone_hi, 255));
    s.vline(14, 2, 13, rgb_to_rgba(stone_dk, 255));
    // Battlements
    s.fill_rect(1, 1, 2, 1, rgb_to_rgba(stone_hi, 255));
    s.fill_rect(7, 1, 2, 1, rgb_to_rgba(stone_hi, 255));
    s.fill_rect(13, 1, 2, 1, rgb_to_rgba(stone_hi, 255));

    // Recessed arched gate opening with crisp stone keystone lintel
    s.hline(5, 10, 5, rgb_to_rgba(stone_hi, 255));
    s.set_rgb(7, 5, [238, 242, 248]);
    s.set_rgb(8, 5, [238, 242, 248]);
    s.fill_rect(5, 7, 6, 7, [26, 22, 26, 255]);
    s.hline(6, 9, 6, [26, 22, 26, 255]);
    if locked {
        // Heavy iron portcullis grate bars
        for x in (6..=10).step_by(2) {
            s.vline(x, 7, 13, rgb_to_rgba(iron, 255));
        }
        s.hline(5, 10, 9, rgb_to_rgba(iron, 255));
        s.hline(5, 10, 12, rgb_to_rgba(iron, 255));
        // Red lock accent on top
        s.fill_rect(7, 4, 2, 2, [224, 72, 68, 255]);
    } else {
        // Warm arched timber doors slightly open
        s.fill_rect(5, 7, 2, 7, rgb_to_rgba(wood, 255));
        s.fill_rect(9, 7, 2, 7, rgb_to_rgba(wood, 255));
        s.hline(6, 9, 7, rgb_to_rgba(darken(wood, 0.7), 255));
    }

    s.add_outline(OUTLINE_DARK);
    s
}

fn bake_water_gate_tile() -> Sprite {
    let mut s = Sprite::new(16, 16);
    let stone_hi = [218, 224, 234];
    let stone_mid = [178, 186, 198];
    let stone_dk = [120, 128, 142];
    let iron = [54, 62, 78];

    // Twin masonry piers rising out of river water
    s.fill_rect(1, 2, 4, 12, rgb_to_rgba(stone_mid, 255));
    s.fill_rect(11, 2, 4, 12, rgb_to_rgba(stone_mid, 255));
    s.fill_rect(4, 2, 8, 4, rgb_to_rgba(stone_mid, 255));
    s.hline(1, 14, 2, rgb_to_rgba(stone_hi, 255));
    s.hline(4, 11, 5, rgb_to_rgba(stone_dk, 255));
    // Battlements
    s.fill_rect(2, 1, 2, 1, rgb_to_rgba(stone_hi, 255));
    s.fill_rect(7, 1, 2, 1, rgb_to_rgba(stone_hi, 255));
    s.fill_rect(12, 1, 2, 1, rgb_to_rgba(stone_hi, 255));
    // Water-gate iron grate dipping into blue river water
    for x in (6..=10).step_by(2) {
        s.vline(x, 6, 13, rgb_to_rgba(iron, 255));
    }
    s.hline(5, 10, 8, rgb_to_rgba(iron, 255));
    s.hline(5, 10, 11, rgb_to_rgba(iron, 255));
    // Water foam lapping at pier bases
    s.hline(5, 10, 13, [148, 206, 238, 220]);
    s.add_outline(OUTLINE_DARK);
    s
}
