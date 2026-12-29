//! Cultures, Cultural Acceptance, Distance/Isolation Divergence (`>= 65 yrs`, `>= 55 tiles` or overseas),
//! Non-Duplicating Hybridization (`>= 45 yrs`, `>= 50` acceptance, 2 distinct traditions),
//! Institutional Faiths (3 Doctrines, Head of Faith, Puritan Reformation Heresies, Syncretism),
//! Holy Relics (strictly deceased subjects for remains!), Self-Faith Heresy Guard, and Zero 0-Convert Spam.
//! Owned in Wave 2B by `sim-politics`.

use crate::id::{CultureId, FaithId, PersonId, RelicId, TitleId, TownId};
use crate::types::{
    text, ActivityMode, BuildingKind, ChronicleCategory, CulturalTradition, Culture, Doctrine,
    Faith, Relic, SocialRole, TerrainKind, WayOfLife, CULTURE_DIVERGENCE_MIN_DIST,
    CULTURE_DIVERGENCE_YEARS, CULTURE_HYBRID_MIN_ACCEPTANCE, CULTURE_HYBRID_YEARS,
};
use crate::world::SimWorld;
use std::collections::{BTreeMap, BTreeSet};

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
            TerrainKind::Hills | TerrainKind::MountainPass | TerrainKind::Tundra => {
                CulturalTradition::HighlandRaiding
            }
            TerrainKind::Steppe | TerrainKind::Desert | TerrainKind::Oasis => {
                CulturalTradition::SteppeHorsemanship
            }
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

/// Builds a strictly deduplicated 2-element tradition list (`trad_a != trad_b`).
fn build_two_distinct_traditions(
    primary: CulturalTradition,
    preferred_second: CulturalTradition,
    fallback_seed: usize,
) -> Vec<CulturalTradition> {
    if primary != preferred_second {
        return vec![primary, preferred_second];
    }
    let alt = ALL_TRADITIONS
        .iter()
        .copied()
        .cycle()
        .skip(fallback_seed % ALL_TRADITIONS.len())
        .find(|&t| t != primary)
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
        .find(|&t| t != t1)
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

/// Seasonal cultural acceptance drift, organic faith founding, missionary conversion
/// (strictly fog-gated & zero 0-convert spam!), Puritan reformations, syncretism, and heresy trials.
pub fn step_season_culture_faith(world: &mut SimWorld) {
    step_cultural_acceptance_drift(world);
    step_organic_faith_founding(world);
    step_missionary_conversion(world);
    step_reformations_and_syncretism(world);
    step_head_of_faith_and_heresy_trials(world);
    step_church_economy_and_active_faiths(world);
}

fn step_cultural_acceptance_drift(world: &mut SimWorld) {
    // 1. Peaceful co-existence inside shared realms & trade partners improves acceptance
    let mut boost_pairs: BTreeSet<(CultureId, CultureId)> = BTreeSet::new();
    for tw in &world.towns {
        if !tw.alive {
            continue;
        }
        let c_town = tw.culture_id;
        if let Some(top) = crate::titles::town_top_realm(world, tw.id) {
            if let Some(rh) = world.title(top).and_then(|t| t.holder) {
                if let Some(rc) = world.person(rh).map(|p| p.culture_id) {
                    if rc != c_town {
                        boost_pairs.insert((c_town.min(rc), c_town.max(rc)));
                    }
                }
            }
        }
        for &partner in &tw.trade_partners {
            if crate::diplomacy::can_towns_interact(world, tw.id, partner, true, false) {
                if let Some(pt) = world.town(partner) {
                    if pt.alive && pt.culture_id != c_town {
                        boost_pairs.insert((c_town.min(pt.culture_id), c_town.max(pt.culture_id)));
                    }
                }
            }
        }
    }
    for (ca, cb) in boost_pairs {
        if let Some(c) = world.cultures.get_mut(ca.index()) {
            let e = c.acceptance.entry(cb).or_insert(25);
            *e = e.saturating_add(2).min(100);
        }
        if let Some(c) = world.cultures.get_mut(cb.index()) {
            let e = c.acceptance.entry(ca).or_insert(25);
            *e = e.saturating_add(2).min(100);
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

    // Pick 3 distinct Doctrines shaped by the prophet & town
    let mut doctrines = Vec::with_capacity(3);
    let start_idx = world.rng.gen_range_usize(ALL_DOCTRINES.len());
    for offset in 0..ALL_DOCTRINES.len() {
        let d = ALL_DOCTRINES[(start_idx + offset) % ALL_DOCTRINES.len()];
        if !doctrines.contains(&d) {
            doctrines.push(d);
            if doctrines.len() == 3 {
                break;
            }
        }
    }

    let fid = FaithId(world.faiths.len() as u32);
    let color_idx = pick_distinct_faith_color(world);
    let tenet = faith_tenet_label(&doctrines);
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

fn step_missionary_conversion(world: &mut SimWorld) {
    let town_ids: Vec<TownId> = world
        .towns
        .iter()
        .filter(|t| t.alive)
        .map(|t| t.id)
        .collect();

    for src_id in town_ids {
        let Some((src_faith, src_residents)) = world
            .town(src_id)
            .and_then(|tw| tw.faith_id.map(|f| (f, tw.residents.clone())))
        else {
            continue;
        };

        // 1. Local conversion inside the town
        let mut local_converts = 0usize;
        for pid in src_residents {
            if world
                .person(pid)
                .is_some_and(|p| p.alive && p.faith_id != Some(src_faith))
                && world.rng.chance_pct(22)
            {
                if let Some(p) = world.person_mut(pid) {
                    p.faith_id = Some(src_faith);
                    local_converts += 1;
                }
            }
        }
        // Zero 0-convert spam: only log rare notable conversions when local_converts >= 4!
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
                    "{} missionaries won {} in {}",
                    fname,
                    text::plural(local_converts, "convert", "converts"),
                    tname
                ),
                "Active local preaching deepened the town's devotion.".to_string(),
                Some(src_id),
                tile,
                Vec::new(),
                None,
            );
        }

        // 2. Cross-town faith spread STRICTLY gated by `can_towns_interact`!
        let known_targets: Vec<TownId> = world
            .town(src_id)
            .map(|tw| tw.known_towns.iter().copied().collect())
            .unwrap_or_default();
        for dst_id in known_targets {
            if dst_id == src_id {
                continue;
            }
            if !crate::diplomacy::can_towns_interact(world, src_id, dst_id, true, false) {
                continue;
            }
            let dst_faith = world.town(dst_id).and_then(|t| t.faith_id);
            if dst_faith == Some(src_faith) {
                continue;
            }
            let is_rival_holy_site = dst_faith.is_some_and(|df| {
                world
                    .faith(df)
                    .is_some_and(|f| f.holy_site_town == Some(dst_id))
            });
            // Religious Rootedness: temples, housed relics, and holy sites strongly resist rapid erasure!
            let (dst_has_temple, dst_has_relics) = world
                .town(dst_id)
                .map(|t| {
                    let has_t = t.buildings.iter().any(|&bid| {
                        world
                            .buildings
                            .get(bid.index())
                            .is_some_and(|b| b.kind == crate::types::BuildingKind::Temple)
                    });
                    (has_t, !t.relics.is_empty())
                })
                .unwrap_or((false, false));
            let spread_chance = if dst_faith.is_none() {
                24
            } else if is_rival_holy_site {
                1
            } else if dst_has_temple || dst_has_relics {
                2
            } else {
                4
            };
            if !world.rng.chance_pct(spread_chance) {
                continue;
            }
            let src_theocracy = crate::titles::town_top_realm(world, src_id)
                .and_then(|r| world.title(r))
                .is_some_and(|t| t.government == crate::types::GovernmentForm::Theocracy);
            let mut convert_per_person_pct = if dst_faith.is_none() {
                35
            } else if is_rival_holy_site || dst_has_relics {
                16
            } else if dst_has_temple {
                22
            } else {
                30
            };
            if src_theocracy {
                convert_per_person_pct = (convert_per_person_pct + 10).min(65);
            }
            let dst_res = world
                .town(dst_id)
                .map(|t| t.residents.clone())
                .unwrap_or_default();
            let mut converted = 0usize;
            for pid in dst_res {
                if world
                    .person(pid)
                    .is_some_and(|p| p.alive && p.faith_id != Some(src_faith))
                    && world.rng.chance_pct(convert_per_person_pct)
                {
                    if let Some(p) = world.person_mut(pid) {
                        p.faith_id = Some(src_faith);
                        converted += 1;
                    }
                }
            }
            // STRICT ZERO-CONVERT GUARD: NEVER log if converted == 0!
            if converted > 0 {
                // Require critical mass (>= 60%) to overthrow an established state faith (50% for unfaithful towns)!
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
                    crate::chronicle::log_chronicle(
                        world,
                        ChronicleCategory::Faith,
                        false,
                        format!(
                            "{} spread to {}, winning {}",
                            fname,
                            dname,
                            text::plural(converted, "convert", "converts")
                        ),
                        "Preachers travelled along known routes between settlements.".to_string(),
                        Some(dst_id),
                        tile,
                        Vec::new(),
                        None,
                    );
                }
                break;
            }
        }
    }

    // 3. Crown State-Faith Cohesion: unified Kingdoms/Empires gently proselytize their own towns
    //    (unless protected by `SpecialRight::ReligiousProtection`) so realms don't stay 1-town checkerboards for 30+ yrs!
    let crown_town_ids: Vec<TownId> = world
        .towns
        .iter()
        .filter(|t| t.alive)
        .map(|t| t.id)
        .collect();
    for tid in crown_town_ids {
        let Some((barony_id, town_faith, residents)) = world
            .town(tid)
            .map(|t| (t.barony_title, t.faith_id, t.residents.clone()))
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
        // Tolerant or syncretic crowns allow minority faiths to coexist peacefully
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
        // Protect active Holy Sites of rival faiths (non-zealous crowns won't erase them; zealous crowns wait 25 yrs)
        let is_protected_holy_site = town_faith.is_some_and(|tf| {
            world.faith(tf).is_some_and(|f| {
                f.holy_site_town == Some(tid)
                    && (!zealous || world.clock.year < f.founded_year.saturating_add(25))
            })
        });
        if is_protected_holy_site {
            continue;
        }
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
            doctrines: vec![
                Doctrine::AsceticVows,
                Doctrine::MonasticScholars,
                Doctrine::SacredHospitality,
            ],
            fervor: 92,
            founded_year: year,
            clerical_decadence: 0,
            syncretic_with: BTreeSet::new(),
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
        if let Some(df) = world.faiths.get_mut(dom_faith.index()) {
            df.clerical_decadence = df.clerical_decadence.saturating_sub(25);
        }
        world.counters.puritan_reformations =
            world.counters.puritan_reformations.saturating_add(1);
        world.counters.personality_macro_events =
            world.counters.personality_macro_events.saturating_add(1);
        let tile = world.town(ref_town).map(|t| t.center);
        let seize_note = if seized > 0 {
            format!(" Reformers seized {}g from corrupt temple coffers for civic relief.", seized)
        } else {
            String::new()
        };
        crate::chronicle::log_chronicle(
            world,
            ChronicleCategory::Faith,
            true,
            format!(
                "Puritan Reformation: {} broke from {} in {} ({})",
                heresy_name,
                parent_name,
                tname,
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
                    world.person(pid).is_some_and(|p| {
                        p.alive && p.age >= 20 && !crate::titles::is_sitting_ruler(world, pid)
                    })
                })
            });
            if let Some(founder_id) = founder {
                let syn_name = format!("Concordant Way of {}", hub_name);
                let new_fid = FaithId(world.faiths.len() as u32);
                let color_idx = pick_distinct_faith_color(world);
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
                    doctrines: vec![
                        Doctrine::TolerantSyncretism,
                        Doctrine::SacredHospitality,
                        Doctrine::MonasticScholars,
                    ],
                    fervor: 78,
                    founded_year: year,
                    clerical_decadence: 0,
                    syncretic_with: BTreeSet::new(),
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
        let head_alive = world.faiths[f_idx]
            .head_of_faith
            .is_some_and(|h| world.person(h).is_some_and(|p| p.alive));
        if !head_alive {
            let next = world
                .people
                .iter()
                .filter(|p| {
                    p.alive
                        && p.age >= 18
                        && p.faith_id == Some(fid)
                        && !matches!(p.activity, ActivityMode::Imprisoned { .. })
                })
                .max_by_key(|p| {
                    (
                        matches!(p.role, SocialRole::Clergy { .. }),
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

        // Action B: Recruit & Fund Holy Order (100% conserved: order chest + local smiths/recruits/seat)
        if (doctrines.contains(&Doctrine::WarriorClergy) || fervor >= 65 || church_gold >= 220)
            && church_gold >= 110
            && world.rng.chance_pct(if church_gold >= 260 { 55 } else { 30 })
        {
            if let Some(oi) = world
                .orders
                .iter()
                .position(|o| o.faith_id == fid && o.troops < 80)
            {
                if let Some(bal) = world.economy_ledger.faith_treasuries.get_mut(&fid) {
                    *bal = bal.saturating_sub(70);
                    church_gold = *bal;
                }
                let oname = world.orders[oi].name.clone();
                let ctown = world.orders[oi].commandery_town;
                world.orders[oi].treasury = world.orders[oi].treasury.saturating_add(50);
                world.orders[oi].troops = world.orders[oi].troops.saturating_add(10).min(120);
                // Remaining 20g pays local Blacksmiths / commandery town for forging arms & tack!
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
            } else {
                let seat = holy_site_opt
                    .filter(|&tid| world.town(tid).is_some_and(|t| t.alive))
                    .unwrap_or(faithful_towns[0]);
                let recruits: Vec<PersonId> = world
                    .town(seat)
                    .map(|t| {
                        t.residents
                            .iter()
                            .copied()
                            .filter(|&pid| {
                                world.person(pid).is_some_and(|p| {
                                    p.alive
                                        && p.age >= 18
                                        && p.faith_id == Some(fid)
                                        && !crate::titles::is_sitting_ruler(world, pid)
                                })
                            })
                            .take(4)
                            .collect()
                    })
                    .unwrap_or_default();
                if recruits.len() >= 2 {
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
                    world.orders.push(crate::types::HolyOrder {
                        id: oid,
                        name: order_name.clone(),
                        kind,
                        faith_id: fid,
                        grandmaster: Some(gm),
                        commandery_town: seat,
                        members: member_set,
                        troops: if kind == crate::types::OrderKind::HolyKnights { 20 } else { 6 },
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
                    && (p.mind.compassionate_vs_cruel < -25 || p.mind.zealous_vs_cynical < -30)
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

/// Annual evaluation for slow distance-driven Culture Divergence (`65 yrs` + distance/overseas +
/// independence), Cross-Cultural Hybridization (`45 yrs` + `>= 50%` acceptance + 2 distinct traditions),
/// and Holy Relic preservation (strictly deceased remains guard!).
pub fn step_year_culture_faith(world: &mut SimWorld) {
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
                    let div_name = clean_culture_name(&t_name, "ian", world.cultures.len());
                    let primary_trad = biome_tradition_for_town(world, town_id);
                    let inherited_trad = culture
                        .traditions
                        .first()
                        .copied()
                        .unwrap_or(CulturalTradition::FeudalLevies);
                    let traditions =
                        build_two_distinct_traditions(primary_trad, inherited_trad, world.cultures.len());
                    let new_cid = CultureId(world.cultures.len() as u32);
                    let mut acceptance = BTreeMap::new();
                    acceptance.insert(t_culture, 65);
                    let way = world
                        .town(town_id)
                        .map(|t| t.way_of_life)
                        .unwrap_or(culture.way_of_life);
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

        // 2. Cross-Cultural Rule Hybridization (`45 yrs` + `>= 50%` acceptance)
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
                    tw.foreign_rule_years
                } else {
                    0
                };
                let acc = world
                    .culture(cur_town_culture)
                    .and_then(|c| c.acceptance.get(&rc).copied())
                    .unwrap_or(0);
                if fy >= CULTURE_HYBRID_YEARS && acc >= CULTURE_HYBRID_MIN_ACCEPTANCE {
                    let _ = form_hybrid_culture(world, town_id, cur_town_culture, rc);
                }
            } else if let Some(tw) = world.town_mut(town_id) {
                tw.foreign_rule_years = 0;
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
