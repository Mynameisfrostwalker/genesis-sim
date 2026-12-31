//! Crisp 32x32 procedural pixel-art Character Portraits reflecting gender, age
//! (child / adult / elder), skin/hair/house/realm colors, role garments & headgear
//! (crown, mitre, helm, beret, merchant cap, hood), expression/stress, imprisonment,
//! bloodlines, and mortality.

use crate::palette::{
    darken, hair_palette, lerp_rgb, lighten, palette_color, rgb_to_rgba, skin_palette, HUD_BG_RGB,
    OUTLINE_DARK,
};
use crate::tiles::Sprite;
use crate::RgbaBuffer;
use genesis_sim::{
    ActivityMode, ClothingStyle, CraftKind, Gender, GovernmentForm, HeadwearStyle, PersonId,
    SimWorld, SocialRole, TitleTier, Trait,
};

/// Renders a 32x32 RGBA procedural portrait for any `PersonId` in `SimWorld`.
pub fn render_portrait(world: &SimWorld, person_id: PersonId) -> RgbaBuffer {
    let mut s = Sprite::new(32, 32);

    // Default dark medieval portrait backdrop
    s.fill_rect(0, 0, 32, 32, rgb_to_rgba(HUD_BG_RGB, 255));
    s.stroke_rect(0, 0, 32, 32, [58, 67, 88, 255]);
    s.fill_rect(2, 2, 28, 28, [34, 42, 60, 255]);

    let Some(person) = world.person(person_id) else {
        // Fallback silhouette if invalid PersonId
        s.fill_circle(16, 13, 5, [86, 94, 112, 255]);
        s.fill_rect(8, 20, 16, 10, [70, 78, 96, 255]);
        return sprite_to_rgba(s);
    };

    // Resolve house & realm heraldic colors
    let house_rgb = world
        .house(person.house_id)
        .map(|h| palette_color(h.color_idx))
        .unwrap_or_else(|| palette_color(person.appearance.tunic_color_idx));

    let primary_title = match person.role {
        SocialRole::Ruler { primary_title } => world.title(primary_title),
        _ => None,
    };

    let realm_rgb = primary_title
        .map(|t| palette_color(t.color_idx))
        .unwrap_or(house_rgb);

    // Subtle heraldic backdrop gradient tinted by house color + status aura
    let bg_top = lerp_rgb([34, 42, 62], darken(house_rgb, 0.45), 0.35);
    let bg_bot = lerp_rgb([24, 30, 44], darken(house_rgb, 0.30), 0.25);
    for y in 2..30 {
        let t = (y - 2) as f32 / 27.0;
        let row_col = lerp_rgb(bg_top, bg_bot, t);
        s.hline(2, 29, y, rgb_to_rgba(row_col, 255));
    }

    // Subtle prophetic / blessed golden halo behind head
    if person.child_of_prophecy {
        s.fill_circle(16, 13, 10, [246, 206, 86, 55]);
        s.fill_circle(16, 13, 8, [255, 232, 128, 70]);
    } else if person.blessed_until_year.is_some() {
        s.fill_circle(16, 13, 9, [134, 214, 252, 50]);
    }

    // Corner heraldic banner stripe
    s.fill_rect(2, 2, 4, 4, rgb_to_rgba(darken(house_rgb, 0.85), 180));
    s.fill_rect(26, 2, 4, 4, rgb_to_rgba(darken(house_rgb, 0.85), 180));

    let (skin, skin_dk, skin_hi) = skin_palette(person.appearance.skin_tone_idx);
    let (hair, hair_hi) = hair_palette(person.appearance.hair_color_idx, person.age);
    let hair_dk = darken(hair, 0.68);
    let tunic_rgb = palette_color(person.appearance.tunic_color_idx);

    let is_child = person.age < 16 || matches!(person.role, SocialRole::Child);
    let is_elder = person.age >= 56;
    let is_armored = matches!(person.activity, ActivityMode::InArmy { .. }) || person.is_knight;

    // 1. Garment / Shoulders (y = 20..30)
    let (garment, trim) = match person.role {
        SocialRole::Ruler { .. } => (realm_rgb, [246, 206, 76]),
        SocialRole::Clergy { is_head, .. } => {
            if is_head {
                ([236, 230, 242], [244, 202, 74])
            } else {
                ([114, 84, 158], [222, 198, 124])
            }
        }
        SocialRole::LandedNoble { .. } => (house_rgb, [238, 196, 84]),
        SocialRole::Burgher { craft, .. } => match craft {
            CraftKind::Blacksmith | CraftKind::MasonBuilder => (darken(tunic_rgb, 0.85), [122, 78, 46]),
            CraftKind::Merchant => ([178, 86, 68], [242, 202, 82]),
            CraftKind::Scholar => ([74, 122, 192], [238, 228, 198]),
            CraftKind::Apothecary => ([228, 232, 226], [214, 58, 62]),
            _ => (tunic_rgb, darken(tunic_rgb, 0.65)),
        },
        SocialRole::Commoner { .. } => (darken(tunic_rgb, 0.78), [132, 98, 64]),
        SocialRole::ImpoverishedGentry { .. } => (darken(house_rgb, 0.64), [168, 152, 118]),
        SocialRole::Outcast { .. } => ([68, 66, 78], [156, 86, 68]),
        SocialRole::Child => (lighten(tunic_rgb, 0.10), [238, 224, 184]),
    };
    let garment_dk = darken(garment, 0.70);
    let garment_hi = lighten(garment, 0.16);

    let sh_y = if is_child { 22 } else { 20 };
    let sh_half = if is_child { 7 } else { 10 };

    // Rounded shoulders & bust
    s.fill_rect(16 - sh_half, sh_y + 2, sh_half * 2, 30 - (sh_y + 2), rgb_to_rgba(garment, 255));
    s.hline(16 - sh_half + 1, 16 + sh_half - 2, sh_y + 1, rgb_to_rgba(garment, 255));
    s.hline(16 - sh_half + 3, 16 + sh_half - 4, sh_y, rgb_to_rgba(garment_hi, 255));
    // Shoulder shading
    s.fill_rect(16 - sh_half, sh_y + 2, 2, 30 - (sh_y + 2), rgb_to_rgba(garment_dk, 255));
    s.fill_rect(16 + sh_half - 2, sh_y + 2, 2, 30 - (sh_y + 2), rgb_to_rgba(garment_dk, 255));

    // Role shoulder accents + Material Culture ClothingStyle trims
    let cult_aest = world.culture(person.culture_id).map(|c| c.aesthetics);
    if let Some(ca) = cult_aest {
        let trim_rgb = ca.accent_rgb;
        match ca.clothing {
            ClothingStyle::FurParka => {
                // Thick pale fur collar framing neck
                s.hline(10, 21, sh_y, [232, 224, 210, 255]);
                s.hline(11, 20, sh_y + 1, [206, 196, 180, 255]);
            }
            ClothingStyle::KaftanRobe => {
                // Diagonal ornate sash & gilded trim
                s.line(11, sh_y + 1, 19, 29, rgb_to_rgba(trim_rgb, 255));
            }
            ClothingStyle::TogaSash => {
                // Draped diagonal senator sash
                s.line(9, sh_y + 1, 21, 29, rgb_to_rgba(trim_rgb, 255));
                s.line(10, sh_y + 1, 22, 29, rgb_to_rgba(lighten(trim_rgb, 0.2), 255));
            }
            ClothingStyle::QuiltedCoat => {
                // Vertical stitched quilting lines
                for qx in [12, 16, 20] {
                    s.vline(qx, sh_y + 2, 29, rgb_to_rgba(darken(garment, 0.62), 255));
                }
            }
            ClothingStyle::BrigandineVest => {
                // Riveted leather/iron studs
                for &(rx, ry) in &[(11, sh_y + 3), (15, sh_y + 3), (19, sh_y + 3), (13, sh_y + 6), (17, sh_y + 6)] {
                    s.set_rgb(rx, ry, [198, 206, 218]);
                }
            }
            ClothingStyle::TunicCloak => {}
        }
    }
    if is_armored {
        // Steel pauldrons & gorget
        s.fill_rect(7, sh_y + 1, 5, 6, [176, 186, 202, 255]);
        s.fill_rect(20, sh_y + 1, 5, 6, [176, 186, 202, 255]);
        s.hline(8, 11, sh_y + 1, [226, 234, 246, 255]);
        s.hline(20, 23, sh_y + 1, [226, 234, 246, 255]);
        s.fill_rect(12, sh_y + 1, 8, 3, [146, 156, 172, 255]);
    } else {
        match person.role {
            SocialRole::Ruler { .. } => {
                // Ermine fur collar & gold chain of office
                s.fill_rect(9, sh_y, 14, 3, [242, 238, 228, 255]);
                s.set_rgb(11, sh_y + 1, [42, 40, 44]);
                s.set_rgb(15, sh_y + 1, [42, 40, 44]);
                s.set_rgb(20, sh_y + 1, [42, 40, 44]);
                s.hline(12, 19, sh_y + 4, rgb_to_rgba(trim, 255));
                s.fill_rect(15, sh_y + 5, 2, 2, rgb_to_rgba(trim, 255));
            }
            SocialRole::Clergy { .. } => {
                // Vertical clerical stole + gold cross pendant
                s.fill_rect(13, sh_y, 2, 30 - sh_y, rgb_to_rgba(trim, 255));
                s.fill_rect(17, sh_y, 2, 30 - sh_y, rgb_to_rgba(trim, 255));
                s.vline(15, sh_y + 3, sh_y + 6, [246, 210, 82, 255]);
                s.hline(14, 16, sh_y + 4, [246, 210, 82, 255]);
            }
            SocialRole::LandedNoble { .. } => {
                // Fur-trimmed noble collar + gold brooch
                s.hline(10, 21, sh_y + 1, rgb_to_rgba(trim, 255));
                s.fill_rect(15, sh_y + 2, 2, 2, [244, 206, 78, 255]);
            }
            SocialRole::Burgher {
                craft: CraftKind::Blacksmith | CraftKind::MasonBuilder,
                ..
            } => {
                // Leather workshop apron straps
                s.fill_rect(11, sh_y + 2, 10, 30 - (sh_y + 2), [118, 76, 46, 255]);
                s.vline(12, sh_y, sh_y + 2, [88, 56, 34, 255]);
                s.vline(19, sh_y, sh_y + 2, [88, 56, 34, 255]);
            }
            _ => {
                // Simple V-neck collar
                s.hline(13, 18, sh_y + 1, rgb_to_rgba(trim, 255));
            }
        }
    }

    // 2. Neck
    s.fill_rect(14, sh_y - 2, 4, 3, rgb_to_rgba(skin_dk, 255));
    s.fill_rect(15, sh_y - 2, 2, 2, rgb_to_rgba(skin, 255));

    // 3. Back hair (for female or long-haired male characters)
    let long_hair = person.gender == Gender::Female || (person.appearance.hair_style_idx % 4 == 2);
    let head_y = if is_child { 10 } else { 8 };
    let head_h = if is_child { 10 } else { 11 };
    let head_w = if is_child { 10 } else { 11 };
    let hx0 = 16 - head_w / 2;

    if long_hair && !is_armored {
        s.fill_rect(hx0 - 2, head_y + 1, head_w + 4, head_h + 4, rgb_to_rgba(hair_dk, 255));
        s.fill_rect(hx0 - 1, head_y, head_w + 2, head_h + 2, rgb_to_rgba(hair, 255));
    }

    // 4. Head & Face Sculpting
    s.fill_rect(hx0, head_y + 1, head_w, head_h - 1, rgb_to_rgba(skin, 255));
    s.hline(hx0 + 1, hx0 + head_w - 2, head_y, rgb_to_rgba(skin_hi, 255));
    s.hline(hx0 + 1, hx0 + head_w - 2, head_y + head_h, rgb_to_rgba(skin_dk, 255));
    // Subtle cheek/jaw shading & ears
    s.vline(hx0, head_y + 3, head_y + head_h - 2, rgb_to_rgba(skin_dk, 255));
    s.vline(hx0 + head_w - 1, head_y + 3, head_y + head_h - 2, rgb_to_rgba(skin_dk, 255));
    s.fill_rect(hx0 - 1, head_y + 4, 1, 3, rgb_to_rgba(skin_dk, 255));
    s.fill_rect(hx0 + head_w, head_y + 4, 1, 3, rgb_to_rgba(skin_dk, 255));
    // Forehead highlight
    s.hline(hx0 + 3, hx0 + head_w - 4, head_y + 2, rgb_to_rgba(skin_hi, 255));

    // 5. Eyes, Brows & Expression (driven by Stress & Traits!)
    let eye_y = head_y + 5;
    let lx = 13;
    let rx = 18;
    let is_stern = person.traits.contains(&Trait::Cruel)
        || person.traits.contains(&Trait::Wrathful)
        || person.stress >= 65;
    let is_warm = !is_stern
        && (person.traits.contains(&Trait::Compassionate)
            || person.traits.contains(&Trait::Gregarious)
            || person.traits.contains(&Trait::Generous)
            || person.stress < 25);

    // Eyes with bright sclera pixel + dark pupil
    s.set_rgb(lx, eye_y, [30, 32, 42]);
    s.set_rgb(lx - 1, eye_y, [236, 238, 242]);
    s.set_rgb(rx, eye_y, [30, 32, 42]);
    s.set_rgb(rx + 1, eye_y, [236, 238, 242]);

    // High stress tired under-eye shadows
    if person.stress >= 60 {
        s.hline(lx - 1, lx, eye_y + 1, rgb_to_rgba(darken(skin_dk, 0.80), 220));
        s.hline(rx, rx + 1, eye_y + 1, rgb_to_rgba(darken(skin_dk, 0.80), 220));
    }

    // Eyebrows
    let brow_col = darken(hair, 0.85);
    if is_stern {
        // Furrowed angled brow
        s.set_rgb(lx - 1, eye_y - 2, brow_col);
        s.set_rgb(lx, eye_y - 1, brow_col);
        s.set_rgb(rx + 1, eye_y - 2, brow_col);
        s.set_rgb(rx, eye_y - 1, brow_col);
    } else {
        s.hline(lx - 1, lx, eye_y - 2, rgb_to_rgba(brow_col, 255));
        s.hline(rx, rx + 1, eye_y - 2, rgb_to_rgba(brow_col, 255));
    }

    // Nose & elder cheek lines
    s.set_rgb(15, eye_y + 2, skin_dk);
    if is_elder {
        s.set_rgb(lx - 1, eye_y + 2, skin_dk);
        s.set_rgb(rx + 1, eye_y + 2, skin_dk);
    }

    // Mouth expression
    let mouth_y = head_y + head_h - 2;
    let mouth_col = darken(skin_dk, 0.72);
    if is_stern {
        // Grim downturned frown
        s.hline(14, 17, mouth_y, rgb_to_rgba(mouth_col, 255));
        s.set_rgb(13, mouth_y + 1, mouth_col);
        s.set_rgb(18, mouth_y + 1, mouth_col);
    } else if is_warm {
        // Warm smile
        s.hline(14, 17, mouth_y, rgb_to_rgba(mouth_col, 255));
        s.set_rgb(13, mouth_y - 1, mouth_col);
        s.set_rgb(18, mouth_y - 1, mouth_col);
    } else {
        // Composed neutral medieval expression
        s.hline(14, 17, mouth_y, rgb_to_rgba(mouth_col, 255));
    }

    // Adult/elder male beard (deterministic from hair_style_idx)
    if person.gender == Gender::Male
        && person.age >= 24
        && (person.appearance.hair_style_idx % 3 != 0 || is_elder)
    {
        s.fill_rect(hx0 + 1, mouth_y + 1, head_w - 2, 2, rgb_to_rgba(hair, 255));
        s.hline(13, 18, mouth_y - 1, rgb_to_rgba(hair, 255)); // mustache
        s.hline(hx0 + 2, hx0 + head_w - 3, mouth_y + 2, rgb_to_rgba(hair_dk, 255));
    }

    // 6. Top Hair Styling
    s.fill_rect(hx0, head_y - 1, head_w, 3, rgb_to_rgba(hair, 255));
    s.hline(hx0 + 2, hx0 + head_w - 3, head_y - 1, rgb_to_rgba(hair_hi, 255));
    // Side locks / bangs variation
    match person.appearance.hair_style_idx % 4 {
        0 => {
            s.vline(hx0, head_y, head_y + 3, rgb_to_rgba(hair, 255));
            s.vline(hx0 + head_w - 1, head_y, head_y + 3, rgb_to_rgba(hair, 255));
        }
        1 => {
            s.fill_rect(hx0 + 1, head_y + 1, 3, 2, rgb_to_rgba(hair, 255));
        }
        2 => {
            s.vline(hx0 - 1, head_y + 1, head_y + 5, rgb_to_rgba(hair, 255));
            s.vline(hx0 + head_w, head_y + 1, head_y + 5, rgb_to_rgba(hair, 255));
        }
        _ => {
            s.hline(hx0 + 1, hx0 + head_w - 2, head_y + 1, rgb_to_rgba(hair_hi, 255));
        }
    }

    // 7. Role Headgear (Crown, Mitre, Steel Helm, Noble Beret, Merchant Cap, Hood!)
    if is_armored {
        // Gleaming steel knight helmet with brow guard & cheekplates
        s.fill_rect(hx0 - 1, head_y - 2, head_w + 2, 5, [174, 184, 200, 255]);
        s.hline(hx0 + 1, hx0 + head_w - 2, head_y - 2, [226, 234, 246, 255]);
        s.vline(15, head_y + 2, head_y + 6, [138, 148, 166, 255]); // nasal bar
        s.vline(16, head_y + 2, head_y + 6, [196, 206, 222, 255]);
        s.vline(hx0 - 1, head_y + 2, head_y + 7, [142, 152, 168, 255]);
        s.vline(hx0 + head_w, head_y + 2, head_y + 7, [142, 152, 168, 255]);
    } else {
        match person.role {
            SocialRole::Ruler { .. } => {
                let tier = primary_title.map(|t| t.tier).unwrap_or(TitleTier::Barony);
                let gov = primary_title
                    .map(|t| t.government)
                    .unwrap_or(GovernmentForm::FeudalMonarchy);
                let (band_col, tip_col) = match tier {
                    TitleTier::Empire | TitleTier::Kingdom => ([242, 198, 66], [255, 236, 128]),
                    TitleTier::Duchy => ([234, 192, 76], [248, 222, 114]),
                    TitleTier::Barony => ([198, 206, 218], [234, 240, 248]),
                };
                if matches!(gov, GovernmentForm::MaritimeRepublic | GovernmentForm::FreeCharteredCity) {
                    // Archon / Doge velvet cap with golden coronet band
                    s.fill_rect(hx0, head_y - 4, head_w, 3, rgb_to_rgba(realm_rgb, 255));
                    s.hline(hx0, hx0 + head_w - 1, head_y - 1, rgb_to_rgba(band_col, 255));
                    s.fill_rect(15, head_y - 3, 2, 2, rgb_to_rgba(tip_col, 255));
                } else {
                    // Jeweled 3-point Royal Crown
                    s.fill_rect(hx0, head_y - 2, head_w, 2, rgb_to_rgba(band_col, 255));
                    s.fill_rect(hx0, head_y - 4, 2, 2, rgb_to_rgba(tip_col, 255));
                    s.fill_rect(15, head_y - 5, 2, 3, rgb_to_rgba(tip_col, 255));
                    s.fill_rect(hx0 + head_w - 2, head_y - 4, 2, 2, rgb_to_rgba(tip_col, 255));
                    s.set_rgb(15, head_y - 2, [224, 58, 66]); // ruby
                    s.set_rgb(12, head_y - 2, [78, 178, 248]); // sapphire
                    s.set_rgb(19, head_y - 2, [78, 178, 248]);
                }
            }
            SocialRole::Clergy { is_head, .. } => {
                if is_head {
                    // Tall ivory & gold Papal/High-Priest Mitre
                    s.fill_rect(hx0 + 1, head_y - 5, head_w - 2, 5, [242, 238, 228, 255]);
                    s.hline(hx0 + 2, hx0 + head_w - 3, head_y - 6, [246, 204, 74, 255]);
                    s.vline(15, head_y - 5, head_y - 1, [246, 204, 74, 255]);
                    s.hline(hx0 + 1, hx0 + head_w - 2, head_y - 1, [246, 204, 74, 255]);
                } else {
                    // Clerical cowl/hood framing face
                    s.fill_rect(hx0 - 1, head_y - 2, head_w + 2, 3, rgb_to_rgba(garment, 255));
                    s.vline(hx0 - 1, head_y, head_y + head_h - 1, rgb_to_rgba(garment_dk, 255));
                    s.vline(hx0 + head_w, head_y, head_y + head_h - 1, rgb_to_rgba(garment_dk, 255));
                }
            }
            SocialRole::LandedNoble { .. } => {
                // Noble velvet beret + golden plume
                s.fill_rect(hx0 - 1, head_y - 3, head_w + 2, 3, rgb_to_rgba(darken(house_rgb, 0.85), 255));
                s.hline(hx0, hx0 + head_w - 1, head_y - 1, [242, 202, 78, 255]);
                s.fill_rect(hx0 + head_w - 2, head_y - 5, 2, 2, [246, 236, 206, 255]);
            }
            SocialRole::Burgher {
                craft: CraftKind::Merchant | CraftKind::Scholar,
                ..
            } => {
                // Merchant / Scholar cap
                s.fill_rect(hx0 - 1, head_y - 3, head_w + 2, 3, rgb_to_rgba(garment, 255));
                s.hline(hx0 - 2, hx0 + head_w + 1, head_y - 1, rgb_to_rgba(garment_dk, 255));
            }
            SocialRole::Outcast { .. } => {
                // Dark hooded mantle
                s.fill_rect(hx0 - 2, head_y - 2, head_w + 4, 3, [52, 52, 64, 255]);
                s.fill_rect(hx0 - 2, head_y, 2, head_h + 1, [44, 44, 56, 255]);
                s.fill_rect(hx0 + head_w, head_y, 2, head_h + 1, [44, 44, 56, 255]);
            }
            _ => {
                // Cultural headwear cue for citizens/commoners/artisans
                if let Some(ca) = cult_aest {
                    let hat_c = ca.primary_rgb;
                    let hat_dk = darken(hat_c, 0.72);
                    match ca.headwear {
                        HeadwearStyle::Turban => {
                            s.fill_rect(hx0 - 1, head_y - 4, head_w + 2, 4, rgb_to_rgba(hat_c, 255));
                            s.hline(hx0, hx0 + head_w - 1, head_y - 2, rgb_to_rgba(ca.accent_rgb, 255));
                        }
                        HeadwearStyle::FurCap => {
                            s.fill_rect(hx0 - 1, head_y - 3, head_w + 2, 3, [142, 114, 86, 255]);
                            s.hline(hx0 - 1, hx0 + head_w, head_y - 1, [224, 214, 198, 255]);
                        }
                        HeadwearStyle::KettleHelm => {
                            s.fill_rect(hx0, head_y - 3, head_w, 2, [168, 178, 194, 255]);
                            s.hline(hx0 - 2, hx0 + head_w + 1, head_y - 1, [128, 138, 154, 255]);
                        }
                        HeadwearStyle::Circlet => {
                            s.hline(hx0, hx0 + head_w - 1, head_y - 1, rgb_to_rgba(ca.accent_rgb, 255));
                        }
                        HeadwearStyle::Hood => {
                            s.fill_rect(hx0 - 1, head_y - 2, head_w + 2, 2, rgb_to_rgba(hat_dk, 255));
                        }
                        HeadwearStyle::None => {}
                    }
                }
            }
        }
    }

    // 8. Bloodline gem emblem in bottom-right corner if person carries a bloodline
    if person.bloodline.is_some() {
        s.fill_rect(25, 25, 4, 4, OUTLINE_DARK);
        s.fill_rect(26, 26, 2, 2, [248, 212, 86, 255]);
    }

    // 9. Imprisonment iron bars overlay
    if matches!(person.activity, ActivityMode::Imprisoned { .. }) {
        for &bx in &[7, 13, 19, 25] {
            s.vline(bx, 2, 29, [62, 68, 82, 215]);
            s.vline(bx + 1, 2, 29, [34, 38, 48, 185]);
        }
    }

    // 10. Clean inner gold/slate portrait frame
    let frame_col = match person.role {
        SocialRole::Ruler { .. } => [212, 168, 75, 255],
        _ => [84, 96, 122, 255],
    };
    s.stroke_rect(1, 1, 30, 30, frame_col);

    let mut out = sprite_to_rgba(s);

    // Deceased portraits rendered in dignified muted sepia-slate!
    if !person.alive {
        for px in out.pixels.as_chunks_mut::<4>().0 {
            let luma = (0.30 * px[0] as f32 + 0.59 * px[1] as f32 + 0.11 * px[2] as f32) as u8;
            px[0] = ((luma as u16 * 88) / 100).min(255) as u8;
            px[1] = ((luma as u16 * 84) / 100).min(255) as u8;
            px[2] = ((luma as u16 * 78) / 100).min(255) as u8;
        }
    }

    out
}

fn sprite_to_rgba(s: Sprite) -> RgbaBuffer {
    RgbaBuffer {
        width: s.w as u32,
        height: s.h as u32,
        pixels: s.pixels,
    }
}
