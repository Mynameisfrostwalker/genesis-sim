//! Color palettes, seasonal terrain ramps, time-of-day ambient lighting,
//! character appearance tones, and perceptual luminance math.

use genesis_sim::{DayPhase, Season, SiteKind};

/// Dark slate-navy HUD backdrop (`#1B202D`) against which all 24 heraldic
/// colors must retain high contrast (WCAG relative luminance >= 0.35).
pub const HUD_BG_RGB: [u8; 3] = [0x1B, 0x20, 0x2D];
pub const HUD_GOLD_RGB: [u8; 3] = [0xD4, 0xA8, 0x4B];
pub const OUTLINE_DARK: [u8; 4] = [28, 30, 38, 255];
pub const OUTLINE_WARM: [u8; 4] = [44, 34, 28, 255];

/// Curated 24-color high-contrast medieval heraldic palette for Realms,
/// Cultures, Faiths, and Houses. Every swatch is mathematically verified to
/// have WCAG relative luminance >= 0.35 (actual minimum ~0.37) for crisp
/// legibility on `#1B202D` UI panels and vivid readability on the map.
pub const PALETTE_24: [[u8; 3]; 24] = [
    [238, 194, 78],  // 0  Royal Gold
    [250, 128, 126], // 1  Crimson Coral
    [104, 182, 248], // 2  Cerulean Sky
    [98, 206, 132],  // 3  Emerald Meadow
    [214, 140, 244], // 4  Royal Orchid
    [246, 162, 84],  // 5  Warm Amber
    [84, 208, 206],  // 6  Turquoise Sea
    [248, 134, 178], // 7  Rose Banner
    [174, 218, 92],  // 8  Chartreuse Leaf
    [148, 166, 252], // 9  Periwinkle Azure
    [248, 152, 114], // 10 Apricot Copper
    [198, 204, 214], // 11 Silver Parchment
    [126, 224, 178], // 12 Mint Jade
    [242, 222, 108], // 13 Sunlit Saffron
    [186, 156, 248], // 14 Lavender Mist
    [126, 212, 246], // 15 Glacier Cyan
    [222, 190, 134], // 16 Warm Sand
    [242, 136, 218], // 17 Magenta Plum
    [156, 198, 128], // 18 Sage Olive
    [252, 156, 156], // 19 Salmon Blush
    [122, 178, 228], // 20 Pale Cobalt
    [226, 178, 96],  // 21 Honey Ochre
    [144, 218, 122], // 22 Spring Lime
    [224, 152, 174], // 23 Dusty Rose
];

#[inline]
pub fn palette_color(color_idx: u8) -> [u8; 3] {
    PALETTE_24[(color_idx as usize) % PALETTE_24.len()]
}

/// High-contrast well-separated Faith palette permutation avoiding adjacent
/// pink/magenta collisions on the Faiths map mode & legend.
const FAITH_ORDER: [u8; 12] = [0, 2, 3, 4, 5, 6, 1, 8, 11, 9, 12, 13];

#[inline]
pub fn faith_palette_color(color_idx: u8) -> [u8; 3] {
    let slot = FAITH_ORDER[(color_idx as usize) % FAITH_ORDER.len()];
    palette_color(slot)
}

/// Scorched caldera volcanic ash tones around `ObsidianForge`.
pub const VOLCANIC_ASH_DARK: [u8; 3] = [52, 46, 52];
pub const VOLCANIC_ASH_MID: [u8; 3] = [72, 64, 68];
pub const VOLCANIC_ASH_SPECK: [u8; 3] = [94, 84, 86];
pub const VOLCANIC_ASH_EMBER: [u8; 3] = [232, 108, 38];

/// Standard WCAG 2.1 linearized relative luminance in `[0.0, 1.0]`.
pub fn relative_luminance(rgb: [u8; 3]) -> f32 {
    #[inline]
    fn to_linear(channel: u8) -> f32 {
        let s = channel as f32 / 255.0;
        if s <= 0.04045 {
            s / 12.92
        } else {
            ((s + 0.055) / 1.055).powf(2.4)
        }
    }
    0.2126 * to_linear(rgb[0]) + 0.7152 * to_linear(rgb[1]) + 0.0722 * to_linear(rgb[2])
}

/// WCAG contrast ratio between two sRGB colors (`1.0..=21.0`).
pub fn contrast_ratio(a: [u8; 3], b: [u8; 3]) -> f32 {
    let la = relative_luminance(a);
    let lb = relative_luminance(b);
    let (hi, lo) = if la >= lb { (la, lb) } else { (lb, la) };
    (hi + 0.05) / (lo + 0.05)
}

/// Deterministic spatial hash for organic pixel-art tile variation (no RNG needed).
#[inline]
pub const fn tile_hash(x: u32, y: u32, salt: u32) -> u32 {
    let mut h = x.wrapping_mul(0x9E37_79B1)
        ^ y.wrapping_mul(0x85EB_CA77)
        ^ salt.wrapping_mul(0xC2B2_AE3D);
    h ^= h >> 16;
    h = h.wrapping_mul(0x7FEB_352D);
    h ^= h >> 15;
    h = h.wrapping_mul(0x846C_A68B);
    h ^ (h >> 16)
}

#[inline]
pub fn rgb_to_rgba(rgb: [u8; 3], a: u8) -> [u8; 4] {
    [rgb[0], rgb[1], rgb[2], a]
}

#[inline]
pub fn darken(rgb: [u8; 3], factor: f32) -> [u8; 3] {
    let f = factor.clamp(0.0, 1.0);
    [
        (rgb[0] as f32 * f).round() as u8,
        (rgb[1] as f32 * f).round() as u8,
        (rgb[2] as f32 * f).round() as u8,
    ]
}

#[inline]
pub fn lighten(rgb: [u8; 3], amount: f32) -> [u8; 3] {
    let a = amount.clamp(0.0, 1.0);
    [
        (rgb[0] as f32 + (255.0 - rgb[0] as f32) * a).round() as u8,
        (rgb[1] as f32 + (255.0 - rgb[1] as f32) * a).round() as u8,
        (rgb[2] as f32 + (255.0 - rgb[2] as f32) * a).round() as u8,
    ]
}

#[inline]
pub fn lerp_rgb(a: [u8; 3], b: [u8; 3], t: f32) -> [u8; 3] {
    let t = t.clamp(0.0, 1.0);
    [
        (a[0] as f32 + (b[0] as f32 - a[0] as f32) * t).round() as u8,
        (a[1] as f32 + (b[1] as f32 - a[1] as f32) * t).round() as u8,
        (a[2] as f32 + (b[2] as f32 - a[2] as f32) * t).round() as u8,
    ]
}

/// Complete seasonal terrain palette capturing Spring blossoms, lush Summer,
/// golden-russet Autumn, and frosted snow-dusted Winter.
#[derive(Clone, Copy, Debug)]
pub struct SeasonPalette {
    pub deep_ocean: [u8; 3],
    pub deep_ocean_wave: [u8; 3],
    pub shallow_water: [u8; 3],
    pub shallow_wave: [u8; 3],
    pub river_water: [u8; 3],
    pub river_ripple: [u8; 3],
    pub lake_water: [u8; 3],
    pub beach_sand: [u8; 3],
    pub beach_speck: [u8; 3],
    pub plains_base: [u8; 3],
    pub plains_alt: [u8; 3],
    pub plains_tuft: [u8; 3],
    pub floodplain_base: [u8; 3],
    pub floodplain_alt: [u8; 3],
    pub flower_a: [u8; 3],
    pub flower_b: [u8; 3],
    pub flower_c: [u8; 3],
    pub forest_ground: [u8; 3],
    pub canopy_dark: [u8; 3],
    pub canopy_mid: [u8; 3],
    pub canopy_light: [u8; 3],
    pub canopy_accent: [u8; 3],
    pub trunk: [u8; 3],
    pub hills_ground: [u8; 3],
    pub rock_dark: [u8; 3],
    pub rock_mid: [u8; 3],
    pub rock_light: [u8; 3],
    pub snow_cap: [u8; 3],
    pub snow_shade: [u8; 3],
    pub marsh_base: [u8; 3],
    pub marsh_pool: [u8; 3],
    pub marsh_reed: [u8; 3],
    pub steppe_base: [u8; 3],
    pub steppe_speck: [u8; 3],
    pub desert_base: [u8; 3],
    pub desert_dune: [u8; 3],
    pub oasis_grass: [u8; 3],
    pub oasis_water: [u8; 3],
    pub tundra_base: [u8; 3],
    pub tundra_speck: [u8; 3],
    pub salt_base: [u8; 3],
    pub salt_glint: [u8; 3],
    pub farm_soil: [u8; 3],
    pub farm_crop_a: [u8; 3],
    pub farm_crop_b: [u8; 3],
    pub dirt_road: [u8; 3],
    pub dirt_edge: [u8; 3],
    pub cobble_base: [u8; 3],
    pub cobble_light: [u8; 3],
    pub cobble_dark: [u8; 3],
    pub snow_dusted: bool,
}

impl SeasonPalette {
    pub const fn for_season(season: Season) -> Self {
        match season {
            Season::Spring => Self {
                deep_ocean: [36, 66, 118],
                deep_ocean_wave: [68, 108, 166],
                shallow_water: [76, 134, 184],
                shallow_wave: [122, 180, 220],
                river_water: [78, 138, 190],
                river_ripple: [130, 188, 228],
                lake_water: [66, 122, 178],
                beach_sand: [212, 188, 134],
                beach_speck: [188, 160, 108],
                plains_base: [90, 148, 72],
                plains_alt: [80, 136, 64],
                plains_tuft: [108, 166, 82],
                floodplain_base: [78, 146, 74],
                floodplain_alt: [96, 162, 86],
                flower_a: [242, 218, 92],  // Buttercup yellow
                flower_b: [236, 130, 158], // Spring pink blossom
                flower_c: [242, 244, 224], // White daisy
                forest_ground: [64, 112, 58],
                canopy_dark: [36, 76, 42],
                canopy_mid: [54, 106, 56],
                canopy_light: [78, 136, 72],
                canopy_accent: [112, 168, 88],
                trunk: [88, 60, 40],
                hills_ground: [110, 132, 86],
                rock_dark: [86, 82, 76],
                rock_mid: [124, 118, 110],
                rock_light: [160, 154, 146],
                snow_cap: [236, 240, 246],
                snow_shade: [194, 204, 218],
                marsh_base: [74, 110, 82],
                marsh_pool: [56, 92, 106],
                marsh_reed: [108, 138, 86],
                steppe_base: [154, 152, 84],
                steppe_speck: [134, 130, 70],
                desert_base: [214, 184, 124],
                desert_dune: [190, 156, 100],
                oasis_grass: [72, 156, 88],
                oasis_water: [66, 174, 188],
                tundra_base: [132, 148, 134],
                tundra_speck: [170, 184, 176],
                salt_base: [216, 218, 210],
                salt_glint: [242, 244, 238],
                farm_soil: [118, 86, 54],
                farm_crop_a: [108, 166, 68],
                farm_crop_b: [132, 188, 78],
                dirt_road: [164, 132, 92],
                dirt_edge: [134, 104, 70],
                cobble_base: [166, 172, 180],
                cobble_light: [194, 200, 208],
                cobble_dark: [128, 134, 144],
                snow_dusted: false,
            },
            Season::Summer => Self {
                deep_ocean: [34, 64, 116],
                deep_ocean_wave: [68, 112, 172],
                shallow_water: [72, 136, 188],
                shallow_wave: [126, 188, 228],
                river_water: [74, 140, 194],
                river_ripple: [134, 194, 234],
                lake_water: [62, 124, 180],
                beach_sand: [218, 192, 134],
                beach_speck: [194, 164, 106],
                plains_base: [84, 142, 68],
                plains_alt: [74, 130, 60],
                plains_tuft: [100, 158, 78],
                floodplain_base: [72, 138, 66],
                floodplain_alt: [90, 156, 78],
                flower_a: [246, 214, 78],
                flower_b: [232, 116, 140],
                flower_c: [244, 240, 208],
                forest_ground: [58, 104, 52],
                canopy_dark: [32, 70, 38],
                canopy_mid: [48, 98, 50],
                canopy_light: [70, 128, 64],
                canopy_accent: [92, 148, 74],
                trunk: [84, 56, 36],
                hills_ground: [116, 126, 82],
                rock_dark: [84, 78, 72],
                rock_mid: [122, 116, 108],
                rock_light: [158, 150, 142],
                snow_cap: [232, 236, 242],
                snow_shade: [190, 198, 212],
                marsh_base: [72, 106, 76],
                marsh_pool: [52, 88, 102],
                marsh_reed: [104, 132, 80],
                steppe_base: [164, 152, 82],
                steppe_speck: [142, 130, 68],
                desert_base: [222, 188, 124],
                desert_dune: [198, 160, 98],
                oasis_grass: [68, 154, 84],
                oasis_water: [62, 178, 192],
                tundra_base: [130, 142, 126],
                tundra_speck: [162, 174, 164],
                salt_base: [222, 222, 212],
                salt_glint: [248, 248, 240],
                farm_soil: [114, 82, 50],
                farm_crop_a: [118, 168, 62],
                farm_crop_b: [166, 188, 72],
                dirt_road: [168, 134, 90],
                dirt_edge: [138, 106, 68],
                cobble_base: [168, 174, 182],
                cobble_light: [196, 202, 210],
                cobble_dark: [130, 136, 146],
                snow_dusted: false,
            },
            Season::Autumn => Self {
                deep_ocean: [36, 62, 110],
                deep_ocean_wave: [66, 102, 154],
                shallow_water: [76, 126, 172],
                shallow_wave: [118, 170, 210],
                river_water: [76, 128, 176],
                river_ripple: [122, 176, 216],
                lake_water: [64, 114, 164],
                beach_sand: [204, 178, 124],
                beach_speck: [180, 152, 100],
                plains_base: [118, 136, 66],
                plains_alt: [106, 124, 58],
                plains_tuft: [138, 148, 74],
                floodplain_base: [104, 132, 64],
                floodplain_alt: [126, 144, 72],
                flower_a: [226, 164, 68],
                flower_b: [204, 108, 72],
                flower_c: [226, 204, 132],
                forest_ground: [96, 86, 48],
                canopy_dark: [98, 54, 28],
                canopy_mid: [176, 94, 34],
                canopy_light: [224, 144, 48],
                canopy_accent: [246, 198, 68],
                trunk: [82, 54, 36],
                hills_ground: [124, 116, 78],
                rock_dark: [82, 76, 72],
                rock_mid: [118, 112, 106],
                rock_light: [152, 146, 138],
                snow_cap: [234, 238, 244],
                snow_shade: [192, 200, 214],
                marsh_base: [86, 100, 72],
                marsh_pool: [56, 86, 98],
                marsh_reed: [134, 126, 74],
                steppe_base: [170, 144, 78],
                steppe_speck: [146, 120, 64],
                desert_base: [214, 180, 120],
                desert_dune: [188, 154, 96],
                oasis_grass: [88, 142, 76],
                oasis_water: [66, 164, 178],
                tundra_base: [142, 146, 136],
                tundra_speck: [184, 190, 186],
                salt_base: [214, 212, 204],
                salt_glint: [238, 238, 232],
                farm_soil: [110, 78, 48],
                farm_crop_a: [206, 164, 60], // Golden autumn harvest!
                farm_crop_b: [228, 190, 82],
                dirt_road: [158, 124, 84],
                dirt_edge: [128, 98, 64],
                cobble_base: [162, 166, 174],
                cobble_light: [190, 194, 202],
                cobble_dark: [124, 128, 138],
                snow_dusted: false,
            },
            Season::Winter => Self {
                deep_ocean: [36, 58, 102],
                deep_ocean_wave: [72, 104, 152],
                shallow_water: [82, 126, 170],
                shallow_wave: [148, 192, 224],
                river_water: [88, 134, 178],
                river_ripple: [164, 204, 234],
                lake_water: [82, 128, 174],
                beach_sand: [192, 182, 152],
                beach_speck: [214, 218, 224],
                plains_base: [150, 176, 164],
                plains_alt: [168, 192, 184],
                plains_tuft: [196, 214, 212],
                floodplain_base: [140, 168, 156],
                floodplain_alt: [164, 188, 180],
                flower_a: [224, 234, 242], // Frost crystals
                flower_b: [206, 220, 232],
                flower_c: [238, 244, 250],
                forest_ground: [114, 138, 132],
                canopy_dark: [42, 72, 64],
                canopy_mid: [58, 94, 82],
                canopy_light: [176, 200, 206], // Snow-frosted pine boughs
                canopy_accent: [224, 236, 244],
                trunk: [76, 56, 44],
                hills_ground: [148, 160, 162],
                rock_dark: [84, 88, 96],
                rock_mid: [122, 128, 136],
                rock_light: [164, 172, 182],
                snow_cap: [242, 246, 252],
                snow_shade: [198, 210, 226],
                marsh_base: [108, 128, 124],
                marsh_pool: [78, 108, 128],
                marsh_reed: [144, 156, 146],
                steppe_base: [166, 170, 148],
                steppe_speck: [204, 212, 214],
                desert_base: [204, 182, 138],
                desert_dune: [182, 158, 114],
                oasis_grass: [96, 144, 114],
                oasis_water: [76, 160, 180],
                tundra_base: [196, 210, 220],
                tundra_speck: [228, 236, 244],
                salt_base: [224, 228, 232],
                salt_glint: [248, 250, 254],
                farm_soil: [106, 86, 72],
                farm_crop_a: [134, 120, 104], // Fallow winter soil
                farm_crop_b: [198, 210, 220], // Snow furrows
                dirt_road: [154, 138, 116],
                dirt_edge: [188, 196, 206],
                cobble_base: [168, 176, 188],
                cobble_light: [208, 216, 226],
                cobble_dark: [130, 138, 152],
                snow_dusted: true,
            },
        }
    }
}

/// Time-of-day ambient RGB multipliers applied before additive torchlight.
#[inline]
pub const fn day_phase_ambient(phase: DayPhase) -> [f32; 3] {
    match phase {
        DayPhase::Dawn => [1.05, 0.94, 0.90],
        DayPhase::Day => [1.00, 1.00, 1.00],
        DayPhase::Dusk => [0.90, 0.77, 0.73],
        DayPhase::Night => [0.46, 0.51, 0.68],
    }
}

#[inline]
fn smoothstep01(t: f32) -> f32 {
    let x = t.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

#[inline]
fn lerp3(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    let s = smoothstep01(t);
    [
        a[0] + (b[0] - a[0]) * s,
        a[1] + (b[1] - a[1]) * s,
        a[2] + (b[2] - a[2]) * s,
    ]
}

/// Smooth continuous ambient tint across the full day cycle (`0.0..1.0`):
/// Dawn (`0.0`) -> Day (`0.33`) -> Dusk (`0.62`) -> readable twilight Night (`0.85`) -> Dawn.
/// When `fast_forward_mode` is `true` (`10x`/`100x`), holds steady daylight to prevent strobing.
pub fn continuous_day_ambient(day_time_01: f32, fast_forward_mode: bool) -> [f32; 3] {
    if fast_forward_mode {
        return [1.0, 1.0, 1.0];
    }
    const DAWN: [f32; 3] = [0.93, 0.88, 0.85];
    const DAY: [f32; 3] = [1.00, 1.00, 1.00];
    const DUSK: [f32; 3] = [0.96, 0.85, 0.75];
    const NIGHT: [f32; 3] = [0.58, 0.62, 0.78];

    let t = day_time_01.rem_euclid(1.0);
    if t < 0.33 {
        lerp3(DAWN, DAY, t / 0.33)
    } else if t < 0.62 {
        lerp3(DAY, DUSK, (t - 0.33) / (0.62 - 0.33))
    } else if t < 0.85 {
        lerp3(DUSK, NIGHT, (t - 0.62) / (0.85 - 0.62))
    } else {
        lerp3(NIGHT, DAWN, (t - 0.85) / (1.0 - 0.85))
    }
}

/// Smooth continuous window/torchlight intensity curve (`0.0..=1.0`) matching `continuous_day_ambient`.
/// Returns `0.0` during `fast_forward_mode` so `10x`/`100x` stays crisp and strobe-free.
pub fn continuous_light_intensity(day_time_01: f32, fast_forward_mode: bool) -> f32 {
    if fast_forward_mode {
        return 0.0;
    }
    let t = day_time_01.rem_euclid(1.0);
    if t < 0.22 {
        // Dawn fading out into bright morning
        0.35 * (1.0 - smoothstep01(t / 0.22))
    } else if t < 0.50 {
        0.0
    } else if t < 0.62 {
        // Golden dusk warming up lanterns
        0.55 * smoothstep01((t - 0.50) / 0.12)
    } else if t < 0.85 {
        // Full twilight glow
        0.55 + 0.45 * smoothstep01((t - 0.62) / (0.85 - 0.62))
    } else {
        // Late night dimming toward dawn
        1.0 - 0.65 * smoothstep01((t - 0.85) / (1.0 - 0.85))
    }
}

/// Whether cottage windows and street lanterns glow warmly.
#[inline]
pub const fn is_lit_phase(phase: DayPhase) -> bool {
    matches!(phase, DayPhase::Dusk | DayPhase::Night)
}

/// Natural character skin tones `(base, shadow, highlight)` for villagers & portraits.
pub const SKIN_TONES: [([u8; 3], [u8; 3], [u8; 3]); 6] = [
    ([244, 208, 180], [208, 164, 134], [254, 226, 204]), // Fair ivory
    ([234, 190, 152], [194, 146, 110], [248, 210, 176]), // Warm peach
    ([216, 168, 126], [176, 126, 88], [234, 188, 148]),  // Olive tan
    ([190, 138, 96], [148, 98, 62], [210, 160, 118]),    // Golden bronze
    ([150, 102, 68], [112, 70, 44], [174, 124, 88]),     // Deep chestnut
    ([110, 72, 48], [76, 46, 30], [136, 94, 66]),        // Rich umber
];

/// Natural hair colors `(base, highlight)` before elder silvering.
pub const HAIR_COLORS: [([u8; 3], [u8; 3]); 8] = [
    ([42, 34, 30], [72, 60, 54]),     // Raven black
    ([86, 56, 34], [122, 84, 52]),    // Chestnut brown
    ([134, 86, 46], [172, 118, 68]),  // Warm brown
    ([198, 160, 82], [228, 196, 116]),// Golden blonde
    ([168, 74, 42], [206, 106, 62]),  // Copper auburn
    ([118, 94, 68], [154, 128, 98]),  // Ash brown
    ([214, 188, 126], [238, 216, 160]),// Flaxen blonde
    ([64, 44, 34], [96, 68, 52]),     // Dark espresso
];

#[inline]
pub fn skin_palette(idx: u8) -> ([u8; 3], [u8; 3], [u8; 3]) {
    SKIN_TONES[(idx as usize) % SKIN_TONES.len()]
}

#[inline]
pub fn hair_palette(idx: u8, age: u16) -> ([u8; 3], [u8; 3]) {
    if age >= 68 {
        ([216, 220, 228], [242, 246, 252]) // Elder white
    } else if age >= 54 {
        let (base, hi) = HAIR_COLORS[(idx as usize) % HAIR_COLORS.len()];
        (lerp_rgb(base, [176, 182, 192], 0.65), lerp_rgb(hi, [216, 222, 232], 0.65))
    } else {
        HAIR_COLORS[(idx as usize) % HAIR_COLORS.len()]
    }
}

/// Custom ambient glow `(rgb, radius_tiles, intensity)` for each of the 12 Mythic Sites.
pub const fn mythic_site_glow(kind: SiteKind) -> ([u8; 3], f32, f32) {
    match kind {
        SiteKind::FallenStar => ([158, 124, 255], 3.0, 0.85),
        SiteKind::HollowOak => ([116, 238, 134], 3.2, 0.80),
        SiteKind::SunlessBarrow => ([122, 216, 174], 2.8, 0.72),
        SiteKind::OraclesSpring => ([120, 214, 255], 3.0, 0.85),
        SiteKind::SunkenVault => ([72, 224, 246], 3.2, 0.90),
        SiteKind::LeviathansGraveyard => ([84, 206, 218], 3.0, 0.75),
        SiteKind::ObsidianForge => ([255, 122, 42], 3.6, 1.00),
        SiteKind::MirrorLake => ([198, 226, 255], 3.0, 0.80),
        SiteKind::GlassSpire => ([178, 244, 255], 3.2, 0.88),
        SiteKind::WeepingMonolith => ([88, 228, 152], 2.9, 0.78),
        SiteKind::EternalBeacon => ([255, 228, 128], 4.2, 1.05),
        SiteKind::CrownOfStones => ([248, 198, 92], 3.0, 0.82),
    }
}
