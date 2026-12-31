//! All 41 Technologies across 6 Historical Eras (`Era I` ~Y1-50 through `Era VI` ~Y520-1000+),
//! divergent contextual tech priorities, scholar-gated Era II+ research, event-driven breakthroughs,
//! physical carrier diffusion (caravans, cogs, traveling scholars, refugees),
//! single-sack Dark Age library loss with monastic preservation, single-source-of-truth
//! `EraRequirementCheck`, and tangible late-era tech hooks.
//! Note: `politics.rs` is the sole source of truth for Power Blocs, Ways of Life, and Government shifts.

use crate::id::{PersonId, TownId};
use crate::types::*;
use crate::world::SimWorld;
use std::collections::BTreeSet;

// ============================================================================
// Tangible Late-Era Tech Hooks (Readable by war / economy / politics / tech)
// ============================================================================

/// `LegalCodes`: reduces town unrest and steadies royal legitimacy.
pub fn tech_legal_codes_unrest_reduction(world: &SimWorld, town_id: TownId) -> u8 {
    if world
        .town(town_id)
        .is_some_and(|t| t.known_techs.contains(&TechId::LegalCodes))
    {
        3
    } else {
        0
    }
}

/// `StandingRegiments`: military power multiplier (%) for professional standing regiments.
pub fn tech_standing_regiments_power_pct(world: &SimWorld, town_id: TownId) -> u32 {
    if world
        .town(town_id)
        .is_some_and(|t| t.known_techs.contains(&TechId::StandingRegiments))
    {
        120
    } else {
        100
    }
}

/// `CharteredCompanies`: long-distance commerce and maritime trade yield multiplier (%).
pub fn tech_chartered_companies_trade_pct(world: &SimWorld, town_id: TownId) -> u32 {
    if world
        .town(town_id)
        .is_some_and(|t| t.known_techs.contains(&TechId::CharteredCompanies))
    {
        125
    } else {
        100
    }
}

/// `Broadsheets`: carrier tech/idea diffusion multiplier (%).
pub fn tech_broadsheets_diffusion_pct(world: &SimWorld, town_id: TownId) -> u32 {
    if world
        .town(town_id)
        .is_some_and(|t| t.known_techs.contains(&TechId::Broadsheets))
    {
        130
    } else {
        100
    }
}

/// `EnlightenmentThought`: scholarly research speed multiplier (%).
pub fn tech_enlightenment_research_pct(world: &SimWorld, town_id: TownId) -> u32 {
    if world
        .town(town_id)
        .is_some_and(|t| t.known_techs.contains(&TechId::EnlightenmentThought))
    {
        120
    } else {
        100
    }
}

// ============================================================================
// #contract Locked Cross-Module Tech Exposure & Single-Sack Library Hooks
// ============================================================================

/// Checks whether `town_id`'s geography/economy satisfies a `TechOriginGate` for independent invention.
/// Towns failing the origin gate can still unlock the tech once they receive physical `tech_exposure`.
pub fn town_satisfies_origin_gate(
    world: &SimWorld,
    town_id: TownId,
    gate: TechOriginGate,
) -> bool {
    let Some(tw) = world.town(town_id) else {
        return false;
    };
    let terrain = world.tile(tw.center.0, tw.center.1).terrain;
    match gate {
        TechOriginGate::Any => true,
        TechOriginGate::Highland => matches!(
            terrain,
            TerrainKind::Hills
                | TerrainKind::MountainPass
                | TerrainKind::Mountain
                | TerrainKind::SnowPeak
                | TerrainKind::Taiga
                | TerrainKind::Tundra
        ),
        TechOriginGate::Steppe => matches!(
            terrain,
            TerrainKind::Steppe | TerrainKind::Savanna | TerrainKind::Desert
        ),
        TechOriginGate::Coastal => tw.has_ocean_access || tw.dock_tier > 0,
        TechOriginGate::Forest => matches!(
            terrain,
            TerrainKind::Forest | TerrainKind::Taiga | TerrainKind::Jungle
        ),
        TechOriginGate::Floodplain => {
            tw.has_fishing_water
                || matches!(
                    terrain,
                    TerrainKind::Plains | TerrainKind::Marsh | TerrainKind::Oasis
                )
        }
        TechOriginGate::SaltOrTrade => {
            tw.trade_partners.len() >= 2
                || tw.stockpiles[GoodKind::Salt as usize] > 0
                || tw.buildings.iter().any(|bid| {
                    world
                        .buildings
                        .get(bid.index())
                        .is_some_and(|b| b.kind == BuildingKind::Market && b.condition > 0)
                })
        }
    }
}

/// `#contract` Carrier tech exposure hook called by `trade.rs`, `maritime.rs`, and `travel.rs`
/// when a physical caravan, trade cog, traveling scholar, or refugee arrives from `src` at `dst`.
pub fn grant_carrier_tech_exposure(world: &mut SimWorld, src: TownId, dst: TownId, amount: u16) {
    if src == dst || amount == 0 {
        return;
    }
    let Some((src_alive, src_known)) = world
        .town(src)
        .map(|t| (t.alive, t.known_techs.clone()))
    else {
        return;
    };
    let Some((dst_alive, dst_era, dst_known, openness)) = world
        .town(dst)
        .map(|t| (t.alive, t.era, t.known_techs.clone(), t.openness_score))
    else {
        return;
    };
    if !src_alive || !dst_alive {
        return;
    }

    let Some(tech) = src_known
        .iter()
        .copied()
        .find(|t| t.era() <= dst_era && !dst_known.contains(t))
    else {
        return;
    };

    let mut eff = (amount as u32 * (60 + openness as u32)).div_ceil(100);
    eff = (eff * tech_broadsheets_diffusion_pct(world, src)) / 100;
    if src_known.contains(&TechId::PublicPamphlets) {
        eff = (eff * 115) / 100;
    }
    if src_known.contains(&TechId::RoyalPostalRelays) {
        eff = (eff * 115) / 100;
    }
    let pts = eff.clamp(1, 240) as u16;
    if let Some(dt) = world.town_mut(dst) {
        let exp = dt.tech_exposure.entry(tech).or_insert(0);
        *exp = exp.saturating_add(pts).min(1000);
    }
    grant_experiential_tech_progress(world, dst, tech, pts);
}

/// `#contract` Battlefield tech exposure hook called by `war.rs` after combat between realms.
/// Exposes both sides (especially the loser reverse-engineering the winner's superior arms).
pub fn grant_battlefield_tech_exposure(
    world: &mut SimWorld,
    winner_town: TownId,
    loser_town: TownId,
) {
    let _ = trigger_combat_breakthrough(world, loser_town, Some(winner_town));
    let _ = trigger_combat_breakthrough(world, winner_town, Some(loser_town));
    grant_carrier_tech_exposure(world, winner_town, loser_town, 18);
}

/// `#contract` Single-sack Library lore loss & manuscript looting hook called by `siege.rs`.
/// Burns an intact Library in `victim_town`, records any lost tech in `dormant_techs` (unless
/// preserved by monastic scribes), and transfers looted lore exposure to `victor_town`.
pub fn sack_town_library_lore(
    world: &mut SimWorld,
    victim_town: TownId,
    victor_town: Option<TownId>,
) {
    let lost = apply_dark_age_sack_regression(world, victim_town);
    if let Some(tech) = lost {
        if let Some(vt) = victor_town {
            if vt != victim_town && world.town(vt).is_some_and(|t| t.alive) {
                if let Some(vtm) = world.town_mut(vt) {
                    let e = vtm.tech_exposure.entry(tech).or_insert(0);
                    *e = e.saturating_add(120).min(1000);
                }
                grant_experiential_tech_progress(world, vt, tech, 120);
            }
        }
    } else if let Some(vt) = victor_town {
        grant_carrier_tech_exposure(world, victim_town, vt, 45);
    }
}

/// Seasonal technology research, event-driven breakthroughs, physical carrier diffusion,
/// late-era civic tech effects, and Era advancement checks.
/// Power Blocs & Ways of Life are exclusively updated in `politics.rs`.
pub fn step_season_tech_and_blocs(world: &mut SimWorld) {
    let town_ids: Vec<TownId> = world
        .towns
        .iter()
        .filter(|t| t.alive)
        .map(|t| t.id)
        .collect();

    // 1. Contextual scholar-gated research progress, focus selection & event breakthroughs
    for &tid in &town_ids {
        advance_town_research(world, tid);
        apply_late_era_civic_tech_effects(world, tid);
    }

    // 2. Physical carrier diffusion (caravans, ships, traveling scholars) + minimal ambient trickle
    diffuse_techs_via_carriers(world, &town_ids);
    diffuse_techs_ambient_trickle(world, &town_ids);
    if world.clock.season != Season::Winter {
        dispatch_traveling_scholars(world, &town_ids);
    }

    // 3. Era advancement checks (PowerBlocs/WayOfLife are owned solely by `politics.rs`)
    for &tid in &town_ids {
        check_era_advancement(world, tid);
    }
}

/// Grants experiential progress points toward `tech` in `town_id` (using `tech.cost()` for 6-Era pacing).
pub fn grant_experiential_tech_progress(
    world: &mut SimWorld,
    town_id: TownId,
    tech: TechId,
    points: u16,
) {
    let Some((alive, era, already_known)) = world
        .town(town_id)
        .map(|t| (t.alive, t.era, t.known_techs.contains(&tech)))
    else {
        return;
    };
    if !alive || already_known || tech.era() > era {
        return;
    }
    let threshold = tech.cost();
    let mut unlocked = false;
    if let Some(t) = world.town_mut(town_id) {
        let entry = t.tech_progress.entry(tech).or_insert(0);
        *entry = entry.saturating_add(points);
        if *entry >= threshold {
            t.known_techs.insert(tech);
            t.dormant_techs.remove(&tech);
            t.tech_progress.remove(&tech);
            if t.active_research_focus == Some(tech) {
                t.active_research_focus = None;
            }
            unlocked = true;
        }
    }
    if unlocked {
        log_tech_discovery(world, town_id, tech);
    }
}

/// Sparks a Refugee Renaissance when fleeing skilled scholars/artisans reach a tolerant host town:
/// grants a burst of scholarly research progress, boosts civic development, and logs a Chronicle entry.
pub fn spark_refugee_renaissance(
    world: &mut SimWorld,
    town_id: TownId,
    scholar_id: PersonId,
) {
    let Some((alive, era, focus, known_techs, tname, center)) = world.town(town_id).map(|t| {
        (
            t.alive,
            t.era,
            t.active_research_focus,
            t.known_techs.clone(),
            t.name.clone(),
            t.center,
        )
    }) else {
        return;
    };
    if !alive {
        return;
    }
    let target_tech = focus
        .filter(|t| !known_techs.contains(t) && t.era() <= era)
        .or_else(|| {
            TechId::ALL
                .into_iter()
                .find(|t| t.era() <= era && !known_techs.contains(t))
        });
    if let Some(tech) = target_tech {
        let boost = (tech.cost() / 8).clamp(80, 260);
        grant_experiential_tech_progress(world, town_id, tech, boost);
        world.counters.refugee_tech_transfers =
            world.counters.refugee_tech_transfers.saturating_add(1);
    }
    if let Some(t) = world.town_mut(town_id) {
        t.development = t.development.saturating_add(3);
    }
    let scholar_name = world.full_name(scholar_id);
    crate::chronicle::log_chronicle(
        world,
        ChronicleCategory::Tech,
        true,
        format!("Refugee scholar {} sparked a renaissance in {}", scholar_name, tname),
        format!(
            "Fleeing upheaval, {} brought manuscripts and craft lore that accelerated learning in {}.",
            scholar_name, tname
        ),
        Some(town_id),
        Some(center),
        vec![scholar_id],
        None,
    );
}

/// Single-source-of-truth 6-Era Requirement evaluator (`Era1..=Era6`).
/// Mathematically guarantees `met_count + missing_clauses.len() == total_count`, so whenever
/// `missing_clauses` is non-empty, `met_count < total_count` ALWAYS holds!
/// Enforces strict civic/building gates so no mud-hut hamlet can ever advance into Era IV+.
pub fn evaluate_era_requirements(world: &SimWorld, town_id: TownId) -> EraRequirementCheck {
    let Some(town) = world.town(town_id) else {
        return EraRequirementCheck {
            current_era: Era::Era1,
            next_era: Some(Era::Era2),
            met_count: 0,
            total_count: 3,
            missing_clauses: vec![
                "12+ residents".to_string(),
                "4 Era I technologies".to_string(),
                "3 dwellings/farms/civic buildings".to_string(),
            ],
        };
    };

    let pop = town.residents.len();
    let count_era_techs = |e: Era| -> usize {
        town.known_techs.iter().filter(|t| t.era() == e).count()
    };
    let built_structures = town
        .buildings
        .iter()
        .filter(|bid| {
            world
                .buildings
                .get(bid.index())
                .is_some_and(|b| b.kind != BuildingKind::Campfire)
        })
        .count();
    let has_library = town.buildings.iter().any(|bid| {
        world
            .buildings
            .get(bid.index())
            .is_some_and(|b| b.kind == BuildingKind::Library)
    });
    let has_market = town.buildings.iter().any(|bid| {
        world
            .buildings
            .get(bid.index())
            .is_some_and(|b| b.kind == BuildingKind::Market)
    });
    let has_smithy = town.buildings.iter().any(|bid| {
        world
            .buildings
            .get(bid.index())
            .is_some_and(|b| b.kind == BuildingKind::Smithy)
    });

    let (next_era, clauses): (Option<Era>, Vec<(bool, String)>) = match town.era {
        Era::Era1 => (
            Some(Era::Era2),
            vec![
                (world.clock.year >= 16, "Year 16+ reached".to_string()),
                (pop >= 14, "14+ residents".to_string()),
                (count_era_techs(Era::Era1) >= 4, "4 Era I technologies".to_string()),
                (
                    built_structures >= 4,
                    "4 dwellings, farms, or civic buildings".to_string(),
                ),
            ],
        ),
        Era::Era2 => (
            Some(Era::Era3),
            vec![
                (pop >= 22, "22+ residents".to_string()),
                (count_era_techs(Era::Era2) >= 4, "4 Era II technologies".to_string()),
                (
                    town.wall_tier >= 2 || town.dock_tier >= 2 || has_library,
                    "Stone Walls, Library, or Stone Harbour".to_string(),
                ),
            ],
        ),
        Era::Era3 => (
            Some(Era::Era4),
            vec![
                (pop >= 32, "32+ residents".to_string()),
                (count_era_techs(Era::Era3) >= 4, "4 Era III technologies".to_string()),
                (
                    (has_market || !town.completed_great_works.is_empty())
                        && (town.wall_tier >= 2 || town.dock_tier >= 2 || has_library),
                    "Market or Great Work plus stone civic works".to_string(),
                ),
            ],
        ),
        Era::Era4 => (
            Some(Era::Era5),
            vec![
                (pop >= 38, "38+ residents".to_string()),
                (count_era_techs(Era::Era4) >= 4, "4 Era IV technologies".to_string()),
                (
                    (has_smithy || has_market) && (has_library || town.wall_tier >= 2 || town.dock_tier >= 2),
                    "Smithy/Market and Library or Stone Fortifications".to_string(),
                ),
            ],
        ),
        Era::Era5 => (
            Some(Era::Era6),
            vec![
                (pop >= 44, "44+ residents".to_string()),
                (count_era_techs(Era::Era5) >= 4, "4 Era V technologies".to_string()),
                (
                    !town.completed_great_works.is_empty()
                        || town.known_techs.contains(&TechId::Universities)
                        || (has_library && has_market),
                    "Great Work, Universities, or Library & Market".to_string(),
                ),
            ],
        ),
        Era::Era6 => (None, Vec::new()),
    };

    let total_count = clauses.len() as u8;
    let mut met_count = 0u8;
    let mut missing_clauses = Vec::new();
    for (met, desc) in clauses {
        if met {
            met_count += 1;
        } else {
            missing_clauses.push(desc);
        }
    }

    EraRequirementCheck {
        current_era: town.era,
        next_era,
        met_count,
        total_count,
        missing_clauses,
    }
}

/// Applies single-sack Dark Age library loss and tech regression, with Monastic Preservation.
/// A single sack can burn an intact Library and cause a Dark Age tech loss, unless monastic scribes
/// (MonasticShrine, intact MonasticScholars commandery, or Temple with MonasticScholars clergy)
/// preserve the manuscripts. Never strips base Era I survival techs or techs gating existing works.
pub fn apply_dark_age_sack_regression(world: &mut SimWorld, town_id: TownId) -> Option<TechId> {
    let town = world.town(town_id)?;
    let tname = town.name.clone();
    let center = town.center;

    // Single-sack Library destruction: a sack burns/ruins an intact Library immediately
    let intact_lib_id = town.buildings.iter().copied().find(|bid| {
        world
            .buildings
            .get(bid.index())
            .is_some_and(|b| b.kind == BuildingKind::Library && b.condition > 0)
    });
    if let Some(lib_id) = intact_lib_id {
        if let Some(b) = world.buildings.get_mut(lib_id.index()) {
            b.condition = 0;
        }
    }

    let town = world.town(town_id)?;
    let has_monastic_shrine = town.founding_origin == FoundingOrigin::MonasticShrine;
    let has_monastic_order = world.orders.iter().any(|o| {
        o.commandery_town == town_id
            && o.kind == OrderKind::MonasticScholars
            && !o.members.is_empty()
    });
    let has_temple = town.buildings.iter().any(|bid| {
        world
            .buildings
            .get(bid.index())
            .is_some_and(|b| b.kind == BuildingKind::Temple && b.condition > 0)
    });
    let has_monastic_clergy = has_temple
        && town.residents.iter().any(|&pid| {
            world.person(pid).is_some_and(|p| {
                p.alive
                    && matches!(p.role, SocialRole::Clergy { faith, .. } if world
                        .faith(faith)
                        .is_some_and(|f| f.doctrines.contains(&Doctrine::MonasticScholars)))
            })
        });
    let monastic_preserved = has_monastic_shrine || has_monastic_order || has_monastic_clergy;

    let has_stone_works = town.wall_tier >= 2
        || town.dock_tier >= 2
        || town.wall_tiles.iter().any(|&(x, y)| {
            world.in_bounds(x as i32, y as i32) && world.tile(x, y).wall == WallKind::StoneWall
        })
        || world
            .bridges
            .iter()
            .any(|b| b.town_id == town_id && b.material == BridgeMaterial::StoneArch)
        || world
            .scaffolds
            .iter()
            .any(|s| s.town_id == town_id && (s.is_wall || s.is_bridge) && s.target_tier >= 2);
    let has_market = town.buildings.iter().any(|bid| {
        world
            .buildings
            .get(bid.index())
            .is_some_and(|b| b.kind == BuildingKind::Market)
    }) || world
        .scaffolds
        .iter()
        .any(|s| s.town_id == town_id && s.kind == BuildingKind::Market);
    let has_smithy = town.buildings.iter().any(|bid| {
        world
            .buildings
            .get(bid.index())
            .is_some_and(|b| b.kind == BuildingKind::Smithy)
    }) || world
        .scaffolds
        .iter()
        .any(|s| s.town_id == town_id && s.kind == BuildingKind::Smithy);

    let candidate = town
        .known_techs
        .iter()
        .copied()
        .filter(|&t| {
            t.era() >= Era::Era2
                && !(t == TechId::Masonry && has_stone_works)
                && !(t == TechId::Mathematics && has_market)
                && !(t == TechId::Metallurgy && has_smithy)
                && !(t == TechId::SteelArms && town.gear_tier >= GearTier::Tier3)
                && !(t == TechId::PikeAndShot && town.gear_tier >= GearTier::T4PikeAndShot)
                && !(t == TechId::FieldArtillery && town.gear_tier >= GearTier::T5RoyalArtillery)
        })
        .max_by_key(|t| (t.era(), *t))?;

    if monastic_preserved {
        crate::chronicle::log_chronicle(
            world,
            ChronicleCategory::Tech,
            false,
            format!("Monastic scribes preserved {} during the sack of {}", candidate.label(), tname),
            format!(
                "Though flames scarred {}, monastic copyists smuggled manuscripts of {} to safety.",
                tname,
                candidate.label()
            ),
            Some(town_id),
            Some(center),
            Vec::new(),
            None,
        );
        return None;
    }

    if let Some(tm) = world.town_mut(town_id) {
        tm.known_techs.remove(&candidate);
        tm.dormant_techs.insert(candidate);
        tm.tech_progress.insert(candidate, 250);
    }

    let lib_note = if intact_lib_id.is_some() {
        format!(
            "The sack burned the Library of {}, casting {} into oblivion.",
            tname,
            candidate.label()
        )
    } else {
        format!(
            "Without an intact Library or monastic scribes after devastation, {} lost mastery of {}.",
            tname,
            candidate.label()
        )
    };
    crate::chronicle::log_chronicle(
        world,
        ChronicleCategory::Tech,
        true,
        format!("Dark Age loss in {}: {} forgotten", tname, candidate.label()),
        lib_note,
        Some(town_id),
        Some(center),
        Vec::new(),
        None,
    );
    Some(candidate)
}

// ============================================================================
// Event-Driven Breakthrough Hooks
// ============================================================================

/// Combat reverse-engineering breakthrough when fighting a foe with superior military tech.
pub fn trigger_combat_breakthrough(
    world: &mut SimWorld,
    town_id: TownId,
    enemy_town: Option<TownId>,
) -> Option<TechId> {
    let (era, known) = world
        .town(town_id)
        .filter(|t| t.alive)
        .map(|t| (t.era, t.known_techs.clone()))?;
    const MIL_TECHS: [TechId; 11] = [
        TechId::Palisades,
        TechId::Metallurgy,
        TechId::Masonry,
        TechId::Siegecraft,
        TechId::FeudalHeraldry,
        TechId::SteelArms,
        TechId::Blackpowder,
        TechId::PikeAndShot,
        TechId::StarFortifications,
        TechId::FieldArtillery,
        TechId::StandingRegiments,
    ];
    let reverse_eng = enemy_town.and_then(|et| {
        world.town(et).and_then(|enemy| {
            MIL_TECHS
                .into_iter()
                .find(|t| t.era() <= era && enemy.known_techs.contains(t) && !known.contains(t))
        })
    });
    let target = reverse_eng.or_else(|| {
        MIL_TECHS
            .into_iter()
            .find(|t| t.era() <= era && !known.contains(t))
    })?;
    let pts = if reverse_eng.is_some() { 24 } else { 10 };
    grant_experiential_tech_progress(world, town_id, target, pts);
    Some(target)
}

/// Maritime voyage breakthrough for coastal towns sailing active ships.
pub fn trigger_voyage_breakthrough(world: &mut SimWorld, town_id: TownId) -> Option<TechId> {
    let (era, known) = world
        .town(town_id)
        .filter(|t| t.alive)
        .map(|t| (t.era, t.known_techs.clone()))?;
    const NAVAL_TECHS: [TechId; 6] = [
        TechId::Sailing,
        TechId::Shipbuilding,
        TechId::Cartography,
        TechId::OceanNavigation,
        TechId::Galleons,
        TechId::GrandCanals,
    ];
    let target = NAVAL_TECHS
        .into_iter()
        .find(|t| t.era() <= era && !known.contains(t))?;
    let bonus = crate::culture_faith::tradition_naval_research_bonus(world, town_id);
    grant_experiential_tech_progress(world, town_id, target, 12 + bonus);
    Some(target)
}

/// Commercial breakthrough from active caravans, markets, and chartered trade.
pub fn trigger_trade_breakthrough(world: &mut SimWorld, town_id: TownId) -> Option<TechId> {
    let (era, known) = world
        .town(town_id)
        .filter(|t| t.alive)
        .map(|t| (t.era, t.known_techs.clone()))?;
    const TRADE_TECHS: [TechId; 8] = [
        TechId::Pottery,
        TechId::Writing,
        TechId::Coinage,
        TechId::Mathematics,
        TechId::GuildCharters,
        TechId::BankingCredit,
        TechId::CharteredCompanies,
        TechId::Broadsheets,
    ];
    let target = TRADE_TECHS
        .into_iter()
        .find(|t| t.era() <= era && !known.contains(t))?;
    grant_experiential_tech_progress(world, town_id, target, 10);
    Some(target)
}

/// Medical breakthrough from treating active plague outbreaks.
pub fn trigger_plague_breakthrough(world: &mut SimWorld, town_id: TownId) -> Option<TechId> {
    let (era, known) = world
        .town(town_id)
        .filter(|t| t.alive)
        .map(|t| (t.era, t.known_techs.clone()))?;
    const MED_TECHS: [TechId; 3] = [
        TechId::Herbalism,
        TechId::Quarantine,
        TechId::PublicHospitals,
    ];
    let target = MED_TECHS
        .into_iter()
        .find(|t| t.era() <= era && !known.contains(t))?;
    grant_experiential_tech_progress(world, town_id, target, 16);
    Some(target)
}

/// Agrarian breakthrough driven by drought, famine, or winter food scarcity.
pub fn trigger_drought_farming_breakthrough(world: &mut SimWorld, town_id: TownId) -> Option<TechId> {
    let (era, known) = world
        .town(town_id)
        .filter(|t| t.alive)
        .map(|t| (t.era, t.known_techs.clone()))?;
    const FARM_TECHS: [TechId; 5] = [
        TechId::Agriculture,
        TechId::AnimalHusbandry,
        TechId::CropRotation,
        TechId::Milling,
        TechId::GrandCanals,
    ];
    let target = FARM_TECHS
        .into_iter()
        .find(|t| t.era() <= era && !known.contains(t))?;
    grant_experiential_tech_progress(world, town_id, target, 14);
    Some(target)
}

fn advance_town_research(world: &mut SimWorld, town_id: TownId) {
    let Some((
        era,
        known_techs,
        focus_opt,
        dev,
        has_ocean,
        has_fishing,
        trade_trips,
        under_siege,
        plague_active,
        barony_id,
        mythic_site,
        residents,
        buildings,
        food_stock,
    )) = world.town(town_id).map(|t| {
        (
            t.era,
            t.known_techs.clone(),
            t.active_research_focus,
            t.development,
            t.has_ocean_access,
            t.has_fishing_water,
            t.trade_trips_this_year,
            t.under_siege.is_some(),
            t.plague_id.is_some(),
            t.barony_title,
            t.mythic_site,
            t.residents.clone(),
            t.buildings.clone(),
            t.stockpiles[GoodKind::Grain as usize]
                .saturating_add(t.stockpiles[GoodKind::Bread as usize])
                .saturating_add(t.stockpiles[GoodKind::Fish as usize]),
        )
    })
    else {
        return;
    };

    let focus = focus_opt
        .filter(|t| !known_techs.contains(t) && t.era() <= era)
        .or_else(|| pick_next_research_focus(world, town_id, era, &known_techs, has_ocean));

    if let Some(f) = focus {
        if let Some(t) = world.town_mut(town_id) {
            t.active_research_focus = Some(f);
        }
    }

    let scholars = residents
        .iter()
        .filter(|&&pid| {
            world.person(pid).is_some_and(|p| {
                p.alive
                    && (matches!(
                        p.role,
                        SocialRole::Burgher {
                            craft: CraftKind::Scholar,
                            ..
                        }
                    ) || p.skills.scholarship >= 65)
            })
        })
        .count() as u32;

    let monastic_clergy = residents
        .iter()
        .filter(|&&pid| {
            world.person(pid).is_some_and(|p| {
                p.alive
                    && matches!(p.role, SocialRole::Clergy { faith, .. } if world
                        .faith(faith)
                        .is_some_and(|f| f.doctrines.contains(&Doctrine::MonasticScholars)))
            })
        })
        .count() as u32;

    let intact_library_tier = buildings
        .iter()
        .filter_map(|bid| world.buildings.get(bid.index()))
        .find(|b| b.kind == BuildingKind::Library && b.condition > 0)
        .map(|b| b.tier as u32)
        .unwrap_or(0);

    let has_university = known_techs.contains(&TechId::Universities)
        && (intact_library_tier > 0 || scholars > 0 || monastic_clergy > 0);
    let has_scholarly_institution =
        scholars > 0 || monastic_clergy > 0 || intact_library_tier > 0 || has_university;

    // Update `literacy_pct` and `openness_score` from real civic institutions & doctrines
    let target_literacy: u8 = (4
        + scholars.min(5) * 6
        + monastic_clergy.min(4) * 5
        + intact_library_tier * 10
        + if known_techs.contains(&TechId::Writing) { 12 } else { 0 }
        + if known_techs.contains(&TechId::PrintingLore) { 16 } else { 0 }
        + if has_university { 14 } else { 0 }
        + if known_techs.contains(&TechId::Broadsheets) { 8 } else { 0 }
        + if known_techs.contains(&TechId::PublicPamphlets) { 8 } else { 0 }
        + if known_techs.contains(&TechId::EnlightenmentThought) { 10 } else { 0 })
    .min(100) as u8;

    let target_openness: u8 = {
        let mut op: i32 = 35;
        if has_ocean { op += 12; }
        op += (trade_trips.min(6) as i32) * 4;
        if crate::culture_faith::town_has_doctrine(world, town_id, Doctrine::TolerantSyncretism) {
            op += 16;
        }
        if crate::culture_faith::town_has_doctrine(world, town_id, Doctrine::SacredHospitality) {
            op += 12;
        }
        if crate::culture_faith::town_has_tradition(world, town_id, CulturalTradition::CharteredGuilds) {
            op += 10;
        }
        if known_techs.contains(&TechId::Broadsheets) || known_techs.contains(&TechId::PublicPamphlets) {
            op += 10;
        }
        if under_siege { op -= 18; }
        if plague_active { op -= 12; }
        op.clamp(5, 100) as u8
    };
    if let Some(t) = world.town_mut(town_id) {
        t.literacy_pct = ((t.literacy_pct as u16 * 3 + target_literacy as u16) / 4) as u8;
        t.openness_score = ((t.openness_score as u16 * 3 + target_openness as u16) / 4) as u8;
    }

    // Scholar-gated Era II+ research: without living Scholars, MonasticScholars Clergy,
    // or an intact Library/University, Era II+ passive research drops to a low trickle (1-2 pts/season)!
    let mut base_pts: u32 = if era >= Era::Era2 && !has_scholarly_institution {
        if dev >= 20 { 2 } else { 1 }
    } else {
        let scholar_power = scholars.min(4) * 3 + monastic_clergy.min(3) * 2;
        let lit_bonus = (target_literacy as u32) / 25;
        match era {
            Era::Era1 => 7 + (dev as u32 / 14).min(4) + scholars.min(2) * 2 + intact_library_tier * 3,
            Era::Era2 => 5 + (dev as u32 / 14).min(5) + scholar_power.min(8) + intact_library_tier * 3 + lit_bonus,
            Era::Era3 => 6 + (dev as u32 / 13).min(6) + scholar_power.min(10) + intact_library_tier * 4 + lit_bonus,
            Era::Era4 => 8 + (dev as u32 / 12).min(7) + scholar_power.min(12) + intact_library_tier * 5 + lit_bonus,
            Era::Era5 => 11 + (dev as u32 / 11).min(9) + scholar_power.min(14) + intact_library_tier * 6 + lit_bonus,
            Era::Era6 => 14 + (dev as u32 / 10).min(10) + scholar_power.min(16) + intact_library_tier * 6 + lit_bonus,
        }
    };
    if let Some(f) = focus {
        if world.town(town_id).is_some_and(|t| t.dormant_techs.contains(&f)) && has_scholarly_institution {
            base_pts = (base_pts * 140) / 100; // Rediscovering dormant lore is faster once scholars return!
        }
    }

    if has_scholarly_institution || era == Era::Era1 {
        if known_techs.contains(&TechId::Writing) {
            base_pts = (base_pts * 108) / 100;
        }
        if known_techs.contains(&TechId::PrintingLore) {
            base_pts = (base_pts * 110) / 100;
        }
        if has_university {
            base_pts = (base_pts * 122) / 100;
        }
        let enlightenment_pct = tech_enlightenment_research_pct(world, town_id);
        base_pts = (base_pts * enlightenment_pct) / 100;

        // Cultural tradition: ScholarlyChronicles accelerates research!
        let trad_pct = crate::culture_faith::tradition_research_speed_pct(world, town_id);
        base_pts = (base_pts * trad_pct) / 100;

        // Mythic Site & Artifact scholarship multipliers
        if let Some(sk) = mythic_site
            .and_then(|sid| world.mythic_sites.get(sid.index()))
            .map(|s| s.kind)
        {
            match sk {
                SiteKind::GlassSpire => base_pts = (base_pts * 112) / 100,
                SiteKind::FallenStar | SiteKind::OraclesSpring => base_pts = (base_pts * 108) / 100,
                _ => {}
            }
        }
        if crate::climate::town_holds_artifact(world, town_id, ArtifactKind::ChaliceOfTheOracle)
            || crate::climate::town_holds_artifact(world, town_id, ArtifactKind::TomeOfUnmaking)
        {
            base_pts = (base_pts * 110) / 100;
        }
    }

    let era_cap: u32 = if era >= Era::Era2 && !has_scholarly_institution {
        2
    } else {
        match era {
            Era::Era1 => 16,
            Era::Era2 => 18,
            Era::Era3 => 22,
            Era::Era4 => 28,
            Era::Era5 => 40,
            Era::Era6 => 50,
        }
    };
    if let Some(f) = focus {
        grant_experiential_tech_progress(world, town_id, f, base_pts.min(era_cap) as u16);
    }

    // Event-driven breakthroughs driven by real town experience:
    // 1. Voyages (active ships or ocean/fishing activity)
    let has_active_ship = world
        .ships
        .iter()
        .any(|s| s.owner_town == Some(town_id) && s.hull > 0);
    if has_active_ship {
        let _ = trigger_voyage_breakthrough(world, town_id);
    } else if has_ocean || has_fishing {
        let naval_bonus = 4 + crate::culture_faith::tradition_naval_research_bonus(world, town_id);
        for mt in [
            TechId::Sailing,
            TechId::Shipbuilding,
            TechId::Cartography,
            TechId::OceanNavigation,
            TechId::Galleons,
            TechId::GrandCanals,
        ] {
            if mt.era() <= era && !known_techs.contains(&mt) {
                grant_experiential_tech_progress(world, town_id, mt, naval_bonus);
                break;
            }
        }
    }

    // 2. Combat reverse-engineering against warring enemy realms
    let top_realm = crate::titles::top_liege(world, barony_id);
    let enemy_realm = world.active_wars.iter().find_map(|w| {
        if w.attackers.contains(&top_realm) || w.allies_atk.contains(&top_realm) {
            w.defenders.first().copied()
        } else if w.defenders.contains(&top_realm) || w.allies_def.contains(&top_realm) {
            w.attackers.first().copied()
        } else {
            None
        }
    });
    if enemy_realm.is_some() || under_siege {
        let enemy_cap = enemy_realm.and_then(|er| crate::titles::realm_capital_town(world, er));
        let _ = trigger_combat_breakthrough(world, town_id, enemy_cap);
    }

    // 3. Trade breakthroughs (scaled by CharteredCompanies)
    if trade_trips > 0 {
        let _ = trigger_trade_breakthrough(world, town_id);
    }

    // 4. Plague treatment breakthroughs
    if plague_active {
        let _ = trigger_plague_breakthrough(world, town_id);
    }

    // 5. Drought / famine farming breakthroughs
    if food_stock < 18 {
        let _ = trigger_drought_farming_breakthrough(world, town_id);
    }

    // Practical Era II stoneworking & masonry momentum for growing/walled/quarrying towns
    if era >= Era::Era2 && !known_techs.contains(&TechId::Masonry) {
        let masonry_practice = world.town(town_id).is_some_and(|tw| {
            tw.residents.len() >= 16
                || tw.wall_tier >= 1
                || tw.stockpiles[GoodKind::Stone as usize] >= 40
        });
        if masonry_practice {
            grant_experiential_tech_progress(world, town_id, TechId::Masonry, 8);
        }
    }
}

/// Applies tangible seasonal civic effects for unlocked late-era technologies
/// (`LegalCodes`, `StandingRegiments`, `CharteredCompanies`, `Broadsheets`, `EnlightenmentThought`).
fn apply_late_era_civic_tech_effects(world: &mut SimWorld, town_id: TownId) {
    let Some((known, barony_id, residents)) = world
        .town(town_id)
        .map(|t| (t.known_techs.clone(), t.barony_title, t.residents.clone()))
    else {
        return;
    };

    if known.contains(&TechId::LegalCodes) {
        let red = tech_legal_codes_unrest_reduction(world, town_id);
        if let Some(t) = world.town_mut(town_id) {
            t.unrest = t.unrest.saturating_sub(red.min(1));
        }
        let top = crate::titles::top_liege(world, barony_id);
        if world.clock.season == Season::Spring
            && world
                .title(top)
                .is_some_and(|ti| ti.capital_town == Some(town_id) && ti.legitimacy < 90)
        {
            if let Some(ti) = world.title_mut(top) {
                ti.legitimacy = ti.legitimacy.saturating_add(1).min(100);
            }
        }
    }

    if known.contains(&TechId::StandingRegiments) {
        if let Some(t) = world.town_mut(town_id) {
            let floor = (t.residents.len() as u16 / 2).clamp(8, 30);
            if t.garrison_strength < floor {
                t.garrison_strength = t.garrison_strength.saturating_add(2).min(floor);
            }
        }
    }

    if known.contains(&TechId::EnlightenmentThought) && world.clock.season == Season::Spring {
        for pid in residents.into_iter().take(6) {
            if let Some(p) = world.person_mut(pid) {
                if p.alive
                    && matches!(
                        p.role,
                        SocialRole::Burgher {
                            craft: CraftKind::Scholar,
                            ..
                        }
                    )
                    && p.skills.scholarship < 95
                {
                    p.skills.scholarship = p.skills.scholarship.saturating_add(1);
                }
            }
        }
    }
}

/// Divergent contextual technology prioritization replacing any static conveyor belt.
/// Weights every eligible technology by local geography, way of life, government, traditions,
/// economy, and current crises so coastal, warring, market, and monastic towns genuinely diverge.
pub fn score_tech_for_town(world: &SimWorld, town_id: TownId, tech: TechId) -> i32 {
    let Some(tw) = world.town(town_id) else {
        return 0;
    };
    let mut score: i32 = (6 - tech.era() as i32) * 10;
    if let Some(&prog) = tw.tech_progress.get(&tech) {
        score += (prog as i32 / 25).min(24);
    }

    let top_realm = crate::titles::top_liege(world, tw.barony_title);
    let at_war = world.active_wars.iter().any(|w| w.involves(top_realm)) || tw.under_siege.is_some();
    let gov = world
        .title(top_realm)
        .map(|ti| ti.government)
        .unwrap_or(GovernmentForm::TribalChiefdom);
    let has_market = tw.buildings.iter().any(|bid| {
        world
            .buildings
            .get(bid.index())
            .is_some_and(|b| b.kind == BuildingKind::Market && b.condition > 0)
    });
    let has_temple = tw.buildings.iter().any(|bid| {
        world
            .buildings
            .get(bid.index())
            .is_some_and(|b| b.kind == BuildingKind::Temple && b.condition > 0)
    });

    let is_coastal = tw.has_ocean_access
        || tw.dock_tier > 0
        || tw.way_of_life == WayOfLife::MaritimeMerchantRepublic
        || gov == GovernmentForm::MaritimeRepublic
        || crate::culture_faith::town_has_tradition(world, town_id, CulturalTradition::MaritimeBanking);

    let is_martial = at_war
        || tw.way_of_life == WayOfLife::FeudalKingdom
        || tw.way_of_life == WayOfLife::HighlandClan
        || gov == GovernmentForm::FeudalMonarchy
        || gov == GovernmentForm::HighlandClan
        || crate::culture_faith::town_has_tradition(world, town_id, CulturalTradition::FeudalLevies)
        || crate::culture_faith::town_has_tradition(world, town_id, CulturalTradition::HighlandRaiding)
        || crate::culture_faith::town_has_tradition(world, town_id, CulturalTradition::SteppeHorsemanship);

    let is_mercantile = has_market
        || tw.trade_trips_this_year > 0
        || tw.way_of_life == WayOfLife::FreeCharteredCity
        || gov == GovernmentForm::FreeCharteredCity
        || crate::culture_faith::town_has_tradition(world, town_id, CulturalTradition::CharteredGuilds)
        || crate::culture_faith::town_has_tradition(world, town_id, CulturalTradition::MasterSmithcraft);

    let is_monastic = gov == GovernmentForm::Theocracy
        || tw.way_of_life == WayOfLife::SacredCity
        || tw.founding_origin == FoundingOrigin::MonasticShrine
        || has_temple
        || crate::culture_faith::town_has_tradition(world, town_id, CulturalTradition::SacredLiturgies)
        || crate::culture_faith::town_has_tradition(world, town_id, CulturalTradition::ScholarlyChronicles)
        || crate::culture_faith::town_has_doctrine(world, town_id, Doctrine::MonasticScholars);

    match tech {
        // Naval & Maritime Banking cluster
        TechId::Sailing
        | TechId::Shipbuilding
        | TechId::OceanNavigation
        | TechId::Galleons
        | TechId::ClinkerLongships
        | TechId::LettersOfMarque => {
            if is_coastal {
                score += 46;
            } else {
                score -= 65;
            }
        }
        TechId::Cartography | TechId::GrandCanals | TechId::CanalLocksAndDikes => {
            if is_coastal {
                score += 36;
            }
            if is_mercantile {
                score += 14;
            }
        }
        // Military & Masonry cluster
        TechId::Palisades
        | TechId::Masonry
        | TechId::Metallurgy
        | TechId::Siegecraft
        | TechId::FeudalHeraldry
        | TechId::SteelArms
        | TechId::Blackpowder
        | TechId::PikeAndShot
        | TechId::StarFortifications
        | TechId::StarFortresses
        | TechId::FieldArtillery
        | TechId::StandingRegiments
        | TechId::StirrupsAndCompositeBows => {
            if is_martial {
                score += 40;
            }
            if at_war {
                score += 22;
            }
            if matches!(tech, TechId::Metallurgy | TechId::SteelArms)
                && crate::culture_faith::town_has_tradition(
                    world,
                    town_id,
                    CulturalTradition::MasterSmithcraft,
                )
            {
                score += 18;
            }
            if tech == TechId::StirrupsAndCompositeBows
                && crate::culture_faith::town_has_tradition(
                    world,
                    town_id,
                    CulturalTradition::SteppeHorsemanship,
                )
            {
                score += 26;
            }
        }
        // Market, Craft, Coinage, Industry & Printing cluster
        TechId::Pottery
        | TechId::Carpentry
        | TechId::Coinage
        | TechId::Mathematics
        | TechId::GuildCharters
        | TechId::BankingCredit
        | TechId::DoubleEntryBookkeeping
        | TechId::PrintingLore
        | TechId::Engineering
        | TechId::CharteredCompanies
        | TechId::Broadsheets
        | TechId::PublicPamphlets
        | TechId::Parliamentarism
        | TechId::Constitutionalism
        | TechId::DeepShaftMining
        | TechId::CharcoalCoppicing
        | TechId::SaltPreservation
        | TechId::Manufactories => {
            if is_mercantile {
                score += 40;
            }
            if is_coastal
                && matches!(
                    tech,
                    TechId::BankingCredit
                        | TechId::CharteredCompanies
                        | TechId::Coinage
                        | TechId::SaltPreservation
                        | TechId::DoubleEntryBookkeeping
                )
            {
                score += 22;
            }
        }
        // Monastic, Writing, Statecraft, Medicine & Universities cluster
        TechId::Writing
        | TechId::Herbalism
        | TechId::LegalCodes
        | TechId::Quarantine
        | TechId::QuarantineLazarettos
        | TechId::GrandArchitecture
        | TechId::Universities
        | TechId::PublicHospitals
        | TechId::EnlightenmentThought
        | TechId::RoyalPostalRelays
        | TechId::DiplomaticCiphers => {
            if is_monastic {
                score += 42;
            }
            if tw.plague_id.is_some()
                && matches!(
                    tech,
                    TechId::Herbalism
                        | TechId::Quarantine
                        | TechId::QuarantineLazarettos
                        | TechId::PublicHospitals
                )
            {
                score += 38;
            }
        }
        // Agrarian survival cluster
        TechId::Agriculture
        | TechId::AnimalHusbandry
        | TechId::CropRotation
        | TechId::Milling
        | TechId::TerraceFarming => {
            if tw.stockpiles[GoodKind::Grain as usize]
                .saturating_add(tw.stockpiles[GoodKind::Bread as usize])
                .saturating_add(tw.stockpiles[GoodKind::Fish as usize])
                < 35
                || tw.era == Era::Era1
            {
                score += 34;
            }
            if gov == GovernmentForm::PeasantCommune || tw.way_of_life == WayOfLife::FrontierFolk {
                score += 20;
            }
        }
    }

    // Small deterministic per-town tie-breaker so similar towns still branch organically
    let jitter = ((town_id.0.wrapping_mul(31) ^ (tech as u32).wrapping_mul(17)) % 7) as i32;
    score + jitter
}

fn pick_next_research_focus(
    world: &SimWorld,
    town_id: TownId,
    era: Era,
    known: &BTreeSet<TechId>,
    _has_ocean: bool,
) -> Option<TechId> {
    let exposure_map = world
        .town(town_id)
        .map(|t| t.tech_exposure.clone())
        .unwrap_or_default();
    let dormant = world
        .town(town_id)
        .map(|t| t.dormant_techs.clone())
        .unwrap_or_default();
    TechId::ALL
        .into_iter()
        .filter(|&t| {
            t.era() <= era
                && !known.contains(&t)
                && (town_satisfies_origin_gate(world, town_id, t.origin_gate())
                    || exposure_map.get(&t).copied().unwrap_or(0) >= 40
                    || dormant.contains(&t))
        })
        .max_by_key(|&t| (score_tech_for_town(world, town_id, t), std::cmp::Reverse(t)))
}

/// Physical carrier technology diffusion: active Caravans and Trade Ships physically transport
/// ideas, tools, and broadsheets between their origin and destination towns!
fn diffuse_techs_via_carriers(world: &mut SimWorld, _town_ids: &[TownId]) {
    let mut grants: Vec<(TownId, TechId, u16)> = Vec::new();
    let mut touched_dests: BTreeSet<TownId> = BTreeSet::new();

    // 1. Active land Caravans carry tech between origin_town <-> target_town
    let caravan_pairs: Vec<(TownId, TownId)> = world
        .caravans
        .iter()
        .map(|c| (c.origin_town, c.target_town))
        .collect();
    for (a, b) in caravan_pairs {
        for (src, dst) in [(a, b), (b, a)] {
            if touched_dests.contains(&dst) {
                continue;
            }
            if let Some((tech, pts)) = compute_carrier_transfer(world, src, dst, 12) {
                grants.push((dst, tech, pts));
                touched_dests.insert(dst);
            }
        }
    }

    // 2. Active Cogs / Ships carry tech between owner_town <-> target_town
    let ship_pairs: Vec<(TownId, TownId)> = world
        .ships
        .iter()
        .filter_map(|s| {
            if s.hull == 0 {
                return None;
            }
            Some((s.owner_town?, s.target_town?))
        })
        .collect();
    for (a, b) in ship_pairs {
        for (src, dst) in [(a, b), (b, a)] {
            if touched_dests.contains(&dst) {
                continue;
            }
            if let Some((tech, pts)) = compute_carrier_transfer(world, src, dst, 14) {
                grants.push((dst, tech, pts));
                touched_dests.insert(dst);
            }
        }
    }

    for (tid, tech, pts) in grants {
        grant_experiential_tech_progress(world, tid, tech, pts);
    }
}

fn compute_carrier_transfer(
    world: &SimWorld,
    src: TownId,
    dst: TownId,
    base_rate: u16,
) -> Option<(TechId, u16)> {
    if src == dst {
        return None;
    }
    let (st, dt) = (world.town(src)?, world.town(dst)?);
    if !st.alive || !dt.alive {
        return None;
    }
    let tech = st
        .known_techs
        .iter()
        .copied()
        .find(|t| t.era() <= dt.era && !dt.known_techs.contains(t))?;

    let mut rate = base_rate as u32;
    if crate::titles::top_liege(world, st.barony_title)
        == crate::titles::top_liege(world, dt.barony_title)
    {
        rate = (rate * 150) / 100;
    }
    if st.known_techs.contains(&TechId::PrintingLore) {
        rate = (rate * 125) / 100;
    }
    rate = (rate * tech_broadsheets_diffusion_pct(world, src)) / 100;
    if st.known_techs.contains(&TechId::CharteredCompanies) {
        rate = (rate * 115) / 100;
    }
    if dt.known_techs.contains(&TechId::Writing) {
        rate += 3;
    }
    Some((tech, rate.min(28) as u16))
}

/// Dramatically scaled-down ambient seasonal diffusion (1-3 pts/season; max 4 intra-realm)
/// so real technology spread relies on physical carriers (caravans, cogs, traveling scholars, refugees).
fn diffuse_techs_ambient_trickle(world: &mut SimWorld, town_ids: &[TownId]) {
    let mut grants: Vec<(TownId, TechId, u16)> = Vec::new();

    for &tid in town_ids {
        let Some((era, known_a, barony_a, partners, known_towns)) = world.town(tid).map(|t| {
            (
                t.era,
                t.known_techs.clone(),
                t.barony_title,
                t.trade_partners.clone(),
                t.known_towns.clone(),
            )
        }) else {
            continue;
        };
        let realm_a = crate::titles::top_liege(world, barony_a);
        let mut best_grant: Option<(u16, TechId)> = None;

        for &other in &known_towns {
            if other == tid {
                continue;
            }
            if !crate::diplomacy::can_towns_interact(world, tid, other, true, false) {
                continue;
            }
            let Some(ob) = world.town(other) else {
                continue;
            };
            if !ob.alive {
                continue;
            }
            let realm_b = crate::titles::top_liege(world, ob.barony_title);
            let same_realm = realm_a == realm_b;
            let is_trade_partner = partners.contains(&other);
            if !same_realm && !is_trade_partner {
                continue;
            }

            // Minimal ambient trickle: 2 pts trade partner / 1 pt same-realm, +50% intra-realm, capped at 4!
            let mut rate: u16 = if is_trade_partner { 2 } else { 1 };
            if same_realm {
                rate = ((rate * 150) / 100).max(2);
            }
            if ob.known_techs.contains(&TechId::Broadsheets) {
                rate = rate.saturating_add(1);
            }
            rate = rate.min(4);

            for &tech in &ob.known_techs {
                if tech.era() <= era && !known_a.contains(&tech) {
                    if best_grant.is_none_or(|(br, _)| rate > br) {
                        best_grant = Some((rate, tech));
                    }
                    break;
                }
            }
        }
        if let Some((rate, tech)) = best_grant {
            grants.push((tid, tech, rate));
        }
    }

    for (tid, tech, pts) in grants {
        grant_experiential_tech_progress(world, tid, tech, pts);
    }
}

/// Dispatches physical Traveling Scholars from Libraries and Monasteries carrying real
/// technology manuscripts (`economy_ledger.scholar_manuscripts`) to allied or trading towns.
fn dispatch_traveling_scholars(world: &mut SimWorld, town_ids: &[TownId]) {
    if world.economy_ledger.scholar_manuscripts.len() >= 6 {
        return;
    }
    let mut dispatched = 0usize;
    for &src_id in town_ids {
        if dispatched >= 2 || world.economy_ledger.scholar_manuscripts.len() >= 6 {
            break;
        }
        let Some((src_lm, src_known, known_towns, has_lib_or_monastery, residents)) =
            world.town(src_id).map(|t| {
                let has_lib = t.buildings.iter().any(|bid| {
                    world
                        .buildings
                        .get(bid.index())
                        .is_some_and(|b| b.kind == BuildingKind::Library && b.condition > 0)
                });
                let is_mon = t.founding_origin == FoundingOrigin::MonasticShrine;
                (
                    t.landmass_id,
                    t.known_techs.clone(),
                    t.known_towns.clone(),
                    has_lib || is_mon,
                    t.residents.clone(),
                )
            })
        else {
            continue;
        };
        if !has_lib_or_monastery || !world.rng.chance_pct(24) {
            continue;
        }

        // Find a reachable destination town lacking a tech we know
        let dest_pick = known_towns.iter().copied().find_map(|dst_id| {
            if dst_id == src_id
                || !crate::diplomacy::can_towns_interact(world, src_id, dst_id, true, false)
            {
                return None;
            }
            let dt = world.town(dst_id)?;
            if !dt.alive
                || dt.under_siege.is_some()
                || dt.gates_quarantined
                || (src_lm != 0 && dt.landmass_id != 0 && dt.landmass_id != src_lm)
            {
                return None;
            }
            let tech = src_known
                .iter()
                .copied()
                .find(|t| t.era() <= dt.era && !dt.known_techs.contains(t))?;
            Some((dst_id, dt.center, tech))
        });
        let Some((dst_id, dst_center, tech)) = dest_pick else {
            continue;
        };

        // Pick a living Scholar or Monastic Clergy in `src_id`
        let scholar = residents.into_iter().find(|&pid| {
            Some(pid) != world.inhabited_person
                && !crate::titles::is_sitting_ruler(world, pid)
                && !world.economy_ledger.scholar_manuscripts.contains_key(&pid)
                && world.person(pid).is_some_and(|p| {
                    p.alive
                        && (18..=65).contains(&p.age)
                        && !p.occupation_locked
                        && matches!(p.activity, ActivityMode::InTown { .. })
                        && (matches!(
                            p.role,
                            SocialRole::Burgher {
                                craft: CraftKind::Scholar,
                                ..
                            } | SocialRole::Clergy { .. }
                        ) || p.skills.scholarship >= 55)
                })
        });
        let Some(scholar_id) = scholar else {
            continue;
        };

        if crate::travel::start_field_mission(
            world,
            scholar_id,
            FieldMissionKind::DiplomaticEnvoy,
            src_id,
            dst_center,
            None,
        ) {
            world
                .economy_ledger
                .scholar_manuscripts
                .insert(scholar_id, (tech, dst_id));
            dispatched += 1;
        }
    }
}

fn check_era_advancement(world: &mut SimWorld, town_id: TownId) {
    let check = evaluate_era_requirements(world, town_id);
    let Some(next) = check.next_era else {
        return;
    };
    if !check.missing_clauses.is_empty() {
        return;
    }

    let (tname, center) = world
        .town(town_id)
        .map(|t| (t.name.clone(), t.center))
        .unwrap_or_else(|| ("A town".to_string(), (0, 0)));
    if let Some(t) = world.town_mut(town_id) {
        t.era = next;
        t.development = t.development.saturating_add(8);
    }

    crate::chronicle::log_chronicle(
        world,
        ChronicleCategory::Tech,
        true,
        format!("{} entered {} ({})", tname, next.roman(), next.title()),
        format!(
            "Mastery of technology and civic institutions ushered {} into {}.",
            tname,
            next.roman()
        ),
        Some(town_id),
        Some(center),
        Vec::new(),
        None,
    );
}

fn log_tech_discovery(world: &mut SimWorld, town_id: TownId, tech: TechId) {
    let notable = matches!(
        tech,
        TechId::Sailing
            | TechId::Masonry
            | TechId::Metallurgy
            | TechId::Mathematics
            | TechId::Siegecraft
            | TechId::SteelArms
            | TechId::Engineering
            | TechId::OceanNavigation
            | TechId::GrandArchitecture
            | TechId::PrintingLore
            | TechId::Blackpowder
            | TechId::PikeAndShot
            | TechId::Universities
            | TechId::FieldArtillery
            | TechId::Constitutionalism
            | TechId::EnlightenmentThought
    );
    if !notable {
        return;
    }
    let (tname, center) = world
        .town(town_id)
        .map(|t| (t.name.clone(), t.center))
        .unwrap_or_else(|| ("A town".to_string(), (0, 0)));
    crate::chronicle::log_chronicle(
        world,
        ChronicleCategory::Tech,
        false,
        format!("{} unlocked {}", tname, tech.label()),
        tech.effect_summary().to_string(),
        Some(town_id),
        Some(center),
        Vec::new(),
        None,
    );
}

// Note: Power Blocs, Ways of Life, and Government shifts are exclusively owned by `politics.rs`.
