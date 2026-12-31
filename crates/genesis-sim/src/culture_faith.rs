//! Cultures, Cultural Acceptance, Distance/Isolation Divergence (`>= 65 yrs`, `>= 55 tiles` or overseas),
//! Non-Duplicating Hybridization (`>= 45 yrs`, `>= 50` acceptance, 2 distinct traditions),
//! Institutional Faiths (3 Doctrines, Head of Faith, Puritan Reformation Heresies, Syncretism),
//! Holy Relics (strictly deceased subjects for remains!), Self-Faith Heresy Guard, and Zero 0-Convert Spam.
//! Owned in Wave 2B by `sim-politics`.

use crate::id::{CultureId, FaithId, PersonId, RelicId, TitleId, TownId};
use crate::rng::SimRng;
use crate::types::{
    text, ActivityMode, BannerShape, BuildingKind, ChronicleCategory, ClothingStyle, CouncilSeat,
    CulturalObsession, CulturalTradition, Culture, CultureAesthetics, Doctrine, Faith,
    FaithOrganization, FaithPrecept, FieldMissionKind, FormerNameRecord, GatheringKind,
    HeadwearStyle, PhoneticProfile, PlazaPropStyle, Relic, SailStyle, Season, SocialRole,
    TerrainKind, WarOutcome, WarType, WayOfLife, CULTURE_DIVERGENCE_MIN_DIST,
    CULTURE_DIVERGENCE_YEARS, CULTURE_HYBRID_MIN_ACCEPTANCE, CULTURE_HYBRID_YEARS,
};
use crate::world::SimWorld;
use std::collections::{BTreeMap, BTreeSet};

// ============================================================================
// Cultural Tradition Mechanical Hooks, Integer Ethos & Dialect Seeds
// ============================================================================

pub const ETHOS_MARTIAL: usize = 0;
pub const ETHOS_MERCANTILE: usize = 1;
pub const ETHOS_PIOUS: usize = 2;
pub const ETHOS_TRADITIONAL: usize = 3;

/// Summary of all 8 mechanical `CulturalTradition` modifiers for a town (100 = baseline).
#[derive(Copy, Clone, Eq, PartialEq, Debug)]
pub struct TraditionModifiers {
    pub levy_pct: u32,
    pub maritime_trade_pct: u32,
    pub raid_hills_pct: u32,
    pub piety_conversion_pct: u32,
    pub craft_output_pct: u32,
    pub smithcraft_pct: u32,
    pub cavalry_pct: u32,
    pub research_pct: u32,
}

pub fn culture_has_tradition(
    world: &SimWorld,
    culture_id: CultureId,
    tradition: CulturalTradition,
) -> bool {
    world
        .culture(culture_id)
        .is_some_and(|c| c.traditions.contains(&tradition))
}

pub fn town_has_tradition(
    world: &SimWorld,
    town_id: TownId,
    tradition: CulturalTradition,
) -> bool {
    world
        .town(town_id)
        .is_some_and(|t| culture_has_tradition(world, t.culture_id, tradition))
}

/// 1. `FeudalLevies`: +15% levy muster size.
pub fn tradition_levy_size_pct(world: &SimWorld, town_id: TownId) -> u32 {
    if town_has_tradition(world, town_id, CulturalTradition::FeudalLevies) {
        115
    } else {
        100
    }
}

/// 1b. `FeudalLevies`: +10% heavy infantry combat power.
pub fn tradition_heavy_infantry_bonus_pct(world: &SimWorld, town_id: TownId) -> u32 {
    if town_has_tradition(world, town_id, CulturalTradition::FeudalLevies) {
        110
    } else {
        100
    }
}

/// 2. `MaritimeBanking`: +20% maritime trade & harbour banking yield.
pub fn tradition_maritime_trade_pct(world: &SimWorld, town_id: TownId) -> u32 {
    if town_has_tradition(world, town_id, CulturalTradition::MaritimeBanking) {
        120
    } else {
        100
    }
}

/// 2b. `MaritimeBanking`: +4 bonus naval/maritime experiential research points.
pub fn tradition_naval_research_bonus(world: &SimWorld, town_id: TownId) -> u16 {
    if town_has_tradition(world, town_id, CulturalTradition::MaritimeBanking) {
        4
    } else {
        0
    }
}

/// 3. `HighlandRaiding`: +20% combat power in rugged/highland terrain (+8% general raiding).
pub fn tradition_raid_and_hills_bonus_pct(
    world: &SimWorld,
    town_id: TownId,
    terrain: TerrainKind,
) -> u32 {
    if !town_has_tradition(world, town_id, CulturalTradition::HighlandRaiding) {
        return 100;
    }
    if matches!(
        terrain,
        TerrainKind::Hills
            | TerrainKind::MountainPass
            | TerrainKind::Mountain
            | TerrainKind::Tundra
            | TerrainKind::Taiga
            | TerrainKind::SnowPeak
    ) {
        120
    } else {
        108
    }
}

/// 4. `SacredLiturgies`: +25% missionary conversion effectiveness & devotional fervor.
pub fn tradition_piety_and_conversion_pct(world: &SimWorld, town_id: TownId) -> u32 {
    if town_has_tradition(world, town_id, CulturalTradition::SacredLiturgies) {
        125
    } else {
        100
    }
}

/// 5. `CharteredGuilds`: +15% urban craft & guild workshop output.
pub fn tradition_craft_output_pct(world: &SimWorld, town_id: TownId) -> u32 {
    if town_has_tradition(world, town_id, CulturalTradition::CharteredGuilds) {
        115
    } else {
        100
    }
}

/// 6. `MasterSmithcraft`: +20% smithing quality, iron arms output & gear combat power.
pub fn tradition_smithcraft_quality_pct(world: &SimWorld, town_id: TownId) -> u32 {
    if town_has_tradition(world, town_id, CulturalTradition::MasterSmithcraft) {
        120
    } else {
        100
    }
}

/// 7. `SteppeHorsemanship`: +25% cavalry speed & power on open plains/steppe/savanna (+12% elsewhere).
pub fn tradition_cavalry_speed_and_power_pct(
    world: &SimWorld,
    town_id: TownId,
    terrain: TerrainKind,
) -> u32 {
    if !town_has_tradition(world, town_id, CulturalTradition::SteppeHorsemanship) {
        return 100;
    }
    if matches!(
        terrain,
        TerrainKind::Steppe | TerrainKind::Savanna | TerrainKind::Plains | TerrainKind::Desert
    ) {
        125
    } else {
        112
    }
}

/// 8. `ScholarlyChronicles`: +20% scholarly research speed.
pub fn tradition_research_speed_pct(world: &SimWorld, town_id: TownId) -> u32 {
    if town_has_tradition(world, town_id, CulturalTradition::ScholarlyChronicles) {
        120
    } else {
        100
    }
}

/// Unified lookup of all 8 mechanical `CulturalTradition` modifiers for a town.
pub fn town_tradition_modifiers(world: &SimWorld, town_id: TownId) -> TraditionModifiers {
    let terrain = world
        .town(town_id)
        .map(|t| world.tile(t.center.0, t.center.1).terrain)
        .unwrap_or(TerrainKind::Plains);
    TraditionModifiers {
        levy_pct: tradition_levy_size_pct(world, town_id),
        maritime_trade_pct: tradition_maritime_trade_pct(world, town_id),
        raid_hills_pct: tradition_raid_and_hills_bonus_pct(world, town_id, terrain),
        piety_conversion_pct: tradition_piety_and_conversion_pct(world, town_id),
        craft_output_pct: tradition_craft_output_pct(world, town_id),
        smithcraft_pct: tradition_smithcraft_quality_pct(world, town_id),
        cavalry_pct: tradition_cavalry_speed_and_power_pct(world, town_id, terrain),
        research_pct: tradition_research_speed_pct(world, town_id),
    }
}

// ============================================================================
// #contract Locked Aggregate Tradition Bonuses & Phonetic Naming Engine
// ============================================================================

/// `#contract` Aggregate combat bonus percentage (`0..=35`) from martial traditions
/// (`FeudalLevies`, `HighlandRaiding`, `MasterSmithcraft`, `SteppeHorsemanship`).
pub fn tradition_combat_bonus_pct(world: &SimWorld, town_id: TownId) -> i32 {
    let mut bonus = 0i32;
    if town_has_tradition(world, town_id, CulturalTradition::FeudalLevies) {
        bonus += 10;
    }
    if town_has_tradition(world, town_id, CulturalTradition::HighlandRaiding) {
        bonus += 10;
    }
    if town_has_tradition(world, town_id, CulturalTradition::MasterSmithcraft) {
        bonus += 12;
    }
    if town_has_tradition(world, town_id, CulturalTradition::SteppeHorsemanship) {
        bonus += 12;
    }
    bonus.min(35)
}

/// `#contract` Aggregate economy/craft bonus percentage (`0..=35`) from economic traditions
/// (`CharteredGuilds`, `MaritimeBanking`, `MasterSmithcraft`).
pub fn tradition_economy_bonus_pct(world: &SimWorld, town_id: TownId) -> i32 {
    let mut bonus = 0i32;
    if town_has_tradition(world, town_id, CulturalTradition::CharteredGuilds) {
        bonus += 15;
    }
    if town_has_tradition(world, town_id, CulturalTradition::MaritimeBanking) {
        bonus += 10;
    }
    if town_has_tradition(world, town_id, CulturalTradition::MasterSmithcraft) {
        bonus += 10;
    }
    bonus.min(35)
}

/// `#contract` Aggregate maritime/trade-cog bonus percentage (`0..=30`) from naval traditions
/// (`MaritimeBanking`, `HighlandRaiding`, `CharteredGuilds`).
pub fn tradition_maritime_bonus_pct(world: &SimWorld, town_id: TownId) -> i32 {
    let mut bonus = 0i32;
    if town_has_tradition(world, town_id, CulturalTradition::MaritimeBanking) {
        bonus += 20;
    }
    if town_has_tradition(world, town_id, CulturalTradition::HighlandRaiding) {
        bonus += 8;
    }
    if town_has_tradition(world, town_id, CulturalTradition::CharteredGuilds) {
        bonus += 6;
    }
    bonus.min(30)
}

/// `#contract` Phonetic name generator producing **10,000+ distinct combinations per `PhoneticProfile`**
/// (`24 onsets x 18 medials x 24 codas = 10,368` base combinations, modulated by `dialect_seed` & `kind`).
pub fn generate_phonetic_name(
    profile: PhoneticProfile,
    dialect_seed: u16,
    rng: &mut SimRng,
    kind: &str,
) -> String {
    let (onsets, medials, codas): (&[&str; 24], &[&str; 18], &[&str; 24]) = match profile {
        PhoneticProfile::NordicHard => (
            &[
                "Skal", "Thor", "Bjor", "Hraf", "Valk", "Gunn", "Sigr", "Ulf",
                "Krag", "Drak", "Fjor", "Eir", "Hald", "Ragn", "Sven", "Torn",
                "Jarl", "Grim", "Astr", "Bryn", "Keld", "Norr", "Ostr", "Vard",
            ],
            &[
                "a", "e", "i", "o", "u", "ar", "en", "ir", "or",
                "al", "el", "il", "ol", "an", "in", "on", "ur", "er",
            ],
            &[
                "heim", "gard", "vik", "fjord", "mark", "stein", "lund", "holm",
                "berg", "dal", "fell", "havn", "skag", "tun", "ness", "by",
                "stad", "rik", "son", "dottir", "vald", "mund", "borg", "kald",
            ],
        ),
        PhoneticProfile::LatinateFlow => (
            &[
                "Val", "Aur", "Cel", "Luc", "Mar", "Sol", "Cor", "Ver",
                "Flor", "Cast", "Mont", "Bel", "Clar", "Silv", "Vesper", "Or",
                "Alb", "Jul", "Oct", "Flav", "Ser", "Mir", "Cal", "Lyr",
            ],
            &[
                "a", "e", "i", "o", "ia", "ea", "io", "ae", "en",
                "ar", "er", "ir", "or", "an", "in", "on", "ul", "al",
            ],
            &[
                "ia", "ium", "ora", "ano", "ina", "ella", "essa", "ara",
                "ento", "ona", "isa", "ura", "oria", "elia", "ario", "eno",
                "ova", "ata", "ica", "ina", "etto", "ando", "iero", "ante",
            ],
        ),
        PhoneticProfile::SteppeGuttural => (
            &[
                "Khar", "Tem", "Batu", "Oged", "Sube", "Qar", "Alt", "Boro",
                "Chag", "Dar", "Erk", "Guch", "Hul", "Joch", "Kok", "Munk",
                "Noy", "Orkh", "Sart", "Targ", "Ulan", "Yeke", "Zul", "Bayan",
            ],
            &[
                "a", "o", "u", "e", "ai", "ei", "oi", "ar", "or",
                "ur", "an", "on", "un", "al", "ol", "ul", "ag", "og",
            ],
            &[
                "khan", "tai", "gor", "bal", "kul", "su", "tur", "dag",
                "bul", "khot", "shar", "nor", "gol", "sai", "bay", "chur",
                "dar", "gan", "jin", "kar", "mor", "nar", "qul", "tar",
            ],
        ),
        PhoneticProfile::CelticMist => (
            &[
                "Bren", "Cael", "Dair", "Eog", "Fion", "Gwen", "Ior", "Kier",
                "Llyr", "Mael", "Niam", "Ois", "Padr", "Rhod", "Seam", "Tadh",
                "Ail", "Bran", "Conn", "Decl", "Eibh", "Ferg", "Gael", "Loch",
            ],
            &[
                "a", "e", "i", "o", "u", "ai", "ei", "oi", "ui",
                "an", "en", "in", "on", "ar", "er", "ir", "or", "al",
            ],
            &[
                "glen", "moor", "loch", "craig", "dun", "rath", "bryn", "coed",
                "glas", "finn", "more", "beg", "wyn", "wen", "ach", "agh",
                "ean", "aidh", "oir", "ann", "eth", "ion", "orn", "uil",
            ],
        ),
        PhoneticProfile::DesertSibilant => (
            &[
                "Zahr", "Sadi", "Qasi", "Tari", "Nasi", "Rashi", "Fari", "Haki",
                "Jami", "Kali", "Maji", "Sali", "Wali", "Yasi", "Zaki", "Amir",
                "Basi", "Dawi", "Ghal", "Hasi", "Idri", "Kari", "Lati", "Muni",
            ],
            &[
                "a", "i", "u", "aa", "ii", "al", "ar", "as", "az",
                "an", "in", "un", "ay", "ey", "ir", "is", "iz", "ur",
            ],
            &[
                "abad", "istan", "qal", "sar", "mir", "zar", "dar", "har",
                "shar", "mar", "nar", "qar", "tar", "var", "yar", "zur",
                "din", "rin", "sin", "tin", "win", "zin", "rah", "sah",
            ],
        ),
        PhoneticProfile::RiverineSoft => (
            &[
                "Ald", "Bram", "Cove", "Dell", "Elm", "Fern", "Glen", "Hazel",
                "Ivy", "Lark", "Mead", "Neth", "Oak", "Reed", "Sedge", "Thorn",
                "Vale", "Will", "Wren", "Yew", "Ash", "Birch", "Brook", "Clov",
            ],
            &[
                "a", "e", "i", "o", "en", "er", "el", "in", "on",
                "an", "ar", "or", "al", "ol", "ey", "ay", "ow", "ew",
            ],
            &[
                "ford", "wick", "ham", "ton", "stead", "brook", "mere", "fen",
                "lea", "worth", "bridge", "well", "shaw", "hurst", "croft", "field",
                "haven", "port", "water", "side", "bank", "bend", "pool", "mouth",
            ],
        ),
    };

    let seed_bias = (dialect_seed as usize).wrapping_mul(7);
    let i_on = (rng.gen_range_usize(onsets.len()) + (seed_bias % 5)) % onsets.len();
    let i_med = (rng.gen_range_usize(medials.len()) + ((seed_bias >> 3) % 3)) % medials.len();
    let i_cod = (rng.gen_range_usize(codas.len()) + ((seed_bias >> 6) % 7)) % codas.len();

    let raw = match kind {
        "person" | "first" => format!("{}{}", onsets[i_on], codas[i_cod]),
        "dynasty" => format!("{}{}{}", onsets[i_on], medials[i_med], codas[i_cod]),
        "culture" => {
            let root = format!("{}{}", onsets[i_on], medials[i_med]);
            format!("{}{}", root, dialect_suffix(dialect_seed))
        }
        _ => format!("{}{}{}", onsets[i_on], medials[i_med], codas[i_cod]),
    };

    let mut chars = raw.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
        None => "Valen".to_string(),
    }
}

/// Derives `CultureAesthetics` deterministically from `PhoneticProfile`, `WayOfLife`, and `dialect_seed`.
pub fn derive_culture_aesthetics(
    phonetics: PhoneticProfile,
    way: WayOfLife,
    dialect_seed: u16,
) -> CultureAesthetics {
    let (clothing, headwear, banner, sail, plaza_prop) = match phonetics {
        PhoneticProfile::NordicHard => (
            ClothingStyle::FurParka,
            HeadwearStyle::FurCap,
            BannerShape::Swallowtail,
            SailStyle::Square,
            PlazaPropStyle::Runestone,
        ),
        PhoneticProfile::LatinateFlow => (
            ClothingStyle::TogaSash,
            HeadwearStyle::Circlet,
            BannerShape::Gonfalon,
            SailStyle::Lateen,
            PlazaPropStyle::Fountain,
        ),
        PhoneticProfile::SteppeGuttural => (
            ClothingStyle::QuiltedCoat,
            HeadwearStyle::FurCap,
            BannerShape::Horsetail,
            SailStyle::Junk,
            PlazaPropStyle::FireBrazier,
        ),
        PhoneticProfile::CelticMist => (
            ClothingStyle::TunicCloak,
            HeadwearStyle::Hood,
            BannerShape::Pennant,
            SailStyle::Square,
            PlazaPropStyle::Runestone,
        ),
        PhoneticProfile::DesertSibilant => (
            ClothingStyle::KaftanRobe,
            HeadwearStyle::Turban,
            BannerShape::Gonfalon,
            SailStyle::Lateen,
            PlazaPropStyle::Obelisk,
        ),
        PhoneticProfile::RiverineSoft => (
            if way == WayOfLife::FeudalKingdom {
                ClothingStyle::BrigandineVest
            } else {
                ClothingStyle::TunicCloak
            },
            if way == WayOfLife::FeudalKingdom {
                HeadwearStyle::KettleHelm
            } else {
                HeadwearStyle::Hood
            },
            BannerShape::SquareStandard,
            SailStyle::Square,
            if way == WayOfLife::FreeCharteredCity || way == WayOfLife::MaritimeMerchantRepublic {
                PlazaPropStyle::MarketCanopy
            } else {
                PlazaPropStyle::StoneWell
            },
        ),
    };
    let s = dialect_seed as u32;
    let primary_rgb = [
        (72 + ((s.wrapping_mul(37)) % 140)) as u8,
        (72 + ((s.wrapping_mul(73)) % 140)) as u8,
        (72 + ((s.wrapping_mul(109)) % 140)) as u8,
    ];
    let accent_rgb = [
        (140 + ((s.wrapping_mul(53)) % 105)) as u8,
        (140 + ((s.wrapping_mul(89)) % 105)) as u8,
        (110 + ((s.wrapping_mul(127)) % 120)) as u8,
    ];
    CultureAesthetics {
        clothing,
        headwear,
        banner,
        sail,
        plaza_prop,
        primary_rgb,
        accent_rgb,
    }
}

/// Derives a `CulturalObsession` from traditions, ethos, and dialect seed across all 6 variants.
pub fn derive_cultural_obsession(
    traditions: &[CulturalTradition],
    ethos: [i8; 4],
    dialect_seed: u16,
) -> CulturalObsession {
    if traditions.contains(&CulturalTradition::SacredLiturgies) || ethos[ETHOS_PIOUS] >= 25 {
        CulturalObsession::RelicHunting
    } else if traditions.contains(&CulturalTradition::SteppeHorsemanship) {
        CulturalObsession::HorseRacing
    } else if traditions.contains(&CulturalTradition::MaritimeBanking)
        || traditions.contains(&CulturalTradition::CharteredGuilds)
    {
        CulturalObsession::SilkTrade
    } else if traditions.contains(&CulturalTradition::MasterSmithcraft)
        || traditions.contains(&CulturalTradition::HighlandRaiding)
    {
        CulturalObsession::DeepMining
    } else if traditions.contains(&CulturalTradition::ScholarlyChronicles) {
        CulturalObsession::LawCoding
    } else if traditions.contains(&CulturalTradition::FeudalLevies) {
        CulturalObsession::TowerBuilding
    } else {
        CulturalObsession::ALL[(dialect_seed as usize) % CulturalObsession::ALL.len()]
    }
}

/// Derives 2 compatible `FaithPrecept`s from a faith's `Doctrine`s.
/// STRICT INVARIANT (`biome_cap_or_precept_contradiction == 0`):
/// NEVER assigns (`CrusadingZeal` + `SilentContemplation`) or (`PuritanAusterity` + `SacredMerchants`)!
pub fn derive_compatible_faith_precepts(doctrines: &[Doctrine], seed: usize) -> Vec<FaithPrecept> {
    let mut candidates = Vec::new();
    if doctrines.contains(&Doctrine::WarriorClergy) {
        candidates.push(FaithPrecept::CrusadingZeal);
    }
    if doctrines.contains(&Doctrine::SacredHospitality) {
        candidates.push(FaithPrecept::CharityFirst);
    }
    if doctrines.contains(&Doctrine::MonasticScholars) {
        candidates.push(FaithPrecept::SilentContemplation);
    }
    if doctrines.contains(&Doctrine::TitheWealth) {
        candidates.push(FaithPrecept::SacredMerchants);
    }
    if doctrines.contains(&Doctrine::AsceticVows) {
        candidates.push(FaithPrecept::PuritanAusterity);
    }
    if doctrines.contains(&Doctrine::DivineKingship) || doctrines.contains(&Doctrine::TolerantSyncretism) {
        candidates.push(FaithPrecept::AncestorVeneration);
    }
    for &p in &FaithPrecept::ALL {
        let idx = (p as usize + seed) % FaithPrecept::ALL.len();
        candidates.push(FaithPrecept::ALL[idx]);
    }

    let mut chosen: Vec<FaithPrecept> = Vec::with_capacity(2);
    for p in candidates {
        if chosen.contains(&p) {
            continue;
        }
        let contradicts = (p == FaithPrecept::CrusadingZeal
            && chosen.contains(&FaithPrecept::SilentContemplation))
            || (p == FaithPrecept::SilentContemplation
                && chosen.contains(&FaithPrecept::CrusadingZeal))
            || (p == FaithPrecept::PuritanAusterity
                && chosen.contains(&FaithPrecept::SacredMerchants))
            || (p == FaithPrecept::SacredMerchants
                && chosen.contains(&FaithPrecept::PuritanAusterity));
        if !contradicts {
            chosen.push(p);
            if chosen.len() == 2 {
                break;
            }
        }
    }
    chosen
}

/// Deterministic non-zero `dialect_seed` derivation for founding, divergence, and hybridization.
pub fn compute_dialect_seed(
    parent_seeds: &[u16],
    town_id: TownId,
    year: u32,
    salt: u16,
) -> u16 {
    let mut acc: u32 = 0x9E37u32
        ^ ((town_id.0.wrapping_add(1)).wrapping_mul(2654435761))
        ^ (year.wrapping_mul(40503))
        ^ ((salt as u32).wrapping_mul(1103515245));
    for (i, &ps) in parent_seeds.iter().enumerate() {
        acc ^= ((ps as u32).wrapping_add(17)).wrapping_mul(31u32.wrapping_add(i as u32 * 13));
        acc = acc.rotate_left(5);
    }
    let mixed = ((acc ^ (acc >> 16)) & 0xFFFF) as u16;
    if mixed == 0 { 1 } else { mixed }
}

fn dialect_suffix(dialect_seed: u16) -> &'static str {
    const SUFFIXES: [&str; 8] = ["ian", "ish", "ic", "ese", "folk", "men", "mark", "ite"];
    SUFFIXES[(dialect_seed as usize) % SUFFIXES.len()]
}

// ============================================================================
// Faith Doctrine Hooks (`SacredHospitality`, `DivineKingship`) & Virtues/Sins
// ============================================================================

pub fn faith_has_doctrine(world: &SimWorld, faith_id: FaithId, doctrine: Doctrine) -> bool {
    world
        .faith(faith_id)
        .is_some_and(|f| f.doctrines.contains(&doctrine))
}

pub fn town_has_doctrine(world: &SimWorld, town_id: TownId, doctrine: Doctrine) -> bool {
    world
        .town(town_id)
        .and_then(|t| t.faith_id)
        .is_some_and(|fid| faith_has_doctrine(world, fid, doctrine))
}

/// `SacredHospitality`: diplomatic & visitor opinion bonus.
pub fn sacred_hospitality_opinion_bonus(world: &SimWorld, faith_id: FaithId) -> i16 {
    if faith_has_doctrine(world, faith_id, Doctrine::SacredHospitality) {
        12
    } else {
        0
    }
}

/// `SacredHospitality`: extra rations provisioned to passing travelers and pilgrims.
pub fn sacred_hospitality_traveler_rations(world: &SimWorld, town_id: TownId) -> u16 {
    if town_has_doctrine(world, town_id, Doctrine::SacredHospitality) {
        15
    } else {
        0
    }
}

/// `DivineKingship`: legitimacy bonus for rulers of a `DivineKingship` faith.
pub fn divine_kingship_legitimacy_bonus(world: &SimWorld, realm_id: TitleId) -> i16 {
    let ruler_faith = world
        .title(realm_id)
        .and_then(|ti| ti.holder)
        .and_then(|h| world.person(h))
        .and_then(|p| p.faith_id);
    if ruler_faith.is_some_and(|fid| faith_has_doctrine(world, fid, Doctrine::DivineKingship)) {
        8
    } else {
        0
    }
}

/// `DivineKingship`: independence desire reduction (negative = less desire to secede) for same-faith vassals.
pub fn divine_kingship_independence_reduction(world: &SimWorld, realm_id: TitleId) -> i16 {
    let ruler_faith = world
        .title(realm_id)
        .and_then(|ti| ti.holder)
        .and_then(|h| world.person(h))
        .and_then(|p| p.faith_id);
    if ruler_faith.is_some_and(|fid| faith_has_doctrine(world, fid, Doctrine::DivineKingship)) {
        -15
    } else {
        0
    }
}

/// Derives a faith-specific Virtue vs. Sin score (`-60..=+60`) strictly from the faith's
/// active `Doctrine`s evaluated against the person's `MindAxes` and `Skills`.
/// Used by Head-of-Faith elections, clergy opinion, and excommunication decisions.
pub fn faith_virtue_sin_score(world: &SimWorld, faith_id: FaithId, person_id: PersonId) -> i16 {
    let (Some(faith), Some(p)) = (world.faith(faith_id), world.person(person_id)) else {
        return 0;
    };
    let mut score: i16 = 0;
    for &doc in &faith.doctrines {
        match doc {
            Doctrine::WarriorClergy => {
                if p.mind.brave_vs_cautious >= 25 { score += 10; }
                else if p.mind.brave_vs_cautious <= -25 { score -= 10; }
                if p.mind.zealous_vs_cynical >= 25 { score += 10; }
                else if p.mind.zealous_vs_cynical <= -25 { score -= 10; }
            }
            Doctrine::SacredHospitality => {
                if p.mind.compassionate_vs_cruel >= 25 { score += 10; }
                else if p.mind.compassionate_vs_cruel <= -25 { score -= 12; }
                if p.mind.generous_vs_greedy >= 25 { score += 10; }
                else if p.mind.generous_vs_greedy <= -25 { score -= 10; }
            }
            Doctrine::MonasticScholars => {
                if p.mind.honest_vs_deceitful >= 25 { score += 10; }
                else if p.mind.honest_vs_deceitful <= -25 { score -= 10; }
                if p.skills.scholarship >= 60 { score += 10; }
                if p.mind.just_vs_arbitrary <= -25 { score -= 8; }
            }
            Doctrine::TitheWealth => {
                if p.mind.ambitious_vs_content >= 25 { score += 8; }
                if p.skills.trading >= 55 { score += 10; }
                if p.mind.honest_vs_deceitful <= -25 { score -= 10; }
                if p.mind.just_vs_arbitrary <= -25 { score -= 10; }
            }
            Doctrine::DivineKingship => {
                if p.mind.just_vs_arbitrary >= 25 { score += 10; }
                else if p.mind.just_vs_arbitrary <= -25 { score -= 12; }
                if p.mind.honest_vs_deceitful >= 25 { score += 8; }
                else if p.mind.honest_vs_deceitful <= -25 { score -= 10; }
            }
            Doctrine::TolerantSyncretism => {
                if p.mind.compassionate_vs_cruel >= 25 { score += 10; }
                else if p.mind.compassionate_vs_cruel <= -25 { score -= 12; }
                if p.mind.gregarious_vs_shy >= 25 { score += 8; }
                if p.mind.zealous_vs_cynical >= 55 { score -= 10; }
            }
            Doctrine::AsceticVows => {
                if p.mind.generous_vs_greedy >= 25 { score += 10; }
                else if p.mind.generous_vs_greedy <= -25 { score -= 12; }
                if p.mind.ambitious_vs_content <= -20 { score += 8; }
                else if p.mind.ambitious_vs_content >= 45 { score -= 10; }
            }
        }
    }
    score.clamp(-60, 60)
}

/// Clergy opinion adjustment derived from a ruler/person's faith-specific Virtues & Sins.
pub fn clergy_opinion_from_virtues(world: &SimWorld, faith_id: FaithId, person_id: PersonId) -> i16 {
    (faith_virtue_sin_score(world, faith_id, person_id) / 2).clamp(-30, 30)
}

/// Selects 3 distinct doctrines shaped by the founding Prophet's `MindAxes`, `Skills`, and town reality.
pub fn pick_prophet_doctrines(
    world: &SimWorld,
    prophet_id: PersonId,
    town_id: TownId,
) -> Vec<Doctrine> {
    let Some(p) = world.person(prophet_id) else {
        return vec![
            Doctrine::SacredHospitality,
            Doctrine::MonasticScholars,
            Doctrine::AsceticVows,
        ];
    };
    let (has_ocean, has_market, has_library, wall_tier, trade_cnt, terrain, treasury) = world
        .town(town_id)
        .map(|t| {
            let market = t.buildings.iter().any(|bid| {
                world
                    .buildings
                    .get(bid.index())
                    .is_some_and(|b| b.kind == BuildingKind::Market)
            });
            let lib = t.buildings.iter().any(|bid| {
                world
                    .buildings
                    .get(bid.index())
                    .is_some_and(|b| b.kind == BuildingKind::Library)
            });
            (
                t.has_ocean_access,
                market,
                lib,
                t.wall_tier,
                t.trade_partners.len() as i32,
                world.tile(t.center.0, t.center.1).terrain,
                t.treasury,
            )
        })
        .unwrap_or((false, false, false, 0, 0, TerrainKind::Plains, 0));

    let harsh_terrain = matches!(
        terrain,
        TerrainKind::Hills
            | TerrainKind::MountainPass
            | TerrainKind::Tundra
            | TerrainKind::Taiga
            | TerrainKind::SnowPeak
            | TerrainKind::Desert
    );
    let top_realm = crate::titles::town_top_realm(world, town_id);
    let at_war = top_realm.is_some_and(|r| world.active_wars.iter().any(|w| w.involves(r)));

    let mut scored: Vec<(i32, Doctrine)> = ALL_DOCTRINES
        .iter()
        .copied()
        .map(|d| {
            let mut s: i32 = match d {
                Doctrine::WarriorClergy => {
                    p.mind.brave_vs_cautious as i32
                        + (p.mind.zealous_vs_cynical as i32) / 2
                        + (p.skills.combat as i32) / 2
                        + if at_war { 22 } else { 0 }
                        + if harsh_terrain { 14 } else { 0 }
                }
                Doctrine::SacredHospitality => {
                    p.mind.compassionate_vs_cruel as i32
                        + (p.mind.generous_vs_greedy as i32) / 2
                        + (p.mind.gregarious_vs_shy as i32) / 2
                        + trade_cnt.min(4) * 6
                }
                Doctrine::MonasticScholars => {
                    (p.skills.scholarship as i32)
                        + (p.mind.honest_vs_deceitful as i32) / 2
                        - (p.mind.gregarious_vs_shy as i32) / 3
                        + if has_library { 24 } else { 0 }
                }
                Doctrine::TitheWealth => {
                    -(p.mind.generous_vs_greedy as i32)
                        + (p.skills.trading as i32) / 2
                        + (p.mind.ambitious_vs_content as i32) / 2
                        + if has_market || has_ocean { 18 } else { 0 }
                        + if treasury >= 140 { 12 } else { 0 }
                }
                Doctrine::DivineKingship => {
                    (p.mind.ambitious_vs_content as i32)
                        + (p.mind.just_vs_arbitrary as i32) / 2
                        + (p.skills.leadership as i32) / 2
                        + (wall_tier as i32) * 10
                }
                Doctrine::TolerantSyncretism => {
                    (p.mind.compassionate_vs_cruel as i32) / 2
                        - (p.mind.zealous_vs_cynical as i32) / 2
                        + (p.skills.diplomacy as i32) / 2
                        + trade_cnt.min(4) * 8
                }
                Doctrine::AsceticVows => {
                    (p.mind.generous_vs_greedy as i32) / 2
                        + (p.mind.zealous_vs_cynical as i32) / 2
                        - (p.mind.ambitious_vs_content as i32) / 2
                        + if harsh_terrain { 18 } else { 0 }
                        + if treasury < 70 { 12 } else { 0 }
                }
            };
            // Deterministic subtle tie-breaker per prophet/town
            s += (((prophet_id.0 ^ town_id.0.wrapping_mul(7) ^ (d as u32).wrapping_mul(13)) % 9)
                as i32)
                - 4;
            (s, d)
        })
        .collect();

    scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));

    let mut chosen = Vec::with_capacity(3);
    for (_, doc) in &scored {
        let conflicts = (*doc == Doctrine::TitheWealth && chosen.contains(&Doctrine::AsceticVows))
            || (*doc == Doctrine::AsceticVows && chosen.contains(&Doctrine::TitheWealth))
            || (*doc == Doctrine::WarriorClergy && chosen.contains(&Doctrine::TolerantSyncretism))
            || (*doc == Doctrine::TolerantSyncretism && chosen.contains(&Doctrine::WarriorClergy));
        if !conflicts && !chosen.contains(doc) {
            chosen.push(*doc);
            if chosen.len() == 3 {
                break;
            }
        }
    }
    for (_, doc) in &scored {
        if chosen.len() == 3 {
            break;
        }
        if !chosen.contains(doc) {
            chosen.push(*doc);
        }
    }
    chosen
}

// ============================================================================
// Cultural Tradition & Name Helpers (Zero `"Nameless"`, Zero Duplicate Traditions!)
// ============================================================================

const ALL_TRADITIONS: [CulturalTradition; 8] = [
    CulturalTradition::FeudalLevies,
    CulturalTradition::MaritimeBanking,
    CulturalTradition::HighlandRaiding,
    CulturalTradition::SacredLiturgies,
    CulturalTradition::CharteredGuilds,
    CulturalTradition::MasterSmithcraft,
    CulturalTradition::SteppeHorsemanship,
    CulturalTradition::ScholarlyChronicles,
];

const ALL_DOCTRINES: [Doctrine; 7] = [
    Doctrine::WarriorClergy,
    Doctrine::SacredHospitality,
    Doctrine::MonasticScholars,
    Doctrine::TitheWealth,
    Doctrine::DivineKingship,
    Doctrine::TolerantSyncretism,
    Doctrine::AsceticVows,
];

/// Selects a high-contrast Faith palette index well separated from existing faiths
/// so no two living faiths share near-duplicate pinks/magentas.
fn pick_distinct_faith_color(world: &SimWorld) -> u8 {
    const HIGH_CONTRAST_ORDER: [u8; 12] = [2, 7, 12, 17, 4, 9, 14, 19, 0, 21, 5, 11];
    let used: Vec<u8> = world.faiths.iter().map(|f| f.color_idx).collect();
    if let Some(&pick) = HIGH_CONTRAST_ORDER
        .iter()
        .find(|&&c| used.iter().all(|&u| u.abs_diff(c) >= 2))
    {
        return pick;
    }
    HIGH_CONTRAST_ORDER[world.faiths.len() % HIGH_CONTRAST_ORDER.len()]
}

/// Derives a crisp `Stance × Focus` tenet label from a faith's 3 mechanical doctrines.
pub fn faith_tenet_label(doctrines: &[Doctrine]) -> String {
    let stance = if doctrines.contains(&Doctrine::WarriorClergy) {
        "Militant"
    } else if doctrines.contains(&Doctrine::TolerantSyncretism) {
        "Tolerant"
    } else if doctrines.contains(&Doctrine::AsceticVows) {
        "Ascetic"
    } else {
        "Orthodox"
    };
    let focus = if doctrines.contains(&Doctrine::MonasticScholars) {
        "Scholarly"
    } else if doctrines.contains(&Doctrine::TitheWealth) {
        "Mercantile"
    } else if doctrines.contains(&Doctrine::DivineKingship) {
        "Regal"
    } else {
        "Hospitaler"
    };
    format!("{} x {}", stance, focus)
}

fn biome_tradition_for_town(world: &SimWorld, town_id: TownId) -> CulturalTradition {
    let Some(tw) = world.town(town_id) else {
        return CulturalTradition::FeudalLevies;
    };
    if tw.has_ocean_access || tw.dock_tier > 0 {
        CulturalTradition::MaritimeBanking
    } else {
        match world.tile(tw.center.0, tw.center.1).terrain {
            TerrainKind::Hills
            | TerrainKind::MountainPass
            | TerrainKind::Tundra
            | TerrainKind::Taiga
            | TerrainKind::SnowPeak => CulturalTradition::HighlandRaiding,
            TerrainKind::Steppe
            | TerrainKind::Savanna
            | TerrainKind::Desert
            | TerrainKind::Oasis => CulturalTradition::SteppeHorsemanship,
            TerrainKind::Jungle => CulturalTradition::SacredLiturgies,
            _ => match tw.way_of_life {
                WayOfLife::SacredCity => CulturalTradition::SacredLiturgies,
                WayOfLife::FreeCharteredCity => CulturalTradition::CharteredGuilds,
                WayOfLife::MaritimeMerchantRepublic => CulturalTradition::MaritimeBanking,
                WayOfLife::HighlandClan => CulturalTradition::HighlandRaiding,
                _ => CulturalTradition::FeudalLevies,
            },
        }
    }
}

/// Returns `true` if `pid` is already the `head_of_faith` of any `Faith` other than `this_faith`.
pub fn is_already_head_of_another_faith(
    world: &SimWorld,
    pid: PersonId,
    this_faith: FaithId,
) -> bool {
    world
        .faiths
        .iter()
        .any(|f| f.id != this_faith && f.head_of_faith == Some(pid))
}

/// Returns `true` if `pid` is currently the `head_of_faith` of ANY existing `Faith`.
fn is_head_of_any_faith(world: &SimWorld, pid: PersonId) -> bool {
    world.faiths.iter().any(|f| f.head_of_faith == Some(pid))
}

/// Builds a strictly deduplicated, non-antagonistic 2-element tradition list
/// (`trad_a != trad_b && !trad_a.are_antagonistic(trad_b)`).
fn build_two_distinct_traditions(
    primary: CulturalTradition,
    preferred_second: CulturalTradition,
    fallback_seed: usize,
) -> Vec<CulturalTradition> {
    if primary != preferred_second && !primary.are_antagonistic(preferred_second) {
        return vec![primary, preferred_second];
    }
    let alt = ALL_TRADITIONS
        .iter()
        .copied()
        .cycle()
        .skip(fallback_seed % ALL_TRADITIONS.len())
        .find(|&t| t != primary && !primary.are_antagonistic(t))
        .unwrap_or(CulturalTradition::ScholarlyChronicles);
    vec![primary, alt]
}

fn clean_culture_name(raw: &str, suffix: &str, idx: usize) -> String {
    let base = raw.trim();
    let safe_base = if base.is_empty() || base.to_ascii_lowercase().contains("nameless") {
        let roots = [
            "Valen", "Aethel", "Korv", "Solv", "Bram", "Osten", "West", "Thorn", "Cald", "Mire",
        ];
        roots[idx % roots.len()]
    } else {
        base
    };
    let clean = safe_base
        .split_whitespace()
        .next()
        .unwrap_or(safe_base)
        .trim_matches(|c: char| !c.is_alphanumeric());
    if clean.is_empty() {
        format!("Valen{}", suffix)
    } else {
        format!("{}{}", clean, suffix)
    }
}

// ============================================================================
// Public Helpers for Hybridization, Faith Guards & Relic Creation
// ============================================================================

/// Creates a Hybrid Culture combining two distinct parent cultures with **2 strictly distinct
/// non-repeating traditions** (`duplicate_hybrid_traditions == 0`).
pub fn form_hybrid_culture(
    world: &mut SimWorld,
    town_id: TownId,
    culture_a: CultureId,
    culture_b: CultureId,
) -> Result<CultureId, String> {
    if culture_a == culture_b {
        return Err("Cannot hybridize a culture with itself.".to_string());
    }
    let (Some(ca), Some(cb)) = (
        world.culture(culture_a).cloned(),
        world.culture(culture_b).cloned(),
    ) else {
        return Err("Unknown parent culture.".to_string());
    };
    let acc = ca.acceptance.get(&culture_b).copied().unwrap_or(0);
    if acc < CULTURE_HYBRID_MIN_ACCEPTANCE {
        return Err(format!(
            "Cultural acceptance ({}%) must reach at least {}% to hybridize.",
            acc, CULTURE_HYBRID_MIN_ACCEPTANCE
        ));
    }

    let t1 = ca
        .traditions
        .first()
        .copied()
        .unwrap_or(CulturalTradition::FeudalLevies);
    let t2 = cb
        .traditions
        .iter()
        .copied()
        .find(|&t| t != t1 && !t1.are_antagonistic(t))
        .unwrap_or_else(|| biome_tradition_for_town(world, town_id));
    let traditions = build_two_distinct_traditions(t1, t2, world.cultures.len());

    let part_a: String = ca.name.chars().take(4).collect();
    let part_b: String = cb.name.chars().take(5).collect();
    let hybrid_name = if part_a.is_empty() || part_b.is_empty() {
        clean_culture_name("Concord", "-Folk", world.cultures.len())
    } else {
        format!("{}-{}", part_a, part_b)
    };

    let new_id = CultureId(world.cultures.len() as u32);
    let mut acceptance = BTreeMap::new();
    acceptance.insert(culture_a, 75);
    acceptance.insert(culture_b, 75);

    let way = world
        .town(town_id)
        .map(|t| t.way_of_life)
        .unwrap_or(ca.way_of_life);
    let blended_ethos = [
        (((ca.ethos[0] as i16) + (cb.ethos[0] as i16)) / 2) as i8,
        (((ca.ethos[1] as i16) + (cb.ethos[1] as i16)) / 2) as i8,
        (((ca.ethos[2] as i16) + (cb.ethos[2] as i16)) / 2) as i8,
        (((ca.ethos[3] as i16) + (cb.ethos[3] as i16)) / 2) as i8,
    ];
    let hybrid_dialect = compute_dialect_seed(
        &[ca.dialect_seed, cb.dialect_seed],
        town_id,
        world.clock.year,
        new_id.0 as u16,
    );
    let hybrid_phonetics = ca.phonetics;
    let hybrid_aesthetics = derive_culture_aesthetics(hybrid_phonetics, way, hybrid_dialect);
    let hybrid_obsession =
        Some(derive_cultural_obsession(&traditions, blended_ethos, hybrid_dialect));
    world.cultures.push(Culture {
        id: new_id,
        name: hybrid_name.clone(),
        color_idx: ((world.cultures.len() * 7 + 4) % 24) as u8,
        homeland_town: town_id,
        parent_cultures: vec![culture_a, culture_b],
        traditions,
        way_of_life: way,
        acceptance,
        created_year: world.clock.year,
        ethos: blended_ethos,
        dialect_seed: hybrid_dialect,
        heritage_id: ca.heritage_id,
        formed_year: world.clock.year,
        prestige_gravity: ((ca.prestige_gravity as u32 + cb.prestige_gravity as u32) / 2).max(10) as u16,
        extinct_year: None,
        obsession: hybrid_obsession,
        aesthetics: hybrid_aesthetics,
        phonetics: hybrid_phonetics,
    });
    if let Some(c) = world.cultures.get_mut(culture_a.index()) {
        c.acceptance.insert(new_id, 75);
    }
    if let Some(c) = world.cultures.get_mut(culture_b.index()) {
        c.acceptance.insert(new_id, 75);
    }

    // Adopt hybrid culture in the town and its residents
    if let Some(tw) = world.town_mut(town_id) {
        tw.culture_id = new_id;
        tw.foreign_rule_years = 0;
        tw.cultural_isolation_years = 0;
    }
    let residents = world
        .town(town_id)
        .map(|t| t.residents.clone())
        .unwrap_or_default();
    for pid in residents {
        if let Some(p) = world.person_mut(pid) {
            if p.alive {
                p.culture_id = new_id;
            }
        }
    }

    let tile = world.town(town_id).map(|t| t.center);
    let tname = world.town(town_id).map(|t| t.name.clone()).unwrap_or_default();
    crate::chronicle::log_chronicle(
        world,
        ChronicleCategory::Culture,
        true,
        format!(
            "The {} culture emerged in {} from {} and {}",
            hybrid_name, tname, ca.name, cb.name
        ),
        "Generations of peaceful cross-cultural rule blended two distinct traditions.".to_string(),
        Some(town_id),
        tile,
        Vec::new(),
        None,
    );
    Ok(new_id)
}

/// Strict Self-Faith Heresy Guard: returns `true` ONLY if `target` can lawfully be accused of
/// heresy by `ruler` / `town` (NEVER for own faith or Head of Faith -> `imprisoned_own_faith_leader == 0`!).
pub fn is_valid_heresy_target(
    world: &SimWorld,
    ruler_id: PersonId,
    town_id: TownId,
    target_id: PersonId,
) -> bool {
    if ruler_id == target_id {
        return false;
    }
    let (Some(rp), Some(tp), Some(tw)) = (
        world.person(ruler_id),
        world.person(target_id),
        world.town(town_id),
    ) else {
        return false;
    };
    if !rp.alive || !tp.alive || tp.age < 16 || crate::people::is_imprisoned(world, target_id) {
        return false;
    }
    let Some(target_faith) = tp.faith_id else {
        return false;
    };
    // ABSOLUTE GUARD: NEVER arrest someone of the ruler's own faith or the town's official faith!
    if rp.faith_id == Some(target_faith) || tw.faith_id == Some(target_faith) {
        return false;
    }
    // ABSOLUTE GUARD: NEVER arrest the Head of Faith of the ruler's or town's faith!
    if let Some(rf) = rp.faith_id {
        if world.faith(rf).is_some_and(|f| f.head_of_faith == Some(target_id)) {
            return false;
        }
        if world
            .faith(rf)
            .is_some_and(|f| f.doctrines.contains(&Doctrine::TolerantSyncretism))
        {
            return false;
        }
    }
    if let Some(tf) = tw.faith_id {
        if world.faith(tf).is_some_and(|f| f.head_of_faith == Some(target_id)) {
            return false;
        }
    }
    true
}

/// Safely creates a Holy Relic, guaranteeing `"Ashes/Bones"` (`is_remains = true`) are ONLY ever
/// created for genuinely **deceased** subjects (`living_ashes_relics == 0`!).
pub fn create_holy_relic(
    world: &mut SimWorld,
    faith_id: FaithId,
    town_id: TownId,
    subject: Option<PersonId>,
) -> RelicId {
    let subject_dead = subject.is_some_and(|pid| world.person(pid).is_some_and(|p| !p.alive));
    let subject_name = subject
        .map(|pid| world.full_name(pid))
        .unwrap_or_else(|| {
            world
                .faith(faith_id)
                .map(|f| f.name.clone())
                .unwrap_or_else(|| "the Dawn".to_string())
        });

    let (is_remains, name) = if subject_dead {
        let styles = [
            format!("Ashes of St. {}", subject_name),
            format!("Bones of {}", subject_name),
            format!("Reliquary of {}", subject_name),
        ];
        let pick = styles[world.relics.len() % styles.len()].clone();
        (true, pick)
    } else {
        // Living subject (or anonymous): STRICTLY an object relic, NEVER ashes/bones!
        let styles = [
            format!("Crook of {}", subject_name),
            format!("Sacred Chalice of {}", subject_name),
            format!("Gilded Mantle of {}", subject_name),
            format!("Psalter of {}", subject_name),
        ];
        let pick = styles[world.relics.len() % styles.len()].clone();
        (false, pick)
    };

    let id = RelicId(world.relics.len() as u32);
    world.relics.push(Relic {
        id,
        name,
        faith_id,
        subject_person: subject,
        is_remains,
        housed_in_town: town_id,
        created_year: world.clock.year,
    });
    if let Some(tw) = world.town_mut(town_id) {
        tw.relics.push(id);
    }
    id
}

// ============================================================================
// Seasonal Culture & Faith Simulation
// ============================================================================

/// Seasonal cultural acceptance drift, organic faith founding, physical missionary conversion
/// (strictly fog-gated & zero 0-convert spam!), Puritan reformations, syncretism, heresy trials,
/// doctrine effects (`SacredHospitality`, `DivineKingship`), Papal agency, and church economy.
pub fn step_season_culture_faith(world: &mut SimWorld) {
    ensure_culture_dialect_seeds(world);
    step_cultural_acceptance_drift(world);
    step_organic_faith_founding(world);
    step_missionary_conversion(world);
    step_reformations_and_syncretism(world);
    step_head_of_faith_and_heresy_trials(world);
    reconcile_unique_heads_of_faith(world);
    reconcile_antagonistic_traditions(world);
    step_doctrine_effects(world);
    step_papal_agency(world);
    step_church_economy_and_active_faiths(world);
}

fn ensure_culture_dialect_seeds(world: &mut SimWorld) {
    for c_idx in 0..world.cultures.len() {
        if world.cultures[c_idx].dialect_seed == 0 {
            let cid = world.cultures[c_idx].id;
            let homeland = world.cultures[c_idx].homeland_town;
            let created = world.cultures[c_idx].created_year;
            world.cultures[c_idx].dialect_seed =
                compute_dialect_seed(&[], homeland, created, cid.0 as u16 + 1);
        }
    }
}

fn step_cultural_acceptance_drift(world: &mut SimWorld) {
    // Track unfostered trade contact vs actively fostered pairs (Chancellor, shared realm, or syncretic/trade fair).
    let mut contact_pairs: BTreeSet<(CultureId, CultureId)> = BTreeSet::new();
    let mut fostered_pairs: BTreeSet<(CultureId, CultureId)> = BTreeSet::new();
    let year = world.clock.year;

    let fair_towns: BTreeSet<TownId> = world
        .gatherings
        .iter()
        .filter(|g| {
            g.year.saturating_add(1) >= year
                && matches!(
                    g.kind,
                    GatheringKind::GrandMarketFair | GatheringKind::HolyPilgrimage
                )
        })
        .map(|g| g.host_town)
        .collect();

    for tw in &world.towns {
        if !tw.alive {
            continue;
        }
        let c_town = tw.culture_id;
        if let Some(top) = crate::titles::town_top_realm(world, tw.id) {
            let has_chancellor = world
                .title(top)
                .and_then(|ti| ti.council.get(CouncilSeat::Chancellor))
                .is_some_and(|cid| world.person(cid).is_some_and(|p| p.alive));
            if let Some(rh) = world.title(top).and_then(|t| t.holder) {
                if let Some(rc) = world.person(rh).map(|p| p.culture_id) {
                    if rc != c_town {
                        let pair = (c_town.min(rc), c_town.max(rc));
                        contact_pairs.insert(pair);
                        // Shared realm (especially with an active Chancellor) fosters acceptance past ~65%!
                        if has_chancellor || world.clock.season == Season::Spring || world.clock.season == Season::Autumn {
                            fostered_pairs.insert(pair);
                        }
                    }
                }
            }
        }
        let host_has_fair = fair_towns.contains(&tw.id);
        let tw_faith = tw.faith_id;
        for &partner in &tw.trade_partners {
            if crate::diplomacy::can_towns_interact(world, tw.id, partner, true, false) {
                if let Some(pt) = world.town(partner) {
                    if pt.alive && pt.culture_id != c_town {
                        let pair = (c_town.min(pt.culture_id), c_town.max(pt.culture_id));
                        contact_pairs.insert(pair);
                        let syncretic_bond = tw_faith.zip(pt.faith_id).is_some_and(|(fa, fb)| {
                            world.faith(fa).is_some_and(|f| {
                                f.doctrines.contains(&Doctrine::TolerantSyncretism)
                                    || f.syncretic_with.contains(&fb)
                            })
                        });
                        if host_has_fair || fair_towns.contains(&partner) || syncretic_bond {
                            fostered_pairs.insert(pair);
                        }
                    }
                }
            }
        }
    }

    // Slow equilibrium cultural acceptance: unfostered contact tapers near ~65%;
    // only Chancellors, shared realms, or syncretic/trade fairs push acceptance cleanly above 65%!
    const EQUILIBRIUM_CAP: u8 = 65;
    for (ca, cb) in contact_pairs {
        let fostered = fostered_pairs.contains(&(ca, cb));
        let cur = world
            .culture(ca)
            .and_then(|c| c.acceptance.get(&cb).copied())
            .unwrap_or(25);
        let delta: i8 = if fostered {
            if cur < EQUILIBRIUM_CAP || matches!(world.clock.season, Season::Spring | Season::Autumn) {
                1
            } else {
                0
            }
        } else if cur < 55 {
            if matches!(world.clock.season, Season::Spring | Season::Autumn) { 1 } else { 0 }
        } else if cur < EQUILIBRIUM_CAP {
            if world.clock.season == Season::Spring { 1 } else { 0 }
        } else if cur > EQUILIBRIUM_CAP && world.clock.season == Season::Winter {
            -1
        } else {
            0
        };

        if delta != 0 {
            let next = if delta > 0 {
                cur.saturating_add(delta as u8).min(100)
            } else {
                cur.saturating_sub((-delta) as u8)
            };
            if let Some(c) = world.cultures.get_mut(ca.index()) {
                c.acceptance.insert(cb, next);
            }
            if let Some(c) = world.cultures.get_mut(cb.index()) {
                c.acceptance.insert(ca, next);
            }
        }
    }

    // 2. Active wars between differing-culture realms erode acceptance
    let mut war_pairs: BTreeSet<(CultureId, CultureId)> = BTreeSet::new();
    for war in &world.active_wars {
        let atk_c = war
            .attackers
            .first()
            .and_then(|&r| world.title(r))
            .and_then(|t| t.holder)
            .and_then(|h| world.person(h))
            .map(|p| p.culture_id);
        let def_c = war
            .defenders
            .first()
            .and_then(|&r| world.title(r))
            .and_then(|t| t.holder)
            .and_then(|h| world.person(h))
            .map(|p| p.culture_id);
        if let (Some(ca), Some(cb)) = (atk_c, def_c) {
            if ca != cb {
                war_pairs.insert((ca.min(cb), ca.max(cb)));
            }
        }
    }
    for (ca, cb) in war_pairs {
        if let Some(c) = world.cultures.get_mut(ca.index()) {
            let e = c.acceptance.entry(cb).or_insert(25);
            *e = e.saturating_sub(2);
        }
        if let Some(c) = world.cultures.get_mut(cb.index()) {
            let e = c.acceptance.entry(ca).or_insert(25);
            *e = e.saturating_sub(2);
        }
    }
}

fn step_organic_faith_founding(world: &mut SimWorld) {
    // Organically birth 3-5 distinct foundational faiths across unfaithful or distant towns
    let living_faiths = count_living_faiths(world);
    if living_faiths >= 4 || world.clock.year < 5 {
        return;
    }
    let chance = if living_faiths < 2 && world.clock.year >= 6 {
        42
    } else if living_faiths < 3 && world.clock.year >= 16 {
        18
    } else if world.clock.year >= 30 {
        7
    } else {
        0
    };
    if chance == 0 || !world.rng.chance_pct(chance) {
        return;
    }

    // 1. Prefer an unfaithful living town first
    let mut target_town = world
        .towns
        .iter()
        .find(|tw| tw.alive && tw.faith_id.is_none() && tw.residents.len() >= 5)
        .map(|tw| tw.id);

    // 2. Distant-town organic prophet fallback ONLY when fewer than 2 faiths exist across the entire world
    if target_town.is_none() && living_faiths < 2 && world.clock.year >= 18 {
        let active_holy_sites: Vec<(TownId, u16, (u16, u16))> = world
            .faiths
            .iter()
            .filter_map(|f| {
                let hs = f.holy_site_town?;
                let tw = world.town(hs)?;
                if tw.alive && tw.faith_id == Some(f.id) {
                    Some((hs, tw.landmass_id, tw.center))
                } else {
                    None
                }
            })
            .collect();
        target_town = world
            .towns
            .iter()
            .filter(|tw| {
                tw.alive
                    && tw.residents.len() >= 6
                    && !active_holy_sites.iter().any(|&(hs, _, _)| hs == tw.id)
            })
            .max_by_key(|tw| {
                let diff_landmass = active_holy_sites
                    .iter()
                    .all(|&(_, lm, _)| lm != tw.landmass_id);
                let min_dist_sq = active_holy_sites
                    .iter()
                    .map(|&(_, _, c)| {
                        let dx = tw.center.0.abs_diff(c.0) as u32;
                        let dy = tw.center.1.abs_diff(c.1) as u32;
                        dx * dx + dy * dy
                    })
                    .min()
                    .unwrap_or(10_000);
                (diff_landmass, min_dist_sq, std::cmp::Reverse(tw.id.0))
            })
            .map(|tw| tw.id);
    }

    let Some(town_id) = target_town else {
        return;
    };

    // Pick a devout/scholarly living adult resident as the founding Prophet
    let prophet = world.town(town_id).and_then(|tw| {
        tw.residents
            .iter()
            .copied()
            .filter(|&pid| {
                world.person(pid).is_some_and(|p| {
                    p.alive
                        && p.age >= 18
                        && !crate::people::is_imprisoned(world, pid)
                        && !crate::titles::is_sitting_ruler(world, pid)
                        && !is_head_of_any_faith(world, pid)
                })
            })
            .max_by_key(|&pid| {
                let p = world.person(pid).unwrap();
                (
                    p.mind.zealous_vs_cynical as i32 + p.skills.scholarship as i32,
                    std::cmp::Reverse(pid.0),
                )
            })
    });
    let Some(prophet_id) = prophet else {
        return;
    };

    let faith_names = [
        "Order of the Dawnlight",
        "Covenant of the Hearth",
        "Way of the Silver Star",
        "Keepers of the Green Bough",
        "Church of the First Flame",
        "Sanctum of the High Tide",
        "Creed of the Stone Crown",
        "Path of the Quiet Mirror",
    ];
    let faith_name = faith_names
        .iter()
        .find(|&&n| !world.faiths.iter().any(|f| f.name == n))
        .copied()
        .map(|s| s.to_string())
        .unwrap_or_else(|| {
            let tname = world
                .town(town_id)
                .map(|t| t.name.clone())
                .unwrap_or_else(|| "Alder".to_string());
            format!("Faith of {}", tname)
        });

    // Pick 3 distinct Doctrines shaped by the founding Prophet's MindAxes, Skills & town reality!
    let doctrines = pick_prophet_doctrines(world, prophet_id, town_id);

    let fid = FaithId(world.faiths.len() as u32);
    let color_idx = pick_distinct_faith_color(world);
    let tenet = faith_tenet_label(&doctrines);
    let org = if world.clock.year < 20
        && world
            .town(town_id)
            .is_some_and(|t| t.era == crate::types::Era::Era1)
    {
        FaithOrganization::UnorganizedFolk
    } else {
        FaithOrganization::Organized
    };
    let liturgical_heritage = world
        .person(prophet_id)
        .and_then(|p| world.culture(p.culture_id))
        .map(|c| c.heritage_id);
    let precepts = derive_compatible_faith_precepts(&doctrines, fid.0 as usize);
    world.faiths.push(Faith {
        id: fid,
        name: faith_name.clone(),
        color_idx,
        founder_id: Some(prophet_id),
        head_of_faith: Some(prophet_id),
        holy_site_town: Some(town_id),
        parent_faith: None,
        is_heresy: false,
        is_syncretic: false,
        doctrines,
        fervor: 82,
        founded_year: world.clock.year,
        clerical_decadence: 0,
        syncretic_with: BTreeSet::new(),
        organization: org,
        formed_year: world.clock.year,
        liturgical_language_heritage: liturgical_heritage,
        precepts,
    });

    crate::people::promote_to_ruler_or_noble(
        world,
        prophet_id,
        SocialRole::Clergy {
            faith: fid,
            is_head: true,
        },
    );
    if let Some(p) = world.person_mut(prophet_id) {
        p.faith_id = Some(fid);
        p.prestige += 80;
    }

    // Convert initial congregation in the founding town (count real conversions!)
    let residents = world
        .town(town_id)
        .map(|t| t.residents.clone())
        .unwrap_or_default();
    let mut converted = 1usize; // Prophet
    for pid in residents {
        if pid == prophet_id {
            continue;
        }
        if world.person(pid).is_some_and(|p| p.alive && p.faith_id != Some(fid))
            && world.rng.chance_pct(65)
        {
            if let Some(p) = world.person_mut(pid) {
                p.faith_id = Some(fid);
                converted += 1;
            }
        }
    }
    if let Some(tw) = world.town_mut(town_id) {
        tw.faith_id = Some(fid);
    }

    let tile = world.town(town_id).map(|t| t.center);
    let tname = world.town(town_id).map(|t| t.name.clone()).unwrap_or_default();
    let pname = world.full_name(prophet_id);
    crate::chronicle::log_chronicle(
        world,
        ChronicleCategory::Faith,
        true,
        format!(
            "Prophet {} founded {} in {} ({})",
            pname,
            faith_name,
            tname,
            text::plural(converted, "convert", "converts")
        ),
        format!("A new institutional faith ({}) took root and seated its first Head of Faith.", tenet),
        Some(town_id),
        tile,
        vec![prophet_id],
        None,
    );
}

fn town_has_living_clergy_or_temple(
    world: &SimWorld,
    town_id: TownId,
    faith_id: FaithId,
) -> bool {
    let Some(tw) = world.town(town_id) else {
        return false;
    };
    let has_temple = tw.buildings.iter().any(|&bid| {
        world
            .buildings
            .get(bid.index())
            .is_some_and(|b| b.kind == BuildingKind::Temple && b.condition > 0)
    });
    if has_temple && tw.faith_id == Some(faith_id) {
        return true;
    }
    tw.residents.iter().any(|&pid| {
        world.person(pid).is_some_and(|p| {
            p.alive && matches!(p.role, SocialRole::Clergy { faith, .. } if faith == faith_id)
        })
    })
}

fn apply_physical_missionary_preaching(
    world: &mut SimWorld,
    src_id: TownId,
    dst_id: TownId,
    src_faith: FaithId,
    preacher_id: Option<PersonId>,
) {
    let dst_faith = world.town(dst_id).and_then(|t| t.faith_id);
    if dst_faith == Some(src_faith) {
        return;
    }
    let is_rival_holy_site = dst_faith.is_some_and(|df| {
        world
            .faith(df)
            .is_some_and(|f| f.holy_site_town == Some(dst_id))
    });
    let (dst_has_temple, dst_has_relics) = world
        .town(dst_id)
        .map(|t| {
            let has_t = t.buildings.iter().any(|&bid| {
                world
                    .buildings
                    .get(bid.index())
                    .is_some_and(|b| b.kind == BuildingKind::Temple && b.condition > 0)
            });
            (has_t, !t.relics.is_empty())
        })
        .unwrap_or((false, false));

    let src_theocracy = crate::titles::town_top_realm(world, src_id)
        .and_then(|r| world.title(r))
        .is_some_and(|t| t.government == crate::types::GovernmentForm::Theocracy);

    let mut convert_per_person_pct = if dst_faith.is_none() {
        38u32
    } else if is_rival_holy_site || dst_has_relics {
        14u32
    } else if dst_has_temple {
        20u32
    } else {
        30u32
    };
    if src_theocracy {
        convert_per_person_pct += 10;
    }
    if let Some(pid) = preacher_id {
        if let Some(mp) = world.person(pid) {
            convert_per_person_pct += (mp.skills.scholarship as u32 + mp.skills.diplomacy as u32) / 16;
            if mp.mind.zealous_vs_cynical >= 25 {
                convert_per_person_pct += 5;
            }
        }
    }
    // `SacredLiturgies` + `CourtChaplain` council bonus boost missionary conversion effectiveness!
    convert_per_person_pct =
        (convert_per_person_pct * tradition_piety_and_conversion_pct(world, src_id)) / 100;
    let chaplain_bonus = crate::titles::town_top_realm(world, src_id)
        .and_then(|r| world.title(r))
        .and_then(|ti| ti.council.get(CouncilSeat::CourtChaplain))
        .and_then(|cid| world.person(cid))
        .filter(|p| p.alive)
        .map(|p| ((p.skills.scholarship as u32 + p.skills.diplomacy as u32) / 14).min(15))
        .unwrap_or(0);
    convert_per_person_pct = convert_per_person_pct.saturating_add(chaplain_bonus);
    let convert_pct = convert_per_person_pct.min(68);

    let dst_res = world
        .town(dst_id)
        .map(|t| t.residents.clone())
        .unwrap_or_default();
    let mut converted = 0usize;
    for pid in dst_res {
        if world
            .person(pid)
            .is_some_and(|p| p.alive && p.faith_id != Some(src_faith))
            && world.rng.chance_pct(convert_pct)
        {
            if let Some(p) = world.person_mut(pid) {
                p.faith_id = Some(src_faith);
                converted += 1;
            }
        }
    }

    // STRICT ZERO-CONVERT GUARD: NEVER log if converted == 0!
    if converted > 0 {
        let share = faith_share_pct_in_town(world, dst_id, src_faith);
        let needed = if dst_faith.is_some() { 60 } else { 50 };
        if share >= needed {
            if let Some(dt) = world.town_mut(dst_id) {
                dt.faith_id = Some(src_faith);
            }
        }
        if converted >= 3 {
            let fname = world
                .faith(src_faith)
                .map(|f| f.name.clone())
                .unwrap_or_default();
            let dname = world.town(dst_id).map(|t| t.name.clone()).unwrap_or_default();
            let tile = world.town(dst_id).map(|t| t.center);
            let preacher_note = preacher_id
                .map(|pid| format!("Missionary {} preached along the road to {}.", world.full_name(pid), dname))
                .unwrap_or_else(|| "Preachers travelled along known routes between settlements.".to_string());
            crate::chronicle::log_chronicle(
                world,
                ChronicleCategory::Faith,
                false,
                format!(
                    "{} missionaries reached {}, winning {}",
                    fname,
                    dname,
                    text::plural(converted, "convert", "converts")
                ),
                preacher_note,
                Some(dst_id),
                tile,
                preacher_id.into_iter().collect(),
                None,
            );
        }
    }
}

fn step_missionary_conversion(world: &mut SimWorld) {
    let town_ids: Vec<TownId> = world
        .towns
        .iter()
        .filter(|t| t.alive)
        .map(|t| t.id)
        .collect();

    // 0. Resolve arriving physical missionaries currently on `FieldMissionKind::Pilgrimage(dst_id)`
    //    who belong to a different faith than `dst_id` and have reached `dst_id` (or begun returning).
    let arriving_missionaries: Vec<(PersonId, TownId, TownId, FaithId)> = {
        let p_start = world.first_alive_person.min(world.people.len());
        world.people[p_start..]
            .iter()
            .filter_map(|p| {
                if !p.alive {
                    return None;
                }
                let fid = p.faith_id?;
                let ActivityMode::InFieldMission { mission } = &p.activity else {
                    return None;
                };
                let FieldMissionKind::Pilgrimage(dst_id) = mission.kind else {
                    return None;
                };
                let dt = world.town(dst_id)?;
                if !dt.alive || dt.faith_id == Some(fid) {
                    return None;
                }
                let dist = crate::travel::chebyshev_dist(p.tile, dt.center);
                if mission.returning_home || dist <= 6 {
                    Some((p.id, mission.origin_town, dst_id, fid))
                } else {
                    None
                }
            })
            .collect()
    };
    let mut preached_targets: BTreeSet<(TownId, FaithId)> = BTreeSet::new();
    for (mid, origin_id, dst_id, fid) in arriving_missionaries {
        if preached_targets.insert((dst_id, fid)) {
            apply_physical_missionary_preaching(world, origin_id, dst_id, fid, Some(mid));
        }
    }

    // Track active missionary missions per faith so roads don't flood
    let mut active_missions_by_faith: BTreeMap<FaithId, usize> = BTreeMap::new();
    {
        let p_start = world.first_alive_person.min(world.people.len());
        for p in &world.people[p_start..] {
            if p.alive {
                if let (Some(fid), ActivityMode::InFieldMission { mission }) =
                    (p.faith_id, &p.activity)
                {
                    if let FieldMissionKind::Pilgrimage(dst_id) = mission.kind {
                        if world.town(dst_id).and_then(|t| t.faith_id) != Some(fid) {
                            *active_missions_by_faith.entry(fid).or_insert(0) += 1;
                        }
                    }
                }
            }
        }
    }

    for src_id in &town_ids {
        let src_id = *src_id;
        let Some((src_faith, src_lm, src_residents)) = world
            .town(src_id)
            .and_then(|tw| tw.faith_id.map(|f| (f, tw.landmass_id, tw.residents.clone())))
        else {
            continue;
        };

        // 1. Local conversion STRICTLY requires living Clergy of `src_faith` OR an intact Temple!
        let has_local_ministry = town_has_living_clergy_or_temple(world, src_id, src_faith);
        if has_local_ministry {
            let local_pct =
                ((22u32 * tradition_piety_and_conversion_pct(world, src_id)) / 100).min(45);
            let mut local_converts = 0usize;
            for &pid in &src_residents {
                if world
                    .person(pid)
                    .is_some_and(|p| p.alive && p.faith_id != Some(src_faith))
                    && world.rng.chance_pct(local_pct)
                {
                    if let Some(p) = world.person_mut(pid) {
                        p.faith_id = Some(src_faith);
                        local_converts += 1;
                    }
                }
            }
            if local_converts >= 4 && world.rng.chance_pct(25) {
                let fname = world
                    .faith(src_faith)
                    .map(|f| f.name.clone())
                    .unwrap_or_default();
                let tname = world.town(src_id).map(|t| t.name.clone()).unwrap_or_default();
                let tile = world.town(src_id).map(|t| t.center);
                crate::chronicle::log_chronicle(
                    world,
                    ChronicleCategory::Faith,
                    false,
                    format!(
                        "{} clergy won {} in {}",
                        fname,
                        text::plural(local_converts, "convert", "converts"),
                        tname
                    ),
                    "Active local temple ministry deepened the town's devotion.".to_string(),
                    Some(src_id),
                    tile,
                    Vec::new(),
                    None,
                );
            }
        }

        // 2. Physical cross-town Missionary Dispatch (ZERO telepathic cross-town flips!)
        if !has_local_ministry || world.clock.season == Season::Winter {
            continue;
        }
        if active_missions_by_faith.get(&src_faith).copied().unwrap_or(0) >= 3 {
            continue;
        }
        let known_targets: Vec<TownId> = world
            .town(src_id)
            .map(|tw| tw.known_towns.iter().copied().collect())
            .unwrap_or_default();
        let head_opt = world.faith(src_faith).and_then(|f| f.head_of_faith);

        for dst_id in known_targets {
            if dst_id == src_id {
                continue;
            }
            if !crate::diplomacy::can_towns_interact(world, src_id, dst_id, true, false) {
                continue;
            }
            let Some((dst_alive, dst_faith, dst_lm, dst_center, dst_siege, dst_quarantine)) =
                world.town(dst_id).map(|t| {
                    (
                        t.alive,
                        t.faith_id,
                        t.landmass_id,
                        t.center,
                        t.under_siege.is_some(),
                        t.gates_quarantined,
                    )
                })
            else {
                continue;
            };
            if !dst_alive || dst_faith == Some(src_faith) || dst_siege || dst_quarantine {
                continue;
            }
            let is_rival_holy_site = dst_faith.is_some_and(|df| {
                world
                    .faith(df)
                    .is_some_and(|f| f.holy_site_town == Some(dst_id))
            });
            let dispatch_chance = if dst_faith.is_none() {
                30
            } else if is_rival_holy_site {
                3
            } else {
                10
            };
            if !world.rng.chance_pct(dispatch_chance) {
                continue;
            }

            let same_landmass = src_lm == 0 || dst_lm == 0 || src_lm == dst_lm;
            if same_landmass {
                // Dispatch a real walking Clergy / devout missionary to `dst_id`!
                let missionary = src_residents
                    .iter()
                    .copied()
                    .filter(|&pid| {
                        Some(pid) != world.inhabited_person
                            && !crate::titles::is_sitting_ruler(world, pid)
                            && world.person(pid).is_some_and(|p| {
                                p.alive
                                    && (18..=62).contains(&p.age)
                                    && !p.occupation_locked
                                    && p.faith_id == Some(src_faith)
                                    && matches!(p.activity, ActivityMode::InTown { .. })
                            })
                    })
                    .max_by_key(|&pid| {
                        world.person(pid).map(|p| {
                            (
                                matches!(p.role, SocialRole::Clergy { .. }),
                                p.mind.zealous_vs_cynical as i32 + p.skills.diplomacy as i32,
                            )
                        })
                    });
                if let Some(mid) = missionary {
                    if crate::travel::start_field_mission(
                        world,
                        mid,
                        FieldMissionKind::Pilgrimage(dst_id),
                        src_id,
                        dst_center,
                        head_opt,
                    ) {
                        *active_missions_by_faith.entry(src_faith).or_insert(0) += 1;
                        break;
                    }
                }
            } else {
                // Overseas missionary voyage: requires an actual active ship from `src_id` at/near `dst_id`!
                let arriving_ship_captain = world.ships.iter().find_map(|s| {
                    if s.hull > 0
                        && s.owner_town == Some(src_id)
                        && s.target_town == Some(dst_id)
                        && crate::travel::chebyshev_dist(s.tile, dst_center) <= 8
                    {
                        Some(s.captain_id)
                    } else {
                        None
                    }
                });
                if let Some(cap_opt) = arriving_ship_captain {
                    if preached_targets.insert((dst_id, src_faith)) {
                        apply_physical_missionary_preaching(world, src_id, dst_id, src_faith, cap_opt);
                        break;
                    }
                }
            }
        }
    }

    // 3. Crown State-Faith Cohesion: unified Kingdoms/Empires convert their own towns ONLY when
    //    either local Clergy/Temple of `cf` is present OR the crown dispatches a physical missionary!
    for &tid in &town_ids {
        let Some((barony_id, town_faith, town_lm, town_center, residents)) = world
            .town(tid)
            .map(|t| (t.barony_title, t.faith_id, t.landmass_id, t.center, t.residents.clone()))
        else {
            continue;
        };
        let top = crate::titles::top_liege(world, barony_id);
        let protected = world
            .title(barony_id)
            .and_then(|t| t.vassal_contract.as_ref())
            .is_some_and(|c| c.rights.contains(&crate::types::SpecialRight::ReligiousProtection));
        if protected {
            continue;
        }
        let crown_faith = world
            .title(top)
            .and_then(|t| t.holder)
            .and_then(|h| world.person(h))
            .and_then(|p| p.faith_id);
        let Some(cf) = crown_faith else {
            continue;
        };
        if town_faith == Some(cf) {
            continue;
        }
        let crown_tolerant = world.faith(cf).is_some_and(|f| {
            f.doctrines.contains(&Doctrine::TolerantSyncretism)
                || town_faith.is_some_and(|tf| f.syncretic_with.contains(&tf))
        });
        if crown_tolerant {
            continue;
        }
        let zealous = world
            .title(top)
            .is_some_and(|t| t.religious_policy_zealous);
        let is_protected_holy_site = town_faith.is_some_and(|tf| {
            world.faith(tf).is_some_and(|f| {
                f.holy_site_town == Some(tid)
                    && (!zealous || world.clock.year < f.founded_year.saturating_add(25))
            })
        });
        if is_protected_holy_site {
            continue;
        }

        if town_has_living_clergy_or_temple(world, tid, cf) {
            let pct = if zealous { 16 } else { 9 };
            for pid in residents {
                if world
                    .person(pid)
                    .is_some_and(|p| p.alive && p.faith_id != Some(cf))
                    && world.rng.chance_pct(pct)
                {
                    if let Some(p) = world.person_mut(pid) {
                        p.faith_id = Some(cf);
                    }
                }
            }
            let needed = if town_faith.is_some() { 60 } else { 45 };
            if faith_share_pct_in_town(world, tid, cf) >= needed {
                if let Some(t) = world.town_mut(tid) {
                    t.faith_id = Some(cf);
                }
            }
        } else if world.clock.season != Season::Winter
            && active_missions_by_faith.get(&cf).copied().unwrap_or(0) < 4
        {
            // Dispatch a crown missionary / Court Chaplain from the realm capital to `tid`!
            let cap_opt = crate::titles::realm_capital_town(world, top);
            if let Some(cap_id) = cap_opt {
                if cap_id != tid
                    && world.town(cap_id).is_some_and(|ct| {
                        ct.alive && (ct.landmass_id == 0 || town_lm == 0 || ct.landmass_id == town_lm)
                    })
                {
                    let chaplain = world
                        .title(top)
                        .and_then(|ti| ti.council.get(CouncilSeat::CourtChaplain))
                        .filter(|&cid| {
                            Some(cid) != world.inhabited_person
                                && world.person(cid).is_some_and(|p| {
                                    p.alive
                                        && p.faith_id == Some(cf)
                                        && p.home_town == cap_id
                                        && matches!(p.activity, ActivityMode::InTown { .. })
                                })
                        })
                        .or_else(|| {
                            world.town(cap_id).and_then(|ct| {
                                ct.residents.iter().copied().find(|&pid| {
                                    Some(pid) != world.inhabited_person
                                        && !crate::titles::is_sitting_ruler(world, pid)
                                        && world.person(pid).is_some_and(|p| {
                                            p.alive
                                                && p.age >= 18
                                                && p.faith_id == Some(cf)
                                                && matches!(p.activity, ActivityMode::InTown { .. })
                                        })
                                })
                            })
                        });
                    if let Some(mid) = chaplain {
                        if crate::travel::start_field_mission(
                            world,
                            mid,
                            FieldMissionKind::Pilgrimage(tid),
                            cap_id,
                            town_center,
                            world.title(top).and_then(|ti| ti.holder),
                        ) {
                            *active_missions_by_faith.entry(cf).or_insert(0) += 1;
                        }
                    }
                }
            }
        }
    }
}

fn step_reformations_and_syncretism(world: &mut SimWorld) {
    let year = world.clock.year;
    if year < 35 || world.faiths.len() >= 14 {
        return;
    }
    // Enforce a 25-year global cooldown between reformations so realms stay cohesive!
    let recent_heresy = world
        .faiths
        .iter()
        .any(|f| f.is_heresy && year < f.founded_year.saturating_add(25));

    // 1. Puritan Reformation Heresy ONLY when a large dominant faith (3+ towns) grows decadent
    let mut town_counts: BTreeMap<FaithId, Vec<TownId>> = BTreeMap::new();
    for tw in &world.towns {
        if tw.alive {
            if let Some(fid) = tw.faith_id {
                town_counts.entry(fid).or_default().push(tw.id);
            }
        }
    }
    let living_faith_cnt = town_counts.len();

    for (dom_faith, towns) in &town_counts {
        if recent_heresy {
            break;
        }
        let dom_faith = *dom_faith;
        let already_has_living_heresy = world.faiths.iter().any(|f| {
            f.parent_faith == Some(dom_faith) && f.is_heresy && town_counts.contains_key(&f.id)
        });
        let min_towns = 3;
        if towns.len() < min_towns || already_has_living_heresy {
            continue;
        }
        let dec_level = world
            .faith(dom_faith)
            .map(|f| f.clerical_decadence)
            .unwrap_or(0);
        let monopoly_pressure = living_faith_cnt <= 1 && towns.len() >= 4;
        let decadent_or_low_fervor = monopoly_pressure
            || world
                .faith(dom_faith)
                .is_some_and(|f| f.clerical_decadence >= 42 || f.fervor < 60);
        if !decadent_or_low_fervor {
            continue;
        }
        let reform_pct = if monopoly_pressure {
            28
        } else if living_faith_cnt <= 2 {
            16
        } else if dec_level >= 60 {
            12
        } else {
            7
        };
        if !world.rng.chance_pct(reform_pct) {
            continue;
        }

        // Pick a non-holy-site town for the Puritan Reformation
        let holy_site = world.faith(dom_faith).and_then(|f| f.holy_site_town);
        let Some(&ref_town) = towns
            .iter()
            .find(|&&tid| Some(tid) != holy_site)
            .or_else(|| towns.first())
        else {
            continue;
        };
        let reformer = world.town(ref_town).and_then(|tw| {
            tw.residents
                .iter()
                .copied()
                .filter(|&pid| {
                    Some(pid) != world.inhabited_person
                        && !is_head_of_any_faith(world, pid)
                        && world.person(pid).is_some_and(|p| {
                            p.alive
                                && p.age >= 20
                                && !crate::titles::is_sitting_ruler(world, pid)
                                && !crate::people::is_imprisoned(world, pid)
                        })
                })
                .max_by_key(|&pid| {
                    (
                        crate::people::personality_decision_score(
                            world,
                            pid,
                            None,
                            crate::people::DecisionKind::Heresy,
                        ),
                        std::cmp::Reverse(pid.0),
                    )
                })
        });
        let Some(reformer_id) = reformer else {
            continue;
        };
        let parent_name = world
            .faith(dom_faith)
            .map(|f| f.name.clone())
            .unwrap_or_else(|| "the Old Church".to_string());
        let tname = world
            .town(ref_town)
            .map(|t| t.name.clone())
            .unwrap_or_else(|| "Alder".to_string());
        let heresy_name = format!("Reformed {} of {}", tname, parent_name.split_whitespace().last().unwrap_or("Dawn"));
        let new_fid = FaithId(world.faiths.len() as u32);
        let color_idx = pick_distinct_faith_color(world);
        let ref_doctrines = vec![
            Doctrine::AsceticVows,
            Doctrine::MonasticScholars,
            Doctrine::SacredHospitality,
        ];
        let ref_precepts = derive_compatible_faith_precepts(&ref_doctrines, new_fid.0 as usize);
        let ref_heritage = world
            .person(reformer_id)
            .and_then(|p| world.culture(p.culture_id))
            .map(|c| c.heritage_id);
        world.faiths.push(Faith {
            id: new_fid,
            name: heresy_name.clone(),
            color_idx,
            founder_id: Some(reformer_id),
            head_of_faith: Some(reformer_id),
            holy_site_town: Some(ref_town),
            parent_faith: Some(dom_faith),
            is_heresy: true,
            is_syncretic: false,
            doctrines: ref_doctrines,
            fervor: 92,
            founded_year: year,
            clerical_decadence: 0,
            syncretic_with: BTreeSet::new(),
            organization: FaithOrganization::ReformedSchism,
            formed_year: year,
            liturgical_language_heritage: ref_heritage,
            precepts: ref_precepts,
        });
        crate::people::promote_to_ruler_or_noble(
            world,
            reformer_id,
            SocialRole::Clergy {
                faith: new_fid,
                is_head: true,
            },
        );
        if let Some(p) = world.person_mut(reformer_id) {
            p.faith_id = Some(new_fid);
        }
        let residents = world
            .town(ref_town)
            .map(|t| t.residents.clone())
            .unwrap_or_default();
        let mut converted = 1usize;
        for pid in residents {
            if pid != reformer_id
                && world.person(pid).is_some_and(|p| p.alive)
                && world.rng.chance_pct(55)
            {
                if let Some(p) = world.person_mut(pid) {
                    p.faith_id = Some(new_fid);
                    converted += 1;
                }
            }
        }
        if let Some(tw) = world.town_mut(ref_town) {
            tw.faith_id = Some(new_fid);
        }
        // Puritan Schism Treasury Seizure (`E-6`, 100% conserved): confiscate 35% of decadent parent church coffers!
        let parent_coffers = world
            .economy_ledger
            .faith_treasuries
            .get(&dom_faith)
            .copied()
            .unwrap_or(0);
        let seized = (parent_coffers * 35) / 100;
        if seized > 0 {
            if let Some(pb) = world.economy_ledger.faith_treasuries.get_mut(&dom_faith) {
                *pb = pb.saturating_sub(seized);
            }
            let to_new_church = seized / 2;
            let to_town = seized.saturating_sub(to_new_church);
            *world
                .economy_ledger
                .faith_treasuries
                .entry(new_fid)
                .or_insert(0) += to_new_church;
            if let Some(tw) = world.town_mut(ref_town) {
                tw.treasury = tw.treasury.saturating_add(to_town);
                tw.unrest = tw.unrest.saturating_sub(12);
            }
            world.economy_ledger.faith_last_spend.insert(
                dom_faith,
                format!("Lost {}g in Puritan schism seizure at {}", seized, tname),
            );
        }
        // Multi-town Puritan Reformation wave: discontented, zealous, or cynical vassals & towns
        // of `dom_faith` can convert alongside the reformer and seize local tithes (100% conserved)!
        let mut wave_towns = 1usize;
        let mut total_seized = seized;
        for &other_tid in towns {
            if other_tid == ref_town || Some(other_tid) == holy_site || wave_towns >= 3 {
                continue;
            }
            if !crate::diplomacy::can_towns_interact(world, ref_town, other_tid, true, false) {
                continue;
            }
            let (barony_id, unrest, other_res) = match world.town(other_tid) {
                Some(ot) if ot.alive => (ot.barony_title, ot.unrest, ot.residents.clone()),
                _ => continue,
            };
            let ruler_opt = world.title(barony_id).and_then(|ti| ti.holder);
            let ruler_sympathetic = ruler_opt.is_some_and(|rid| {
                Some(rid) != world.inhabited_person
                    && world.person(rid).is_some_and(|p| {
                        p.alive
                            && (p.mind.zealous_vs_cynical >= 20
                                || p.mind.zealous_vs_cynical <= -20
                                || p.mind.ambitious_vs_content >= 25)
                    })
            });
            if unrest < 18 && !ruler_sympathetic {
                continue;
            }
            if !world.rng.chance_pct(if ruler_sympathetic { 60 } else { 35 }) {
                continue;
            }
            if let Some(rid) = ruler_opt {
                if Some(rid) != world.inhabited_person {
                    if let Some(rp) = world.person_mut(rid) {
                        if rp.alive {
                            rp.faith_id = Some(new_fid);
                            converted += 1;
                        }
                    }
                }
            }
            for pid in other_res {
                if Some(pid) != world.inhabited_person
                    && world.person(pid).is_some_and(|p| p.alive)
                    && world.rng.chance_pct(55)
                {
                    if let Some(p) = world.person_mut(pid) {
                        p.faith_id = Some(new_fid);
                        converted += 1;
                    }
                }
            }
            if let Some(ot) = world.town_mut(other_tid) {
                ot.faith_id = Some(new_fid);
                ot.unrest = ot.unrest.saturating_sub(10);
            }
            // Conserved local tithe seizure (15% of remaining parent church coffers)
            let rem_coffers = world
                .economy_ledger
                .faith_treasuries
                .get(&dom_faith)
                .copied()
                .unwrap_or(0);
            let local_seize = (rem_coffers * 15) / 100;
            if local_seize > 0 {
                if let Some(pb) = world.economy_ledger.faith_treasuries.get_mut(&dom_faith) {
                    *pb = pb.saturating_sub(local_seize);
                }
                let to_new = local_seize / 2;
                let to_local_town = local_seize.saturating_sub(to_new);
                *world
                    .economy_ledger
                    .faith_treasuries
                    .entry(new_fid)
                    .or_insert(0) += to_new;
                if let Some(ot) = world.town_mut(other_tid) {
                    ot.treasury = ot.treasury.saturating_add(to_local_town);
                }
                total_seized = total_seized.saturating_add(local_seize);
            }
            wave_towns += 1;
        }

        if let Some(df) = world.faiths.get_mut(dom_faith.index()) {
            df.clerical_decadence = df.clerical_decadence.saturating_sub(25);
        }
        world.counters.puritan_reformations =
            world.counters.puritan_reformations.saturating_add(1);
        world.counters.personality_macro_events =
            world.counters.personality_macro_events.saturating_add(1);
        let tile = world.town(ref_town).map(|t| t.center);
        let seize_note = if total_seized > 0 {
            format!(
                " Reformers seized {}g from corrupt temple coffers across {} for civic relief.",
                total_seized,
                text::plural(wave_towns, "town", "towns")
            )
        } else {
            format!(
                " The reformation wave swept {}.",
                text::plural(wave_towns, "town", "towns")
            )
        };
        crate::chronicle::log_chronicle(
            world,
            ChronicleCategory::Faith,
            true,
            format!(
                "Puritan Reformation: {} broke from {} in {} ({}, {})",
                heresy_name,
                parent_name,
                tname,
                text::plural(wave_towns, "town", "towns"),
                text::plural(converted, "convert", "converts")
            ),
            format!(
                "Reformers condemned temple luxury and preached strict ascetic renewal.{}",
                seize_note
            ),
            Some(ref_town),
            tile,
            vec![reformer_id],
            None,
        );
        break;
    }

    // 2. Border Syncretism along peaceful multi-faith trade routes & hubs
    //    Enforces Sprint 31's 40+ year requirement and 25+ years of established history for both faiths!
    if year >= 40 {
        let mut border_pairs: BTreeSet<(FaithId, FaithId)> = BTreeSet::new();
        for tw in &world.towns {
            if !tw.alive {
                continue;
            }
            let Some(fa) = tw.faith_id else {
                continue;
            };
            let fa_mature = world
                .faith(fa)
                .is_some_and(|f| year.saturating_sub(f.founded_year) >= 25);
            if !fa_mature {
                continue;
            }
            for &partner in &tw.trade_partners {
                if !crate::diplomacy::can_towns_interact(world, tw.id, partner, true, false) {
                    continue;
                }
                if let Some(fb) = world.town(partner).filter(|p| p.alive).and_then(|p| p.faith_id) {
                    if fa != fb {
                        let fb_mature = world
                            .faith(fb)
                            .is_some_and(|f| year.saturating_sub(f.founded_year) >= 25);
                        let already = world
                            .faith(fa)
                            .is_some_and(|f| f.syncretic_with.contains(&fb));
                        if fb_mature && !already {
                            border_pairs.insert((fa.min(fb), fa.max(fb)));
                        }
                    }
                }
            }
        }
        for (fa, fb) in border_pairs {
            if world.rng.chance_pct(14) {
                if let Some(f) = world.faiths.get_mut(fa.index()) {
                    f.syncretic_with.insert(fb);
                }
                if let Some(f) = world.faiths.get_mut(fb.index()) {
                    f.syncretic_with.insert(fa);
                }
                world.counters.border_syncretisms =
                    world.counters.border_syncretisms.saturating_add(1);
                let na = world.faith(fa).map(|f| f.name.clone()).unwrap_or_default();
                let nb = world.faith(fb).map(|f| f.name.clone()).unwrap_or_default();
                let hs = world.faith(fa).and_then(|f| f.holy_site_town);
                let tile = hs.and_then(|tid| world.town(tid).map(|t| t.center));
                crate::chronicle::log_chronicle(
                    world,
                    ChronicleCategory::Faith,
                    false,
                    format!("Border Syncretism: {} and {} adopted mutual concord", na, nb),
                    "Sustained peaceful trade between bordering faithful eased doctrinal hostility."
                        .to_string(),
                    hs,
                    tile,
                    Vec::new(),
                    None,
                );
                break;
            }
        }
    }

    // 3. Syncretic Faith in peaceful multi-faith trade hubs (year >= 50, max 2 syncretic faiths, 40y cooldown)
    let syncretic_count = world.faiths.iter().filter(|f| f.is_syncretic).count();
    let recent_syncretic = world
        .faiths
        .iter()
        .any(|f| f.is_syncretic && year < f.founded_year.saturating_add(40));
    if year >= 50
        && syncretic_count < 2
        && !recent_syncretic
        && world.faiths.len() < 10
        && world.rng.chance_pct(6)
    {
        let hub = world
            .towns
            .iter()
            .find(|tw| {
                tw.alive
                    && tw.faith_id.is_some()
                    && tw.trade_partners.len() >= 2
                    && tw.trade_partners.iter().any(|&p| {
                        crate::diplomacy::can_towns_interact(world, tw.id, p, true, false)
                            && world
                                .town(p)
                                .is_some_and(|pt| pt.alive && pt.faith_id.is_some() && pt.faith_id != tw.faith_id)
                    })
                    && !world
                        .faiths
                        .iter()
                        .any(|f| f.is_syncretic && f.holy_site_town == Some(tw.id))
            })
            .map(|tw| (tw.id, tw.name.clone(), tw.faith_id.unwrap()));

        if let Some((hub_id, hub_name, base_fid)) = hub {
            let founder = world.town(hub_id).and_then(|tw| {
                tw.residents.iter().copied().find(|&pid| {
                    !is_head_of_any_faith(world, pid)
                        && world.person(pid).is_some_and(|p| {
                            p.alive && p.age >= 20 && !crate::titles::is_sitting_ruler(world, pid)
                        })
                })
            });
            if let Some(founder_id) = founder {
                let syn_name = format!("Concordant Way of {}", hub_name);
                let new_fid = FaithId(world.faiths.len() as u32);
                let color_idx = pick_distinct_faith_color(world);
                let syn_doctrines = vec![
                    Doctrine::TolerantSyncretism,
                    Doctrine::SacredHospitality,
                    Doctrine::MonasticScholars,
                ];
                let syn_precepts =
                    derive_compatible_faith_precepts(&syn_doctrines, new_fid.0 as usize);
                let syn_heritage = world
                    .person(founder_id)
                    .and_then(|p| world.culture(p.culture_id))
                    .map(|c| c.heritage_id);
                world.faiths.push(Faith {
                    id: new_fid,
                    name: syn_name.clone(),
                    color_idx,
                    founder_id: Some(founder_id),
                    head_of_faith: Some(founder_id),
                    holy_site_town: Some(hub_id),
                    parent_faith: Some(base_fid),
                    is_heresy: false,
                    is_syncretic: true,
                    doctrines: syn_doctrines,
                    fervor: 78,
                    founded_year: year,
                    clerical_decadence: 0,
                    syncretic_with: BTreeSet::new(),
                    organization: FaithOrganization::Organized,
                    formed_year: year,
                    liturgical_language_heritage: syn_heritage,
                    precepts: syn_precepts,
                });
                crate::people::promote_to_ruler_or_noble(
                    world,
                    founder_id,
                    SocialRole::Clergy {
                        faith: new_fid,
                        is_head: true,
                    },
                );
                if let Some(p) = world.person_mut(founder_id) {
                    p.faith_id = Some(new_fid);
                }
                let residents = world
                    .town(hub_id)
                    .map(|t| t.residents.clone())
                    .unwrap_or_default();
                let mut converted = 1usize;
                for pid in residents {
                    if pid != founder_id
                        && world.person(pid).is_some_and(|p| p.alive)
                        && world.rng.chance_pct(45)
                    {
                        if let Some(p) = world.person_mut(pid) {
                            p.faith_id = Some(new_fid);
                            converted += 1;
                        }
                    }
                }
                if let Some(tw) = world.town_mut(hub_id) {
                    tw.faith_id = Some(new_fid);
                }
                if let Some(nf) = world.faiths.get_mut(new_fid.index()) {
                    nf.syncretic_with.insert(base_fid);
                }
                world.counters.border_syncretisms =
                    world.counters.border_syncretisms.saturating_add(1);
                let tile = world.town(hub_id).map(|t| t.center);
                crate::chronicle::log_chronicle(
                    world,
                    ChronicleCategory::Faith,
                    true,
                    format!(
                        "Syncretic faith {} arose in {} ({})",
                        syn_name,
                        hub_name,
                        text::plural(converted, "convert", "converts")
                    ),
                    "Decades of multi-faith commerce blended neighbouring creeds into one tolerant rite."
                        .to_string(),
                    Some(hub_id),
                    tile,
                    vec![founder_id],
                    None,
                );
            }
        }
    }
}

fn step_head_of_faith_and_heresy_trials(world: &mut SimWorld) {
    // 1. Ensure every living faith has a free living Head of Faith & gently drift fervor
    for f_idx in 0..world.faiths.len() {
        let fid = world.faiths[f_idx].id;
        // If a captor town or ruler converted to this faith while holding its Head of Faith, release them!
        if let Some(hof_id) = world.faiths[f_idx].head_of_faith {
            let held_by_own_faith = world.person(hof_id).is_some_and(|p| {
                p.alive
                    && matches!(p.activity, ActivityMode::Imprisoned { captor_town, captor_realm, .. }
                        if world.town(captor_town).is_some_and(|t| t.faith_id == Some(fid))
                            || world.title(captor_realm)
                                .and_then(|ti| ti.holder)
                                .and_then(|h| world.person(h))
                                .is_some_and(|rp| rp.faith_id == Some(fid)))
            });
            if held_by_own_faith {
                crate::people::release_prisoner(world, hof_id);
            }
        }
        let head_valid = world.faiths[f_idx].head_of_faith.is_some_and(|h| {
            world.person(h).is_some_and(|p| p.alive) && !is_already_head_of_another_faith(world, h, fid)
        });
        if !head_valid {
            // Elect a unique new Head of Faith using Clergy role, faith-specific Virtues/Sins, and Scholarship!
            let next = world
                .people
                .iter()
                .filter(|p| {
                    p.alive
                        && p.age >= 18
                        && p.faith_id == Some(fid)
                        && !matches!(p.activity, ActivityMode::Imprisoned { .. })
                        && !is_already_head_of_another_faith(world, p.id, fid)
                })
                .max_by_key(|p| {
                    (
                        matches!(p.role, SocialRole::Clergy { .. }),
                        faith_virtue_sin_score(world, fid, p.id),
                        p.skills.scholarship,
                        std::cmp::Reverse(p.id.0),
                    )
                })
                .map(|p| p.id);
            world.faiths[f_idx].head_of_faith = next;
            if let Some(nh) = next {
                if crate::titles::primary_title(world, nh).is_none() {
                    crate::people::promote_to_ruler_or_noble(
                        world,
                        nh,
                        SocialRole::Clergy {
                            faith: fid,
                            is_head: true,
                        },
                    );
                }
            }
        }
        // Gradual fervor equilibrium & clerical decadence accumulation (spurs Puritan Reformations!)
        let faith_towns: Vec<TownId> = world
            .towns
            .iter()
            .filter(|t| t.alive && t.faith_id == Some(fid))
            .map(|t| t.id)
            .collect();
        let wealthy_towns = faith_towns
            .iter()
            .filter(|&&tid| world.town(tid).is_some_and(|t| t.treasury >= 220))
            .count();
        let has_tithe = world.faiths[f_idx].doctrines.contains(&Doctrine::TitheWealth);
        let has_ascetic = world.faiths[f_idx].doctrines.contains(&Doctrine::AsceticVows)
            || world.faiths[f_idx].doctrines.contains(&Doctrine::MonasticScholars);
        // Ensure every faith has valid non-contradictory precepts & run UnorganizedFolk -> Great Council!
        if world.faiths[f_idx].precepts.is_empty() {
            let docs = world.faiths[f_idx].doctrines.clone();
            world.faiths[f_idx].precepts = derive_compatible_faith_precepts(&docs, f_idx);
        }
        if world.faiths[f_idx].organization == FaithOrganization::UnorganizedFolk {
            let has_council_seat = faith_towns.len() >= 2
                || faith_towns.iter().any(|&tid| {
                    world.town(tid).is_some_and(|t| {
                        t.era >= crate::types::Era::Era2
                            && t.buildings.iter().any(|bid| {
                                world
                                    .buildings
                                    .get(bid.index())
                                    .is_some_and(|b| b.kind == BuildingKind::Temple && b.condition > 0)
                            })
                    })
                });
            if has_council_seat && world.faiths[f_idx].head_of_faith.is_some() {
                world.faiths[f_idx].organization = FaithOrganization::Organized;
                world.faiths[f_idx].fervor = world.faiths[f_idx].fervor.saturating_add(8).min(100);
                let docs = world.faiths[f_idx].doctrines.clone();
                world.faiths[f_idx].precepts = derive_compatible_faith_precepts(&docs, f_idx);
                let fname = world.faiths[f_idx].name.clone();
                let hof_opt = world.faiths[f_idx].head_of_faith;
                let hs = world.faiths[f_idx].holy_site_town.or_else(|| faith_towns.first().copied());
                let tile = hs.and_then(|tid| world.town(tid).map(|t| t.center));
                crate::chronicle::log_chronicle(
                    world,
                    ChronicleCategory::Faith,
                    true,
                    format!("Great Council organized {}", fname),
                    "Elders and priests convened a Great Council to codify liturgy, precepts, and canon law.".to_string(),
                    hs,
                    tile,
                    hof_opt.into_iter().collect(),
                    None,
                );
            }
        }
        if has_tithe && world.faiths[f_idx].fervor > 50 && world.rng.chance_pct(25) {
            world.faiths[f_idx].fervor = world.faiths[f_idx].fervor.saturating_sub(1);
        }
        let mut dec_delta: i16 = 0;
        if faith_towns.len() >= 3 {
            dec_delta += 2;
        }
        if has_tithe {
            dec_delta += 2;
        }
        if wealthy_towns >= 2 {
            dec_delta += 2;
        }
        if world.faiths[f_idx].fervor < 65 {
            dec_delta += 1;
        }
        if has_ascetic {
            dec_delta -= 2;
        }
        if dec_delta > 0 {
            world.faiths[f_idx].clerical_decadence = world.faiths[f_idx]
                .clerical_decadence
                .saturating_add(dec_delta as u8)
                .min(100);
        } else if dec_delta < 0 {
            world.faiths[f_idx].clerical_decadence = world.faiths[f_idx]
                .clerical_decadence
                .saturating_sub((-dec_delta) as u8);
        }
    }

    // 1.5 Organic Divine Favour generation from Temples, Relics & active Holy Pilgrimages
    let mut devotion_gain: u32 = 0;
    for tw in &world.towns {
        if !tw.alive {
            continue;
        }
        let has_temple = tw.buildings.iter().any(|&bid| {
            world
                .buildings
                .get(bid.index())
                .is_some_and(|b| b.kind == crate::types::BuildingKind::Temple)
        });
        if has_temple {
            devotion_gain = devotion_gain.saturating_add(1);
        }
        if !tw.relics.is_empty() {
            devotion_gain = devotion_gain.saturating_add(1);
        }
    }
    let active_pilgrimages = world
        .gatherings
        .iter()
        .filter(|g| g.kind == crate::types::GatheringKind::HolyPilgrimage)
        .count() as u32;
    devotion_gain = devotion_gain.saturating_add(active_pilgrimages.saturating_mul(2));
    if devotion_gain > 0 {
        world.divine_favour = world
            .divine_favour
            .saturating_add(devotion_gain.min(6))
            .min(500);
    }

        // 2. Zealous heresy trials (STRICT Self-Faith Heresy Guard -> `imprisoned_own_faith_leader == 0`!)
    let zealous_realms: Vec<(TitleId, PersonId, TownId)> = world
        .titles
        .iter()
        .filter(|t| {
            t.dissolved_year.is_none()
                && t.de_facto_liege.is_none()
                && t.religious_policy_zealous
        })
        .filter_map(|t| {
            let h = t.holder?;
            let cap = crate::titles::realm_capital_town(world, t.id)?;
            Some((t.id, h, cap))
        })
        .collect();

    for (realm_id, ruler_id, cap_id) in zealous_realms {
        if world.inhabited_person == Some(ruler_id) || !world.rng.chance_pct(10) {
            continue;
        }
        let target = world.town(cap_id).and_then(|tw| {
            tw.residents
                .iter()
                .copied()
                .find(|&pid| is_valid_heresy_target(world, ruler_id, cap_id, pid))
        });
        if let Some(tid) = target {
            if crate::people::imprison_person(world, tid, cap_id, realm_id, 45).is_ok() {
                crate::people::add_opinion_modifier(
                    world,
                    tid,
                    ruler_id,
                    "Imprisoned for heresy".to_string(),
                    -50,
                    Some(20),
                );
            }
        }
    }
}

/// Active seasonal effects of `SacredHospitality` (+opinion, traveler rations, Refugee Renaissances)
/// and `DivineKingship` (+legitimacy, same-faith vassal loyalty / -independence desire),
/// plus clergy opinion reflecting faith-specific Virtues & Sins.
fn step_doctrine_effects(world: &mut SimWorld) {
    // 1. `SacredHospitality`: hospitality opinion, traveler relief & Refugee Renaissance attraction
    let besieged_towns: Vec<(TownId, u16)> = world
        .towns
        .iter()
        .filter(|t| t.alive && t.under_siege.is_some())
        .map(|t| (t.id, t.landmass_id))
        .collect();

    let hospitality_towns: Vec<(TownId, FaithId, u16)> = world
        .towns
        .iter()
        .filter_map(|t| {
            if !t.alive || t.under_siege.is_some() {
                return None;
            }
            let fid = t.faith_id?;
            if faith_has_doctrine(world, fid, Doctrine::SacredHospitality) {
                Some((t.id, fid, t.landmass_id))
            } else {
                None
            }
        })
        .collect();

    for (tid, fid, lm) in hospitality_towns {
        if let Some(t) = world.town_mut(tid) {
            t.unrest = t.unrest.saturating_sub(1);
        }
        // Grant hospitality opinion between host ruler and trade-partner rulers
        let host_ruler = crate::titles::town_top_realm(world, tid)
            .and_then(|r| world.title(r))
            .and_then(|ti| ti.holder);
        if let Some(hr) = host_ruler {
            let bonus = sacred_hospitality_opinion_bonus(world, fid);
            let partners: Vec<TownId> = world
                .town(tid)
                .map(|t| t.trade_partners.iter().copied().take(2).collect())
                .unwrap_or_default();
            for pt in partners {
                if let Some(pr) = crate::titles::town_top_realm(world, pt)
                    .and_then(|r| world.title(r))
                    .and_then(|ti| ti.holder)
                {
                    if pr != hr && world.clock.season == Season::Spring {
                        crate::people::add_opinion_modifier(
                            world,
                            pr,
                            hr,
                            "Sacred Hospitality".to_string(),
                            bonus,
                            Some(4),
                        );
                    }
                }
            }
        }

        // Attract fleeing scholars for a Refugee Renaissance when a reachable town is besieged!
        if !besieged_towns.is_empty() && world.rng.chance_pct(14) {
            let refugee = besieged_towns.iter().find_map(|&(bt, blm)| {
                if bt == tid || (lm != 0 && blm != 0 && lm != blm) {
                    return None;
                }
                world.town(bt).and_then(|tw| {
                    tw.residents.iter().copied().find(|&pid| {
                        Some(pid) != world.inhabited_person
                            && !crate::titles::is_sitting_ruler(world, pid)
                            && world.person(pid).is_some_and(|p| {
                                p.alive
                                    && (matches!(
                                        p.role,
                                        SocialRole::Burgher {
                                            craft: crate::types::CraftKind::Scholar,
                                            ..
                                        }
                                    ) || p.skills.scholarship >= 60)
                            })
                    })
                })
            });
            if let Some(scholar_id) = refugee {
                crate::tech::spark_refugee_renaissance(world, tid, scholar_id);
            }
        }
    }

    // 2. `DivineKingship`: steady legitimacy & lower independence desire via same-faith vassal reverence
    let independent_realms: Vec<(TitleId, PersonId, FaithId)> = world
        .titles
        .iter()
        .filter(|ti| ti.dissolved_year.is_none() && ti.de_facto_liege.is_none())
        .filter_map(|ti| {
            let h = ti.holder?;
            let fid = world.person(h).filter(|p| p.alive).and_then(|p| p.faith_id)?;
            Some((ti.id, h, fid))
        })
        .collect();

    for (rid, ruler_id, fid) in independent_realms {
        let virtue = faith_virtue_sin_score(world, fid, ruler_id);
        // Update Head-of-Faith opinion from ruler's Virtues & Sins annually
        if world.clock.season == Season::Spring {
            if let Some(hof) = world.faith(fid).and_then(|f| f.head_of_faith) {
                if hof != ruler_id {
                    let op = clergy_opinion_from_virtues(world, fid, ruler_id);
                    if op != 0 {
                        let label = if op > 0 {
                            "Virtuous Sovereign".to_string()
                        } else {
                            "Sinful Sovereign".to_string()
                        };
                        crate::people::add_opinion_modifier(world, hof, ruler_id, label, op, Some(4));
                    }
                }
            }
        }

        if faith_has_doctrine(world, fid, Doctrine::DivineKingship) {
            if virtue >= 0 && world.clock.season == Season::Spring {
                if let Some(ti) = world.title_mut(rid) {
                    if ti.legitimacy < 95 {
                        ti.legitimacy = ti.legitimacy.saturating_add(1).min(100);
                    }
                }
            }
            if world.clock.season == Season::Spring {
                let vassal_holders: Vec<PersonId> = world
                    .titles
                    .iter()
                    .filter(|v| v.dissolved_year.is_none() && v.de_facto_liege == Some(rid))
                    .filter_map(|v| v.holder)
                    .filter(|&vh| {
                        vh != ruler_id
                            && world
                                .person(vh)
                                .is_some_and(|p| p.alive && p.faith_id == Some(fid))
                    })
                    .collect();
                let loyalty_bonus = (-divine_kingship_independence_reduction(world, rid)).max(0);
                for vh in vassal_holders {
                    crate::people::add_opinion_modifier(
                        world,
                        vh,
                        ruler_id,
                        "Divine Kingship".to_string(),
                        loyalty_bonus,
                        Some(4),
                    );
                }
            }
        }
    }
}

/// Papal / Head-of-Faith Agency:
/// 1. `Great Holy War` when a faith's Holy Site is held by a rival (non-syncretic) faith.
/// 2. `Truce of God` halting bleeding same-faith conquest wars between fellow believers.
fn step_papal_agency(world: &mut SimWorld) {
    let year = world.clock.year;
    if year < 18 {
        return;
    }

    struct PapalFaithSnap {
        id: FaithId,
        name: String,
        head: Option<PersonId>,
        holy_site: Option<TownId>,
        fervor: u8,
        is_militant: bool,
        is_tolerant: bool,
    }
    let faiths_snapshot: Vec<PapalFaithSnap> = world
        .faiths
        .iter()
        .map(|f| PapalFaithSnap {
            id: f.id,
            name: f.name.clone(),
            head: f.head_of_faith,
            holy_site: f.holy_site_town,
            fervor: f.fervor,
            is_militant: f.doctrines.contains(&Doctrine::WarriorClergy),
            is_tolerant: f.doctrines.contains(&Doctrine::TolerantSyncretism),
        })
        .collect();

    for snap in faiths_snapshot {
        let PapalFaithSnap {
            id: fid,
            name: fname,
            head: head_opt,
            holy_site: holy_site_opt,
            fervor,
            is_militant,
            is_tolerant,
        } = snap;
        let Some(hof_id) = head_opt else {
            continue;
        };
        if !world
            .person(hof_id)
            .is_some_and(|p| p.alive && !crate::people::is_imprisoned(world, hof_id))
        {
            continue;
        }

        // 1. Great Holy War: reclaim a Holy Site held by a rival (non-syncretic) faith!
        if !is_tolerant && (is_militant || fervor >= 72) && world.rng.chance_pct(18) {
            if let Some(hs_id) = holy_site_opt {
                if let Some(def_realm) = crate::titles::town_top_realm(world, hs_id) {
                    let def_faith = world
                        .title(def_realm)
                        .and_then(|ti| ti.holder)
                        .and_then(|h| world.person(h))
                        .and_then(|p| p.faith_id);
                    let rival_held = def_faith != Some(fid)
                        && !def_faith.is_some_and(|df| {
                            world.faith(fid).is_some_and(|f| f.syncretic_with.contains(&df))
                        });
                    let already_holy_war = world.active_wars.iter().any(|w| {
                        w.war_type == WarType::HolyWar && w.target_town == Some(hs_id)
                    });
                    if rival_held && !already_holy_war {
                        // Pick strongest faithful independent realm able to march on `hs_id`
                        let champion = world
                            .titles
                            .iter()
                            .filter(|ti| {
                                ti.dissolved_year.is_none()
                                    && ti.de_facto_liege.is_none()
                                    && ti.id != def_realm
                                    && ti.holder != world.inhabited_person
                                    && ti.holder.is_some_and(|h| {
                                        world.person(h).is_some_and(|p| p.alive && p.faith_id == Some(fid))
                                    })
                                    && !crate::war::is_realm_at_war(world, ti.id)
                                    && !crate::war::have_active_truce(world, ti.id, def_realm)
                            })
                            .filter_map(|ti| {
                                let cap = crate::titles::realm_capital_town(world, ti.id)?;
                                if !crate::diplomacy::can_towns_interact(world, cap, hs_id, true, false) {
                                    return None;
                                }
                                let power = world.town(cap).map(|t| t.residents.len()).unwrap_or(0);
                                Some((power, ti.id, cap))
                            })
                            .max_by_key(|&(pow, rid, _)| (pow, std::cmp::Reverse(rid.0)));

                        if let Some((_, champ_realm, champ_cap)) = champion {
                            if crate::war::declare_war(
                                world,
                                champ_realm,
                                def_realm,
                                WarType::HolyWar,
                                Some(hs_id),
                                None,
                            )
                            .is_ok()
                            {
                                // Conserved war-chest subsidy from church treasury -> champion capital
                                let coffers = world
                                    .economy_ledger
                                    .faith_treasuries
                                    .get(&fid)
                                    .copied()
                                    .unwrap_or(0);
                                let subsidy = if coffers >= 80 { 40 } else { 0 };
                                if subsidy > 0 {
                                    if let Some(bal) = world.economy_ledger.faith_treasuries.get_mut(&fid) {
                                        *bal = bal.saturating_sub(subsidy);
                                    }
                                    if let Some(ct) = world.town_mut(champ_cap) {
                                        ct.treasury = ct.treasury.saturating_add(subsidy);
                                    }
                                }
                                let hof_name = world.full_name(hof_id);
                                let hs_name = world.town(hs_id).map(|t| t.name.clone()).unwrap_or_default();
                                crate::chronicle::log_chronicle(
                                    world,
                                    ChronicleCategory::Faith,
                                    true,
                                    format!(
                                        "Great Holy War proclaimed by {} to reclaim {}!",
                                        hof_name, hs_name
                                    ),
                                    format!(
                                        "The Head of {} called faithful banners to liberate their sacred seat.",
                                        fname
                                    ),
                                    Some(hs_id),
                                    world.town(hs_id).map(|t| t.center),
                                    vec![hof_id],
                                    None,
                                );
                            }
                        }
                    }
                }
            }
        }

        // 2. Truce of God: halt bleeding same-faith conquest wars!
        if fervor >= 55 && world.rng.chance_pct(22) {
            let bleeding_war = world.active_wars.iter().find_map(|w| {
                if !matches!(w.war_type, WarType::Conquest | WarType::BorderRaid) {
                    return None;
                }
                if year < w.start_year.saturating_add(2) {
                    return None;
                }
                let atk = *w.attackers.first()?;
                let def = *w.defenders.first()?;
                let atk_holder = world.title(atk).and_then(|t| t.holder)?;
                let def_holder = world.title(def).and_then(|t| t.holder)?;
                if Some(atk_holder) == world.inhabited_person {
                    return None;
                }
                let same_faith = world.person(atk_holder).is_some_and(|p| p.faith_id == Some(fid))
                    && world.person(def_holder).is_some_and(|p| p.faith_id == Some(fid));
                if same_faith {
                    Some((w.id, atk, def, w.target_town))
                } else {
                    None
                }
            });

            if let Some((wid, atk_realm, def_realm, target_t)) = bleeding_war {
                crate::war::end_war(world, wid, WarOutcome::WhitePeace);
                crate::war::seal_truce(
                    world,
                    atk_realm,
                    def_realm,
                    6,
                    "Truce of God".to_string(),
                );
                let hof_name = world.full_name(hof_id);
                let aname = world
                    .title(atk_realm)
                    .map(|t| t.name.clone())
                    .unwrap_or_default();
                let dname = world
                    .title(def_realm)
                    .map(|t| t.name.clone())
                    .unwrap_or_default();
                crate::chronicle::log_chronicle(
                    world,
                    ChronicleCategory::Faith,
                    true,
                    format!(
                        "Truce of God: {} halted bloodshed between {} and {}",
                        hof_name, aname, dname
                    ),
                    format!(
                        "The Head of {} enforced a 6-year Truce of God to stop brother-against-brother slaughter.",
                        fname
                    ),
                    target_t,
                    target_t.and_then(|t| world.town(t).map(|tw| tw.center)),
                    vec![hof_id],
                    None,
                );
            }
        }
    }
}

/// Active Church Economy: faithful towns pay conserved tithes into their Faith Treasury,
/// and churches spend that gold according to their Doctrines (Plague Infirmaries, Holy Orders,
/// Monastic Abbeys/Libraries, and Political Influence / Excommunications).
fn step_church_economy_and_active_faiths(world: &mut SimWorld) {
    let faith_ids: Vec<FaithId> = world.faiths.iter().map(|f| f.id).collect();
    if faith_ids.is_empty() {
        return;
    }

    // 0. Protect MonasticShrine settlements from reverting into generic towns when clergy are
    //    present or their faith doctrine supports monasticism.
    protect_monastic_shrine_settlements(world);

    // 1. Collect conserved seasonal tithes from solvent faithful towns
    let living_towns: Vec<(TownId, FaithId, u32, bool)> = world
        .towns
        .iter()
        .filter_map(|t| {
            if !t.alive || t.under_siege.is_some() {
                return None;
            }
            let fid = t.faith_id?;
            let has_temple = t.buildings.iter().any(|bid| {
                world
                    .buildings
                    .get(bid.index())
                    .is_some_and(|b| b.kind == BuildingKind::Temple)
            });
            Some((t.id, fid, t.treasury, has_temple))
        })
        .collect();

    for (tid, fid, treas, has_temple) in &living_towns {
        if *treas < 45 {
            continue;
        }
        let Some(doctrines) = world.faith(*fid).map(|f| f.doctrines.clone()) else {
            continue;
        };
        let mut tithe: u32 = if *has_temple { 6 } else { 3 };
        if doctrines.contains(&Doctrine::TitheWealth) {
            tithe = (tithe * 165).div_ceil(100);
        }
        let is_theocracy = crate::titles::town_top_realm(world, *tid)
            .and_then(|r| world.title(r))
            .is_some_and(|t| t.government == crate::types::GovernmentForm::Theocracy);
        if is_theocracy {
            // Avoid integer truncation (`(3 * 125) / 100 == 3`): always award real theocratic tithe boost!
            tithe = (tithe * 125).div_ceil(100);
        }
        if doctrines.contains(&Doctrine::AsceticVows) {
            tithe = (tithe / 2).max(1);
        }
        let paid = tithe.min(treas.saturating_sub(30) / 4);
        if paid > 0 {
            if let Some(t) = world.town_mut(*tid) {
                t.treasury -= paid;
            }
            let entry = world.economy_ledger.faith_treasuries.entry(*fid).or_insert(0);
            *entry = (*entry).saturating_add(paid);
        }
    }

    // 2. Active Church Spending (100% conserved — zero passive 4,000g hoarding!):
    //    clergy stipends, shrine/temple maintenance, plague infirmaries, Holy Orders,
    //    MonasticShrine support/founding, and surplus alms!
    for fid in faith_ids {
        let Some((fname, doctrines, head_opt, holy_site_opt, fervor)) = world.faith(fid).map(|f| {
            (
                f.name.clone(),
                f.doctrines.clone(),
                f.head_of_faith,
                f.holy_site_town,
                f.fervor,
            )
        }) else {
            continue;
        };
        let mut church_gold = world
            .economy_ledger
            .faith_treasuries
            .get(&fid)
            .copied()
            .unwrap_or(0);
        if church_gold < 12 {
            continue;
        }

        let faithful_towns: Vec<TownId> = world
            .towns
            .iter()
            .filter(|t| t.alive && t.faith_id == Some(fid))
            .map(|t| t.id)
            .collect();
        if faithful_towns.is_empty() {
            continue;
        }

        // Conserved payout helper: pays `budget` to matching living recipients in `town_id`
        // (remainder flows to `town_id.treasury` so 100% of church coin is conserved!).
        let disburse_to_town_folk = |world: &mut SimWorld,
                                     town_id: TownId,
                                     mut budget: u32,
                                     prefer_roles: &[crate::types::CraftKind]| {
            if budget == 0 {
                return;
            }
            let targets: Vec<PersonId> = world
                .town(town_id)
                .map(|t| {
                    t.residents
                        .iter()
                        .copied()
                        .filter(|&pid| {
                            world.person(pid).is_some_and(|p| {
                                p.alive
                                    && (matches!(p.role, SocialRole::Clergy { .. })
                                        || matches!(p.role, SocialRole::Burgher { craft, .. } if prefer_roles.contains(&craft)))
                            })
                        })
                        .take(4)
                        .collect()
                })
                .unwrap_or_default();
            if !targets.is_empty() {
                let share = (budget / targets.len() as u32).max(1);
                for pid in targets {
                    let pay = share.min(budget);
                    if pay == 0 {
                        break;
                    }
                    if let Some(p) = world.person_mut(pid) {
                        p.wealth = p.wealth.saturating_add(pay);
                        budget -= pay;
                    }
                }
            }
            if budget > 0 {
                if let Some(t) = world.town_mut(town_id) {
                    t.treasury = t.treasury.saturating_add(budget);
                }
            }
        };

        // Recurring Channel 1: Active Clergy Stipends & Head of Faith Upkeep (100% conserved)
        if church_gold >= 16 {
            let clergy_recipients: Vec<PersonId> = faithful_towns
                .iter()
                .flat_map(|&tid| {
                    world
                        .town(tid)
                        .map(|t| t.residents.clone())
                        .unwrap_or_default()
                })
                .filter(|&pid| {
                    world.person(pid).is_some_and(|p| {
                        p.alive && matches!(p.role, SocialRole::Clergy { faith, .. } if faith == fid)
                    })
                })
                .take(16)
                .collect();
            if !clergy_recipients.is_empty() {
                let per_clergy: u32 = if church_gold >= 240 {
                    6
                } else if church_gold >= 100 {
                    4
                } else {
                    2
                };
                let max_budget = (church_gold / 4).max(per_clergy).min(church_gold);
                let mut total_paid = 0u32;
                for cpid in clergy_recipients {
                    let pay = per_clergy.min(max_budget.saturating_sub(total_paid));
                    if pay == 0 {
                        break;
                    }
                    if let Some(p) = world.person_mut(cpid) {
                        p.wealth = p.wealth.saturating_add(pay);
                        total_paid += pay;
                    }
                }
                if total_paid > 0 {
                    if let Some(bal) = world.economy_ledger.faith_treasuries.get_mut(&fid) {
                        *bal = bal.saturating_sub(total_paid);
                        church_gold = *bal;
                    }
                    world.economy_ledger.faith_last_spend.insert(
                        fid,
                        format!("Paid seasonal clergy stipends ({}g)", total_paid),
                    );
                }
            }
        }

        // Recurring Channel 2: Shrine, Temple & MonasticShrine Maintenance (100% conserved)
        if church_gold >= 30 {
            let shrine_town = faithful_towns
                .iter()
                .copied()
                .find(|&tid| {
                    world.town(tid).is_some_and(|t| {
                        t.founding_origin == crate::types::FoundingOrigin::MonasticShrine
                            || Some(tid) == holy_site_opt
                    })
                })
                .or_else(|| {
                    faithful_towns.iter().copied().find(|&tid| {
                        world.town(tid).is_some_and(|t| {
                            t.buildings.iter().any(|bid| {
                                world
                                    .buildings
                                    .get(bid.index())
                                    .is_some_and(|b| b.kind == BuildingKind::Temple)
                            })
                        })
                    })
                })
                .unwrap_or(faithful_towns[0]);
            let maint_budget = if church_gold >= 250 {
                36u32
            } else if church_gold >= 100 {
                18u32
            } else {
                10u32
            }
            .min(church_gold / 3);
            if maint_budget >= 6 {
                if let Some(bal) = world.economy_ledger.faith_treasuries.get_mut(&fid) {
                    *bal = bal.saturating_sub(maint_budget);
                    church_gold = *bal;
                }
                let to_town = maint_budget / 2;
                let to_folk = maint_budget.saturating_sub(to_town);
                let sname = world
                    .town(shrine_town)
                    .map(|t| t.name.clone())
                    .unwrap_or_default();
                if let Some(t) = world.town_mut(shrine_town) {
                    t.treasury = t.treasury.saturating_add(to_town);
                    t.unrest = t.unrest.saturating_sub(2);
                }
                disburse_to_town_folk(
                    world,
                    shrine_town,
                    to_folk,
                    &[
                        crate::types::CraftKind::MasonBuilder,
                        crate::types::CraftKind::Scholar,
                    ],
                );
                let has_temple = world.town(shrine_town).is_some_and(|t| {
                    t.buildings.iter().any(|bid| {
                        world
                            .buildings
                            .get(bid.index())
                            .is_some_and(|b| b.kind == BuildingKind::Temple)
                    })
                });
                if !has_temple {
                    let _ = crate::buildings::queue_scaffold(
                        world,
                        shrine_town,
                        BuildingKind::Temple,
                        1,
                        None,
                    );
                }
                world.economy_ledger.faith_last_spend.insert(
                    fid,
                    format!("Maintained shrines & temples in {} ({}g)", sname, maint_budget),
                );
            }
        }

        // Action A: Church Plague Infirmary (35g strictly conserved: 15g town + 20g healers/clergy)
        let plagued_town = faithful_towns
            .iter()
            .copied()
            .find(|&tid| world.town(tid).is_some_and(|t| t.plague_severity >= 10));
        if let Some(pt) = plagued_town {
            if church_gold >= 35 {
                if let Some(bal) = world.economy_ledger.faith_treasuries.get_mut(&fid) {
                    *bal = bal.saturating_sub(35);
                    church_gold = *bal;
                }
                let res_list = world
                    .town(pt)
                    .map(|t| t.residents.clone())
                    .unwrap_or_default();
                let (pt_name, pt_center) = world
                    .town(pt)
                    .map(|t| (t.name.clone(), t.center))
                    .unwrap_or_default();
                if let Some(t) = world.town_mut(pt) {
                    t.plague_severity = t.plague_severity.saturating_sub(20);
                    t.unrest = t.unrest.saturating_sub(6);
                    t.treasury = t.treasury.saturating_add(15);
                }
                disburse_to_town_folk(world, pt, 20, &[crate::types::CraftKind::Apothecary]);
                for pid in res_list.into_iter().take(12) {
                    if let Some(p) = world.person_mut(pid) {
                        if p.alive {
                            p.health = p.health.saturating_add(14).min(100);
                        }
                    }
                }
                let _ = crate::buildings::queue_scaffold(world, pt, BuildingKind::Apothecary, 1, None);
                world.economy_ledger.faith_last_spend.insert(
                    fid,
                    format!("Funded plague infirmary in {} (35g)", pt_name),
                );
                crate::chronicle::log_chronicle(
                    world,
                    ChronicleCategory::Faith,
                    false,
                    format!("{} opened a plague infirmary in {}", fname, pt_name),
                    "Church tithes paid local apothecaries, clergy, and town infirmary stores.".to_string(),
                    Some(pt),
                    Some(pt_center),
                    head_opt.into_iter().collect(),
                    None,
                );
            }
        }

        // Action B: Unified Holy Order Management (STRICTLY 1 order per faith; actively recruit
        // 4–8 living zealous/martial knights with 100% conserved upkeep from church chest/commandery!)
        if let Some(oi) = world.orders.iter().position(|o| o.faith_id == fid) {
            // 1. Prune dead or apostate members & ensure living Grandmaster
            let cur_members: Vec<PersonId> = world.orders[oi].members.iter().copied().collect();
            let mut living_members: BTreeSet<PersonId> = cur_members
                .into_iter()
                .filter(|&pid| {
                    world
                        .person(pid)
                        .is_some_and(|p| p.alive && p.faith_id == Some(fid))
                })
                .collect();

            // 2. Actively recruit living zealous/martial knights up to 4–8 members!
            let target_members = if church_gold >= 160 || world.orders[oi].treasury >= 80 {
                8usize
            } else {
                6usize
            };
            if living_members.len() < target_members {
                let already_in_any_order: BTreeSet<PersonId> = world
                    .orders
                    .iter()
                    .flat_map(|o| o.members.iter().copied())
                    .collect();
                let mut candidates: Vec<(i32, PersonId)> = faithful_towns
                    .iter()
                    .flat_map(|&tid| {
                        world
                            .town(tid)
                            .map(|t| t.residents.clone())
                            .unwrap_or_default()
                    })
                    .filter(|&pid| {
                        Some(pid) != world.inhabited_person
                            && !living_members.contains(&pid)
                            && !already_in_any_order.contains(&pid)
                            && !crate::titles::is_sitting_ruler(world, pid)
                            && !crate::people::is_imprisoned(world, pid)
                            && world.person(pid).is_some_and(|p| {
                                p.alive && p.age >= 18 && p.age <= 55 && p.faith_id == Some(fid)
                            })
                    })
                    .map(|pid| {
                        let p = world.person(pid).unwrap();
                        let score = (p.skills.combat as i32) * 2
                            + p.mind.zealous_vs_cynical as i32
                            + p.mind.brave_vs_cautious as i32;
                        (score, pid)
                    })
                    .collect();
                candidates.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
                for (_, cid) in candidates {
                    if living_members.len() >= target_members {
                        break;
                    }
                    living_members.insert(cid);
                }
            }

            let gm_alive = world.orders[oi]
                .grandmaster
                .is_some_and(|g| living_members.contains(&g));
            if !gm_alive {
                world.orders[oi].grandmaster = living_members.iter().next().copied();
            }
            world.orders[oi].members = living_members.clone();
            let member_count = living_members.len() as u16;
            if world.orders[oi].troops < member_count.saturating_mul(5) {
                world.orders[oi].troops = member_count.saturating_mul(5).min(120);
            }

            // 3. Conserved seasonal member upkeep from order chest / church chest / commandery
            let ctown = world.orders[oi].commandery_town;
            let needed_upkeep = (living_members.len() as u32).saturating_mul(2);
            if needed_upkeep > 0 && world.orders[oi].treasury < needed_upkeep {
                let shortfall = needed_upkeep.saturating_sub(world.orders[oi].treasury);
                let from_church = shortfall.min(church_gold);
                if from_church > 0 {
                    if let Some(bal) = world.economy_ledger.faith_treasuries.get_mut(&fid) {
                        *bal = bal.saturating_sub(from_church);
                        church_gold = *bal;
                    }
                    world.orders[oi].treasury = world.orders[oi].treasury.saturating_add(from_church);
                }
                let rem_short = needed_upkeep.saturating_sub(world.orders[oi].treasury);
                if rem_short > 0 {
                    let from_cmd = world
                        .town(ctown)
                        .map(|t| t.treasury.saturating_sub(60).min(rem_short))
                        .unwrap_or(0);
                    if from_cmd > 0 {
                        if let Some(t) = world.town_mut(ctown) {
                            t.treasury -= from_cmd;
                        }
                        world.orders[oi].treasury = world.orders[oi].treasury.saturating_add(from_cmd);
                    }
                }
            }
            let mut paid_upkeep = 0u32;
            let avail = world.orders[oi].treasury;
            for &mpid in &living_members {
                let pay = 2u32.min(avail.saturating_sub(paid_upkeep));
                if pay == 0 {
                    break;
                }
                if let Some(p) = world.person_mut(mpid) {
                    p.wealth = p.wealth.saturating_add(pay);
                    paid_upkeep += pay;
                }
            }
            world.orders[oi].treasury = world.orders[oi].treasury.saturating_sub(paid_upkeep);

            // 4. Optional reinforcement from abundant church coffers (100% conserved)
            if (doctrines.contains(&Doctrine::WarriorClergy) || fervor >= 65 || church_gold >= 220)
                && church_gold >= 110
                && world.orders[oi].troops < 80
                && world.rng.chance_pct(if church_gold >= 260 { 55 } else { 30 })
            {
                if let Some(bal) = world.economy_ledger.faith_treasuries.get_mut(&fid) {
                    *bal = bal.saturating_sub(70);
                    church_gold = *bal;
                }
                let oname = world.orders[oi].name.clone();
                world.orders[oi].treasury = world.orders[oi].treasury.saturating_add(50);
                world.orders[oi].troops = world.orders[oi].troops.saturating_add(10).min(120);
                disburse_to_town_folk(world, ctown, 20, &[crate::types::CraftKind::Blacksmith]);
                world.economy_ledger.faith_last_spend.insert(
                    fid,
                    format!("Reinforced {} (+10 knights, 70g)", oname),
                );
                crate::chronicle::log_chronicle(
                    world,
                    ChronicleCategory::Faith,
                    false,
                    format!("{} reinforced {}", fname, oname),
                    "Church treasury funded the order's chest and paid local smiths for arms and tack.".to_string(),
                    Some(ctown),
                    world.town(ctown).map(|t| t.center),
                    head_opt.into_iter().collect(),
                    None,
                );
            }
        } else if (doctrines.contains(&Doctrine::WarriorClergy)
            || fervor >= 65
            || church_gold >= 220)
            && church_gold >= 110
            && world.rng.chance_pct(if church_gold >= 260 { 55 } else { 30 })
        {
            // Strictly 1 Holy Order per faith: only create if NONE exists for `fid`!
            let seat = holy_site_opt
                .filter(|&tid| world.town(tid).is_some_and(|t| t.alive))
                .unwrap_or(faithful_towns[0]);
            let already_in_any_order: BTreeSet<PersonId> = world
                .orders
                .iter()
                .flat_map(|o| o.members.iter().copied())
                .collect();
            let mut ranked_recruits: Vec<(i32, PersonId)> = faithful_towns
                .iter()
                .flat_map(|&tid| {
                    world
                        .town(tid)
                        .map(|t| t.residents.clone())
                        .unwrap_or_default()
                })
                .filter(|&pid| {
                    Some(pid) != world.inhabited_person
                        && !already_in_any_order.contains(&pid)
                        && !crate::titles::is_sitting_ruler(world, pid)
                        && !crate::people::is_imprisoned(world, pid)
                        && world.person(pid).is_some_and(|p| {
                            p.alive && p.age >= 18 && p.age <= 55 && p.faith_id == Some(fid)
                        })
                })
                .map(|pid| {
                    let p = world.person(pid).unwrap();
                    let score = (p.skills.combat as i32) * 2
                        + p.mind.zealous_vs_cynical as i32
                        + p.mind.brave_vs_cautious as i32;
                    (score, pid)
                })
                .collect();
            ranked_recruits.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
            let recruits: Vec<PersonId> = ranked_recruits
                .into_iter()
                .take(6)
                .map(|(_, pid)| pid)
                .collect();
            if recruits.len() >= 4 {
                if let Some(bal) = world.economy_ledger.faith_treasuries.get_mut(&fid) {
                    *bal = bal.saturating_sub(90);
                    church_gold = *bal;
                }
                let oid = crate::id::OrderId(world.orders.len() as u32);
                let kind = if doctrines.contains(&Doctrine::WarriorClergy) {
                    crate::types::OrderKind::HolyKnights
                } else {
                    crate::types::OrderKind::MonasticScholars
                };
                let seat_name = world.town(seat).map(|t| t.name.clone()).unwrap_or_default();
                let order_name = if kind == crate::types::OrderKind::HolyKnights {
                    format!("Knights of {}", seat_name)
                } else {
                    format!("Abbey Scholars of {}", seat_name)
                };
                let gm = recruits[0];
                // 60g -> order treasury, 15g -> recruit stipends, 15g -> seat town treasury (90g conserved!)
                let mut stip_rem = 15u32;
                let per_rec = (15 / recruits.len() as u32).max(1);
                for &rid in &recruits {
                    let pay = per_rec.min(stip_rem);
                    if let Some(p) = world.person_mut(rid) {
                        p.wealth = p.wealth.saturating_add(pay);
                        stip_rem -= pay;
                    }
                }
                if let Some(st) = world.town_mut(seat) {
                    st.treasury = st.treasury.saturating_add(15 + stip_rem);
                }
                let member_set: BTreeSet<PersonId> = recruits.into_iter().collect();
                let troops = (member_set.len() as u16 * 5).max(if kind == crate::types::OrderKind::HolyKnights { 20 } else { 10 });
                world.orders.push(crate::types::HolyOrder {
                    id: oid,
                    name: order_name.clone(),
                    kind,
                    faith_id: fid,
                    grandmaster: Some(gm),
                    commandery_town: seat,
                    members: member_set,
                    troops,
                    treasury: 60,
                });
                world.economy_ledger.faith_last_spend.insert(
                    fid,
                    format!("Founded {} in {} (90g)", order_name, seat_name),
                );
                crate::chronicle::log_chronicle(
                    world,
                    ChronicleCategory::Faith,
                    true,
                    format!("{} chartered the {} in {}", fname, order_name, seat_name),
                    "Accumulated tithes endowed a permanent religious order and paid charter fees.".to_string(),
                    Some(seat),
                    world.town(seat).map(|t| t.center),
                    vec![gm],
                    None,
                );
            }
        }

        // Action C: Monastic Libraries, Shrines & Abbeys (65g conserved: 40g town + 25g masons/scholars/clergy)
        if (doctrines.contains(&Doctrine::MonasticScholars)
            || doctrines.contains(&Doctrine::AsceticVows)
            || doctrines.contains(&Doctrine::SacredHospitality)
            || church_gold >= 160)
            && church_gold >= 75
            && world.rng.chance_pct(if church_gold >= 220 { 65 } else { 40 })
        {
            let target_t = faithful_towns
                .iter()
                .copied()
                .find(|&tid| {
                    world.town(tid).is_some_and(|t| {
                        t.under_siege.is_none()
                            && (!t.buildings.iter().any(|bid| {
                                world
                                    .buildings
                                    .get(bid.index())
                                    .is_some_and(|b| b.kind == BuildingKind::Temple)
                            }) || (t.known_techs.contains(&crate::types::TechId::Writing)
                                && !t.buildings.iter().any(|bid| {
                                    world
                                        .buildings
                                        .get(bid.index())
                                        .is_some_and(|b| b.kind == BuildingKind::Library)
                                })))
                    })
                })
                .unwrap_or(faithful_towns[0]);
            if let Some(bal) = world.economy_ledger.faith_treasuries.get_mut(&fid) {
                *bal = bal.saturating_sub(65);
                church_gold = *bal;
            }
            let (tname, tcenter) = world
                .town(target_t)
                .map(|t| (t.name.clone(), t.center))
                .unwrap_or_default();
            if let Some(t) = world.town_mut(target_t) {
                t.treasury = t.treasury.saturating_add(40);
                t.development = t.development.saturating_add(2);
                let focus = t.active_research_focus.unwrap_or(crate::types::TechId::Writing);
                if focus.era() <= t.era && !t.known_techs.contains(&focus) {
                    let e = t.tech_progress.entry(focus).or_insert(0);
                    *e = (*e).saturating_add(120).min(focus.cost());
                }
            }
            disburse_to_town_folk(
                world,
                target_t,
                25,
                &[
                    crate::types::CraftKind::MasonBuilder,
                    crate::types::CraftKind::Scholar,
                ],
            );
            let built_lib = crate::buildings::queue_scaffold(world, target_t, BuildingKind::Library, 1, None).is_ok();
            if !built_lib {
                let _ = crate::buildings::queue_scaffold(world, target_t, BuildingKind::Temple, 1, None);
            }
            world.economy_ledger.faith_last_spend.insert(
                fid,
                format!("Endowed monastic abbey & lore in {} (65g)", tname),
            );
            crate::chronicle::log_chronicle(
                world,
                ChronicleCategory::Faith,
                false,
                format!("{} endowed a monastic abbey and scriptorium in {}", fname, tname),
                "Church funds paid local masons, scribes, and civic builders.".to_string(),
                Some(target_t),
                Some(tcenter),
                head_opt.into_iter().collect(),
                None,
            );
        }

        // Action C2: Found / Sponsor a MonasticShrine Frontier Expedition when Church has abundant surplus
        if church_gold >= 160 && world.clock.year >= 15 {
            let existing_shrines = faithful_towns
                .iter()
                .filter(|&&tid| {
                    world
                        .town(tid)
                        .is_some_and(|t| t.founding_origin == crate::types::FoundingOrigin::MonasticShrine)
                })
                .count();
            if existing_shrines < 2 && world.rng.chance_pct(35) {
                let sponsor_town = holy_site_opt
                    .filter(|&tid| world.town(tid).is_some_and(|t| t.alive && t.residents.len() >= 14))
                    .or_else(|| {
                        faithful_towns.iter().copied().find(|&tid| {
                            world.town(tid).is_some_and(|t| t.alive && t.residents.len() >= 14)
                        })
                    });
                if let Some(st_id) = sponsor_town {
                    let charted = world.town(st_id).and_then(|t| {
                        t.charted_inland_sites.iter().copied().find(|&(sx, sy, _)| {
                            let min_sp = world
                                .rules
                                .map_size
                                .min_town_spacing()
                                .max(crate::types::MIN_TOWN_SPACING);
                            world
                                .towns
                                .iter()
                                .all(|ot| !ot.alive || crate::travel::chebyshev_dist(ot.center, (sx, sy)) >= min_sp)
                        })
                    });
                    if let Some((sx, sy, _)) = charted {
                        let pilgrims: Vec<PersonId> = world
                            .town(st_id)
                            .map(|t| {
                                t.residents
                                    .iter()
                                    .copied()
                                    .filter(|&pid| {
                                        Some(pid) != world.inhabited_person
                                            && !crate::titles::is_sitting_ruler(world, pid)
                                            && world.person(pid).is_some_and(|p| {
                                                p.alive
                                                    && (18..=50).contains(&p.age)
                                                    && p.faith_id == Some(fid)
                                                    && matches!(p.activity, ActivityMode::InTown { .. })
                                            })
                                    })
                                    .take(4)
                                    .collect()
                            })
                            .unwrap_or_default();
                        if pilgrims.len() >= 3 {
                            let mut dispatched = 0usize;
                            for &mid in &pilgrims {
                                if crate::travel::start_field_mission(
                                    world,
                                    mid,
                                    crate::types::FieldMissionKind::SettlerExpedition,
                                    st_id,
                                    (sx, sy),
                                    head_opt,
                                ) {
                                    dispatched += 1;
                                }
                            }
                            if dispatched > 0 {
                                if let Some(tw) = world.town_mut(st_id) {
                                    if let Some(slot) = tw
                                        .charted_inland_sites
                                        .iter_mut()
                                        .find(|(cx, cy, _)| *cx == sx && *cy == sy)
                                    {
                                        slot.2 = crate::types::FoundingOrigin::MonasticShrine;
                                    }
                                    tw.treasury = tw.treasury.saturating_add(50);
                                }
                                if let Some(bal) = world.economy_ledger.faith_treasuries.get_mut(&fid) {
                                    *bal = bal.saturating_sub(50);
                                    church_gold = *bal;
                                }
                                world.economy_ledger.faith_last_spend.insert(
                                    fid,
                                    format!("Chartered Monastic Shrine expedition ({}g)", 50),
                                );
                            }
                        }
                    }
                }
            }
        }

        // Action D: Political Influence & Excommunication (55g conserved: opposition nobles/clergy + Head of Faith + Holy Site!)
        if (doctrines.contains(&Doctrine::DivineKingship) || doctrines.contains(&Doctrine::TitheWealth))
            && church_gold >= 95
            && world.rng.chance_pct(25)
        {
            let sinful_ruler = world.titles.iter().find_map(|ti| {
                if ti.dissolved_year.is_some() || ti.de_facto_liege.is_some() {
                    return None;
                }
                let h = ti.holder?;
                let p = world.person(h)?;
                if p.alive
                    && p.faith_id == Some(fid)
                    && Some(h) != head_opt
                    && (faith_virtue_sin_score(world, fid, h) <= -14
                        || p.mind.compassionate_vs_cruel < -25
                        || p.mind.zealous_vs_cynical < -30)
                {
                    Some((ti.id, h, ti.capital_town))
                } else {
                    None
                }
            });
            if let Some((rid, holder, cap_opt)) = sinful_ruler {
                if let Some(bal) = world.economy_ledger.faith_treasuries.get_mut(&fid) {
                    *bal = bal.saturating_sub(55);
                    church_gold = *bal;
                }
                let mut rem = 55u32;
                // 25g funds opposition nobles/clergy inside the denounced ruler's capital!
                if let Some(cap_id) = cap_opt {
                    let backers: Vec<PersonId> = world
                        .town(cap_id)
                        .map(|t| {
                            t.residents
                                .iter()
                                .copied()
                                .filter(|&pid| {
                                    pid != holder
                                        && world.person(pid).is_some_and(|p| {
                                            p.alive
                                                && p.age >= 16
                                                && matches!(
                                                    p.role,
                                                    SocialRole::Clergy { .. }
                                                        | SocialRole::LandedNoble { .. }
                                                        | SocialRole::ImpoverishedGentry { .. }
                                                )
                                        })
                                })
                                .take(3)
                                .collect()
                        })
                        .unwrap_or_default();
                    if !backers.is_empty() {
                        let pay_pool = 25u32.min(rem);
                        let per = (pay_pool / backers.len() as u32).max(1);
                        let mut left = pay_pool;
                        for bpid in backers {
                            let give = per.min(left);
                            if let Some(bp) = world.person_mut(bpid) {
                                bp.wealth = bp.wealth.saturating_add(give);
                                left -= give;
                                rem -= give;
                            }
                        }
                    }
                }
                // 15g goes to the Head of Faith's court purse
                if let Some(hof) = head_opt {
                    if let Some(hp) = world.person_mut(hof) {
                        if hp.alive {
                            let give = 15u32.min(rem);
                            hp.wealth = hp.wealth.saturating_add(give);
                            rem -= give;
                        }
                    }
                }
                // Remaining gold flows to the Faith's Holy Site (or first faithful town) treasury!
                let seat = holy_site_opt
                    .filter(|&tid| world.town(tid).is_some_and(|t| t.alive))
                    .unwrap_or(faithful_towns[0]);
                if rem > 0 {
                    if let Some(st) = world.town_mut(seat) {
                        st.treasury = st.treasury.saturating_add(rem);
                    }
                }

                if let Some(ti) = world.title_mut(rid) {
                    ti.legitimacy = ti.legitimacy.saturating_sub(14);
                }
                let hname = world.full_name(holder);
                if let Some(hof) = head_opt {
                    crate::people::add_opinion_modifier(
                        world,
                        hof,
                        holder,
                        "Excommunicated".to_string(),
                        -40,
                        Some(12),
                    );
                }
                world.economy_ledger.faith_last_spend.insert(
                    fid,
                    format!("Excommunicated {} (55g)", hname),
                );
                crate::chronicle::log_chronicle(
                    world,
                    ChronicleCategory::Faith,
                    true,
                    format!("{} excommunicated {}!", fname, hname),
                    "Church stipends rallied rival nobles and clergy to denounce a cruel or cynical sovereign.".to_string(),
                    cap_opt,
                    cap_opt.and_then(|c| world.town(c).map(|t| t.center)),
                    vec![holder],
                    None,
                );
            }
        }

        // Action E: Surplus Charitable Alms & Civic Poor Relief (prevents passive gold hoarding!)
        if church_gold >= 260 {
            let surplus_spend = ((church_gold - 180) / 3).max(40).min(church_gold);
            if let Some(bal) = world.economy_ledger.faith_treasuries.get_mut(&fid) {
                *bal = bal.saturating_sub(surplus_spend);
            }
            let per_town = (surplus_spend / faithful_towns.len() as u32).max(1);
            let mut rem = surplus_spend;
            for &tid in &faithful_towns {
                let share = per_town.min(rem);
                if share == 0 {
                    break;
                }
                rem -= share;
                let civic_cut = share / 2;
                let alms_cut = share.saturating_sub(civic_cut);
                if let Some(t) = world.town_mut(tid) {
                    t.treasury = t.treasury.saturating_add(civic_cut);
                    t.unrest = t.unrest.saturating_sub(3);
                }
                disburse_to_town_folk(
                    world,
                    tid,
                    alms_cut,
                    &[
                        crate::types::CraftKind::Apothecary,
                        crate::types::CraftKind::Scholar,
                    ],
                );
            }
            if rem > 0 {
                if let Some(t) = world.town_mut(faithful_towns[0]) {
                    t.treasury = t.treasury.saturating_add(rem);
                }
            }
            world.economy_ledger.faith_last_spend.insert(
                fid,
                format!("Distributed charitable alms & shrine grants ({}g)", surplus_spend),
            );
        }
    }

    // 3. Dispatch real walking AI pilgrims from faithful towns to Holy Sites & Monastic Shrines!
    if world.clock.season != crate::types::Season::Winter {
        dispatch_seasonal_pilgrims(world);
    }
}

/// Protects `FoundingOrigin::MonasticShrine` settlements from reverting into generic towns
/// whenever clergy are present or their faith doctrine supports monasticism.
fn protect_monastic_shrine_settlements(world: &mut SimWorld) {
    let year = world.clock.year;
    let shrine_towns: Vec<(TownId, Option<FaithId>, crate::id::TitleId, crate::types::WayOfLife)> =
        world
            .towns
            .iter()
            .filter(|t| {
                t.alive && t.founding_origin == crate::types::FoundingOrigin::MonasticShrine
            })
            .map(|t| (t.id, t.faith_id, t.barony_title, t.way_of_life))
            .collect();

    for (tid, faith_opt, barony_id, cur_way) in shrine_towns {
        let Some(fid) = faith_opt else {
            continue;
        };
        let doctrine_supports = world.faith(fid).is_some_and(|f| {
            f.doctrines.contains(&Doctrine::MonasticScholars)
                || f.doctrines.contains(&Doctrine::AsceticVows)
                || f.doctrines.contains(&Doctrine::SacredHospitality)
                || f.doctrines.contains(&Doctrine::DivineKingship)
                || f.holy_site_town == Some(tid)
        });
        let clergy_cnt = world
            .town(tid)
            .map(|t| {
                t.residents
                    .iter()
                    .filter(|&&pid| {
                        world.person(pid).is_some_and(|p| {
                            p.alive && matches!(p.role, SocialRole::Clergy { .. })
                        })
                    })
                    .count()
            })
            .unwrap_or(0);

        // If a MonasticShrine has a living monastic faith but 0 clergy (e.g. after plague), ordain a devout monk
        let has_clergy = if clergy_cnt > 0 {
            true
        } else if doctrine_supports {
            let novice = world.town(tid).and_then(|t| {
                t.residents
                    .iter()
                    .copied()
                    .find(|&pid| {
                        Some(pid) != world.inhabited_person
                            && !crate::titles::is_sitting_ruler(world, pid)
                            && world.person(pid).is_some_and(|p| {
                                p.alive
                                    && p.age >= 18
                                    && !p.occupation_locked
                                    && !crate::people::is_imprisoned(world, pid)
                            })
                    })
            });
            if let Some(npid) = novice {
                crate::people::promote_to_ruler_or_noble(
                    world,
                    npid,
                    SocialRole::Clergy {
                        faith: fid,
                        is_head: false,
                    },
                );
                if let Some(p) = world.person_mut(npid) {
                    p.faith_id = Some(fid);
                }
                true
            } else {
                false
            }
        } else {
            false
        };

        if !has_clergy && !doctrine_supports {
            continue;
        }

        // Preserve monastic identity: reinforce clergy power bloc & protect SacredCity / Theocracy!
        if let Some(tw) = world.town_mut(tid) {
            if tw.power_blocs.clergy < 52 {
                tw.power_blocs.clergy = 52;
                tw.power_blocs.normalize();
            }
            if year >= 20 && cur_way != crate::types::WayOfLife::SacredCity {
                tw.way_of_life = crate::types::WayOfLife::SacredCity;
                tw.way_of_life_adopted_year.get_or_insert(year);
            }
            tw.bloc_dominance_years = 0;
        }
        let is_indep_ai = world.title(barony_id).is_some_and(|bt| {
            bt.dissolved_year.is_none()
                && bt.de_facto_liege.is_none()
                && bt.holder != world.inhabited_person
        });
        if is_indep_ai {
            if let Some(bt) = world.title_mut(barony_id) {
                bt.government = crate::types::GovernmentForm::Theocracy;
            }
        }
    }
}

/// Organically dispatches real walking pilgrims (`FieldMissionKind::Pilgrimage`) from faithful
/// settlements to known same-landmass Holy Sites and Monastic Shrines.
fn dispatch_seasonal_pilgrims(world: &mut SimWorld) {
    let mut active_pilgrim_origins: BTreeSet<TownId> = BTreeSet::new();
    let p_start = world.first_alive_person.min(world.people.len());
    for p in &world.people[p_start..] {
        if p.alive {
            if let ActivityMode::InFieldMission { mission } = &p.activity {
                if matches!(mission.kind, crate::types::FieldMissionKind::Pilgrimage(_)) {
                    active_pilgrim_origins.insert(mission.origin_town);
                }
            }
        }
    }
    if active_pilgrim_origins.len() >= 4 {
        return;
    }

    let town_ids: Vec<TownId> = world
        .towns
        .iter()
        .filter(|t| {
            t.alive
                && t.faith_id.is_some()
                && t.under_siege.is_none()
                && !t.gates_quarantined
                && t.residents.len() >= 10
                && !active_pilgrim_origins.contains(&t.id)
        })
        .map(|t| t.id)
        .collect();

    let mut sent = 0usize;
    for src_id in town_ids {
        if sent >= 2 {
            break;
        }
        if !world.rng.chance_pct(22) {
            continue;
        }
        let Some((fid, src_lm, known)) = world
            .town(src_id)
            .and_then(|t| Some((t.faith_id?, t.landmass_id, t.known_towns.clone())))
        else {
            continue;
        };
        let holy_site = world.faith(fid).and_then(|f| f.holy_site_town);
        let shrine_dest = holy_site
            .filter(|&hs| {
                hs != src_id
                    && known.contains(&hs)
                    && world.town(hs).is_some_and(|ht| {
                        ht.alive
                            && ht.under_siege.is_none()
                            && !ht.gates_quarantined
                            && (src_lm == 0 || ht.landmass_id == src_lm)
                    })
            })
            .or_else(|| {
                known.iter().copied().find(|&other| {
                    other != src_id
                        && world.town(other).is_some_and(|ot| {
                            ot.alive
                                && ot.faith_id == Some(fid)
                                && ot.under_siege.is_none()
                                && !ot.gates_quarantined
                                && (src_lm == 0 || ot.landmass_id == src_lm)
                                && (ot.founding_origin == crate::types::FoundingOrigin::MonasticShrine
                                    || !ot.relics.is_empty())
                        })
                })
            });
        let Some(dest_id) = shrine_dest else {
            continue;
        };
        let Some(dest_center) = world.town(dest_id).map(|t| t.center) else {
            continue;
        };

        // Prefer a devout adult (or cursed bloodline seeker!) who isn't a sitting ruler
        let pilgrim = world.town(src_id).and_then(|t| {
            t.residents
                .iter()
                .copied()
                .filter(|&pid| {
                    Some(pid) != world.inhabited_person
                        && !crate::titles::is_sitting_ruler(world, pid)
                        && world.person(pid).is_some_and(|p| {
                            p.alive
                                && (18..=62).contains(&p.age)
                                && !p.occupation_locked
                                && p.faith_id == Some(fid)
                                && matches!(p.activity, ActivityMode::InTown { .. })
                        })
                })
                .max_by_key(|&pid| {
                    world.person(pid).map(|p| {
                        let cursed = p
                            .bloodline
                            .and_then(|bid| world.bloodlines.get(bid.index()))
                            .is_some_and(|b| b.kind.is_curse() && b.lifted_year.is_none());
                        (cursed, p.mind.zealous_vs_cynical as i32 + p.stress as i32)
                    })
                })
        });
        if let Some(pid) = pilgrim {
            if crate::travel::start_field_mission(
                world,
                pid,
                crate::types::FieldMissionKind::Pilgrimage(dest_id),
                src_id,
                dest_center,
                None,
            ) {
                sent += 1;
            }
        }
    }
}

fn count_living_faiths(world: &SimWorld) -> usize {
    let mut active = BTreeSet::new();
    for tw in &world.towns {
        if tw.alive {
            if let Some(fid) = tw.faith_id {
                active.insert(fid);
            }
        }
    }
    active.len()
}

fn faith_share_pct_in_town(world: &SimWorld, town_id: TownId, faith_id: FaithId) -> usize {
    let Some(tw) = world.town(town_id) else {
        return 0;
    };
    let mut living = 0usize;
    let mut matching = 0usize;
    for &pid in &tw.residents {
        if let Some(p) = world.person(pid) {
            if p.alive {
                living += 1;
                if p.faith_id == Some(faith_id) {
                    matching += 1;
                }
            }
        }
    }
    (matching * 100).checked_div(living).unwrap_or(0)
}

// ============================================================================
// Annual Culture Divergence, Hybridization & Relic Creation
// ============================================================================

/// Slowly evolves integer `Culture.ethos: [i8; 4]` (`[martial, mercantile, pious, traditional]`)
/// from real town behavior across each culture's living settlements.
pub fn evolve_culture_ethos(world: &mut SimWorld) {
    ensure_culture_dialect_seeds(world);
    let culture_count = world.cultures.len();
    for c_idx in 0..culture_count {
        let cid = world.cultures[c_idx].id;
        let traditions = world.cultures[c_idx].traditions.clone();
        let towns: Vec<TownId> = world
            .towns
            .iter()
            .filter(|t| t.alive && t.culture_id == cid)
            .map(|t| t.id)
            .collect();
        if towns.is_empty() {
            continue;
        }

        let mut d_martial: i16 = 0;
        let mut d_mercantile: i16 = 0;
        let mut d_pious: i16 = 0;
        let mut d_traditional: i16 = 0;

        for &tid in &towns {
            let Some(tw) = world.town(tid) else {
                continue;
            };
            let top = crate::titles::town_top_realm(world, tid);
            let at_war = top.is_some_and(|r| world.active_wars.iter().any(|w| w.involves(r)));
            let is_theocracy = top
                .and_then(|r| world.title(r))
                .is_some_and(|ti| ti.government == crate::types::GovernmentForm::Theocracy);
            let has_temple = tw.buildings.iter().any(|bid| {
                world
                    .buildings
                    .get(bid.index())
                    .is_some_and(|b| b.kind == BuildingKind::Temple && b.condition > 0)
            });
            let has_market = tw.buildings.iter().any(|bid| {
                world
                    .buildings
                    .get(bid.index())
                    .is_some_and(|b| b.kind == BuildingKind::Market && b.condition > 0)
            });

            if at_war || tw.wall_tier >= 2 {
                d_martial += 2;
            } else if tw.trade_trips_this_year >= 2 && tw.wall_tier == 0 {
                d_martial -= 1;
            }

            if has_market || tw.dock_tier >= 1 || tw.trade_partners.len() >= 2 {
                d_mercantile += 2;
            } else if tw.trade_partners.is_empty() {
                d_mercantile -= 1;
            }

            if has_temple || !tw.relics.is_empty() || is_theocracy {
                d_pious += 2;
            } else if tw.faith_id.is_none() {
                d_pious -= 1;
            }

            if tw.known_techs.contains(&crate::types::TechId::PrintingLore)
                || tw.known_techs.contains(&crate::types::TechId::Universities)
                || tw.trade_partners.len() >= 3
            {
                d_traditional -= 1;
            } else if matches!(
                tw.way_of_life,
                WayOfLife::HighlandClan | WayOfLife::FrontierFolk | WayOfLife::FeudalKingdom
            ) {
                d_traditional += 1;
            }
        }

        if traditions.contains(&CulturalTradition::FeudalLevies)
            || traditions.contains(&CulturalTradition::HighlandRaiding)
            || traditions.contains(&CulturalTradition::SteppeHorsemanship)
        {
            d_martial += 1;
        }
        if traditions.contains(&CulturalTradition::MaritimeBanking)
            || traditions.contains(&CulturalTradition::CharteredGuilds)
        {
            d_mercantile += 1;
        }
        if traditions.contains(&CulturalTradition::SacredLiturgies) {
            d_pious += 1;
        }
        if traditions.contains(&CulturalTradition::ScholarlyChronicles) {
            d_traditional -= 1;
        }

        let deltas = [d_martial, d_mercantile, d_pious, d_traditional];
        for axis in 0..4 {
            let step = deltas[axis].clamp(-2, 2) as i8;
            let cur = world.cultures[c_idx].ethos[axis];
            world.cultures[c_idx].ethos[axis] = cur.saturating_add(step).clamp(-100, 100);
        }

        // Update Culture prestige_gravity, obsession, aesthetics, and extinct_year
        let mut gravity: u32 = (towns.len() as u32) * 12;
        for &tid in &towns {
            if let Some(tw) = world.town(tid) {
                gravity += (tw.development as u32) / 3
                    + (tw.relics.len() as u32) * 10
                    + (tw.completed_great_works.len() as u32) * 20
                    + (tw.known_techs.len() as u32) * 2;
            }
        }
        world.cultures[c_idx].prestige_gravity = gravity.min(u16::MAX as u32) as u16;
        world.cultures[c_idx].extinct_year = None;
        if world.cultures[c_idx].obsession.is_none() {
            let obs = derive_cultural_obsession(
                &world.cultures[c_idx].traditions,
                world.cultures[c_idx].ethos,
                world.cultures[c_idx].dialect_seed,
            );
            world.cultures[c_idx].obsession = Some(obs);
        }
    }

    // Mark extinct cultures cleanly when 0 living towns and 0 living people belong to them
    let year = world.clock.year;
    for c_idx in 0..world.cultures.len() {
        let cid = world.cultures[c_idx].id;
        let has_town = world.towns.iter().any(|t| t.alive && t.culture_id == cid);
        if !has_town {
            let has_person = world.people.iter().any(|p| p.alive && p.culture_id == cid);
            if !has_person && world.cultures[c_idx].extinct_year.is_none() {
                world.cultures[c_idx].extinct_year = Some(year);
            }
        }
    }
}

/// Reconciles duplicate `head_of_faith` assignments across distinct faiths (e.g. from legacy
/// saves or edge-case promotions) by electing a distinct living cleric for any secondary faith
/// (or setting `None` if no eligible cleric exists), guaranteeing `shared_head_of_faith == 0`.
pub fn reconcile_unique_heads_of_faith(world: &mut SimWorld) {
    let mut claimed: BTreeSet<PersonId> = BTreeSet::new();
    for f_idx in 0..world.faiths.len() {
        let fid = world.faiths[f_idx].id;
        let Some(hof_id) = world.faiths[f_idx].head_of_faith else {
            continue;
        };
        let is_alive = world.person(hof_id).is_some_and(|p| p.alive);
        if !is_alive || !claimed.insert(hof_id) {
            let replacement = world
                .people
                .iter()
                .filter(|p| {
                    p.alive
                        && p.age >= 18
                        && p.faith_id == Some(fid)
                        && !matches!(p.activity, ActivityMode::Imprisoned { .. })
                        && !claimed.contains(&p.id)
                        && !is_already_head_of_another_faith(world, p.id, fid)
                })
                .max_by_key(|p| {
                    (
                        matches!(p.role, SocialRole::Clergy { .. }),
                        faith_virtue_sin_score(world, fid, p.id),
                        p.skills.scholarship,
                        std::cmp::Reverse(p.id.0),
                    )
                })
                .map(|p| p.id);
            world.faiths[f_idx].head_of_faith = replacement;
            if let Some(nh) = replacement {
                claimed.insert(nh);
                if crate::titles::primary_title(world, nh).is_none() {
                    crate::people::promote_to_ruler_or_noble(
                        world,
                        nh,
                        SocialRole::Clergy {
                            faith: fid,
                            is_head: true,
                        },
                    );
                }
            }
        }
    }
}

/// Ensures no culture retains duplicate or antagonistic `CulturalTradition` pairs
/// (`CulturalTradition::are_antagonistic`), preserving the primary tradition and swapping any
/// conflicting secondary tradition to a harmonious alternative.
pub fn reconcile_antagonistic_traditions(world: &mut SimWorld) {
    for c_idx in 0..world.cultures.len() {
        let trads = &world.cultures[c_idx].traditions;
        if trads.len() < 2 {
            continue;
        }
        let mut has_conflict = false;
        'outer: for i in 0..trads.len() {
            for j in (i + 1)..trads.len() {
                if trads[i] == trads[j] || trads[i].are_antagonistic(trads[j]) {
                    has_conflict = true;
                    break 'outer;
                }
            }
        }
        if has_conflict {
            let primary = trads[0];
            let preferred = trads
                .iter()
                .copied()
                .skip(1)
                .find(|&t| t != primary && !primary.are_antagonistic(t))
                .unwrap_or(primary);
            world.cultures[c_idx].traditions =
                build_two_distinct_traditions(primary, preferred, c_idx);
        }
    }
}

/// Annual evaluation for slow distance-driven Culture Divergence (`65 yrs` + distance/overseas +
/// independence), Cross-Cultural Hybridization (`45 yrs` + `>= 50%` acceptance + 2 distinct traditions),
/// integer Culture Ethos evolution, and Holy Relic preservation (strictly deceased remains guard!).
pub fn step_year_culture_faith(world: &mut SimWorld) {
    reconcile_unique_heads_of_faith(world);
    reconcile_antagonistic_traditions(world);
    evolve_culture_ethos(world);
    let year = world.clock.year;
    let town_ids: Vec<TownId> = world
        .towns
        .iter()
        .filter(|t| t.alive)
        .map(|t| t.id)
        .collect();

    for town_id in town_ids {
        let Some((t_culture, t_center, t_landmass, t_name)) = world
            .town(town_id)
            .map(|t| (t.culture_id, t.center, t.landmass_id, t.name.clone()))
        else {
            continue;
        };
        let Some(top_realm) = crate::titles::town_top_realm(world, town_id) else {
            continue;
        };

        // 1. Slow Distance-Driven Culture Divergence (`close_or_young_divergences == 0`)
        if let Some(culture) = world.culture(t_culture).cloned() {
            let homeland = culture.homeland_town;
            let homeland_top = crate::titles::town_top_realm(world, homeland);
            let politically_separate = homeland != town_id && homeland_top != Some(top_realm);
            let geographically_distant = world.town(homeland).is_some_and(|ht| {
                let diff_landmass = t_landmass != 0 && ht.landmass_id != 0 && t_landmass != ht.landmass_id;
                let dx = t_center.0.abs_diff(ht.center.0) as u32;
                let dy = t_center.1.abs_diff(ht.center.1) as u32;
                let dist_sq = dx * dx + dy * dy;
                let far_enough =
                    dist_sq >= (CULTURE_DIVERGENCE_MIN_DIST as u32) * (CULTURE_DIVERGENCE_MIN_DIST as u32);
                let mountain_barrier = has_mountain_barrier_between(world, t_center, ht.center);
                diff_landmass || far_enough || mountain_barrier
            });

            if politically_separate && geographically_distant {
                let iso_yrs = if let Some(tw) = world.town_mut(town_id) {
                    tw.cultural_isolation_years = tw.cultural_isolation_years.saturating_add(1);
                    tw.cultural_isolation_years
                } else {
                    0
                };
                if year >= CULTURE_DIVERGENCE_YEARS as u32 && iso_yrs >= CULTURE_DIVERGENCE_YEARS {
                    let new_cid = CultureId(world.cultures.len() as u32);
                    let div_dialect = compute_dialect_seed(
                        &[culture.dialect_seed],
                        town_id,
                        year,
                        new_cid.0 as u16,
                    );
                    let div_name =
                        clean_culture_name(&t_name, dialect_suffix(div_dialect), world.cultures.len());
                    let primary_trad = biome_tradition_for_town(world, town_id);
                    let inherited_trad = culture
                        .traditions
                        .first()
                        .copied()
                        .unwrap_or(CulturalTradition::FeudalLevies);
                    let traditions =
                        build_two_distinct_traditions(primary_trad, inherited_trad, world.cultures.len());
                    let mut acceptance = BTreeMap::new();
                    acceptance.insert(t_culture, 65);
                    let way = world
                        .town(town_id)
                        .map(|t| t.way_of_life)
                        .unwrap_or(culture.way_of_life);
                    let div_aesthetics =
                        derive_culture_aesthetics(culture.phonetics, way, div_dialect);
                    let div_obsession =
                        Some(derive_cultural_obsession(&traditions, culture.ethos, div_dialect));
                    world.cultures.push(Culture {
                        id: new_cid,
                        name: div_name.clone(),
                        color_idx: ((world.cultures.len() * 5 + 1) % 24) as u8,
                        homeland_town: town_id,
                        parent_cultures: vec![t_culture],
                        traditions,
                        way_of_life: way,
                        acceptance,
                        created_year: year,
                        ethos: culture.ethos,
                        dialect_seed: div_dialect,
                        heritage_id: culture.heritage_id,
                        formed_year: year,
                        prestige_gravity: (culture.prestige_gravity / 2).max(10),
                        extinct_year: None,
                        obsession: div_obsession,
                        aesthetics: div_aesthetics,
                        phonetics: culture.phonetics,
                    });
                    if let Some(pc) = world.cultures.get_mut(t_culture.index()) {
                        pc.acceptance.insert(new_cid, 65);
                    }
                    if let Some(tw) = world.town_mut(town_id) {
                        tw.culture_id = new_cid;
                        tw.cultural_isolation_years = 0;
                    }
                    let res = world
                        .town(town_id)
                        .map(|t| t.residents.clone())
                        .unwrap_or_default();
                    for pid in res {
                        if let Some(p) = world.person_mut(pid) {
                            if p.alive {
                                p.culture_id = new_cid;
                            }
                        }
                    }
                    crate::chronicle::log_chronicle(
                        world,
                        ChronicleCategory::Culture,
                        true,
                        format!(
                            "The {} culture diverged from {} in {}",
                            div_name, culture.name, t_name
                        ),
                        format!(
                            "Separated across distance and rule for {} uninterrupted years.",
                            CULTURE_DIVERGENCE_YEARS
                        ),
                        Some(town_id),
                        Some(t_center),
                        Vec::new(),
                        None,
                    );
                }
            } else if let Some(tw) = world.town_mut(town_id) {
                tw.cultural_isolation_years = 0;
            }
        }

        // 2. 4-Force Coalescence & Cross-Cultural Rule Hybridization (`45 yrs` + `>= 50%` acceptance)
        let ruler_culture = world
            .title(top_realm)
            .and_then(|t| t.holder)
            .and_then(|h| world.person(h))
            .map(|p| p.culture_id);
        let cur_town_culture = world.town(town_id).map(|t| t.culture_id).unwrap_or(t_culture);
        if let Some(rc) = ruler_culture {
            if rc != cur_town_culture {
                let fy = if let Some(tw) = world.town_mut(town_id) {
                    tw.foreign_rule_years = tw.foreign_rule_years.saturating_add(1);
                    let e = tw.cultural_control_years.entry(rc).or_insert(0);
                    *e = e.saturating_add(1);
                    tw.foreign_rule_years
                } else {
                    0
                };
                let acc = world
                    .culture(cur_town_culture)
                    .and_then(|c| c.acceptance.get(&rc).copied())
                    .unwrap_or(0);
                // 4-force coalescence: political rule + prestige gravity + shared faith + trade/acceptance
                let rc_grav = world.culture(rc).map(|c| c.prestige_gravity).unwrap_or(0);
                let tc_grav = world
                    .culture(cur_town_culture)
                    .map(|c| c.prestige_gravity)
                    .unwrap_or(0);
                let shared_faith = world.town(town_id).and_then(|t| t.faith_id).is_some_and(|tf| {
                    world
                        .title(top_realm)
                        .and_then(|ti| ti.holder)
                        .and_then(|h| world.person(h))
                        .is_some_and(|p| p.faith_id == Some(tf))
                });
                let strong_coalescence = fy >= 30
                    && acc < CULTURE_HYBRID_MIN_ACCEPTANCE
                    && rc_grav > tc_grav.saturating_add(25)
                    && shared_faith
                    && world.town(town_id).is_some_and(|t| t.residents.len() <= 20);
                if fy >= CULTURE_HYBRID_YEARS && acc >= CULTURE_HYBRID_MIN_ACCEPTANCE {
                    let _ = form_hybrid_culture(world, town_id, cur_town_culture, rc);
                } else if strong_coalescence {
                    let (old_name, old_phon, new_phon, new_seed) = (
                        world.town(town_id).map(|t| t.name.clone()).unwrap_or_default(),
                        world.culture(cur_town_culture).map(|c| c.phonetics),
                        world.culture(rc).map(|c| c.phonetics),
                        world.culture(rc).map(|c| c.dialect_seed).unwrap_or(1),
                    );
                    if let Some(tw) = world.town_mut(town_id) {
                        tw.culture_id = rc;
                        tw.foreign_rule_years = 0;
                    }
                    if old_phon != new_phon {
                        if let Some(np) = new_phon {
                            let new_tname = generate_phonetic_name(np, new_seed, &mut world.rng, "town");
                            if !new_tname.is_empty() && new_tname != old_name {
                                if let Some(tw) = world.town_mut(town_id) {
                                    tw.former_names.push(FormerNameRecord {
                                        name: old_name,
                                        culture_id: Some(cur_town_culture),
                                        renamed_year: year,
                                    });
                                    tw.name = new_tname;
                                }
                            }
                        }
                    }
                }
            } else if let Some(tw) = world.town_mut(town_id) {
                tw.foreign_rule_years = 0;
                let e = tw.cultural_control_years.entry(rc).or_insert(0);
                *e = e.saturating_add(1);
            }
        }

        // 3. Occasional Holy Relic enshrinement (strictly deceased subjects for remains!)
        let has_temple = world.buildings.iter().any(|b| {
            b.town_id == town_id && b.kind == BuildingKind::Temple
        });
        let town_faith = world.town(town_id).and_then(|t| t.faith_id);
        let relic_cnt = world.town(town_id).map(|t| t.relics.len()).unwrap_or(0);
        if has_temple && relic_cnt < 2 && world.rng.chance_pct(4) {
            if let Some(fid) = town_faith {
                // Prefer a deceased founder or revered elder of this faith for genuine remains relic
                let dead_saint = world
                    .people
                    .iter()
                    .find(|p| {
                        !p.alive
                            && p.faith_id == Some(fid)
                            && matches!(p.activity, ActivityMode::Dead { .. })
                            && (p.prestige >= 60 || matches!(p.role, SocialRole::Clergy { .. }))
                            && !world.relics.iter().any(|r| r.subject_person == Some(p.id))
                    })
                    .map(|p| p.id);
                let _ = create_holy_relic(world, fid, town_id, dead_saint);
            }
        }
    }
}

fn has_mountain_barrier_between(world: &SimWorld, a: (u16, u16), b: (u16, u16)) -> bool {
    let steps = 16i32;
    let mut mountains = 0u8;
    for i in 1..steps {
        let x = a.0 as i32 + ((b.0 as i32 - a.0 as i32) * i) / steps;
        let y = a.1 as i32 + ((b.1 as i32 - a.1 as i32) * i) / steps;
        if world.in_bounds(x, y) && world.tile(x as u16, y as u16).terrain == TerrainKind::Mountain
        {
            mountains += 1;
            if mountains >= 2 {
                return true;
            }
        }
    }
    false
}
