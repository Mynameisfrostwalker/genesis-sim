//! Procedural pixel-art sprites for all 19 building types (with Dusk/Night lit windows
//! & multi-tile Grand Monuments), visible Scaffolds, atomic single-pass 16x16 Villagers,
//! 6 Vessel classes, Harbor Blockade iron chain & pennant, Siege engines & smoke,
//! Landless Camps, Caravans, Deer herds, and all 12 glowing Mythic Sites.

use crate::palette::{
    darken, hair_palette, lighten, palette_color, rgb_to_rgba, skin_palette, SeasonPalette,
    OUTLINE_DARK,
};
use crate::tiles::{season_index, Sprite};
use genesis_sim::{
    ActivityMode, BuildingKind, CampKind, CarryKind, ClothingStyle, CommonerWork, CraftKind,
    CropKind, CultureAesthetics, FieldMissionKind, GreatWorkKind, HeadwearStyle, LandmarkKind,
    Person, PlazaPropStyle, Season, ShipKind, SiteKind, SocialRole, TownTask,
};

const WINDOW_DARK: [u8; 3] = [44, 52, 72];
const WINDOW_LIT: [u8; 3] = [255, 224, 110];
const WINDOW_LIT_CORE: [u8; 3] = [255, 246, 178];

/// Stack-allocated atomic 16x16 pixel sprite for zero-allocation villager rendering.
pub struct AtomicSprite16 {
    pub pixels: [u8; 16 * 16 * 4],
}

impl AtomicSprite16 {
    #[inline]
    pub fn new() -> Self {
        Self {
            pixels: [0u8; 16 * 16 * 4],
        }
    }

    #[inline]
    fn set(&mut self, x: i32, y: i32, rgba: [u8; 4]) {
        if x < 0 || y < 0 || x >= 16 || y >= 16 {
            return;
        }
        let idx = ((y as usize) * 16 + (x as usize)) * 4;
        self.pixels[idx..idx + 4].copy_from_slice(&rgba);
    }

    #[inline]
    fn set_rgb(&mut self, x: i32, y: i32, rgb: [u8; 3]) {
        self.set(x, y, [rgb[0], rgb[1], rgb[2], 255]);
    }

    #[inline]
    fn fill_rect(&mut self, x: i32, y: i32, w: i32, h: i32, rgb: [u8; 3]) {
        for py in y..(y + h) {
            for px in x..(x + w) {
                self.set_rgb(px, py, rgb);
            }
        }
    }

    #[inline]
    fn hline(&mut self, x0: i32, x1: i32, y: i32, rgb: [u8; 3]) {
        for x in x0..=x1 {
            self.set_rgb(x, y, rgb);
        }
    }

    #[inline]
    fn vline(&mut self, x: i32, y0: i32, y1: i32, rgb: [u8; 3]) {
        for y in y0..=y1 {
            self.set_rgb(x, y, rgb);
        }
    }

    /// Adds a crisp 1px dark outline around the unified villager body silhouette.
    fn add_outline(&mut self) {
        let orig = self.pixels;
        let a = |x: i32, y: i32| -> u8 {
            if x < 0 || y < 0 || x >= 16 || y >= 16 {
                0
            } else {
                orig[((y as usize) * 16 + (x as usize)) * 4 + 3]
            }
        };
        for y in 0..16 {
            for x in 0..16 {
                if a(x, y) == 0
                    && (a(x - 1, y) > 128
                        || a(x + 1, y) > 128
                        || a(x, y - 1) > 128
                        || a(x, y + 1) > 128)
                {
                    self.set(x, y, OUTLINE_DARK);
                }
            }
        }
    }
}

/// Renders a living villager in ONE atomic pass (feet + torso/tunic/cloak + head/skin/eyes
/// + hair/headgear + held role accessories + unified silhouette outline).
impl Default for AtomicSprite16 {
    fn default() -> Self {
        Self::new()
    }
}

///   Physically guarantees zero orphaned floating hair or bodyless clothes!
pub fn render_villager_atomic(
    person: &Person,
    realm_rgb: [u8; 3],
    step_bob: i32,
    show_activity_icon: bool,
) -> AtomicSprite16 {
    render_villager_atomic_cultural(person, realm_rgb, step_bob, show_activity_icon, None, false)
}

/// Extended cultural & seasonal villager renderer applying Material Culture
/// `ClothingStyle`, `HeadwearStyle`, dye accents, and Winter fur mantles.
pub fn render_villager_atomic_cultural(
    person: &Person,
    realm_rgb: [u8; 3],
    step_bob: i32,
    show_activity_icon: bool,
    aesthetics: Option<CultureAesthetics>,
    winter_furs: bool,
) -> AtomicSprite16 {
    let mut s = AtomicSprite16::new();
    let (skin, skin_dk, _) = skin_palette(person.appearance.skin_tone_idx);
    let (hair, hair_hi) = hair_palette(person.appearance.hair_color_idx, person.age);
    let tunic_base = match aesthetics {
        Some(ca) => [
            ((palette_color(person.appearance.tunic_color_idx)[0] as u16 * 3 + ca.primary_rgb[0] as u16 * 2) / 5) as u8,
            ((palette_color(person.appearance.tunic_color_idx)[1] as u16 * 3 + ca.primary_rgb[1] as u16 * 2) / 5) as u8,
            ((palette_color(person.appearance.tunic_color_idx)[2] as u16 * 3 + ca.primary_rgb[2] as u16 * 2) / 5) as u8,
        ],
        None => palette_color(person.appearance.tunic_color_idx),
    };

    let is_child = person.age < 16 || matches!(person.role, SocialRole::Child);
    let is_soldier = matches!(person.activity, ActivityMode::InArmy { .. })
        || person.is_knight
        || matches!(
            person.role,
            SocialRole::Commoner {
                work: CommonerWork::Watchman
            }
        );

    // Subtle ground contact shadow
    for x in 5..=10 {
        s.set(x, 14, [20, 22, 30, 125]);
    }

    let dy = if is_child { 2 } else { 0 } - step_bob.clamp(0, 1);

    // Choose garment palette from role so social classes read immediately at a glance
    let (garment, trim) = match person.role {
        SocialRole::Ruler { .. } => (realm_rgb, [242, 202, 74]), // Royal cloak + gold trim
        SocialRole::Clergy { is_head, .. } => {
            if is_head {
                ([234, 228, 240], [242, 198, 76]) // High Priest white/gold vestments
            } else {
                ([116, 86, 158], [218, 196, 128]) // Clerical purple-indigo robe
            }
        }
        SocialRole::LandedNoble { .. } => (
            lighten(darken(realm_rgb, 0.88), 0.05),
            [234, 194, 86],
        ),
        SocialRole::Burgher { craft, .. } => match craft {
            CraftKind::Blacksmith | CraftKind::MasonBuilder => (tunic_base, [112, 74, 46]),
            CraftKind::Merchant => ([176, 88, 66], [234, 198, 92]),
            CraftKind::Scholar => ([74, 118, 186], [234, 226, 198]),
            CraftKind::Apothecary => ([224, 228, 222], [210, 62, 62]),
            _ => (tunic_base, darken(tunic_base, 0.7)),
        },
        SocialRole::Commoner { .. } => (darken(tunic_base, 0.78), [118, 92, 62]),
        SocialRole::ImpoverishedGentry { .. } => (darken(realm_rgb, 0.65), [168, 152, 116]),
        SocialRole::Outcast { .. } => ([68, 66, 78], [148, 86, 68]),
        SocialRole::Child => (lighten(tunic_base, 0.12), [228, 214, 172]),
    };
    let garment_dk = darken(garment, 0.72);
    let boot = [58, 42, 32];

    // 1. Boots / Feet (anchored at y = 13 + dy)
    s.fill_rect(6, 13 + dy.min(1), 2, 1, boot);
    s.fill_rect(8, 13 + dy.min(1), 2, 1, boot);

    // 2. Torso & Tunic/Robe (atomic body block)
    let body_top = 8 + dy;
    let body_h = if is_child { 4 } else { 5 };
    s.fill_rect(5, body_top, 6, body_h, garment);
    s.vline(5, body_top, body_top + body_h - 1, garment_dk);
    s.vline(10, body_top, body_top + body_h - 1, garment_dk);

    // Role garments / cloaks / aprons
    match person.role {
        SocialRole::Ruler { .. } => {
            // Sweeping royal cloak shoulders & gold belt/hem
            s.vline(4, body_top + 1, body_top + body_h - 1, darken(realm_rgb, 0.8));
            s.vline(11, body_top + 1, body_top + body_h - 1, darken(realm_rgb, 0.8));
            s.hline(6, 9, body_top + 2, trim);
            s.hline(5, 10, body_top + body_h - 1, trim);
        }
        SocialRole::Clergy { .. } => {
            // Central clerical stole
            s.vline(7, body_top, body_top + body_h - 1, trim);
            s.vline(8, body_top, body_top + body_h - 1, trim);
        }
        SocialRole::LandedNoble { .. } => {
            // Diagonal noble sash
            s.set_rgb(6, body_top, trim);
            s.set_rgb(7, body_top + 1, trim);
            s.set_rgb(8, body_top + 2, trim);
            s.set_rgb(9, body_top + 3, trim);
        }
        SocialRole::Burgher {
            craft: CraftKind::Blacksmith | CraftKind::MasonBuilder,
            ..
        } => {
            // Leather craftsman apron
            s.fill_rect(6, body_top + 1, 4, body_h - 1, [118, 76, 46]);
            s.hline(6, 9, body_top + 1, [88, 56, 34]);
        }
        _ => {
            // Belt line
            s.hline(5, 10, body_top + body_h - 2, darken(garment, 0.58));
        }
    }

    // Material Culture ClothingStyle & Seasonal Winter Furs overlay
    if let Some(ca) = aesthetics {
        let acc = ca.accent_rgb;
        match ca.clothing {
            ClothingStyle::FurParka => {
                s.hline(5, 10, body_top, [230, 222, 208]);
                s.hline(5, 10, body_top + body_h - 1, [202, 194, 178]);
            }
            ClothingStyle::KaftanRobe => {
                s.vline(7, body_top, body_top + body_h - 1, acc);
                s.hline(5, 10, body_top + body_h - 1, acc);
            }
            ClothingStyle::TogaSash => {
                s.set_rgb(5, body_top, acc);
                s.set_rgb(6, body_top + 1, acc);
                s.set_rgb(7, body_top + 2, acc);
                s.set_rgb(8, body_top + 3, acc);
            }
            ClothingStyle::QuiltedCoat => {
                s.vline(6, body_top + 1, body_top + body_h - 1, garment_dk);
                s.vline(9, body_top + 1, body_top + body_h - 1, garment_dk);
            }
            ClothingStyle::BrigandineVest => {
                s.set_rgb(6, body_top + 1, [194, 202, 214]);
                s.set_rgb(9, body_top + 1, [194, 202, 214]);
                s.set_rgb(7, body_top + 2, [194, 202, 214]);
                s.set_rgb(8, body_top + 2, [194, 202, 214]);
            }
            ClothingStyle::TunicCloak => {}
        }
    }
    if winter_furs {
        // Warm pale fur mantle around neck & shoulders during Winter!
        s.hline(4, 11, body_top, [234, 228, 216]);
        s.set_rgb(5, body_top + 1, [206, 198, 184]);
        s.set_rgb(10, body_top + 1, [206, 198, 184]);
    }

    // Hands (skin dots at sides)
    s.set_rgb(4, body_top + 2, skin);
    s.set_rgb(11, body_top + 2, skin);

    // 3. Head & Face (atomic on top of shoulders!)
    let head_top = 4 + dy;
    s.fill_rect(6, head_top, 4, 4, skin);
    s.hline(6, 9, head_top + 3, skin_dk); // subtle chin shade
    // Crisp dark eyes
    s.set_rgb(6, head_top + 2, [28, 28, 36]);
    s.set_rgb(9, head_top + 2, [28, 28, 36]);

    // 4. Hair & Headgear (drawn directly atop the head)
    if is_soldier {
        // Steel nasal helmet covering top of head!
        s.fill_rect(5, head_top - 1, 6, 2, [178, 188, 202]);
        s.hline(6, 9, head_top - 1, [224, 232, 242]);
        s.set_rgb(7, head_top + 1, [142, 152, 168]); // nasal guard
        s.set_rgb(8, head_top + 1, [142, 152, 168]);
        // Armored chestplate sheen
        s.fill_rect(6, body_top, 4, 3, [164, 174, 190]);
        s.hline(6, 9, body_top, [212, 220, 232]);
        // Subtle helmet plume so watchmen/soldiers read instantly in battle
        s.set_rgb(7, head_top - 2, realm_rgb);
        s.set_rgb(8, head_top - 2, lighten(realm_rgb, 0.25));
    } else {
        // Natural hair cap
        s.hline(6, 9, head_top, hair);
        s.hline(6, 9, head_top - 1, hair_hi);
        s.set_rgb(5, head_top, hair);
        s.set_rgb(10, head_top, hair);
        if person.gender == genesis_sim::Gender::Female {
            // Longer hair locks framing face
            s.vline(5, head_top, head_top + 3, hair);
            s.vline(10, head_top, head_top + 3, hair);
        }

        // Role headgear
        match person.role {
            SocialRole::Ruler { .. } => {
                // Gleaming 3-point gold crown!
                s.hline(5, 10, head_top - 1, [238, 194, 64]);
                s.set_rgb(5, head_top - 2, [255, 226, 96]);
                s.set_rgb(7, head_top - 2, [255, 236, 128]);
                s.set_rgb(8, head_top - 2, [255, 236, 128]);
                s.set_rgb(10, head_top - 2, [255, 226, 96]);
                s.set_rgb(7, head_top - 1, [224, 62, 68]); // ruby gem
            }
            SocialRole::Clergy { is_head, .. } => {
                if is_head {
                    // Tall golden mitre
                    s.fill_rect(6, head_top - 2, 4, 2, [242, 238, 228]);
                    s.hline(7, 8, head_top - 3, [244, 200, 74]);
                    s.vline(7, head_top - 2, head_top - 1, [244, 200, 74]);
                } else {
                    // Clerical hood
                    s.hline(5, 10, head_top - 1, garment);
                    s.vline(5, head_top, head_top + 2, garment_dk);
                    s.vline(10, head_top, head_top + 2, garment_dk);
                }
            }
            SocialRole::LandedNoble { .. } => {
                // Noble beret / circlet
                s.hline(5, 10, head_top - 1, darken(realm_rgb, 0.85));
                s.set_rgb(9, head_top - 2, [244, 208, 86]); // plume
            }
            SocialRole::Burgher {
                craft: CraftKind::Merchant,
                ..
            } => {
                // Wide merchant travel hat
                s.hline(4, 11, head_top - 1, [146, 96, 54]);
                s.hline(6, 9, head_top - 2, [176, 122, 72]);
            }
            SocialRole::Outcast { .. } => {
                // Dark hood
                s.hline(5, 10, head_top - 1, [54, 54, 66]);
                s.vline(5, head_top, head_top + 2, [54, 54, 66]);
                s.vline(10, head_top, head_top + 2, [54, 54, 66]);
            }
            _ => {
                // Cultural headwear cue for citizens/commoners/artisans
                if let Some(ca) = aesthetics {
                    let hc = ca.primary_rgb;
                    match ca.headwear {
                        HeadwearStyle::Turban => {
                            s.fill_rect(5, head_top - 2, 6, 2, hc);
                            s.hline(6, 9, head_top - 1, ca.accent_rgb);
                        }
                        HeadwearStyle::FurCap => {
                            s.fill_rect(5, head_top - 2, 6, 2, [136, 108, 82]);
                            s.hline(5, 10, head_top - 1, [226, 216, 200]);
                        }
                        HeadwearStyle::KettleHelm => {
                            s.hline(4, 11, head_top - 1, [166, 176, 192]);
                            s.hline(6, 9, head_top - 2, [212, 220, 232]);
                        }
                        HeadwearStyle::Circlet => {
                            s.hline(6, 9, head_top - 1, ca.accent_rgb);
                        }
                        HeadwearStyle::Hood => {
                            s.hline(5, 10, head_top - 1, darken(hc, 0.72));
                            s.set_rgb(5, head_top, darken(hc, 0.72));
                            s.set_rgb(10, head_top, darken(hc, 0.72));
                        }
                        HeadwearStyle::None => {}
                    }
                }
            }
        }
    }

    // 5. Role Accessories (held in hand, joined cleanly to silhouette!)
    if is_soldier {
        // Upright steel spear on right + realm-colored heater shield on left!
        s.vline(12, 2 + dy.max(0), 13, [126, 86, 48]);
        s.set_rgb(12, 1 + dy.max(0), [224, 232, 244]); // spear tip
        s.set_rgb(12, 2 + dy.max(0), [188, 198, 214]);
        // Heater shield
        s.fill_rect(2, body_top, 3, 4, realm_rgb);
        s.set_rgb(3, body_top + 4, realm_rgb);
        s.set_rgb(3, body_top + 1, [242, 210, 88]); // shield boss
    } else {
        match person.role {
            SocialRole::Clergy { .. } => {
                // Pastoral wooden/gold staff
                s.vline(12, 3 + dy, 13, [142, 98, 52]);
                s.set_rgb(12, 2 + dy, [248, 212, 84]);
                s.set_rgb(11, 2 + dy, [248, 212, 84]);
            }
            SocialRole::Burgher {
                craft: CraftKind::Blacksmith | CraftKind::MasonBuilder,
                ..
            } => {
                // Forging hammer in right hand
                s.vline(12, body_top, body_top + 3, [124, 82, 46]);
                s.hline(11, 13, body_top - 1, [168, 176, 188]);
            }
            SocialRole::Burgher {
                craft: CraftKind::Merchant,
                ..
            } => {
                // Travel pack / coin satchel on side
                s.fill_rect(2, body_top + 1, 2, 3, [166, 114, 62]);
                s.set_rgb(2, body_top + 1, [240, 200, 76]);
            }
            SocialRole::Burgher {
                craft: CraftKind::Scholar,
                ..
            } => {
                // Parchment scroll in hand
                s.fill_rect(12, body_top + 1, 2, 3, [238, 228, 196]);
            }
            SocialRole::Commoner {
                work: CommonerWork::FreeholderFarmer | CommonerWork::TenantFarmer,
            } => {
                // Straw hat rim accent
                s.hline(4, 11, head_top - 1, [216, 186, 98]);
            }
            _ => {}
        }
    }

    // 6. Carried Resource / Item Bundle (drawn atomically with villager!)
    match person.carrying {
        CarryKind::None => {}
        CarryKind::Timber => {
            // Warm-brown stacked cut timber logs carried on shoulder/side
            s.fill_rect(1, body_top - 1, 4, 3, [146, 98, 52]);
            s.hline(1, 4, body_top - 1, [182, 128, 72]);
            s.hline(1, 4, body_top + 1, [98, 62, 32]);
            s.set_rgb(4, body_top, [212, 174, 118]); // log endgrain
        }
        CarryKind::Stone => {
            // Dressed pale-grey quarry stone block
            s.fill_rect(1, body_top - 1, 4, 3, [174, 182, 194]);
            s.hline(1, 4, body_top - 1, [218, 224, 234]);
            s.hline(1, 4, body_top + 1, [118, 126, 140]);
        }
        CarryKind::Grain => {
            // Golden tied wheat sheaf
            s.fill_rect(1, body_top - 1, 3, 4, [238, 196, 68]);
            s.vline(2, body_top - 2, body_top + 2, [252, 226, 108]);
            s.hline(1, 3, body_top + 1, [156, 102, 46]); // twine tie
        }
        CarryKind::Scroll => {
            // Ivory envoy scroll tied with crimson seal ribbon
            s.fill_rect(12, body_top - 1, 3, 4, [244, 236, 208]);
            s.hline(12, 14, body_top + 1, [216, 62, 62]);
            s.set_rgb(13, body_top - 1, [255, 250, 236]);
        }
        CarryKind::Torch => {
            // Raised wooden riot/night torch with blazing flame!
            s.vline(13, body_top - 2, body_top + 3, [122, 78, 42]);
            s.fill_rect(12, body_top - 4, 3, 2, [250, 118, 36]);
            s.set_rgb(13, body_top - 5, [255, 232, 106]);
        }
    }

    // 7. Add unified 1px dark pixel-art outline around the whole character!
    s.add_outline();

    // 8. Optional subtle Child of Prophecy star glint or Intimate-Zoom tiny activity pip
    if person.child_of_prophecy {
        s.set_rgb(8, 0, [255, 240, 132]);
        s.set_rgb(7, 1, [255, 216, 92]);
        s.set_rgb(9, 1, [255, 216, 92]);
    } else if show_activity_icon {
        let pip_col: Option<[u8; 3]> = match &person.activity {
            ActivityMode::InTown { task } => match task {
                TownTask::Sleeping => Some([138, 182, 248]),
                TownTask::Working(_) => Some([246, 188, 78]),
                TownTask::TrainingAtArms => Some([238, 102, 98]),
                TownTask::Studying => Some([118, 206, 250]),
                TownTask::Feasting => Some([244, 152, 204]),
                TownTask::Preaching => Some([250, 224, 108]),
                TownTask::Playing => Some([168, 238, 132]),
                TownTask::Exploring => Some([116, 226, 182]),
                TownTask::ChoppingWood => Some([196, 142, 82]),
                TownTask::Hauling => Some([216, 168, 96]),
                TownTask::Fishing => Some([102, 198, 242]),
                TownTask::Patrolling => Some([238, 118, 92]),
                TownTask::Inspecting => Some([212, 174, 248]),
                TownTask::Trading => Some([246, 208, 76]),
                TownTask::Governing
                | TownTask::InspectingEstate(_)
                | TownTask::Socializing
                | TownTask::Foraging
                | TownTask::Idle => None,
            },
            ActivityMode::InFieldMission { mission } => match mission.kind {
                FieldMissionKind::TradeCaravan => Some([246, 208, 76]),
                FieldMissionKind::MythicDelve(_) | FieldMissionKind::RuinDelve(_) => {
                    Some([168, 134, 255])
                }
                _ => Some([132, 224, 156]),
            },
            _ => None,
        };
        if let Some(c) = pip_col {
            s.fill_rect(12, 0, 3, 3, [24, 28, 38]);
            s.set_rgb(13, 1, c);
        }
    }

    s
}

/// Cached procedural sprite atlas for all buildings, vessels, sieges, camps,
/// wildlife, and all 12 glowing Mythic Sites.
pub struct SpriteAtlas {
    /// Dwellings `[tier 0..4][lit 0..2]`
    pub dwellings: [[Sprite; 2]; 4],
    /// Overgrown abandoned dwellings `[tier 0..4]` (when `building.abandoned_years > 0`)
    pub abandoned_dwellings: [Sprite; 4],
    /// Town Halls `[tier 0..4][lit 0..2]` (tier 3 = 24x24 Grand Citadel!)
    pub town_halls: [[Sprite; 2]; 4],
    /// Temples `[tier 0..4][lit 0..2]` (tier 3 = 24x28 Golden-Domed Grand Cathedral!)
    pub temples: [[Sprite; 2]; 4],
    /// Docks `[tier 0..3][lit 0..2]`
    pub docks: [[Sprite; 2]; 3],
    /// Directional Wooden Pier head `[0=N, 1=E, 2=S, 3=W]` jutting out over coastal water!
    pub dock_piers_dir: [Sprite; 4],
    /// Seasonal farms `[season 0..4]`
    pub farms: [Sprite; 4],
    /// 4 distinct crop growth stages (`0..25` tilled, `25..55` sprouts, `55..85` lush, `85..=100` golden ripe)
    pub farm_stages: [Sprite; 4],
    /// 5 distinct crop kinds x 4 seasonal/growth stages `[crop_idx][0=winter fallow, 1=spring, 2=summer, 3=autumn]`
    pub crop_plots: [[Sprite; 4]; 5],
    /// Physical multi-tile pixel-snapped Great Work landmarks `[GreatWorkKind 0..6]`
    pub great_works: [Sprite; 6],
    /// Pastures `[variant 0..2]`
    pub pastures: [Sprite; 2],
    /// Animated campfire `[frame 0..2]`
    pub campfires: [Sprite; 2],
    /// Animated windmill `[frame 0..2][lit 0..2]`
    pub windmills: [[Sprite; 2]; 2],
    /// Other Tier-1 civic & craft buildings `[lit 0..2]`
    pub granary: [Sprite; 2],
    pub well: Sprite,
    pub kiln: [Sprite; 2],
    pub smithy: [Sprite; 2],
    pub weaver: [Sprite; 2],
    pub market: [Sprite; 2],
    pub tavern: [Sprite; 2],
    pub library: [Sprite; 2],
    pub apothecary: [Sprite; 2],
    pub guardhouse: [Sprite; 2],
    pub graveyard: Sprite,
    /// Construction scaffold base (progress bar drawn dynamically)
    pub scaffold: Sprite,
    /// All 6 Ship classes
    pub ships: [Sprite; 6],
    /// Harbor blockade iron chain & crimson crossed-anchor pennant
    pub blockade_chain: Sprite,
    /// Siege weaponry & camp sprites
    pub army_formation: Sprite,
    pub cavalry_rider: Sprite,
    pub caravan_horse: Sprite,
    pub siege_trebuchet: Sprite,
    pub siege_ram: Sprite,
    pub siege_smoke: [Sprite; 2],
    pub tent_mercenary: Sprite,
    pub tent_adventurer: Sprite,
    pub tent_outlaw: Sprite,
    pub caravan_wagon: Sprite,
    pub deer_herd: Sprite,
    pub sheep: Sprite,
    pub cow: Sprite,
    /// Forest wolf predator sprite
    pub wolf: Sprite,
    /// Matching wooden palisade gate & watchtower sprites (for wall_tier == 1)
    pub timber_gate_open: Sprite,
    pub timber_gate_locked: Sprite,
    pub timber_tower: Sprite,
    /// All 12 Mythic Sites `[site_idx 0..12][anim_frame 0..2]`
    pub mythic_sites: [[Sprite; 2]; 12],
    /// All 8 World Landmarks (`LandmarkKind::ALL`)
    pub landmarks: [Sprite; 8],
    /// Historic Battlefield / Event Marker cairn
    pub historic_marker: Sprite,
    /// All 6 Material Culture Plaza Props (`PlazaPropStyle`)
    pub plaza_props: [Sprite; 6],
}

impl SpriteAtlas {
    pub fn new() -> Self {
        let dwellings = std::array::from_fn(|t| [bake_dwelling(t as u8 + 1, false), bake_dwelling(t as u8 + 1, true)]);
        let abandoned_dwellings = std::array::from_fn(|t| bake_abandoned_dwelling(t as u8 + 1));
        let town_halls = std::array::from_fn(|t| [bake_town_hall(t as u8 + 1, false), bake_town_hall(t as u8 + 1, true)]);
        let temples = std::array::from_fn(|t| [bake_temple(t as u8 + 1, false), bake_temple(t as u8 + 1, true)]);
        let docks = std::array::from_fn(|t| [bake_dock(t as u8 + 1, false), bake_dock(t as u8 + 1, true)]);
        let dock_piers_dir = [
            bake_dock_pier_dir(0), // North into water
            bake_dock_pier_dir(1), // East into water
            bake_dock_pier_dir(2), // South into water
            bake_dock_pier_dir(3), // West into water
        ];
        let farms = [
            bake_farm(Season::Spring),
            bake_farm(Season::Summer),
            bake_farm(Season::Autumn),
            bake_farm(Season::Winter),
        ];
        let farm_stages = [
            bake_farm_stage(0),
            bake_farm_stage(1),
            bake_farm_stage(2),
            bake_farm_stage(3),
        ];
        let crop_kinds = [
            CropKind::Wheat,
            CropKind::Flax,
            CropKind::Barley,
            CropKind::Rice,
            CropKind::Rye,
        ];
        let crop_plots = std::array::from_fn(|ci| {
            let ck = crop_kinds[ci];
            [
                bake_crop_plot(ck, 0),
                bake_crop_plot(ck, 1),
                bake_crop_plot(ck, 2),
                bake_crop_plot(ck, 3),
            ]
        });
        let great_works = [
            bake_great_work(GreatWorkKind::DrainMarsh),
            bake_great_work(GreatWorkKind::ClearAncientRuins),
            bake_great_work(GreatWorkKind::DeepCistern),
            bake_great_work(GreatWorkKind::GrandMonument),
            bake_great_work(GreatWorkKind::GreatCathedral),
            bake_great_work(GreatWorkKind::GreatTollBridge),
        ];
        let pastures = [bake_pasture(0), bake_pasture(1)];
        let campfires = [bake_campfire(0), bake_campfire(1)];
        let windmills = [
            [bake_windmill(0, false), bake_windmill(0, true)],
            [bake_windmill(1, false), bake_windmill(1, true)],
        ];
        let ships = [
            bake_ship(ShipKind::FishingBoat),
            bake_ship(ShipKind::TradeCog),
            bake_ship(ShipKind::ExplorerCaravel),
            bake_ship(ShipKind::WarGalley),
            bake_ship(ShipKind::TroopTransport),
            bake_ship(ShipKind::CorsairRaider),
        ];
        let mythic_sites = std::array::from_fn(|idx| {
            let kind = SiteKind::ALL[idx];
            [bake_mythic_site(kind, 0), bake_mythic_site(kind, 1)]
        });

        Self {
            dwellings,
            abandoned_dwellings,
            town_halls,
            temples,
            docks,
            dock_piers_dir,
            farms,
            farm_stages,
            crop_plots,
            great_works,
            pastures,
            campfires,
            windmills,
            granary: [bake_granary(false), bake_granary(true)],
            well: bake_well(),
            kiln: [bake_kiln(0), bake_kiln(1)],
            smithy: [bake_smithy(0), bake_smithy(1)],
            weaver: [bake_weaver(false), bake_weaver(true)],
            market: [bake_market(false), bake_market(true)],
            tavern: [bake_tavern(false), bake_tavern(true)],
            library: [bake_library(false), bake_library(true)],
            apothecary: [bake_apothecary(false), bake_apothecary(true)],
            guardhouse: [bake_guardhouse(false), bake_guardhouse(true)],
            graveyard: bake_graveyard(),
            scaffold: bake_scaffold(),
            ships,
            blockade_chain: bake_blockade_chain(),
            army_formation: bake_army_formation(),
            cavalry_rider: bake_cavalry_rider(),
            caravan_horse: bake_caravan_horse(),
            siege_trebuchet: bake_siege_trebuchet(),
            siege_ram: bake_siege_ram(),
            siege_smoke: [bake_siege_smoke(0), bake_siege_smoke(1)],
            tent_mercenary: bake_camp_tent([196, 72, 72], [238, 200, 82]),
            tent_adventurer: bake_camp_tent([78, 152, 92], [234, 198, 86]),
            tent_outlaw: bake_camp_tent([72, 68, 78], [218, 68, 68]),
            caravan_wagon: bake_caravan_wagon(),
            deer_herd: bake_deer_herd(),
            sheep: bake_sheep(),
            cow: bake_cow(),
            wolf: bake_wolf(),
            timber_gate_open: bake_timber_gate(false),
            timber_gate_locked: bake_timber_gate(true),
            timber_tower: bake_timber_tower(),
            mythic_sites,
            landmarks: LandmarkKind::ALL.map(bake_landmark),
            historic_marker: bake_historic_marker(),
            plaza_props: [
                bake_plaza_prop(PlazaPropStyle::StoneWell),
                bake_plaza_prop(PlazaPropStyle::Runestone),
                bake_plaza_prop(PlazaPropStyle::MarketCanopy),
                bake_plaza_prop(PlazaPropStyle::Fountain),
                bake_plaza_prop(PlazaPropStyle::FireBrazier),
                bake_plaza_prop(PlazaPropStyle::Obelisk),
            ],
        }
    }

    pub fn get_building(
        &self,
        kind: BuildingKind,
        tier: u8,
        season: Season,
        lit: bool,
        anim_frame: u8,
        variant: u8,
    ) -> &Sprite {
        let l = usize::from(lit);
        let f = (anim_frame & 1) as usize;
        let t4 = tier.clamp(1, 4) as usize - 1;
        let t3 = tier.clamp(1, 3) as usize - 1;
        match kind {
            BuildingKind::Dwelling => &self.dwellings[t4][l],
            BuildingKind::FarmPlot => &self.farms[season_index(season)],
            BuildingKind::Pasture => &self.pastures[(variant & 1) as usize],
            BuildingKind::Campfire => &self.campfires[f],
            BuildingKind::TownHall => &self.town_halls[t4][l],
            BuildingKind::Granary => &self.granary[l],
            BuildingKind::Well => &self.well,
            BuildingKind::Kiln => &self.kiln[f],
            BuildingKind::Smithy => &self.smithy[f],
            BuildingKind::Weaver => &self.weaver[l],
            BuildingKind::Windmill => &self.windmills[f][l],
            BuildingKind::Market => &self.market[l],
            BuildingKind::Tavern => &self.tavern[l],
            BuildingKind::Temple => &self.temples[t4][l],
            BuildingKind::Library => &self.library[l],
            BuildingKind::Apothecary => &self.apothecary[l],
            BuildingKind::Guardhouse => &self.guardhouse[l],
            BuildingKind::Dock => &self.docks[t3][l],
            BuildingKind::Graveyard => &self.graveyard,
        }
    }

    #[inline]
    pub fn get_dock_pier_dir(&self, dir: u8) -> &Sprite {
        &self.dock_piers_dir[(dir as usize) & 3]
    }

    #[inline]
    pub fn get_abandoned_dwelling(&self, tier: u8) -> &Sprite {
        let t4 = tier.clamp(1, 4) as usize - 1;
        &self.abandoned_dwellings[t4]
    }

    #[inline]
    pub fn get_landmark(&self, kind: LandmarkKind) -> &Sprite {
        let idx = match kind {
            LandmarkKind::VolcanicCaldera => 0,
            LandmarkKind::IronGatePass => 1,
            LandmarkKind::GrandRiverDelta => 2,
            LandmarkKind::AncientMeteorCrater => 3,
            LandmarkKind::TwinFjords => 4,
            LandmarkKind::SaltFlats => 5,
            LandmarkKind::SunkenCauseway => 6,
            LandmarkKind::SacredMonolith => 7,
        };
        &self.landmarks[idx]
    }

    #[inline]
    pub fn get_plaza_prop(&self, style: PlazaPropStyle) -> &Sprite {
        let idx = match style {
            PlazaPropStyle::StoneWell => 0,
            PlazaPropStyle::Runestone => 1,
            PlazaPropStyle::MarketCanopy => 2,
            PlazaPropStyle::Fountain => 3,
            PlazaPropStyle::FireBrazier => 4,
            PlazaPropStyle::Obelisk => 5,
        };
        &self.plaza_props[idx]
    }

    #[inline]
    pub fn get_farm_by_growth(&self, crop_growth: u8, season: Season) -> &Sprite {
        if season == Season::Winter && crop_growth < 25 {
            return &self.farms[season_index(Season::Winter)];
        }
        let stage = match crop_growth {
            0..=24 => 0,
            25..=54 => 1,
            55..=84 => 2,
            _ => 3,
        };
        &self.farm_stages[stage]
    }

    #[inline]
    pub fn get_farm_by_crop_and_growth(
        &self,
        crop: CropKind,
        crop_growth: u8,
        season: Season,
    ) -> &Sprite {
        let ci = match crop {
            CropKind::Wheat => 0,
            CropKind::Flax => 1,
            CropKind::Barley => 2,
            CropKind::Rice => 3,
            CropKind::Rye => 4,
        };
        let stage = if season == Season::Winter {
            0 // Winter snow-dusted fallow brown furrows
        } else {
            match crop_growth {
                0..=24 => match season {
                    Season::Spring => 1,
                    Season::Summer => 2,
                    Season::Autumn => 3,
                    Season::Winter => 0,
                },
                25..=54 => 1,
                55..=84 => 2,
                _ => 3,
            }
        };
        &self.crop_plots[ci][stage]
    }

    #[inline]
    pub fn get_great_work(&self, kind: GreatWorkKind) -> &Sprite {
        let idx = match kind {
            GreatWorkKind::DrainMarsh => 0,
            GreatWorkKind::ClearAncientRuins => 1,
            GreatWorkKind::DeepCistern => 2,
            GreatWorkKind::GrandMonument => 3,
            GreatWorkKind::GreatCathedral => 4,
            GreatWorkKind::GreatTollBridge => 5,
        };
        &self.great_works[idx]
    }

    #[inline]
    pub fn get_ship(&self, kind: ShipKind) -> &Sprite {
        let idx = match kind {
            ShipKind::FishingBoat => 0,
            ShipKind::TradeCog => 1,
            ShipKind::ExplorerCaravel => 2,
            ShipKind::WarGalley => 3,
            ShipKind::TroopTransport => 4,
            ShipKind::CorsairRaider => 5,
        };
        &self.ships[idx]
    }

    #[inline]
    pub fn get_camp_tent(&self, kind: CampKind) -> &Sprite {
        match kind {
            CampKind::MercenaryCompany => &self.tent_mercenary,
            CampKind::AdventurerBand => &self.tent_adventurer,
            CampKind::OutlawBand => &self.tent_outlaw,
        }
    }

    #[inline]
    pub fn get_mythic_site(&self, kind: SiteKind, anim_frame: u8) -> &Sprite {
        let idx = site_index(kind);
        &self.mythic_sites[idx][(anim_frame & 1) as usize]
    }
}

impl Default for SpriteAtlas {
    fn default() -> Self {
        Self::new()
    }
}

#[inline]
pub const fn site_index(kind: SiteKind) -> usize {
    match kind {
        SiteKind::FallenStar => 0,
        SiteKind::HollowOak => 1,
        SiteKind::SunlessBarrow => 2,
        SiteKind::OraclesSpring => 3,
        SiteKind::SunkenVault => 4,
        SiteKind::LeviathansGraveyard => 5,
        SiteKind::ObsidianForge => 6,
        SiteKind::MirrorLake => 7,
        SiteKind::GlassSpire => 8,
        SiteKind::WeepingMonolith => 9,
        SiteKind::EternalBeacon => 10,
        SiteKind::CrownOfStones => 11,
    }
}

fn draw_window(s: &mut Sprite, x: i32, y: i32, w: i32, h: i32, lit: bool) {
    let col = if lit { WINDOW_LIT } else { WINDOW_DARK };
    s.fill_rect(x, y, w, h, rgb_to_rgba(col, 255));
    if lit && w >= 2 && h >= 2 {
        s.set_rgb(x, y, WINDOW_LIT_CORE);
    }
}

// ============================================================================
// 19 Building Sprites
// ============================================================================

fn bake_dwelling(tier: u8, lit: bool) -> Sprite {
    let mut s = Sprite::new(16, 16);
    match tier {
        1 => {
            // Mud Hut (warm brown thatch roof + mud walls, matching Pelgorwick!)
            let thatch_hi = [204, 166, 86];
            let thatch = [174, 134, 62];
            let mud = [166, 132, 92];
            s.fill_rect(3, 8, 10, 6, rgb_to_rgba(mud, 255));
            // Conical/gable thatch roof
            s.hline(6, 9, 3, rgb_to_rgba(thatch_hi, 255));
            s.hline(4, 11, 4, rgb_to_rgba(thatch_hi, 255));
            s.hline(3, 12, 5, rgb_to_rgba(thatch, 255));
            s.hline(2, 13, 6, rgb_to_rgba(thatch, 255));
            s.hline(2, 13, 7, rgb_to_rgba(darken(thatch, 0.8), 255));
            // Door + tiny window
            s.fill_rect(7, 10, 2, 4, [76, 52, 34, 255]);
            draw_window(&mut s, 4, 10, 2, 2, lit);
        }
        2 => {
            // Timber Cottage (warm pitched shingle roof + half-timbered plaster walls)
            let roof_hi = [166, 108, 66];
            let roof = [134, 82, 48];
            let wall = [214, 196, 164];
            let beam = [96, 64, 40];
            s.fill_rect(2, 7, 12, 7, rgb_to_rgba(wall, 255));
            s.vline(2, 7, 13, rgb_to_rgba(beam, 255));
            s.vline(13, 7, 13, rgb_to_rgba(beam, 255));
            s.hline(2, 13, 7, rgb_to_rgba(beam, 255));
            // Pitched timber roof
            s.hline(5, 10, 2, rgb_to_rgba(roof_hi, 255));
            s.hline(3, 12, 3, rgb_to_rgba(roof_hi, 255));
            s.hline(2, 13, 4, rgb_to_rgba(roof, 255));
            s.hline(1, 14, 5, rgb_to_rgba(roof, 255));
            s.hline(1, 14, 6, rgb_to_rgba(darken(roof, 0.75), 255));
            s.fill_rect(7, 10, 2, 4, [82, 54, 34, 255]);
            draw_window(&mut s, 4, 9, 2, 2, lit);
            draw_window(&mut s, 10, 9, 2, 2, lit);
        }
        3 => {
            // Stone Cottage (iconic pale stone walls + slate-blue roof + warm glowing windows!)
            let roof_hi = [114, 132, 164];
            let roof = [84, 100, 132];
            let stone = [208, 212, 218];
            let stone_dk = [168, 174, 184];
            s.fill_rect(2, 7, 12, 7, rgb_to_rgba(stone, 255));
            s.hline(2, 13, 13, rgb_to_rgba(stone_dk, 255));
            // Slate blue roof
            s.hline(5, 10, 2, rgb_to_rgba(roof_hi, 255));
            s.hline(3, 12, 3, rgb_to_rgba(roof_hi, 255));
            s.hline(2, 13, 4, rgb_to_rgba(roof, 255));
            s.hline(1, 14, 5, rgb_to_rgba(roof, 255));
            s.hline(1, 14, 6, rgb_to_rgba(darken(roof, 0.78), 255));
            // Chimney
            s.fill_rect(11, 2, 2, 3, [146, 150, 158, 255]);
            s.fill_rect(7, 10, 2, 4, [92, 62, 42, 255]);
            draw_window(&mut s, 4, 9, 2, 2, lit);
            draw_window(&mut s, 10, 9, 2, 2, lit);
        }
        _ => {
            // Tier 4 Noble Estate (rich crimson-slate roof, white ashlar stone, gold trim, twin chimneys)
            let roof_hi = [168, 72, 78];
            let roof = [132, 52, 58];
            let stone = [226, 224, 216];
            let gold = [232, 192, 78];
            s.fill_rect(1, 6, 14, 8, rgb_to_rgba(stone, 255));
            s.hline(1, 14, 6, rgb_to_rgba(gold, 255));
            // Twin chimneys
            s.fill_rect(2, 1, 2, 4, [148, 150, 158, 255]);
            s.fill_rect(12, 1, 2, 4, [148, 150, 158, 255]);
            // Grand hipped roof
            s.hline(4, 11, 2, rgb_to_rgba(roof_hi, 255));
            s.hline(2, 13, 3, rgb_to_rgba(roof_hi, 255));
            s.hline(1, 14, 4, rgb_to_rgba(roof, 255));
            s.hline(1, 14, 5, rgb_to_rgba(darken(roof, 0.8), 255));
            s.fill_rect(7, 10, 2, 4, [106, 68, 42, 255]);
            draw_window(&mut s, 3, 8, 2, 2, lit);
            draw_window(&mut s, 7, 7, 2, 2, lit);
            draw_window(&mut s, 11, 8, 2, 2, lit);
        }
    }
    s.add_outline(OUTLINE_DARK);
    s
}

fn bake_farm(season: Season) -> Sprite {
    let pal = SeasonPalette::for_season(season);
    let mut s = Sprite::filled(16, 16, pal.farm_soil);
    // Crisp horizontal tilled furrows with seasonal crop rows (matching all screenshots!)
    s.stroke_rect(0, 0, 16, 16, rgb_to_rgba(darken(pal.farm_soil, 0.72), 255));
    for row in 0..4 {
        let y = 2 + row * 3;
        let col = if row % 2 == 0 {
            pal.farm_crop_a
        } else {
            pal.farm_crop_b
        };
        s.hline(2, 13, y, rgb_to_rgba(col, 255));
        s.hline(2, 13, y + 1, rgb_to_rgba(darken(col, 0.85), 255));
        // Subtle texture flecks along row
        for x in (3..13).step_by(3) {
            s.set_rgb(x + (row % 2), y, lighten(col, 0.18));
        }
    }
    s
}

fn bake_pasture(variant: u8) -> Sprite {
    let mut s = Sprite::new(16, 16);
    let fence = [132, 92, 54];
    let fence_hi = [166, 120, 72];
    // Timber rail fence around pasture edges
    s.hline(1, 14, 1, rgb_to_rgba(fence_hi, 255));
    s.hline(1, 14, 2, rgb_to_rgba(fence, 255));
    s.hline(1, 14, 13, rgb_to_rgba(fence_hi, 255));
    s.hline(1, 14, 14, rgb_to_rgba(fence, 255));
    s.vline(1, 1, 14, rgb_to_rgba(fence, 255));
    s.vline(14, 1, 14, rgb_to_rgba(fence, 255));
    // Fence posts
    for &(px, py) in &[(1, 1), (8, 1), (14, 1), (1, 13), (14, 13)] {
        s.fill_rect(px, py, 2, 2, rgb_to_rgba(darken(fence, 0.75), 255));
    }
    if variant == 0 {
        // Two adorable white woolly sheep!
        for &(sx, sy) in &[(4, 6), (9, 9)] {
            s.fill_rect(sx, sy, 3, 2, [242, 240, 232, 255]);
            s.set_rgb(sx + 3, sy, [54, 48, 44]); // tiny head
            s.set_rgb(sx, sy + 2, [54, 48, 44]);
            s.set_rgb(sx + 2, sy + 2, [54, 48, 44]);
        }
    } else {
        // Two warm brown/spotted cattle!
        for &(cx, cy) in &[(4, 9), (9, 5)] {
            s.fill_rect(cx, cy, 3, 2, [152, 98, 58, 255]);
            s.set_rgb(cx + 1, cy, [234, 224, 206]); // spotted patch
            s.set_rgb(cx + 3, cy, [104, 64, 38]);
            s.set_rgb(cx, cy + 2, [74, 48, 30]);
            s.set_rgb(cx + 2, cy + 2, [74, 48, 30]);
        }
    }
    s
}

fn bake_campfire(frame: u8) -> Sprite {
    let mut s = Sprite::new(16, 16);
    // Ring of hearth stones
    s.fill_circle(8, 10, 4, [108, 112, 120, 255]);
    s.fill_circle(8, 10, 2, [68, 42, 26, 255]);
    // Crossed logs
    s.line(5, 11, 11, 9, [118, 76, 42, 255]);
    s.line(5, 9, 11, 11, [98, 62, 34, 255]);
    // Flickering flames
    let tip_x = if frame == 0 { 8 } else { 7 };
    s.fill_rect(6, 7, 4, 3, [242, 116, 36, 255]);
    s.fill_rect(7, 5, 2, 4, [255, 198, 62, 255]);
    s.set_rgb(tip_x, 4, [255, 244, 152]);
    s.set_rgb(if frame == 0 { 10 } else { 5 }, 5, [255, 162, 54]); // rising spark
    s.add_outline(OUTLINE_DARK);
    s
}

fn bake_town_hall(tier: u8, lit: bool) -> Sprite {
    match tier {
        1 => {
            // Moot Hall (sturdy timber longhouse)
            let mut s = Sprite::new(16, 16);
            s.fill_rect(2, 6, 12, 8, [164, 122, 74, 255]);
            s.hline(4, 11, 2, [196, 146, 74, 255]);
            s.hline(2, 13, 3, [172, 122, 58, 255]);
            s.hline(1, 14, 4, [142, 96, 46, 255]);
            s.hline(1, 14, 5, [112, 74, 36, 255]);
            s.fill_rect(6, 9, 4, 5, [76, 50, 32, 255]);
            draw_window(&mut s, 3, 8, 2, 2, lit);
            draw_window(&mut s, 11, 8, 2, 2, lit);
            s.add_outline(OUTLINE_DARK);
            s
        }
        2 => {
            // Burgess Keep (stone base + timber hall + gold banner)
            let mut s = Sprite::new(16, 16);
            s.fill_rect(2, 6, 12, 8, [194, 198, 204, 255]);
            s.fill_rect(1, 4, 14, 3, [96, 114, 148, 255]);
            s.hline(3, 12, 3, [126, 146, 182, 255]);
            // Roof banner mast
            s.vline(8, 0, 3, [92, 62, 36, 255]);
            s.fill_rect(9, 0, 3, 2, [238, 192, 68, 255]);
            s.fill_rect(6, 10, 4, 4, [82, 54, 34, 255]);
            draw_window(&mut s, 3, 8, 2, 2, lit);
            draw_window(&mut s, 11, 8, 2, 2, lit);
            s.add_outline(OUTLINE_DARK);
            s
        }
        3 => {
            // Stone Keep (crenellated fortified keep with twin side towers)
            let mut s = Sprite::with_anchor(16, 20, 0, -4);
            let hi = [220, 226, 234];
            let mid = [184, 192, 204];
            let dk = [132, 140, 154];
            // Side turrets
            s.fill_rect(1, 3, 4, 15, rgb_to_rgba(mid, 255));
            s.fill_rect(11, 3, 4, 15, rgb_to_rgba(mid, 255));
            // Center keep
            s.fill_rect(4, 5, 8, 13, rgb_to_rgba(hi, 255));
            s.hline(1, 4, 2, rgb_to_rgba(hi, 255));
            s.hline(11, 14, 2, rgb_to_rgba(hi, 255));
            s.hline(5, 10, 4, rgb_to_rgba(dk, 255));
            // Arched doorway + lit windows
            s.fill_rect(6, 13, 4, 5, [52, 44, 42, 255]);
            draw_window(&mut s, 6, 8, 4, 2, lit);
            draw_window(&mut s, 2, 7, 2, 2, lit);
            draw_window(&mut s, 12, 7, 2, 2, lit);
            // Gold finial flag
            s.vline(8, 0, 4, OUTLINE_DARK);
            s.fill_rect(9, 0, 4, 2, [242, 198, 74, 255]);
            s.add_outline(OUTLINE_DARK);
            s
        }
        _ => {
            // Tier 4 Grand Citadel (24x24 imposing multi-tower white/gold royal castle!)
            let mut s = Sprite::with_anchor(24, 24, -4, -8);
            let hi = [232, 236, 242];
            let mid = [194, 202, 214];
            let dk = [136, 144, 160];
            let slate = [76, 102, 154];
            let gold = [242, 198, 72];
            // Outer twin towers
            s.fill_rect(2, 7, 5, 15, rgb_to_rgba(mid, 255));
            s.fill_rect(17, 7, 5, 15, rgb_to_rgba(mid, 255));
            // Conical blue spires on twin towers
            s.hline(3, 5, 5, rgb_to_rgba(slate, 255));
            s.hline(2, 6, 6, rgb_to_rgba(slate, 255));
            s.set_rgb(4, 4, gold);
            s.hline(18, 20, 5, rgb_to_rgba(slate, 255));
            s.hline(17, 21, 6, rgb_to_rgba(slate, 255));
            s.set_rgb(19, 4, gold);
            // Central soaring donjon
            s.fill_rect(7, 4, 10, 18, rgb_to_rgba(hi, 255));
            s.hline(7, 16, 3, rgb_to_rgba(gold, 255));
            s.hline(8, 15, 2, rgb_to_rgba(slate, 255));
            s.hline(10, 13, 1, rgb_to_rgba(gold, 255));
            // Grand arched gate & shading
            s.hline(2, 21, 21, rgb_to_rgba(dk, 255));
            s.fill_rect(9, 15, 6, 7, [48, 42, 46, 255]);
            s.hline(10, 13, 14, [48, 42, 46, 255]);
            // Glowing palace windows
            draw_window(&mut s, 9, 7, 2, 3, lit);
            draw_window(&mut s, 13, 7, 2, 3, lit);
            draw_window(&mut s, 3, 11, 2, 2, lit);
            draw_window(&mut s, 19, 11, 2, 2, lit);
            s.add_outline(OUTLINE_DARK);
            s
        }
    }
}


fn bake_temple(tier: u8, lit: bool) -> Sprite {
    match tier {
        1 => {
            // Wayside Shrine
            let mut s = Sprite::new(16, 16);
            s.fill_rect(4, 11, 8, 3, [158, 164, 172, 255]);
            s.fill_rect(6, 5, 4, 6, [196, 200, 208, 255]);
            s.vline(8, 2, 6, [242, 202, 78, 255]);
            s.hline(6, 10, 3, [242, 202, 78, 255]);
            if lit {
                s.set_rgb(7, 9, WINDOW_LIT);
                s.set_rgb(8, 9, WINDOW_LIT_CORE);
            }
            s.add_outline(OUTLINE_DARK);
            s
        }
        2 => {
            // Parish Chapel (purple-slate roof + gold cross, matching Dramoor/Elvale!)
            let mut s = Sprite::new(16, 16);
            let roof = [122, 86, 158];
            let wall = [214, 212, 206];
            s.fill_rect(3, 7, 10, 7, rgb_to_rgba(wall, 255));
            s.hline(6, 9, 3, rgb_to_rgba(lighten(roof, 0.16), 255));
            s.hline(4, 11, 4, rgb_to_rgba(roof, 255));
            s.hline(3, 12, 5, rgb_to_rgba(roof, 255));
            s.hline(2, 13, 6, rgb_to_rgba(darken(roof, 0.78), 255));
            // Gold cross atop gable
            s.vline(8, 0, 3, [244, 206, 82, 255]);
            s.hline(7, 9, 1, [244, 206, 82, 255]);
            s.fill_rect(7, 10, 2, 4, [84, 56, 40, 255]);
            draw_window(&mut s, 4, 9, 2, 2, lit);
            draw_window(&mut s, 10, 9, 2, 2, lit);
            s.add_outline(OUTLINE_DARK);
            s
        }
        3 => {
            // Stone Abbey (bell tower + cloister roof)
            let mut s = Sprite::with_anchor(16, 20, 0, -4);
            let roof = [92, 112, 162];
            let wall = [220, 222, 226];
            s.fill_rect(2, 10, 12, 8, rgb_to_rgba(wall, 255));
            s.fill_rect(5, 4, 6, 8, rgb_to_rgba(wall, 255));
            s.hline(1, 14, 9, rgb_to_rgba(roof, 255));
            s.hline(5, 10, 3, rgb_to_rgba(roof, 255));
            s.vline(8, 0, 3, [244, 204, 78, 255]);
            s.hline(7, 9, 1, [244, 204, 78, 255]);
            s.fill_rect(7, 14, 2, 4, [72, 50, 36, 255]);
            draw_window(&mut s, 7, 6, 2, 2, lit);
            draw_window(&mut s, 3, 12, 2, 2, lit);
            draw_window(&mut s, 11, 12, 2, 2, lit);
            s.add_outline(OUTLINE_DARK);
            s
        }
        _ => {
            // Tier 4 Grand Cathedral (24x28 iconic golden-domed cathedral matching Dramoor!)
            let mut s = Sprite::with_anchor(24, 28, -4, -12);
            let marble = [236, 238, 242];
            let shade = [194, 200, 212];
            let roof_blue = [74, 116, 186];
            let gold = [248, 206, 72];
            let gold_hi = [255, 236, 138];

            // Wide cathedral nave & side buttresses
            s.fill_rect(2, 14, 20, 12, rgb_to_rgba(marble, 255));
            s.hline(2, 21, 25, rgb_to_rgba(shade, 255));
            s.fill_rect(1, 12, 22, 3, rgb_to_rgba(roof_blue, 255));
            // Upper sanctuary drum
            s.fill_rect(6, 8, 12, 7, rgb_to_rgba(marble, 255));
            s.hline(6, 17, 11, rgb_to_rgba(gold, 255));
            // Gleaming Golden Dome!
            s.fill_circle(12, 7, 4, rgb_to_rgba(gold, 255));
            s.fill_circle(11, 6, 2, rgb_to_rgba(gold_hi, 255));
            // Tall golden cross spire
            s.vline(12, 0, 4, rgb_to_rgba(gold_hi, 255));
            s.hline(10, 14, 2, rgb_to_rgba(gold, 255));
            // Rose stained-glass window & grand arched doors
            draw_window(&mut s, 10, 15, 4, 4, lit);
            draw_window(&mut s, 4, 17, 2, 4, lit);
            draw_window(&mut s, 18, 17, 2, 4, lit);
            s.fill_rect(10, 21, 4, 5, [54, 44, 48, 255]);
            s.add_outline(OUTLINE_DARK);
            s
        }
    }
}


fn bake_dock_pier_dir(dir: u8) -> Sprite {
    let mut s = Sprite::new(16, 16);
    let wood = [156, 108, 60];
    let wood_dk = [104, 68, 36];
    let post = [74, 48, 28];
    match dir {
        0 => {
            // Jutting NORTH (bottom edge connects to land, extends toward top)
            s.fill_rect(4, 3, 8, 13, rgb_to_rgba(wood, 255));
            for y in (5..16).step_by(3) {
                s.hline(4, 11, y, rgb_to_rgba(wood_dk, 255));
            }
            s.fill_rect(4, 3, 2, 2, rgb_to_rgba(post, 255));
            s.fill_rect(10, 3, 2, 2, rgb_to_rgba(post, 255));
            s.fill_rect(6, 7, 4, 3, [196, 154, 88, 255]);
        }
        1 => {
            // Jutting EAST (left edge connects to land, extends toward right)
            s.fill_rect(0, 4, 13, 8, rgb_to_rgba(wood, 255));
            for x in (0..13).step_by(3) {
                s.vline(x, 4, 11, rgb_to_rgba(wood_dk, 255));
            }
            s.fill_rect(11, 4, 2, 2, rgb_to_rgba(post, 255));
            s.fill_rect(11, 10, 2, 2, rgb_to_rgba(post, 255));
            s.fill_rect(4, 6, 3, 4, [196, 154, 88, 255]);
        }
        2 => {
            // Jutting SOUTH (top edge connects to land, extends toward bottom)
            s.fill_rect(4, 0, 8, 13, rgb_to_rgba(wood, 255));
            for y in (0..13).step_by(3) {
                s.hline(4, 11, y, rgb_to_rgba(wood_dk, 255));
            }
            s.fill_rect(4, 11, 2, 2, rgb_to_rgba(post, 255));
            s.fill_rect(10, 11, 2, 2, rgb_to_rgba(post, 255));
            s.fill_rect(6, 5, 4, 3, [196, 154, 88, 255]);
        }
        _ => {
            // Jutting WEST (right edge connects to land, extends toward left)
            s.fill_rect(3, 4, 13, 8, rgb_to_rgba(wood, 255));
            for x in (5..16).step_by(3) {
                s.vline(x, 4, 11, rgb_to_rgba(wood_dk, 255));
            }
            s.fill_rect(3, 4, 2, 2, rgb_to_rgba(post, 255));
            s.fill_rect(3, 10, 2, 2, rgb_to_rgba(post, 255));
            s.fill_rect(8, 6, 3, 4, [196, 154, 88, 255]);
        }
    }
    s.add_outline(OUTLINE_DARK);
    s
}

fn bake_dock(tier: u8, lit: bool) -> Sprite {
    let mut s = Sprite::new(16, 16);
    let wood = [156, 108, 60];
    let wood_dk = [104, 68, 36];
    let stone = [184, 192, 204];
    match tier {
        1 => {
            // Wooden Pier jutting over coastal water (matching Pelgorwick & Raburg!)
            s.fill_rect(4, 2, 8, 12, rgb_to_rgba(wood, 255));
            for y in (3..14).step_by(3) {
                s.hline(4, 11, y, rgb_to_rgba(wood_dk, 255));
            }
            // Corner mooring posts
            for &(px, py) in &[(4, 2), (11, 2), (4, 12), (11, 12)] {
                s.fill_rect(px, py, 2, 2, [74, 48, 28, 255]);
            }
            // Cargo crate on pier
            s.fill_rect(6, 5, 4, 3, [196, 154, 88, 255]);
        }
        2 => {
            // Stone Harbour (dressed stone quay + timber warehouse + loading crane)
            s.fill_rect(2, 2, 12, 12, rgb_to_rgba(stone, 255));
            s.hline(2, 13, 2, [218, 224, 234, 255]);
            s.hline(2, 13, 13, [126, 134, 148, 255]);
            // Harbour warehouse roof
            s.fill_rect(3, 3, 6, 5, [154, 88, 56, 255]);
            draw_window(&mut s, 5, 6, 2, 2, lit);
            // Wooden crane arm
            s.vline(11, 4, 11, rgb_to_rgba(wood_dk, 255));
            s.hline(9, 13, 4, rgb_to_rgba(wood, 255));
            s.set_rgb(13, 6, [238, 198, 86]);
        }
        _ => {
            // Tier 3 Grand Port (grand twin stone breakwaters + harbor lantern + crane)
            s.fill_rect(1, 2, 14, 12, rgb_to_rgba(stone, 255));
            s.hline(1, 14, 2, [232, 236, 244, 255]);
            // Harbour customs house
            s.fill_rect(2, 3, 7, 6, [76, 112, 168, 255]);
            draw_window(&mut s, 4, 6, 3, 2, lit);
            // Harbor lighthouse beacon post
            s.fill_rect(11, 3, 3, 8, [224, 228, 234, 255]);
            s.fill_rect(11, 1, 3, 2, rgb_to_rgba(if lit { WINDOW_LIT } else { [242, 198, 82] }, 255));
        }
    }
    s.add_outline(OUTLINE_DARK);
    s
}

fn bake_granary(lit: bool) -> Sprite {
    let mut s = Sprite::new(16, 16);
    // Warm golden domed grain silo & timber barn
    s.fill_rect(3, 7, 10, 7, [186, 142, 82, 255]);
    s.hline(5, 10, 3, [236, 198, 96, 255]);
    s.hline(3, 12, 4, [218, 178, 78, 255]);
    s.hline(2, 13, 5, [196, 154, 66, 255]);
    s.hline(2, 13, 6, [164, 124, 52, 255]);
    // Timber bands & doorway
    s.hline(3, 12, 9, [118, 82, 46, 255]);
    s.fill_rect(6, 10, 4, 4, [82, 54, 34, 255]);
    if lit {
        s.set_rgb(4, 11, WINDOW_LIT);
    }
    // Grain sacks beside door
    s.fill_rect(11, 12, 2, 2, [236, 214, 142, 255]);
    s.add_outline(OUTLINE_DARK);
    s
}

fn bake_well() -> Sprite {
    let mut s = Sprite::new(16, 16);
    // Circular stone well curb + blue water center + wooden bucket roof
    s.fill_circle(8, 10, 4, [168, 174, 184, 255]);
    s.fill_circle(8, 10, 2, [64, 132, 194, 255]);
    s.set_rgb(7, 9, [138, 202, 240]);
    // Timber posts & small pitched roof
    s.vline(4, 4, 10, [112, 74, 42, 255]);
    s.vline(12, 4, 10, [112, 74, 42, 255]);
    s.hline(5, 11, 3, [162, 104, 60, 255]);
    s.hline(3, 13, 4, [134, 82, 46, 255]);
    s.add_outline(OUTLINE_DARK);
    s
}

fn bake_kiln(frame: u8) -> Sprite {
    let mut s = Sprite::new(16, 16);
    // Iconic orange-terracotta beehive pottery kiln (matching screenshots!)
    let brick_hi = [218, 124, 68];
    let brick = [184, 92, 46];
    let brick_dk = [132, 62, 34];
    s.fill_circle(8, 10, 5, rgb_to_rgba(brick, 255));
    s.fill_circle(7, 8, 3, rgb_to_rgba(brick_hi, 255));
    s.fill_rect(3, 11, 10, 3, rgb_to_rgba(brick_dk, 255));
    // Chimney top & smoke wisp
    s.fill_rect(7, 4, 2, 2, rgb_to_rgba(brick_dk, 255));
    let sx = if frame == 0 { 8 } else { 9 };
    s.set(sx, 2, [196, 200, 208, 175]);
    s.set(sx - 1, 3, [172, 176, 184, 145]);
    // Glowing hot orange kiln mouth!
    s.fill_rect(6, 10, 4, 4, [248, 116, 36, 255]);
    s.fill_rect(7, 11, 2, 2, [255, 224, 92, 255]);
    s.add_outline(OUTLINE_DARK);
    s
}

fn bake_smithy(frame: u8) -> Sprite {
    let mut s = Sprite::new(16, 16);
    // Dark stone forge workshop with fiery orange furnace & anvil
    s.fill_rect(2, 6, 12, 8, [122, 126, 136, 255]);
    s.fill_rect(1, 4, 14, 3, [82, 86, 98, 255]);
    // Chimney with rising orange spark
    s.fill_rect(11, 1, 3, 4, [96, 100, 112, 255]);
    s.set_rgb(12, if frame == 0 { 0 } else { 1 }, [255, 166, 54]);
    // Glowing forge hearth mouth
    s.fill_rect(3, 9, 4, 5, [238, 92, 32, 255]);
    s.fill_rect(4, 10, 2, 3, [255, 214, 84, 255]);
    // Crisp dark iron anvil silhouette on right
    s.hline(9, 13, 10, [64, 68, 78, 255]);
    s.fill_rect(10, 11, 2, 3, [54, 58, 68, 255]);
    s.add_outline(OUTLINE_DARK);
    s
}

fn bake_weaver(lit: bool) -> Sprite {
    let mut s = Sprite::new(16, 16);
    s.fill_rect(2, 6, 12, 8, [206, 188, 158, 255]);
    s.fill_rect(1, 4, 14, 3, [112, 86, 146, 255]);
    // Colorful hanging woven cloth bolts
    s.fill_rect(3, 9, 2, 4, [218, 78, 86, 255]);
    s.fill_rect(6, 9, 2, 4, [238, 194, 74, 255]);
    s.fill_rect(9, 9, 2, 4, [78, 156, 218, 255]);
    draw_window(&mut s, 11, 8, 2, 2, lit);
    s.add_outline(OUTLINE_DARK);
    s
}

fn bake_windmill(frame: u8, lit: bool) -> Sprite {
    let mut s = Sprite::with_anchor(16, 20, 0, -4);
    // Tapered pale stone/cream tower
    s.fill_rect(5, 7, 6, 11, [218, 212, 198, 255]);
    s.fill_rect(6, 5, 4, 3, [154, 102, 62, 255]);
    s.fill_rect(7, 14, 2, 4, [82, 54, 34, 255]);
    draw_window(&mut s, 7, 10, 2, 2, lit);

    // Crisp rotating 4-blade timber-and-canvas windmill sails! (matching Dramoor & Broby!)
    let sail = [244, 236, 212];
    let spar = [128, 86, 48];
    let cx = 8;
    let cy = 8;
    if frame == 0 {
        // '+' orientation
        s.vline(cx, cy - 6, cy + 6, rgb_to_rgba(spar, 255));
        s.hline(cx - 6, cx + 6, cy, rgb_to_rgba(spar, 255));
        s.fill_rect(cx + 1, cy - 6, 2, 4, rgb_to_rgba(sail, 255));
        s.fill_rect(cx - 3, cy + 2, 2, 4, rgb_to_rgba(sail, 255));
        s.fill_rect(cx + 2, cy + 1, 4, 2, rgb_to_rgba(sail, 255));
        s.fill_rect(cx - 6, cy - 3, 4, 2, rgb_to_rgba(sail, 255));
    } else {
        // 'x' rotated 45-degree orientation
        s.line(cx - 5, cy - 5, cx + 5, cy + 5, rgb_to_rgba(spar, 255));
        s.line(cx - 5, cy + 5, cx + 5, cy - 5, rgb_to_rgba(spar, 255));
        for d in 2..=5 {
            s.set_rgb(cx - d + 1, cy - d, sail);
            s.set_rgb(cx + d - 1, cy + d, sail);
            s.set_rgb(cx + d, cy - d + 1, sail);
            s.set_rgb(cx - d, cy + d - 1, sail);
        }
    }
    s.fill_rect(cx - 1, cy - 1, 2, 2, [96, 62, 34, 255]);
    s.add_outline(OUTLINE_DARK);
    s
}

fn bake_market(lit: bool) -> Sprite {
    let mut s = Sprite::new(16, 16);
    // Iconic red-and-white striped market stall awning (matching Durheim/Elvale/Dramoor!)
    for x in 1..15 {
        let stripe = if ((x - 1) / 2) % 2 == 0 {
            [218, 66, 66]
        } else {
            [244, 240, 232]
        };
        s.vline(x, 3, 7, rgb_to_rgba(stripe, 255));
    }
    s.hline(1, 14, 7, [164, 48, 48, 255]);
    // Timber posts & counter with produce/goods
    s.vline(2, 8, 14, [118, 76, 42, 255]);
    s.vline(13, 8, 14, [118, 76, 42, 255]);
    s.fill_rect(2, 10, 12, 4, [154, 106, 60, 255]);
    // Colorful market wares
    s.fill_rect(4, 9, 2, 2, [242, 198, 66, 255]);
    s.fill_rect(7, 9, 2, 2, [104, 186, 86, 255]);
    s.fill_rect(10, 9, 2, 2, if lit { [255, 228, 114, 255] } else { [218, 102, 72, 255] });
    s.add_outline(OUTLINE_DARK);
    s
}

fn bake_tavern(lit: bool) -> Sprite {
    let mut s = Sprite::new(16, 16);
    // Cozy timber-and-brick tavern with glowing amber windows & hanging golden tankard sign
    s.fill_rect(2, 6, 12, 8, [176, 134, 88, 255]);
    s.fill_rect(1, 3, 14, 4, [152, 74, 48, 255]);
    s.hline(3, 12, 2, [184, 96, 62, 255]);
    s.fill_rect(6, 10, 3, 4, [82, 52, 32, 255]);
    // Warm cozy tavern windows (lit even gently by dusk/night!)
    draw_window(&mut s, 3, 8, 2, 2, lit);
    draw_window(&mut s, 10, 8, 3, 2, lit);
    // Hanging golden ale-mug signboard on left
    s.hline(0, 2, 7, [76, 52, 34, 255]);
    s.fill_rect(0, 8, 2, 2, [246, 204, 72, 255]);
    s.add_outline(OUTLINE_DARK);
    s
}

fn bake_library(lit: bool) -> Sprite {
    let mut s = Sprite::new(16, 16);
    // Royal-blue roofed stone library with crisp white open-book facade (matching Elvale & Dramoor!)
    s.fill_rect(2, 6, 12, 8, [218, 224, 234, 255]);
    s.fill_rect(1, 2, 14, 5, [54, 116, 206, 255]);
    s.hline(3, 12, 2, [88, 152, 236, 255]);
    // Open book / codex emblem on blue facade
    s.fill_rect(4, 7, 8, 5, [62, 126, 214, 255]);
    s.fill_rect(5, 8, 2, 3, [246, 248, 252, 255]);
    s.fill_rect(9, 8, 2, 3, [246, 248, 252, 255]);
    if lit {
        s.set_rgb(7, 9, WINDOW_LIT);
        s.set_rgb(8, 9, WINDOW_LIT);
    }
    s.add_outline(OUTLINE_DARK);
    s
}

fn bake_apothecary(lit: bool) -> Sprite {
    let mut s = Sprite::new(16, 16);
    // Clean white clinic with unmistakable red-cross medical emblem (matching Elvale/Raburg/Dramoor!)
    s.fill_rect(2, 6, 12, 8, [238, 240, 236, 255]);
    s.fill_rect(1, 3, 14, 3, [98, 146, 104, 255]);
    s.hline(3, 12, 2, [126, 174, 130, 255]);
    // Bold crimson apothecary cross
    s.vline(7, 7, 12, [214, 52, 56, 255]);
    s.vline(8, 7, 12, [214, 52, 56, 255]);
    s.hline(5, 10, 9, [214, 52, 56, 255]);
    s.hline(5, 10, 10, [214, 52, 56, 255]);
    if lit {
        draw_window(&mut s, 3, 11, 2, 2, true);
        draw_window(&mut s, 11, 11, 2, 2, true);
    }
    s.add_outline(OUTLINE_DARK);
    s
}

fn bake_guardhouse(lit: bool) -> Sprite {
    let mut s = Sprite::new(16, 16);
    // Sturdy stone barracks with dark battlements & red roof pennant (matching Broby/Dramoor!)
    s.fill_rect(3, 5, 10, 9, [196, 202, 212, 255]);
    s.hline(3, 12, 5, [224, 230, 238, 255]);
    // Battlement merlons
    s.fill_rect(3, 3, 2, 2, [184, 190, 202, 255]);
    s.fill_rect(7, 3, 2, 2, [184, 190, 202, 255]);
    s.fill_rect(11, 3, 2, 2, [184, 190, 202, 255]);
    // Red watch pennant
    s.vline(11, 0, 3, OUTLINE_DARK);
    s.fill_rect(12, 0, 3, 2, [226, 64, 64, 255]);
    // Heavy iron-bound watch door + arrow slits
    s.fill_rect(6, 10, 4, 4, [52, 56, 68, 255]);
    draw_window(&mut s, 4, 7, 2, 2, lit);
    draw_window(&mut s, 10, 7, 2, 2, lit);
    s.add_outline(OUTLINE_DARK);
    s
}

fn bake_graveyard() -> Sprite {
    let mut s = Sprite::new(16, 16);
    // Wrought-iron low fence + neat grey tombstones
    let iron = [56, 62, 72];
    let stone = [182, 188, 196];
    let stone_dk = [124, 130, 140];
    s.hline(1, 14, 13, rgb_to_rgba(iron, 255));
    for x in (1..=14).step_by(3) {
        s.vline(x, 11, 14, rgb_to_rgba(iron, 255));
    }
    // Three weathered headstones
    for &(gx, gy) in &[(3, 5), (7, 4), (11, 6)] {
        s.fill_rect(gx, gy, 3, 5, rgb_to_rgba(stone, 255));
        s.hline(gx, gx + 2, gy + 4, rgb_to_rgba(stone_dk, 255));
        s.set_rgb(gx + 1, gy + 1, stone_dk);
    }
    s.add_outline(OUTLINE_DARK);
    s
}

fn bake_scaffold() -> Sprite {
    let mut s = Sprite::new(16, 16);
    // Timber construction scaffolding + stone/wood foundation + tiny hammer icon
    let pole = [164, 118, 66];
    let pole_dk = [114, 78, 42];
    let foundation = [166, 170, 178];
    s.fill_rect(2, 9, 12, 4, rgb_to_rgba(foundation, 230));
    // Vertical & horizontal wooden scaffold poles
    s.vline(2, 2, 12, rgb_to_rgba(pole, 255));
    s.vline(13, 2, 12, rgb_to_rgba(pole, 255));
    s.hline(1, 14, 4, rgb_to_rgba(pole, 255));
    s.hline(1, 14, 9, rgb_to_rgba(pole_dk, 255));
    // Diagonal cross-brace
    s.line(3, 5, 12, 11, rgb_to_rgba(pole_dk, 255));
    s.line(12, 5, 3, 11, rgb_to_rgba(pole, 255));
    // Tiny hammer motif in center
    s.vline(8, 5, 8, [132, 86, 44, 255]);
    s.hline(7, 10, 5, [212, 218, 228, 255]);
    s.add_outline(OUTLINE_DARK);
    s
}

// ============================================================================
// 6 Vessel Classes & Harbor Blockade Chain
// ============================================================================

fn bake_ship(kind: ShipKind) -> Sprite {
    let mut s = Sprite::new(16, 16);
    match kind {
        ShipKind::FishingBoat => {
            // Small wooden skiff + tan triangular sail
            s.hline(4, 11, 11, [142, 94, 52, 255]);
            s.hline(5, 10, 12, [104, 66, 36, 255]);
            s.vline(8, 5, 10, [94, 62, 34, 255]);
            // Triangular off-white sail
            s.vline(7, 6, 10, [238, 232, 212, 255]);
            s.vline(6, 7, 10, [224, 216, 192, 255]);
            s.set_rgb(5, 9, [224, 216, 192]);
            s.hline(4, 11, 13, [154, 212, 242, 180]); // water wake
        }
        ShipKind::TradeCog => {
            // Broad merchant cog hull + full billowing white square sail!
            s.fill_rect(2, 10, 12, 3, [146, 96, 52, 255]);
            s.hline(4, 11, 13, [102, 64, 34, 255]);
            s.vline(8, 2, 10, [92, 58, 32, 255]);
            s.fill_rect(4, 4, 8, 5, [246, 244, 236, 255]);
            s.hline(4, 11, 6, [224, 206, 164, 255]); // stitched sail band
            s.fill_rect(9, 2, 3, 1, [238, 194, 72, 255]); // golden merchant pennant
        }
        ShipKind::ExplorerCaravel => {
            // Sleek explorer caravel with dual cream/gold lateen sails & bowsprit
            s.hline(2, 13, 11, [156, 104, 56, 255]);
            s.hline(4, 12, 12, [112, 72, 38, 255]);
            s.line(12, 10, 14, 9, [118, 76, 40, 255]); // bowsprit
            // Main & mizzen triangular sails
            s.vline(9, 3, 10, [92, 58, 32, 255]);
            s.fill_rect(6, 5, 3, 5, [248, 236, 186, 255]);
            s.set_rgb(8, 4, [248, 236, 186]);
            s.vline(5, 5, 10, [92, 58, 32, 255]);
            s.fill_rect(3, 7, 2, 3, [236, 222, 168, 255]);
            s.fill_rect(10, 3, 3, 1, [94, 198, 238, 255]); // azure explorer pennant
        }
        ShipKind::WarGalley => {
            // Long war galley with shields, crimson sail & unmistakable RED war pennant!
            s.fill_rect(1, 10, 14, 3, [116, 72, 44, 255]);
            s.hline(3, 12, 13, [76, 46, 28, 255]);
            // Row of tiny round shields along gunwale
            for x in (3..=12).step_by(2) {
                s.set_rgb(x, 11, [218, 222, 230]);
            }
            // Crimson-striped war sail
            s.vline(8, 2, 10, [82, 52, 30, 255]);
            s.fill_rect(4, 4, 8, 5, [226, 66, 62, 255]);
            s.vline(7, 4, 8, [246, 238, 224, 255]);
            s.vline(8, 4, 8, [246, 238, 224, 255]);
            // Bright red war pennant flying at top!
            s.fill_rect(9, 1, 5, 2, [238, 48, 48, 255]);
            s.set_rgb(13, 1, [255, 120, 96]);
        }
        ShipKind::TroopTransport => {
            // Heavy wide transport cog with armored helms visible on deck
            s.fill_rect(2, 10, 12, 3, [132, 88, 48, 255]);
            s.hline(4, 11, 13, [88, 56, 32, 255]);
            // Soldier helmets on deck
            s.set_rgb(4, 9, [196, 206, 218]);
            s.set_rgb(11, 9, [196, 206, 218]);
            s.vline(8, 2, 10, [86, 54, 30, 255]);
            s.fill_rect(5, 4, 6, 5, [224, 214, 188, 255]);
            s.hline(5, 10, 6, [196, 72, 68, 255]);
            s.fill_rect(9, 2, 4, 2, [226, 76, 68, 255]);
        }
        ShipKind::CorsairRaider => {
            // Sleek dark pirate corsair with charcoal sail & BLACK flag!
            s.fill_rect(2, 10, 12, 3, [64, 54, 56, 255]);
            s.hline(4, 11, 13, [42, 36, 38, 255]);
            s.vline(8, 2, 10, [48, 42, 46, 255]);
            s.fill_rect(4, 4, 8, 5, [54, 52, 62, 255]);
            // Crisp white skull mark on dark sail
            s.fill_rect(7, 5, 2, 2, [238, 238, 242, 255]);
            // Black pirate pennant
            s.fill_rect(9, 1, 5, 2, [26, 26, 34, 255]);
            s.set_rgb(11, 1, [236, 236, 242]);
        }
    }
    s.add_outline(OUTLINE_DARK);
    s
}

/// Crisp iron harbor chain + crimson crossed-anchor blockade pennant (NO white box with red slash!).
fn bake_blockade_chain() -> Sprite {
    let mut s = Sprite::new(16, 16);
    let iron_dk = [52, 58, 72];
    let iron_hi = [154, 166, 186];
    let buoy = [126, 82, 44];

    // Heavy iron chain sagging slightly across harbor water
    for x in 0..16 {
        let sag = if (4..=11).contains(&x) { 1 } else { 0 };
        let y = 11 + sag;
        let is_link = (x % 2) == 0;
        if is_link {
            s.fill_rect(x, y, 2, 2, rgb_to_rgba(iron_dk, 255));
            s.set_rgb(x, y, iron_hi);
        } else {
            s.set_rgb(x, y + 1, iron_dk);
        }
    }
    // Timber mooring buoy + crimson crossed-anchor blockade pennant!
    s.fill_rect(6, 9, 4, 4, rgb_to_rgba(buoy, 255));
    s.vline(7, 1, 9, OUTLINE_DARK);
    s.fill_rect(8, 1, 7, 5, [214, 44, 50, 255]);
    s.hline(8, 14, 1, [242, 82, 82, 255]);
    // White mini crossed-anchor emblem on the crimson pennant
    s.vline(11, 2, 4, [248, 244, 236, 255]);
    s.hline(10, 12, 4, [248, 244, 236, 255]);
    s.set_rgb(9, 2, [248, 224, 118]);
    s.set_rgb(13, 2, [248, 224, 118]);
    s.add_outline(OUTLINE_DARK);
    s
}

/// Crisp 16x16 armored warband formation (twin steel-helmed soldiers, heater shields, upright spears).
fn bake_army_formation() -> Sprite {
    let mut s = Sprite::new(16, 16);
    let steel = [184, 194, 210];
    let steel_hi = [232, 238, 248];
    let mail = [126, 136, 152];
    let shaft = [124, 82, 44];
    let shield_trim = [242, 206, 78];
    let skin = [228, 184, 148];

    // Ground formation shadow
    s.hline(2, 13, 14, [20, 22, 30, 140]);

    for &(ox, oy) in &[(2, 0), (8, 1)] {
        // Upright spear behind shoulder
        s.vline(ox + 4, oy, oy + 12, rgb_to_rgba(shaft, 255));
        s.set_rgb(ox + 4, oy, steel_hi);
        s.set_rgb(ox + 4, oy + 1, steel);
        // Boots & armored mail torso
        s.fill_rect(ox + 1, oy + 12, 2, 1, [54, 42, 34, 255]);
        s.fill_rect(ox + 1, oy + 7, 3, 5, rgb_to_rgba(mail, 255));
        s.hline(ox + 1, ox + 3, oy + 7, rgb_to_rgba(steel, 255));
        // Face & nasal steel helmet
        s.fill_rect(ox + 1, oy + 5, 3, 2, rgb_to_rgba(skin, 255));
        s.fill_rect(ox + 1, oy + 3, 3, 2, rgb_to_rgba(steel, 255));
        s.hline(ox + 1, ox + 3, oy + 3, rgb_to_rgba(steel_hi, 255));
        // Front heater shield
        s.fill_rect(ox, oy + 7, 3, 4, [186, 56, 58, 255]);
        s.set_rgb(ox + 1, oy + 8, shield_trim);
        s.set_rgb(ox + 1, oy + 11, [148, 42, 46]);
    }
    s.add_outline(OUTLINE_DARK);
    s
}

/// Crisp 16x16 armored mounted cavalryman on a chestnut warhorse with raised lance!
fn bake_cavalry_rider() -> Sprite {
    let mut s = Sprite::with_anchor(18, 18, -1, -2);
    let coat = [132, 82, 46];
    let coat_hi = [174, 114, 66];
    let coat_dk = [86, 50, 28];
    let mane = [46, 30, 20];
    let hoof = [32, 26, 22];
    let steel = [188, 198, 214];
    let steel_hi = [236, 242, 252];
    let lance = [132, 88, 46];

    // Ground contact shadow
    s.hline(2, 15, 16, [20, 22, 30, 140]);
    // Muscular hindquarters, barrel chest & belly tuck
    s.fill_rect(3, 9, 9, 4, rgb_to_rgba(coat, 255));
    s.fill_rect(3, 8, 3, 2, rgb_to_rgba(coat_hi, 255)); // croup
    s.hline(4, 10, 9, rgb_to_rgba(coat_hi, 255));
    s.hline(4, 10, 12, rgb_to_rgba(coat_dk, 255));
    s.set_rgb(11, 10, coat_hi); // shoulder muscle
    // Sweeping arched neck, flowing mane, pricked ears & tapered equine head
    s.fill_rect(11, 6, 2, 4, rgb_to_rgba(coat, 255));
    s.set_rgb(12, 7, coat_hi);
    s.vline(10, 5, 8, rgb_to_rgba(mane, 255)); // mane crest
    s.set_rgb(11, 5, mane);
    s.set_rgb(12, 4, coat_dk); // near ear
    s.set_rgb(14, 4, coat_dk); // far ear
    s.fill_rect(12, 5, 3, 2, rgb_to_rgba(coat, 255)); // brow & bridge
    s.set_rgb(13, 5, [28, 22, 20]); // eye
    s.set_rgb(15, 6, coat_dk); // tapered nostril/muzzle
    s.set_rgb(15, 7, coat_dk);
    s.set_rgb(16, 7, [48, 34, 28]); // bit/muzzle tip
    // Flowing arched tail
    s.set_rgb(2, 9, mane);
    s.vline(1, 10, 13, rgb_to_rgba(mane, 255));
    s.set_rgb(1, 13, coat_dk);
    // 4 articulated striding legs with dark hooves
    s.set_rgb(3, 13, coat_dk);
    s.set_rgb(2, 14, coat_dk);
    s.set_rgb(2, 15, hoof); // back far leg extended
    s.vline(5, 13, 14, rgb_to_rgba(coat, 255));
    s.set_rgb(5, 15, hoof);
    s.vline(9, 13, 14, rgb_to_rgba(coat_dk, 255));
    s.set_rgb(9, 15, hoof);
    s.set_rgb(11, 13, coat);
    s.set_rgb(12, 14, coat);
    s.set_rgb(13, 15, hoof); // front near leg striding forward
    // Royal crimson caparison saddlecloth with gold border
    s.fill_rect(5, 9, 5, 3, [196, 58, 58, 255]);
    s.hline(5, 9, 11, [244, 208, 78, 255]);
    // Armored knight rider + visored helm + raised pennanted lance
    s.fill_rect(6, 5, 3, 4, rgb_to_rgba(steel, 255));
    s.fill_rect(6, 2, 3, 3, rgb_to_rgba(steel_hi, 255));
    s.set_rgb(8, 3, [40, 46, 58]); // visor slit
    s.vline(10, 0, 9, rgb_to_rgba(lance, 255));
    s.set_rgb(10, 0, steel_hi);
    s.fill_rect(11, 1, 3, 2, [242, 202, 74, 255]);
    s.add_outline(OUTLINE_DARK);
    s
}

fn bake_caravan_horse() -> Sprite {
    // Crisp unmistakable bay riding/pack horse with ears, arched neck, mane,
    // tapered muzzle, saddle, flowing tail, and 4 slender articulated legs.
    let mut s = Sprite::new(16, 16);
    let coat = [142, 88, 48];
    let coat_hi = [184, 124, 72];
    let coat_dk = [92, 54, 30];
    let mane = [46, 30, 20];
    let hoof = [32, 26, 22];

    s.hline(2, 13, 14, [20, 22, 30, 135]);
    // Rounded barrel body, chest & hindquarters
    s.fill_rect(3, 8, 8, 3, rgb_to_rgba(coat, 255));
    s.hline(4, 9, 8, rgb_to_rgba(coat_hi, 255));
    s.hline(3, 10, 11, rgb_to_rgba(coat_dk, 255));
    s.set_rgb(10, 9, coat_hi); // shoulder
    // Saddle & bridle accent
    s.fill_rect(6, 8, 3, 2, [118, 76, 44, 255]);
    s.set_rgb(7, 8, [232, 194, 86]);
    // Arched neck + mane + pricked ears + sloped jaw & muzzle
    s.fill_rect(10, 5, 2, 4, rgb_to_rgba(coat, 255));
    s.vline(9, 4, 7, rgb_to_rgba(mane, 255));
    s.set_rgb(11, 3, coat_dk); // near ear
    s.set_rgb(13, 3, coat_dk); // far ear
    s.fill_rect(11, 4, 3, 2, rgb_to_rgba(coat, 255));
    s.set_rgb(12, 4, [28, 22, 20]); // eye
    s.set_rgb(14, 5, coat_dk); // muzzle bridge
    s.set_rgb(14, 6, [48, 34, 28]); // nostrils
    // Flowing arched tail
    s.set_rgb(2, 8, mane);
    s.vline(1, 9, 12, rgb_to_rgba(mane, 255));
    // 4 slender articulated legs + dark hooves
    s.set_rgb(3, 12, coat_dk);
    s.set_rgb(3, 13, coat_dk);
    s.set_rgb(2, 14, hoof);
    s.vline(5, 12, 13, rgb_to_rgba(coat, 255));
    s.set_rgb(5, 14, hoof);
    s.vline(9, 12, 13, rgb_to_rgba(coat_dk, 255));
    s.set_rgb(9, 14, hoof);
    s.set_rgb(10, 12, coat);
    s.set_rgb(11, 13, coat);
    s.set_rgb(11, 14, hoof);
    s.add_outline(OUTLINE_DARK);
    s
}

fn bake_plaza_prop(style: PlazaPropStyle) -> Sprite {
    let mut s = Sprite::new(16, 16);
    match style {
        PlazaPropStyle::StoneWell => {
            s.fill_circle(8, 10, 4, [132, 138, 148, 255]);
            s.fill_circle(8, 10, 2, [58, 124, 178, 255]);
            s.vline(5, 5, 9, [108, 72, 44, 255]);
            s.vline(11, 5, 9, [108, 72, 44, 255]);
            s.hline(4, 12, 5, [154, 96, 54, 255]);
            s.hline(5, 11, 4, [182, 118, 68, 255]);
        }
        PlazaPropStyle::Runestone => {
            s.fill_rect(6, 4, 4, 10, [132, 142, 154, 255]);
            s.hline(7, 8, 3, [172, 182, 194, 255]);
            s.vline(7, 6, 11, [94, 214, 238, 255]);
            s.set_rgb(8, 7, [218, 246, 255]);
            s.set_rgb(8, 9, [94, 214, 238]);
        }
        PlazaPropStyle::MarketCanopy => {
            s.vline(4, 7, 13, [118, 78, 46, 255]);
            s.vline(11, 7, 13, [118, 78, 46, 255]);
            for x in 3..=12 {
                let col = if (x / 2) % 2 == 0 { [214, 68, 68, 255] } else { [244, 232, 204, 255] };
                s.vline(x, 5, 7, col);
            }
            s.hline(4, 11, 11, [148, 104, 62, 255]);
        }
        PlazaPropStyle::Fountain => {
            s.fill_circle(8, 10, 5, [168, 176, 188, 255]);
            s.fill_circle(8, 10, 3, [74, 168, 224, 255]);
            s.vline(8, 5, 9, [188, 228, 252, 255]);
            s.set_rgb(7, 6, [232, 248, 255]);
            s.set_rgb(9, 6, [232, 248, 255]);
        }
        PlazaPropStyle::FireBrazier => {
            s.fill_rect(6, 10, 4, 4, [72, 74, 82, 255]);
            s.fill_rect(5, 8, 6, 2, [96, 98, 108, 255]);
            s.fill_rect(6, 5, 4, 3, [242, 112, 34, 255]);
            s.hline(7, 8, 4, [255, 224, 88, 255]);
            s.set_rgb(7, 3, [255, 242, 164]);
        }
        PlazaPropStyle::Obelisk => {
            s.fill_rect(5, 12, 6, 2, [196, 186, 162, 255]);
            s.fill_rect(6, 5, 4, 7, [218, 208, 182, 255]);
            s.fill_rect(7, 2, 2, 3, [242, 204, 84, 255]);
            s.set_rgb(7, 1, [255, 238, 148]);
        }
    }
    s.add_outline(OUTLINE_DARK);
    s
}

fn bake_landmark(kind: LandmarkKind) -> Sprite {
    let mut s = Sprite::new(16, 16);
    match kind {
        LandmarkKind::VolcanicCaldera => {
            s.fill_circle(8, 10, 6, [66, 56, 60, 255]);
            s.fill_circle(8, 8, 4, [42, 36, 40, 255]);
            s.fill_circle(8, 8, 2, [242, 108, 36, 255]);
            s.set_rgb(8, 8, [255, 224, 96]);
            s.set_rgb(6, 12, [196, 82, 32]);
            s.set_rgb(10, 12, [196, 82, 32]);
        }
        LandmarkKind::IronGatePass => {
            s.fill_rect(1, 4, 4, 11, [94, 98, 108, 255]);
            s.fill_rect(11, 4, 4, 11, [94, 98, 108, 255]);
            s.fill_rect(4, 3, 8, 3, [128, 134, 146, 255]);
            s.fill_rect(5, 6, 6, 9, [48, 52, 62, 180]);
            s.hline(5, 10, 5, [216, 178, 86, 255]);
        }
        LandmarkKind::GrandRiverDelta => {
            s.fill_circle(8, 9, 6, [74, 154, 198, 255]);
            s.fill_circle(5, 10, 2, [88, 164, 82, 255]);
            s.fill_circle(11, 9, 2, [88, 164, 82, 255]);
            s.fill_circle(8, 13, 2, [94, 170, 86, 255]);
            s.hline(4, 12, 6, [152, 212, 240, 255]);
        }
        LandmarkKind::AncientMeteorCrater => {
            s.fill_circle(8, 9, 6, [118, 112, 108, 255]);
            s.fill_circle(8, 9, 4, [62, 58, 66, 255]);
            s.fill_circle(8, 9, 2, [132, 178, 224, 255]);
            s.set_rgb(8, 8, [222, 242, 255]);
        }
        LandmarkKind::TwinFjords => {
            s.fill_rect(2, 2, 4, 12, [104, 118, 134, 255]);
            s.fill_rect(10, 2, 4, 12, [104, 118, 134, 255]);
            s.fill_rect(6, 2, 4, 12, [58, 124, 184, 255]);
            s.hline(2, 5, 2, [238, 244, 252, 255]);
            s.hline(10, 13, 2, [238, 244, 252, 255]);
            s.hline(7, 8, 7, [142, 206, 242, 255]);
        }
        LandmarkKind::SaltFlats => {
            s.fill_circle(8, 9, 6, [228, 232, 226, 255]);
            s.hline(4, 12, 7, [188, 194, 188, 255]);
            s.hline(5, 11, 11, [188, 194, 188, 255]);
            s.set_rgb(6, 6, [255, 255, 255]);
            s.set_rgb(10, 9, [255, 255, 255]);
            s.set_rgb(8, 12, [255, 255, 255]);
        }
        LandmarkKind::SunkenCauseway => {
            s.fill_rect(1, 5, 14, 6, [54, 114, 168, 255]);
            for bx in [2, 6, 10] {
                s.fill_rect(bx, 6, 3, 4, [186, 182, 170, 255]);
                s.hline(bx, bx + 2, 6, [222, 218, 204, 255]);
            }
        }
        LandmarkKind::SacredMonolith => {
            s.fill_rect(5, 12, 6, 3, [122, 128, 138, 255]);
            s.fill_rect(6, 3, 4, 10, [148, 156, 170, 255]);
            s.hline(6, 9, 2, [188, 196, 210, 255]);
            s.vline(7, 5, 10, [118, 224, 248, 255]);
            s.set_rgb(8, 7, [224, 248, 255]);
        }
    }
    s.add_outline(OUTLINE_DARK);
    s
}

fn bake_historic_marker() -> Sprite {
    let mut s = Sprite::new(16, 16);
    // Weathered stone cairn & crossed bronze blades for HistoricSite battlefields
    s.fill_rect(5, 11, 6, 3, [134, 130, 126, 255]);
    s.fill_rect(6, 9, 4, 2, [168, 164, 158, 255]);
    s.line(5, 4, 10, 9, [228, 194, 88, 255]);
    s.line(10, 4, 5, 9, [228, 194, 88, 255]);
    s.set_rgb(7, 6, [252, 232, 146]);
    s.add_outline(OUTLINE_DARK);
    s
}

// ============================================================================
// Sieges, Camps, Caravans & Wildlife
// ============================================================================

fn bake_siege_trebuchet() -> Sprite {
    let mut s = Sprite::with_anchor(20, 16, -2, 0);
    let wood = [138, 92, 48];
    let wood_hi = [174, 122, 68];
    let wood_dk = [88, 56, 30];
    let stone = [184, 190, 200];

    // Timber base chassis + wheels
    s.fill_rect(3, 12, 14, 2, rgb_to_rgba(wood, 255));
    s.fill_circle(5, 13, 1, rgb_to_rgba(wood_dk, 255));
    s.fill_circle(14, 13, 1, rgb_to_rgba(wood_dk, 255));
    // A-frame upright support
    s.line(6, 12, 10, 4, rgb_to_rgba(wood_hi, 255));
    s.line(14, 12, 10, 4, rgb_to_rgba(wood, 255));
    // Angled throwing arm + hanging counterweight box + stone projectile
    s.line(4, 2, 15, 9, rgb_to_rgba(wood_hi, 255));
    s.fill_rect(13, 8, 4, 3, rgb_to_rgba(wood_dk, 255));
    s.fill_circle(4, 2, 1, rgb_to_rgba(stone, 255)); // hurled boulder
    s.add_outline(OUTLINE_DARK);
    s
}

fn bake_siege_ram() -> Sprite {
    let mut s = Sprite::new(16, 16);
    let roof = [146, 98, 52];
    let wood = [108, 70, 38];
    let iron = [164, 174, 188];
    // Timber shed canopy
    s.fill_rect(3, 6, 9, 5, rgb_to_rgba(roof, 255));
    s.hline(4, 10, 5, [182, 130, 74, 255]);
    // Iron-capped battering beam jutting right
    s.fill_rect(2, 9, 13, 2, rgb_to_rgba(wood, 255));
    s.fill_rect(13, 8, 2, 4, rgb_to_rgba(iron, 255));
    // Wheels
    s.fill_circle(4, 12, 1, [72, 48, 28, 255]);
    s.fill_circle(10, 12, 1, [72, 48, 28, 255]);
    s.add_outline(OUTLINE_DARK);
    s
}

fn bake_siege_smoke(frame: u8) -> Sprite {
    let mut s = Sprite::new(16, 16);
    let dy = if frame == 0 { 0 } else { -1 };
    let dx = if frame == 0 { 0 } else { 1 };
    s.fill_circle(7 + dx, 10 + dy, 3, [118, 114, 112, 165]);
    s.fill_circle(10 - dx, 7 + dy, 3, [152, 148, 144, 145]);
    s.fill_circle(6 + dx, 4 + dy, 2, [186, 184, 180, 115]);
    s.set_rgb(8, 11, [255, 138, 42]); // fire ember
    s.set_rgb(6 + dx, 8, [255, 198, 72]);
    s
}

fn bake_camp_tent(primary: [u8; 3], trim: [u8; 3]) -> Sprite {
    let mut s = Sprite::new(16, 16);
    let dark = darken(primary, 0.72);
    // Pointed medieval pavilion tent
    for row in 0..8 {
        let y = 5 + row;
        let span = (row * 6) / 7;
        s.hline(8 - span, 8 + span, y, rgb_to_rgba(primary, 255));
        if span > 1 {
            s.hline(8, 8 + span, y, rgb_to_rgba(dark, 255));
        }
    }
    // Dark tent doorway & banner tip
    s.fill_rect(7, 9, 2, 4, [34, 30, 34, 255]);
    s.vline(8, 2, 5, OUTLINE_DARK);
    s.fill_rect(9, 2, 3, 2, rgb_to_rgba(trim, 255));
    s.add_outline(OUTLINE_DARK);
    s
}

fn bake_caravan_wagon() -> Sprite {
    let mut s = Sprite::new(16, 16);
    // Covered merchant wagon + ox/mule
    s.fill_rect(3, 5, 8, 5, [238, 228, 204, 255]);
    s.hline(4, 9, 4, [248, 242, 224, 255]);
    s.fill_rect(2, 10, 10, 2, [138, 92, 48, 255]);
    s.fill_circle(4, 12, 1, [82, 52, 28, 255]);
    s.fill_circle(10, 12, 1, [82, 52, 28, 255]);
    // Pack horse/ox ahead of cart
    s.fill_rect(12, 9, 3, 2, [142, 94, 58, 255]);
    s.set_rgb(14, 8, [122, 78, 46]);
    s.set_rgb(12, 11, [74, 48, 30]);
    s.set_rgb(14, 11, [74, 48, 30]);
    s.add_outline(OUTLINE_DARK);
    s
}

fn bake_deer_herd() -> Sprite {
    let mut s = Sprite::new(16, 16);
    let fur = [174, 118, 68];
    let belly = [226, 198, 158];
    let antler = [224, 214, 186];
    // Stag + doe silhouettes
    for &(x, y, has_antler) in &[(3, 7, true), (9, 10, false)] {
        s.fill_rect(x, y, 4, 2, rgb_to_rgba(fur, 255));
        s.hline(x + 1, x + 2, y + 1, rgb_to_rgba(belly, 255));
        s.set_rgb(x, y, [246, 244, 238]); // white tail!
        s.set_rgb(x + 4, y - 1, fur); // head
        s.set_rgb(x + 1, y + 2, darken(fur, 0.7));
        s.set_rgb(x + 3, y + 2, darken(fur, 0.7));
        if has_antler {
            s.set_rgb(x + 4, y - 2, antler);
            s.set_rgb(x + 5, y - 2, antler);
        }
    }
    s.add_outline(OUTLINE_DARK);
    s
}

// ============================================================================
// ALL 12 Unmistakable Glowing Mythic Sites of Power!
// ============================================================================

fn bake_mythic_site(kind: SiteKind, frame: u8) -> Sprite {
    let pulse = frame == 1;
    match kind {
        SiteKind::FallenStar => {
            // Meteor impact crater + radiant violet-cyan star-metal crystal core
            let mut s = Sprite::with_anchor(20, 20, -2, -2);
            s.fill_circle(10, 11, 7, [76, 68, 82, 255]);
            s.fill_circle(10, 11, 5, [48, 42, 62, 255]);
            // Glowing jagged star-metal meteor shard
            s.fill_rect(8, 6, 4, 7, [144, 108, 248, 255]);
            s.fill_rect(9, 4, 2, 8, [196, 234, 255, 255]);
            if pulse {
                s.set_rgb(6, 5, [224, 244, 255]);
                s.set_rgb(14, 7, [196, 152, 255]);
            } else {
                s.set_rgb(13, 4, [224, 244, 255]);
                s.set_rgb(5, 8, [196, 152, 255]);
            }
            s.add_outline(OUTLINE_DARK);
            s
        }
        SiteKind::HollowOak => {
            // Ancient towering luminescent World-Tree with golden hollow & glowing leaves
            let mut s = Sprite::with_anchor(20, 24, -2, -8);
            // Massive gnarled roots & trunk
            s.fill_rect(7, 13, 6, 9, [96, 66, 42, 255]);
            s.fill_rect(5, 19, 10, 3, [82, 54, 34, 255]);
            // Glowing amber heartwood hollow
            s.fill_rect(9, 15, 2, 4, if pulse { [255, 234, 118, 255] } else { [244, 192, 74, 255] });
            // Lush glowing emerald-gold canopy
            s.fill_circle(10, 9, 7, [38, 108, 56, 255]);
            s.fill_circle(7, 8, 4, [66, 168, 86, 255]);
            s.fill_circle(13, 8, 4, [66, 168, 86, 255]);
            s.fill_circle(10, 6, 4, [118, 224, 126, 255]);
            // Floating golden pollen motes
            s.set_rgb(if pulse { 4 } else { 15 }, 4, [255, 236, 128]);
            s.set_rgb(if pulse { 15 } else { 5 }, 13, [186, 255, 168]);
            s.add_outline(OUTLINE_DARK);
            s
        }
        SiteKind::SunlessBarrow => {
            // Dread mossy burial mound with megalith portal & ghostly pale-jade mist
            let mut s = Sprite::with_anchor(20, 20, -2, -4);
            s.fill_circle(10, 14, 7, [62, 78, 66, 255]);
            s.fill_circle(10, 12, 5, [82, 98, 86, 255]);
            // Stone megalith doorway arch
            s.fill_rect(6, 10, 8, 7, [134, 142, 146, 255]);
            s.fill_rect(8, 12, 4, 5, [22, 26, 36, 255]);
            // Eerie spectral green-cyan wisp
            let wy = if pulse { 11 } else { 12 };
            s.fill_rect(9, wy, 2, 3, [126, 244, 198, 255]);
            s.set_rgb(if pulse { 7 } else { 12 }, 7, [164, 252, 224]);
            s.add_outline(OUTLINE_DARK);
            s
        }
        SiteKind::OraclesSpring => {
            // Tiered alabaster shrine pool with shimmering prophetic azure spring
            let mut s = Sprite::with_anchor(20, 20, -2, -4);
            s.fill_circle(10, 13, 6, [218, 224, 232, 255]);
            s.fill_circle(10, 13, 4, [76, 196, 248, 255]);
            s.fill_circle(10, 13, 2, [198, 246, 255, 255]);
            // Twin white oracle pillars & golden radiant halo
            s.fill_rect(4, 6, 2, 7, [234, 238, 244, 255]);
            s.fill_rect(14, 6, 2, 7, [234, 238, 244, 255]);
            s.set_rgb(10, if pulse { 5 } else { 6 }, [255, 236, 142]);
            s.set_rgb(9, 7, [166, 234, 255]);
            s.set_rgb(11, 7, [166, 234, 255]);
            s.add_outline(OUTLINE_DARK);
            s
        }
        SiteKind::SunkenVault => {
            // Iconic coastal ruined marble pillars + bright aqua-blue glow + gold relic core!
            // (Faithful to Broby / Kedrarest / Fenmar screenshots!)
            let mut s = Sprite::with_anchor(20, 20, -2, -4);
            // Glowing submerged cyan marble plinth
            s.fill_rect(2, 13, 16, 4, [72, 198, 232, 225]);
            s.hline(3, 16, 15, [154, 240, 255, 240]);
            // Three ruined ivory marble columns
            s.fill_rect(3, 5, 3, 10, [224, 230, 238, 255]);
            s.fill_rect(14, 5, 3, 10, [224, 230, 238, 255]);
            s.fill_rect(8, 3, 4, 3, [212, 220, 232, 255]); // broken pediment
            // Radiant golden-aqua vault altar in center
            s.fill_rect(7, 9, 6, 5, [76, 224, 246, 255]);
            s.fill_rect(9, 10, 2, 3, if pulse { [255, 238, 126, 255] } else { [248, 198, 72, 255] });
            s.set_rgb(if pulse { 6 } else { 13 }, 7, [202, 250, 255]);
            s.add_outline(OUTLINE_DARK);
            s
        }
        SiteKind::LeviathansGraveyard => {
            // Colossal bleached-ivory sea-monster ribcage arches rising from ocean surf!
            let mut s = Sprite::with_anchor(22, 18, -3, -2);
            let bone_hi = [242, 238, 226];
            let bone_dk = [184, 178, 162];
            // Seafoam surf base
            s.hline(2, 19, 14, [114, 218, 226, 220]);
            // Three massive curved ivory ribs
            for &rx in &[5, 11, 16] {
                s.line(rx - 2, 14, rx - 1, 5, rgb_to_rgba(bone_hi, 255));
                s.line(rx - 1, 5, rx + 2, 4, rgb_to_rgba(bone_hi, 255));
                s.line(rx + 2, 4, rx + 1, 13, rgb_to_rgba(bone_dk, 255));
            }
            // Eerie teal phosphorescent glow inside ribs
            s.fill_rect(8, 11, 5, 3, if pulse { [112, 246, 232, 220] } else { [76, 208, 214, 200] });
            s.add_outline(OUTLINE_DARK);
            s
        }
        SiteKind::ObsidianForge => {
            // Iconic volcanic black basalt spire with blazing orange-yellow lava core & rising sparks!
            // (Faithful to Durheim & Dramoor screenshots!)
            let mut s = Sprite::with_anchor(20, 24, -2, -8);
            let basalt = [36, 32, 38];
            let basalt_hi = [68, 58, 66];
            let magma = [244, 86, 26];
            let lava = [255, 196, 48];
            let white_hot = [255, 244, 156];

            // Jagged volcanic spire cone
            for row in 0..18 {
                let y = 21 - row;
                let half = (18 - row) * 8 / 18;
                s.hline(10 - half, 10 + half, y, rgb_to_rgba(basalt, 255));
                if half >= 2 {
                    s.set_rgb(10 - half + 1, y, basalt_hi);
                }
            }
            // Molten vertical forge fissure & glowing base vents!
            s.fill_rect(8, 10, 4, 10, rgb_to_rgba(magma, 255));
            s.fill_rect(9, 6, 2, 13, rgb_to_rgba(lava, 255));
            s.vline(9, 8, 16, rgb_to_rgba(white_hot, 255));
            // Glowing magma vents on left/right base
            s.fill_rect(4, 19, 2, 2, rgb_to_rgba(lava, 255));
            s.fill_rect(14, 19, 2, 2, rgb_to_rgba(lava, 255));
            // Rising animated orange embers!
            if pulse {
                s.set_rgb(7, 4, lava);
                s.set_rgb(13, 6, magma);
                s.set_rgb(10, 2, white_hot);
            } else {
                s.set_rgb(12, 3, lava);
                s.set_rgb(6, 7, magma);
                s.set_rgb(9, 1, lava);
            }
            s.add_outline(OUTLINE_DARK);
            s
        }
        SiteKind::MirrorLake => {
            // Pristine silver-blue sacred basin with crescent moon shrine
            let mut s = Sprite::with_anchor(20, 18, -2, -2);
            s.fill_circle(10, 10, 7, [122, 168, 224, 255]);
            s.fill_circle(10, 10, 5, [186, 222, 252, 255]);
            s.fill_circle(10, 10, 3, if pulse { [244, 250, 255, 255] } else { [218, 238, 255, 255] });
            // Mirrored silver crescent obelisk
            s.fill_rect(9, 3, 2, 6, [234, 240, 250, 255]);
            s.set_rgb(8, 4, [246, 250, 255]);
            s.add_outline(OUTLINE_DARK);
            s
        }
        SiteKind::GlassSpire => {
            // Tall crystalline prism spire refracting cyan-white-gold light
            let mut s = Sprite::with_anchor(18, 24, -1, -8);
            for row in 0..19 {
                let y = 21 - row;
                let half = ((19 - row) * 4) / 19;
                for dx in -half..=half {
                    let col = if dx < 0 {
                        [188, 246, 255]
                    } else if dx == 0 {
                        [246, 252, 255]
                    } else {
                        [112, 198, 236]
                    };
                    s.set_rgb(9 + dx, y, col);
                }
            }
            // Prismatic sparkle rays
            let ry = if pulse { 5 } else { 7 };
            s.set_rgb(5, ry, [255, 232, 146]);
            s.set_rgb(13, ry + 2, [196, 168, 255]);
            s.add_outline(OUTLINE_DARK);
            s
        }
        SiteKind::WeepingMonolith => {
            // Moss-draped dark monolith weeping glowing emerald alchemical droplets
            let mut s = Sprite::with_anchor(18, 22, -1, -6);
            s.fill_circle(9, 17, 6, [44, 98, 76, 225]);
            s.fill_rect(6, 4, 6, 14, [62, 68, 76, 255]);
            s.vline(6, 4, 17, [92, 102, 112, 255]);
            // Glowing emerald tears running down stone
            s.vline(8, 7, 15, [94, 242, 158, 255]);
            s.vline(10, 9, 16, [72, 218, 134, 255]);
            s.set_rgb(8, if pulse { 17 } else { 16 }, [176, 255, 208]);
            s.add_outline(OUTLINE_DARK);
            s
        }
        SiteKind::EternalBeacon => {
            // Soaring coastal stone lighthouse crowned with blazing golden eternal flame!
            let mut s = Sprite::with_anchor(18, 26, -1, -10);
            s.fill_rect(5, 19, 8, 5, [174, 182, 194, 255]);
            s.fill_rect(6, 8, 6, 12, [224, 228, 236, 255]);
            s.hline(6, 11, 12, [212, 76, 72, 255]); // red-banded lighthouse stripe
            s.hline(6, 11, 13, [212, 76, 72, 255]);
            // Brazier gallery & blazing eternal golden flame!
            s.fill_rect(5, 7, 8, 2, [104, 110, 124, 255]);
            s.fill_circle(9, 4, 3, [255, 208, 72, 255]);
            s.fill_circle(9, 4, 2, [255, 248, 184, 255]);
            if pulse {
                s.hline(2, 5, 4, [255, 244, 164, 190]);
                s.hline(13, 16, 4, [255, 244, 164, 190]);
            }
            s.add_outline(OUTLINE_DARK);
            s
        }
        SiteKind::CrownOfStones => {
            // Highland standing stone ring pulsing with royal golden runes
            let mut s = Sprite::with_anchor(20, 20, -2, -4);
            // Cairn ring base
            s.fill_circle(10, 13, 7, [106, 112, 108, 255]);
            s.fill_circle(10, 13, 4, [132, 136, 128, 255]);
            // Five standing megaliths arranged in a crown circle
            for &(mx, my, mh) in &[(4, 8, 6), (8, 5, 7), (12, 6, 6), (15, 9, 5), (9, 13, 5)] {
                s.fill_rect(mx, my, 2, mh, [188, 194, 204, 255]);
                s.set_rgb(mx, my + 2, if pulse { [255, 228, 96] } else { [236, 184, 62] });
            }
            // Central golden crown rune shimmer
            s.fill_rect(9, 10, 2, 2, [255, 226, 98, 255]);
            s.add_outline(OUTLINE_DARK);
            s
        }
    }
}



/// 4 distinct farm crop growth stages driven by `Building::crop_growth`:
/// 0 = freshly tilled soil, 1 = tender sprouts, 2 = lush green grain, 3 = golden ripe wheat!
fn bake_farm_stage(stage: u8) -> Sprite {
    let soil = [110, 78, 48];
    let mut s = Sprite::filled(16, 16, soil);
    s.stroke_rect(0, 0, 16, 16, rgb_to_rgba(darken(soil, 0.72), 255));
    for row in 0..4 {
        let y = 2 + row * 3;
        match stage {
            0 => {
                // Freshly tilled dark soil furrows with tiny scattered seeds
                s.hline(2, 13, y, rgb_to_rgba(darken(soil, 0.80), 255));
                s.hline(2, 13, y + 1, rgb_to_rgba(lighten(soil, 0.10), 255));
                for x in (3..13).step_by(4) {
                    s.set_rgb(x + (row % 2), y, [176, 152, 98]);
                }
            }
            1 => {
                // Tender green sprouts peeking out of brown furrows
                s.hline(2, 13, y + 1, rgb_to_rgba(darken(soil, 0.82), 255));
                for x in (2..14).step_by(2) {
                    s.set_rgb(x, y, [112, 184, 78]);
                    if (x + row) % 3 == 0 {
                        s.set_rgb(x, y - 1, [148, 212, 96]);
                    }
                }
            }
            2 => {
                // Lush dense vibrant green growing grain rows
                let c = if row % 2 == 0 { [88, 162, 66] } else { [108, 182, 74] };
                s.hline(2, 13, y, rgb_to_rgba(c, 255));
                s.hline(2, 13, y + 1, rgb_to_rgba(darken(c, 0.84), 255));
                for x in (3..13).step_by(3) {
                    s.set_rgb(x + (row % 2), y, lighten(c, 0.22));
                }
            }
            _ => {
                // Tall gleaming golden ripe wheat ready for harvest!
                let c = if row % 2 == 0 { [218, 174, 58] } else { [242, 204, 78] };
                s.hline(2, 13, y, rgb_to_rgba(c, 255));
                s.hline(2, 13, y + 1, rgb_to_rgba(darken(c, 0.84), 255));
                for x in (2..14).step_by(2) {
                    s.set_rgb(x, y, [252, 232, 124]);
                }
            }
        }
    }
    s
}

/// Renders one of the 5 crop varieties across 4 seasonal stages:
/// `0` = Winter snow-dusted fallow furrows, `1` = Spring sprouts,
/// `2` = Summer lush growing rows, `3` = Autumn ripe harvest rows.
fn bake_crop_plot(crop: CropKind, stage: u8) -> Sprite {
    let soil = match crop {
        CropKind::Rice => [82, 92, 84], // Damp terraced paddy mud
        _ => [110, 78, 48],
    };
    let mut s = Sprite::filled(16, 16, soil);
    s.stroke_rect(0, 0, 16, 16, rgb_to_rgba(darken(soil, 0.72), 255));

    // Subtle flooded water shimmer bands in Rice paddies (Spring-Autumn)
    if crop == CropKind::Rice && stage > 0 {
        for row in 0..4 {
            let y = 3 + row * 3;
            s.hline(1, 14, y, [78, 138, 162, 185]);
        }
    }

    let (grow_a, grow_b, ripe_a, ripe_b, accent) = match crop {
        CropKind::Wheat => (
            [92, 166, 66],
            [114, 186, 76],
            [222, 178, 56],
            [246, 208, 78],
            [254, 236, 132],
        ),
        CropKind::Flax => (
            [68, 148, 128],
            [84, 168, 146],
            [74, 152, 158],
            [94, 176, 186],
            [148, 212, 250], // Delicate flax blue blossoms
        ),
        CropKind::Barley => (
            [118, 168, 64],
            [142, 188, 74],
            [208, 138, 48],
            [232, 168, 64],
            [248, 210, 108],
        ),
        CropKind::Rice => (
            [56, 166, 92],
            [78, 192, 108],
            [72, 188, 98],
            [132, 212, 112],
            [228, 236, 148],
        ),
        CropKind::Rye => (
            [96, 148, 68],
            [118, 168, 78],
            [168, 158, 64],
            [196, 182, 76],
            [232, 218, 122],
        ),
    };

    for row in 0..4 {
        let y = 2 + row * 3;
        match stage {
            0 => {
                // Winter snow-dusted fallow brown furrows
                s.hline(2, 13, y, rgb_to_rgba(darken(soil, 0.78), 255));
                s.hline(2, 13, y + 1, [202, 214, 224, 215]);
                for x in (3..13).step_by(4) {
                    s.set_rgb(x + (row % 2), y + 1, [238, 244, 250]);
                }
            }
            1 => {
                // Spring fresh sprouts
                s.hline(2, 13, y + 1, rgb_to_rgba(darken(soil, 0.82), 255));
                for x in (2..14).step_by(2) {
                    s.set_rgb(x, y, grow_a);
                    if (x + row) % 3 == 0 {
                        s.set_rgb(x, y - 1, grow_b);
                    }
                }
            }
            2 => {
                // Summer lush growing rows
                let c = if row % 2 == 0 { grow_a } else { grow_b };
                s.hline(2, 13, y, rgb_to_rgba(c, 255));
                s.hline(2, 13, y + 1, rgb_to_rgba(darken(c, 0.84), 255));
                for x in (3..13).step_by(3) {
                    s.set_rgb(x + (row % 2), y, lighten(c, 0.20));
                }
            }
            _ => {
                // Autumn ripe harvest rows with distinct crop color & blossom/head glint
                let c = if row % 2 == 0 { ripe_a } else { ripe_b };
                s.hline(2, 13, y, rgb_to_rgba(c, 255));
                s.hline(2, 13, y + 1, rgb_to_rgba(darken(c, 0.84), 255));
                for x in (2..14).step_by(3) {
                    s.set_rgb(x + (row % 2), y, accent);
                }
            }
        }
    }
    s
}

/// Overgrown abandoned cottage (`building.abandoned_years > 0`): weathered darkened roof,
/// cracked walls, dark boarded doorway, and creeping moss/ivy vines!
fn bake_abandoned_dwelling(tier: u8) -> Sprite {
    let mut s = bake_dwelling(tier, false);
    for px in s.pixels.as_chunks_mut::<4>().0 {
        if px[3] > 0 {
            let luma = (px[0] as u32 * 3 + px[1] as u32 * 5 + px[2] as u32 * 2) / 10;
            px[0] = ((px[0] as u32 * 55 + luma * 35) / 100) as u8;
            px[1] = ((px[1] as u32 * 58 + luma * 36) / 100) as u8;
            px[2] = ((px[2] as u32 * 52 + luma * 35) / 100) as u8;
        }
    }
    // Roof gap / broken shingle holes
    s.fill_rect(6, 4, 2, 2, [42, 38, 36, 255]);
    s.set_rgb(10, 5, [42, 38, 36]);
    // Creeping emerald/olive ivy vines & weeds over foundation and eaves
    let moss_dk = [56, 98, 48];
    let moss_hi = [88, 138, 64];
    for &(vx, vy) in &[
        (2, 12), (3, 11), (3, 12), (4, 13), (5, 13),
        (11, 13), (12, 12), (13, 11), (13, 12),
        (4, 6), (5, 5), (11, 6), (12, 7),
    ] {
        s.set_rgb(vx, vy, if (vx + vy) % 2 == 0 { moss_hi } else { moss_dk });
    }
    s
}

/// Physical multi-tile pixel-snapped `GreatWork` landmarks (`building.great_work.is_some()`).
fn bake_great_work(kind: GreatWorkKind) -> Sprite {
    match kind {
        GreatWorkKind::GreatCathedral => {
            let mut s = bake_temple(4, true);
            s.fill_rect(3, 6, 3, 8, [232, 236, 242, 255]);
            s.fill_rect(18, 6, 3, 8, [232, 236, 242, 255]);
            s.hline(3, 5, 5, [74, 116, 186, 255]);
            s.hline(18, 20, 5, [74, 116, 186, 255]);
            s.set_rgb(4, 4, [252, 220, 86]);
            s.set_rgb(19, 4, [252, 220, 86]);
            s.add_outline(OUTLINE_DARK);
            s
        }
        GreatWorkKind::GrandMonument => {
            let mut s = Sprite::with_anchor(20, 26, -2, -10);
            let marble_hi = [238, 240, 244];
            let marble_mid = [196, 202, 214];
            let marble_dk = [134, 142, 156];
            let gold = [248, 206, 72];
            let gold_hi = [255, 238, 138];
            s.fill_rect(2, 21, 16, 3, rgb_to_rgba(marble_dk, 255));
            s.fill_rect(4, 18, 12, 4, rgb_to_rgba(marble_mid, 255));
            s.hline(4, 15, 18, rgb_to_rgba(marble_hi, 255));
            s.fill_rect(7, 6, 6, 13, rgb_to_rgba(marble_hi, 255));
            s.vline(12, 6, 18, rgb_to_rgba(marble_mid, 255));
            s.hline(7, 12, 12, rgb_to_rgba(gold, 255));
            s.fill_rect(8, 3, 4, 3, rgb_to_rgba(gold, 255));
            s.fill_rect(9, 1, 2, 3, rgb_to_rgba(gold_hi, 255));
            s.set_rgb(7, 2, gold_hi);
            s.set_rgb(12, 2, gold_hi);
            s.fill_rect(3, 16, 2, 3, rgb_to_rgba(marble_mid, 255));
            s.set_rgb(3, 15, [255, 196, 66]);
            s.fill_rect(15, 16, 2, 3, rgb_to_rgba(marble_mid, 255));
            s.set_rgb(16, 15, [255, 196, 66]);
            s.add_outline(OUTLINE_DARK);
            s
        }
        GreatWorkKind::DeepCistern => {
            let mut s = Sprite::with_anchor(20, 18, -2, -2);
            let stone_hi = [218, 224, 234];
            let stone_mid = [174, 182, 194];
            let stone_dk = [118, 126, 140];
            s.fill_circle(10, 10, 7, rgb_to_rgba(stone_dk, 255));
            s.fill_circle(10, 9, 6, rgb_to_rgba(stone_hi, 255));
            s.fill_circle(10, 10, 4, [58, 148, 212, 255]);
            s.hline(8, 12, 9, [146, 216, 250, 255]);
            s.fill_rect(2, 3, 16, 3, rgb_to_rgba(stone_mid, 255));
            s.hline(2, 17, 3, rgb_to_rgba(stone_hi, 255));
            s.hline(3, 16, 4, [78, 168, 224, 255]);
            s.add_outline(OUTLINE_DARK);
            s
        }
        GreatWorkKind::GreatTollBridge => {
            let mut s = Sprite::with_anchor(20, 18, -2, -2);
            let stone_hi = [224, 228, 236];
            let stone_mid = [182, 190, 204];
            let gold = [242, 198, 72];
            s.fill_rect(1, 8, 18, 7, rgb_to_rgba(stone_mid, 255));
            s.hline(1, 18, 8, rgb_to_rgba(stone_hi, 255));
            s.fill_rect(2, 3, 4, 12, rgb_to_rgba(stone_hi, 255));
            s.fill_rect(14, 3, 4, 12, rgb_to_rgba(stone_hi, 255));
            s.fill_rect(6, 4, 8, 4, rgb_to_rgba(stone_mid, 255));
            s.hline(7, 12, 5, rgb_to_rgba(gold, 255));
            s.fill_rect(8, 9, 4, 6, [44, 40, 46, 255]);
            s.fill_rect(3, 1, 2, 2, rgb_to_rgba(gold, 255));
            s.fill_rect(15, 1, 2, 2, rgb_to_rgba(gold, 255));
            s.add_outline(OUTLINE_DARK);
            s
        }
        GreatWorkKind::DrainMarsh => {
            let mut s = Sprite::new(16, 16);
            s.fill_rect(2, 3, 12, 10, [94, 162, 78, 255]);
            s.fill_rect(1, 6, 14, 4, [72, 146, 202, 255]);
            s.hline(1, 14, 5, [186, 192, 204, 255]);
            s.hline(1, 14, 10, [154, 162, 174, 255]);
            s.fill_rect(6, 4, 4, 8, [166, 174, 186, 255]);
            s.fill_rect(7, 6, 2, 4, [52, 62, 78, 255]);
            s.add_outline(OUTLINE_DARK);
            s
        }
        GreatWorkKind::ClearAncientRuins => {
            let mut s = Sprite::with_anchor(20, 22, -2, -6);
            let marble = [234, 236, 240];
            let blue = [64, 124, 208];
            let gold = [246, 204, 74];
            s.fill_rect(2, 10, 16, 10, rgb_to_rgba(marble, 255));
            s.fill_rect(1, 8, 18, 3, rgb_to_rgba(blue, 255));
            s.hline(2, 17, 10, rgb_to_rgba(gold, 255));
            s.fill_circle(10, 6, 4, rgb_to_rgba(blue, 255));
            s.hline(8, 12, 3, rgb_to_rgba(gold, 255));
            s.set_rgb(10, 1, gold);
            for &px in &[4, 8, 12, 16] {
                s.vline(px, 11, 19, [176, 184, 198, 255]);
            }
            s.fill_rect(9, 14, 2, 6, [54, 46, 48, 255]);
            s.add_outline(OUTLINE_DARK);
            s
        }
    }
}

fn bake_sheep() -> Sprite {
    let mut s = Sprite::new(10, 8);
    s.hline(2, 7, 6, [20, 22, 30, 120]);
    // Fluffy cream-white wool body
    s.fill_rect(2, 2, 5, 3, [242, 238, 226, 255]);
    s.hline(3, 5, 1, [252, 250, 244, 255]);
    s.hline(2, 6, 4, [212, 206, 192, 255]);
    // Dark head & tiny legs (facing right)
    s.fill_rect(7, 2, 2, 2, [58, 52, 48, 255]);
    s.set_rgb(6, 1, [74, 66, 62]); // ear
    s.set_rgb(3, 5, [58, 52, 48]);
    s.set_rgb(6, 5, [58, 52, 48]);
    s.add_outline(OUTLINE_DARK);
    s
}

fn bake_cow() -> Sprite {
    let mut s = Sprite::new(12, 9);
    s.hline(2, 9, 7, [20, 22, 30, 125]);
    // Warm spotted chestnut-and-cream cow body (facing right)
    s.fill_rect(2, 2, 6, 4, [146, 94, 58, 255]);
    s.fill_rect(4, 2, 2, 3, [238, 232, 218, 255]); // white saddle patch
    s.hline(2, 7, 5, [108, 68, 42, 255]);
    s.vline(1, 3, 5, [108, 68, 42, 255]); // tail
    // Head, muzzle & small pale horns
    s.fill_rect(8, 2, 3, 3, [126, 78, 48, 255]);
    s.set_rgb(10, 4, [224, 188, 166]); // muzzle
    s.set_rgb(8, 1, [236, 226, 198]);  // horn
    s.set_rgb(9, 1, [236, 226, 198]);  // horn
    // Four legs
    s.vline(2, 6, 7, [72, 48, 34, 255]);
    s.vline(4, 6, 7, [92, 62, 42, 255]);
    s.vline(6, 6, 7, [72, 48, 34, 255]);
    s.vline(7, 6, 7, [92, 62, 42, 255]);
    s.add_outline(OUTLINE_DARK);
    s
}

/// Snarling grey-brown Forest Wolf sprite (facing right; flipped at blit time when facing left).
fn bake_wolf() -> Sprite {
    let mut s = Sprite::new(16, 16);
    let fur = [112, 108, 104];
    let fur_dk = [72, 68, 66];
    let fur_hi = [152, 146, 138];
    let belly = [182, 176, 166];
    let amber = [244, 198, 68];

    // Ground shadow
    s.hline(3, 12, 13, [20, 22, 30, 125]);
    // Bushy tail (left)
    s.fill_rect(1, 7, 3, 2, rgb_to_rgba(fur_dk, 255));
    s.set_rgb(2, 6, fur);
    s.set_rgb(1, 8, fur_hi);
    // Body & shoulder ruff
    s.fill_rect(4, 7, 7, 4, rgb_to_rgba(fur, 255));
    s.hline(5, 10, 7, rgb_to_rgba(fur_hi, 255));
    s.hline(5, 9, 10, rgb_to_rgba(belly, 255));
    // Thick shoulder mane
    s.fill_rect(9, 6, 3, 4, rgb_to_rgba(fur_hi, 255));
    // Four sturdy legs
    s.vline(4, 11, 13, rgb_to_rgba(fur_dk, 255));
    s.vline(6, 11, 13, rgb_to_rgba(fur, 255));
    s.vline(9, 11, 13, rgb_to_rgba(fur_dk, 255));
    s.vline(11, 11, 13, rgb_to_rgba(fur, 255));
    // Head, pointed ears & snarling snout (right)
    s.fill_rect(10, 5, 4, 4, rgb_to_rgba(fur, 255));
    s.set_rgb(10, 4, fur_dk); // back ear
    s.set_rgb(12, 4, fur_dk); // front ear
    s.set_rgb(12, 5, fur_hi);
    s.fill_rect(13, 7, 2, 2, rgb_to_rgba(fur_dk, 255)); // snout
    s.set_rgb(14, 7, [28, 24, 26]); // nose
    s.set_rgb(13, 8, [238, 232, 218]); // fang gleam
    // Glowing amber predator eye
    s.set_rgb(12, 6, amber);

    s.add_outline(OUTLINE_DARK);
    s
}

/// Matching wooden Timber Palisade Gatehouse (`wall_tier == 1`, zero stone pixels!).
fn bake_timber_gate(locked: bool) -> Sprite {
    let mut s = Sprite::new(16, 16);
    let log_hi = [164, 116, 66];
    let log_mid = [126, 84, 46];
    let log_dk = [86, 56, 32];
    let beam = [104, 68, 38];
    let iron = [92, 98, 108];

    // Heavy left & right vertical log towers flanking the gate passage
    for &(tx, tw) in &[(0, 5), (11, 5)] {
        for x in tx..(tx + tw) {
            let col = if (x & 1) == 0 { log_mid } else { log_hi };
            s.vline(x, 2, 14, rgb_to_rgba(col, 255));
            s.set_rgb(x, 1, log_hi); // pointed stake tip
        }
        s.vline(tx + tw - 1, 2, 14, rgb_to_rgba(log_dk, 255));
        // Horizontal rope/timber bracing bands
        s.hline(tx, tx + tw - 1, 6, rgb_to_rgba(beam, 255));
        s.hline(tx, tx + tw - 1, 11, rgb_to_rgba(beam, 255));
    }

    // Overhead timber crossbeam lintel (warm wood, never stone!)
    s.fill_rect(4, 3, 8, 3, rgb_to_rgba(log_mid, 255));
    s.hline(4, 11, 3, rgb_to_rgba(log_hi, 255));
    s.hline(4, 11, 5, rgb_to_rgba(log_dk, 255));
    // Short parapet stakes above the lintel
    for &px in &[5, 7, 9, 10] {
        s.vline(px, 1, 2, rgb_to_rgba(log_hi, 255));
    }

    if locked {
        // Closed heavy oak double doors with diagonal/cross iron straps
        s.fill_rect(5, 6, 6, 8, rgb_to_rgba([96, 62, 34], 255));
        s.vline(7, 6, 13, rgb_to_rgba(log_dk, 255));
        s.vline(8, 6, 13, rgb_to_rgba(log_dk, 255));
        s.hline(5, 10, 8, rgb_to_rgba(iron, 255));
        s.hline(5, 10, 11, rgb_to_rgba(iron, 255));
        s.set_rgb(6, 9, [238, 198, 72]); // brass lock bolt
        s.set_rgb(9, 9, [238, 198, 72]);
    } else {
        // Open dark gate archway with warm dirt road threshold
        s.fill_rect(5, 6, 6, 8, [34, 24, 18, 255]);
        s.fill_rect(5, 12, 6, 2, [152, 118, 78, 255]);
        // Slightly ajar wooden gate leaves visible inside jambs
        s.vline(5, 6, 12, rgb_to_rgba(log_mid, 255));
        s.vline(10, 6, 12, rgb_to_rgba(log_mid, 255));
    }

    // Small warm torch brackets on each side of the gate
    s.set_rgb(4, 7, [255, 196, 78]);
    s.set_rgb(11, 7, [255, 196, 78]);

    s.add_outline(OUTLINE_DARK);
    s
}

/// Matching circular wooden Palisade Watchtower (`wall_tier == 1`; realm pennant drawn dynamically!).
fn bake_timber_tower() -> Sprite {
    let mut s = Sprite::new(16, 16);
    let log_hi = [168, 118, 66];
    let log_mid = [126, 84, 46];
    let log_dk = [82, 54, 30];
    let roof_hi = [152, 96, 54];
    let roof_dk = [96, 58, 32];

    // Ground shadow
    s.hline(3, 12, 14, [20, 22, 30, 125]);
    // Sturdy wooden palisade shaft
    s.fill_rect(3, 7, 10, 7, rgb_to_rgba(log_mid, 255));
    for x in (4..12).step_by(2) {
        s.vline(x, 7, 13, rgb_to_rgba(log_hi, 255));
    }
    s.vline(12, 7, 13, rgb_to_rgba(log_dk, 255));
    // Horizontal iron/rope bracing rings
    s.hline(3, 12, 9, rgb_to_rgba(log_dk, 255));
    s.hline(3, 12, 12, rgb_to_rgba(log_dk, 255));
    // Upper lookout deck / parapet platform
    s.fill_rect(2, 5, 12, 3, rgb_to_rgba(log_hi, 255));
    s.hline(2, 13, 7, rgb_to_rgba(log_dk, 255));
    // Lookout dark window slits
    s.fill_rect(5, 6, 2, 1, [34, 24, 18, 255]);
    s.fill_rect(9, 6, 2, 1, [34, 24, 18, 255]);
    // Conical wooden shingle roof cap
    s.fill_rect(2, 4, 12, 1, rgb_to_rgba(roof_dk, 255));
    s.fill_rect(4, 3, 8, 1, rgb_to_rgba(roof_hi, 255));
    s.fill_rect(6, 2, 4, 1, rgb_to_rgba(roof_hi, 255));
    // Flag mast pole (realm pennant painted dynamically in renderer.rs)
    s.vline(8, 0, 2, rgb_to_rgba(log_dk, 255));

    s.add_outline(OUTLINE_DARK);
    s
}
