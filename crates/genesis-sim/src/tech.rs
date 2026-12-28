//! All 41 Technologies across 6 Historical Eras (`Era I` ~Y1-50 through `Era VI` ~Y520-1000+),
//! experiential discovery bonuses, physical trade-route & `+50%` intra-realm diffusion,
//! Refugee Renaissances (`spark_refugee_renaissance`), Dark Age regression on sacked towns losing
//! their Library/scholars, single-source-of-truth `EraRequirementCheck` (strictly `met < total`
//! whenever missing clauses exist + strict civic/building gates preventing Era IV mud-hut hamlets!),
//! and 4 Internal Town Power Blocs (`Nobility`, `Burghers`, `Clergy`, `Folk`) organically driving
//! the 5 Ways of Life with strict Year-20 / Era-II gating & mid-game constitutional transformations.
//! Owned in Wave 2B by `sim-world`.

use crate::id::{PersonId, TownId};
use crate::types::*;
use crate::world::SimWorld;

/// Seasonal technology research, experiential bonuses, trade-route & intra-realm diffusion,
/// Era advancement checks, Power Blocs, and Ways of Life.
pub fn step_season_tech_and_blocs(world: &mut SimWorld) {
    let town_ids: Vec<TownId> = world
        .towns
        .iter()
        .filter(|t| t.alive)
        .map(|t| t.id)
        .collect();

    // 1. Experiential research progress & focus selection
    for &tid in &town_ids {
        advance_town_research(world, tid);
    }

    // 2. Physical trade-route & +50% intra-realm tech diffusion
    diffuse_techs_between_towns(world, &town_ids);

    // 3. Era advancement checks & 4 Internal Power Blocs / Ways of Life
    for &tid in &town_ids {
        check_era_advancement(world, tid);
        update_power_blocs_and_way_of_life(world, tid);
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

/// Applies Dark Age tech regression when a sacked town loses its Library and scholars.
/// Never strips base survival/maritime techs or techs gating existing built structures/gear.
pub fn apply_dark_age_sack_regression(world: &mut SimWorld, town_id: TownId) -> Option<TechId> {
    let town = world.town(town_id)?;
    let has_library = town.buildings.iter().any(|bid| {
        world
            .buildings
            .get(bid.index())
            .is_some_and(|b| b.kind == BuildingKind::Library)
    });
    let scholars = town
        .residents
        .iter()
        .filter(|&&pid| {
            world.person(pid).is_some_and(|p| {
                p.alive
                    && matches!(
                        p.role,
                        SocialRole::Burgher {
                            craft: CraftKind::Scholar,
                            ..
                        }
                    )
            })
        })
        .count();
    if has_library || scholars > 0 {
        return None;
    }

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

    let tname = town.name.clone();
    let center = town.center;
    if let Some(tm) = world.town_mut(town_id) {
        tm.known_techs.remove(&candidate);
        tm.tech_progress.insert(candidate, 250);
    }

    crate::chronicle::log_chronicle(
        world,
        ChronicleCategory::Tech,
        true,
        format!("Dark Age loss in {}: {} forgotten", tname, candidate.label()),
        format!(
            "Without a Library or surviving scholars after devastation, {} lost mastery of {}.",
            tname,
            candidate.label()
        ),
        Some(town_id),
        Some(center),
        Vec::new(),
        None,
    );
    Some(candidate)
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

    let library_tier = buildings
        .iter()
        .filter_map(|bid| world.buildings.get(bid.index()))
        .find(|b| b.kind == BuildingKind::Library)
        .map(|b| b.tier as u32)
        .unwrap_or(0);

    // Calibrated for authentic 6-Era pacing (~Y1-30 Era I, ~Y30-80 Era II, ~Y80-150 Era III,
    // ~Y150-240 Era IV, ~Y240-350 Era V, ~Y350-480+ Era VI — never Era IV by Year 40!):
    let mut base_pts: u32 = match era {
        Era::Era1 => 7 + (dev as u32 / 14).min(4) + scholars.min(2) * 2 + library_tier * 3,
        Era::Era2 => 6 + (dev as u32 / 14).min(5) + scholars.min(3) * 2 + library_tier * 3,
        Era::Era3 => 7 + (dev as u32 / 13).min(6) + scholars.min(3) * 3 + library_tier * 4,
        Era::Era4 => 9 + (dev as u32 / 12).min(7) + scholars.min(4) * 3 + library_tier * 5,
        Era::Era5 => 12 + (dev as u32 / 11).min(9) + scholars.min(4) * 4 + library_tier * 6,
        Era::Era6 => 15 + (dev as u32 / 10).min(10) + scholars.min(4) * 4 + library_tier * 6,
    };
    if known_techs.contains(&TechId::Writing) {
        base_pts = (base_pts * 108) / 100;
    }
    if known_techs.contains(&TechId::PrintingLore) {
        base_pts = (base_pts * 110) / 100;
    }
    if known_techs.contains(&TechId::Universities) {
        base_pts = (base_pts * 122) / 100;
    }
    if known_techs.contains(&TechId::EnlightenmentThought) {
        base_pts = (base_pts * 115) / 100;
    }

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

    let era_cap: u32 = match era {
        Era::Era1 => 16,
        Era::Era2 => 16,
        Era::Era3 => 20,
        Era::Era4 => 26,
        Era::Era5 => 38,
        Era::Era6 => 48,
    };
    if let Some(f) = focus {
        grant_experiential_tech_progress(world, town_id, f, base_pts.min(era_cap) as u16);
    }

    // Experiential discovery bonuses driven by real town activity (subtle so 6-Era pacing holds!)
    if has_ocean || has_fishing {
        for mt in [
            TechId::Sailing,
            TechId::Shipbuilding,
            TechId::Cartography,
            TechId::OceanNavigation,
            TechId::Galleons,
            TechId::GrandCanals,
        ] {
            if mt.era() <= era && !known_techs.contains(&mt) {
                grant_experiential_tech_progress(world, town_id, mt, 4);
                break;
            }
        }
    }

    let top_realm = crate::titles::top_liege(world, barony_id);
    let at_war = world.active_wars.iter().any(|w| w.involves(top_realm));
    if at_war || under_siege {
        for wt in [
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
        ] {
            if wt.era() <= era && !known_techs.contains(&wt) {
                grant_experiential_tech_progress(world, town_id, wt, 5);
                break;
            }
        }
    }

    if trade_trips > 0 {
        for tt in [
            TechId::Pottery,
            TechId::Writing,
            TechId::Coinage,
            TechId::Mathematics,
            TechId::GuildCharters,
            TechId::BankingCredit,
            TechId::CharteredCompanies,
            TechId::Broadsheets,
        ] {
            if tt.era() <= era && !known_techs.contains(&tt) {
                grant_experiential_tech_progress(world, town_id, tt, 4);
                break;
            }
        }
    }

    if plague_active {
        for pt in [TechId::Herbalism, TechId::Quarantine, TechId::PublicHospitals] {
            if pt.era() <= era && !known_techs.contains(&pt) {
                grant_experiential_tech_progress(world, town_id, pt, 7);
                break;
            }
        }
    }

    // Practical Era II stoneworking & masonry momentum for growing/walled/quarrying towns
    // so thriving towns unlock Masonry & raise Stone Walls cleanly around Year 45-58.
    if era >= Era::Era2 && !known_techs.contains(&TechId::Masonry) {
        let masonry_practice = world.town(town_id).is_some_and(|tw| {
            tw.residents.len() >= 16
                || tw.wall_tier >= 1
                || tw.stockpiles[crate::types::GoodKind::Stone as usize] >= 40
        });
        if masonry_practice {
            grant_experiential_tech_progress(world, town_id, TechId::Masonry, 8);
        }
    }
}

fn pick_next_research_focus(
    world: &SimWorld,
    town_id: TownId,
    era: Era,
    known: &std::collections::BTreeSet<TechId>,
    has_ocean: bool,
) -> Option<TechId> {
    let priority_order = [
        TechId::Agriculture,
        TechId::Carpentry,
        TechId::Sailing,
        TechId::Palisades,
        TechId::Pottery,
        TechId::AnimalHusbandry,
        TechId::Herbalism,
        TechId::Masonry,
        TechId::Metallurgy,
        TechId::Writing,
        TechId::Shipbuilding,
        TechId::CropRotation,
        TechId::Milling,
        TechId::LegalCodes,
        TechId::Mathematics,
        TechId::Coinage,
        TechId::Cartography,
        TechId::GuildCharters,
        TechId::FeudalHeraldry,
        TechId::Siegecraft,
        TechId::Quarantine,
        TechId::SteelArms,
        TechId::Engineering,
        TechId::OceanNavigation,
        TechId::GrandArchitecture,
        TechId::BankingCredit,
        TechId::PrintingLore,
        TechId::Blackpowder,
        TechId::PikeAndShot,
        TechId::Universities,
        TechId::Galleons,
        TechId::StarFortifications,
        TechId::CharteredCompanies,
        TechId::Parliamentarism,
        TechId::FieldArtillery,
        TechId::StandingRegiments,
        TechId::PublicHospitals,
        TechId::Broadsheets,
        TechId::GrandCanals,
        TechId::Constitutionalism,
        TechId::EnlightenmentThought,
    ];
    for tech in priority_order {
        if tech.era() > era || known.contains(&tech) {
            continue;
        }
        if !has_ocean
            && matches!(
                tech,
                TechId::Sailing | TechId::Shipbuilding | TechId::OceanNavigation | TechId::Galleons
            )
            && world.town(town_id).is_some_and(|t| t.known_techs.len() < 16)
        {
            continue;
        }
        return Some(tech);
    }
    TechId::ALL
        .into_iter()
        .find(|t| t.era() <= era && !known.contains(t))
}

/// Physical trade-route & `+50%` intra-realm technology diffusion strictly gated by `can_towns_interact`.
/// Bounded per receiving town per season (taking the strongest single contact per tech, max 1 diffused
/// tech/season) so large empires diffuse smoothly without instant Era VI snowballing!
fn diffuse_techs_between_towns(world: &mut SimWorld, town_ids: &[TownId]) {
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

            let mut rate: u16 = if is_trade_partner { 12 } else { 8 };
            if same_realm {
                rate = (rate * 150) / 100; // Explicit +50% intra-realm tech diffusion!
            }
            if ob.known_techs.contains(&TechId::PrintingLore) {
                rate = (rate * 125) / 100;
            }
            if ob.known_techs.contains(&TechId::Broadsheets) {
                rate = (rate * 120) / 100;
            }
            if ob.known_techs.contains(&TechId::Universities) {
                rate = (rate * 115) / 100;
            }
            if known_a.contains(&TechId::Writing) {
                rate = rate.saturating_add(3);
            }
            let dest_has_library = world.town(tid).is_some_and(|t| {
                t.buildings.iter().any(|bid| {
                    world
                        .buildings
                        .get(bid.index())
                        .is_some_and(|b| b.kind == BuildingKind::Library && b.condition > 0)
                })
            });
            if !dest_has_library && era >= Era::Era2 {
                rate = ((rate * 65) / 100).max(3); // Losing or lacking a Library slows regional lore diffusion!
            }
            rate = rate.min(26);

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

// ============================================================================
// 4 Internal Town Power Blocs & 5 Ways of Life (Strict Year-20 / Era-II Gate!)
// ============================================================================

fn update_power_blocs_and_way_of_life(world: &mut SimWorld, town_id: TownId) {
    let Some((
        pop,
        era,
        barony_id,
        center,
        estate_bp,
        wall_tier,
        dock_tier,
        trade_trips,
        has_ocean,
        faith_id,
        relics_len,
        way_of_life,
        cur_blocs,
        bloc_dom_years,
        known_techs,
        buildings,
        residents,
    )) = world.town(town_id).map(|t| {
        (
            t.residents.len(),
            t.era,
            t.barony_title,
            t.center,
            t.estate_share_bp,
            t.wall_tier,
            t.dock_tier,
            t.trade_trips_this_year,
            t.has_ocean_access,
            t.faith_id,
            t.relics.len(),
            t.way_of_life,
            t.power_blocs,
            t.bloc_dominance_years,
            t.known_techs.clone(),
            t.buildings.clone(),
            t.residents.clone(),
        )
    })
    else {
        return;
    };

    let mut noble_cnt = 0u32;
    let mut burgher_cnt = 0u32;
    let mut clergy_cnt = 0u32;
    let mut commoner_cnt = 0u32;
    for pid in &residents {
        if let Some(p) = world.person(*pid) {
            if !p.alive {
                continue;
            }
            match p.role {
                SocialRole::Ruler { .. } | SocialRole::LandedNoble { .. } => noble_cnt += 1,
                SocialRole::Burgher { .. } => burgher_cnt += 1,
                SocialRole::Clergy { .. } => clergy_cnt += 1,
                SocialRole::Commoner { .. } => commoner_cnt += 1,
                _ => {}
            }
        }
    }

    let mut townhall_tier = 0u32;
    let mut temple_tier = 0u32;
    let mut has_market = false;
    let mut pastures = 0u32;
    let mut farms = 0u32;
    for bid in &buildings {
        if let Some(b) = world.buildings.get(bid.index()) {
            match b.kind {
                BuildingKind::TownHall => townhall_tier = b.tier as u32,
                BuildingKind::Temple => temple_tier = b.tier as u32,
                BuildingKind::Market => has_market = true,
                BuildingKind::Pasture => pastures += 1,
                BuildingKind::FarmPlot => farms += 1,
                _ => {}
            }
        }
    }

    let guild_chapters = world
        .guilds
        .iter()
        .filter(|g| g.chapters.contains(&town_id))
        .count() as u32;
    let is_holy_site = world
        .faiths
        .iter()
        .any(|f| f.holy_site_town == Some(town_id));
    let top_realm = crate::titles::top_liege(world, barony_id);
    let at_war = world.active_wars.iter().any(|w| w.involves(top_realm));
    let terrain = world.tile(center.0, center.1).terrain;
    let is_highland_or_steppe = matches!(
        terrain,
        TerrainKind::Hills | TerrainKind::Tundra | TerrainKind::Steppe | TerrainKind::MountainPass
    );

    let w_nobility = 12
        + noble_cnt * 7
        + (estate_bp as u32) / 280
        + (wall_tier as u32) * 14
        + if at_war { 12 } else { 0 }
        + if townhall_tier >= 2 { 12 } else { 0 };

    let w_burghers = 10
        + burgher_cnt * 7
        + (dock_tier as u32) * 18
        + if has_market { 22 } else { 0 }
        + (trade_trips.min(10) as u32) * 3
        + guild_chapters * 14
        + if known_techs.contains(&TechId::GuildCharters) { 10 } else { 0 };

    let w_clergy = 4
        + clergy_cnt * 10
        + temple_tier * 10
        + (relics_len as u32) * 8
        + if is_holy_site { 24 } else { 0 }
        + if faith_id.is_some() { 6 } else { 0 };

    let w_folk = 20
        + commoner_cnt * 3
        + pastures * 9
        + farms * 5
        + if is_highland_or_steppe { 22 } else { 0 }
        + ((10_000u32.saturating_sub(estate_bp as u32)) / 360);

    let total_w = (w_nobility + w_burghers + w_clergy + w_folk).max(1);
    let t_nob = ((w_nobility * 100) / total_w) as u8;
    let t_bur = ((w_burghers * 100) / total_w) as u8;
    let t_clr = ((w_clergy * 100) / total_w) as u8;
    let t_flk = 100u8.saturating_sub(t_nob.saturating_add(t_bur).saturating_add(t_clr));

    let blend = |cur: u8, target: u8| -> u8 {
        ((cur as u16 * 3 + target as u16) / 4) as u8
    };
    let mut next_blocs = PowerBlocs {
        nobility: blend(cur_blocs.nobility, t_nob),
        burghers: blend(cur_blocs.burghers, t_bur),
        clergy: blend(cur_blocs.clergy, t_clr),
        folk: blend(cur_blocs.folk, t_flk),
    };
    next_blocs.normalize();

    if let Some(t) = world.town_mut(town_id) {
        t.power_blocs = next_blocs;
    }

    // HARD GATE: ZERO settled Ways of Life before Year 20 (`early_archetypes_before_y20 == 0`)!
    if world.clock.year < 20 || (era < Era::Era2 && pop < 18) {
        return;
    }

    let candidate = pick_way_of_life_from_blocs(
        next_blocs,
        has_ocean,
        dock_tier,
        has_market,
        known_techs.contains(&TechId::GuildCharters),
        faith_id.is_some(),
        temple_tier,
        is_holy_site,
        is_highland_or_steppe,
        wall_tier,
        townhall_tier,
    );

    if candidate == WayOfLife::FrontierFolk || candidate == way_of_life {
        if let Some(t) = world.town_mut(town_id) {
            t.bloc_dominance_years = 0;
        }
        return;
    }

    if candidate == WayOfLife::SacredCity {
        let living = world.living_town_count().max(1);
        let sacred_now = world
            .towns
            .iter()
            .filter(|t| t.alive && t.way_of_life == WayOfLife::SacredCity)
            .count();
        if (sacred_now + 1) * 100 > living * 40 {
            return;
        }
    }

    let should_transform = if way_of_life == WayOfLife::FrontierFolk {
        true
    } else {
        let next_dom = bloc_dom_years.saturating_add(1);
        if let Some(t) = world.town_mut(town_id) {
            t.bloc_dominance_years = next_dom;
        }
        next_dom >= 6
    };

    if !should_transform {
        return;
    }

    let year = world.clock.year;
    let tname = world
        .town(town_id)
        .map(|t| t.name.clone())
        .unwrap_or_else(|| "A town".to_string());
    if let Some(t) = world.town_mut(town_id) {
        t.way_of_life = candidate;
        t.way_of_life_adopted_year = Some(year);
        t.bloc_dominance_years = 0;
    }

    let new_gov = match candidate {
        WayOfLife::MaritimeMerchantRepublic => GovernmentForm::MaritimeRepublic,
        WayOfLife::FreeCharteredCity => GovernmentForm::FreeCharteredCity,
        WayOfLife::SacredCity => GovernmentForm::Theocracy,
        WayOfLife::HighlandClan => GovernmentForm::HighlandClan,
        WayOfLife::FeudalKingdom => GovernmentForm::FeudalMonarchy,
        WayOfLife::FrontierFolk => GovernmentForm::TribalChiefdom,
    };
    if let Some(bt) = world.title_mut(barony_id) {
        bt.government = new_gov;
    }
    let top_is_capital_here = world
        .title(top_realm)
        .is_some_and(|ti| ti.capital_town == Some(town_id));
    if top_is_capital_here {
        if let Some(top_t) = world.title_mut(top_realm) {
            top_t.government = new_gov;
        }
    }

    crate::chronicle::log_chronicle(
        world,
        ChronicleCategory::Politics,
        true,
        format!("{} embraced the {} way of life", tname, candidate.label()),
        format!(
            "Shifting civic power blocs ({}% Nobility, {}% Burghers, {}% Clergy, {}% Folk) reshaped governance in {}.",
            next_blocs.nobility, next_blocs.burghers, next_blocs.clergy, next_blocs.folk, tname
        ),
        Some(town_id),
        Some(center),
        Vec::new(),
        None,
    );
}

#[allow(clippy::too_many_arguments)]
fn pick_way_of_life_from_blocs(
    b: PowerBlocs,
    has_ocean: bool,
    dock_tier: u8,
    has_market: bool,
    has_guild_charters: bool,
    has_faith: bool,
    temple_tier: u32,
    is_holy_site: bool,
    is_highland_or_steppe: bool,
    wall_tier: u8,
    townhall_tier: u32,
) -> WayOfLife {
    if b.burghers >= b.nobility && b.burghers >= b.clergy && b.burghers >= 32 {
        if has_ocean && dock_tier >= 1 {
            return WayOfLife::MaritimeMerchantRepublic;
        }
        if has_market || has_guild_charters {
            return WayOfLife::FreeCharteredCity;
        }
    }
    if has_faith
        && (temple_tier >= 2 || is_holy_site)
        && b.clergy >= 38
        && b.clergy > b.nobility
        && b.clergy > b.burghers
        && b.clergy > b.folk
    {
        return WayOfLife::SacredCity;
    }
    if b.nobility >= b.burghers && b.nobility >= 30 && (wall_tier >= 1 || townhall_tier >= 2) {
        return WayOfLife::FeudalKingdom;
    }
    if is_highland_or_steppe && b.folk >= 34 {
        return WayOfLife::HighlandClan;
    }
    if has_ocean && dock_tier >= 1 && b.burghers >= 26 {
        return WayOfLife::MaritimeMerchantRepublic;
    }
    if has_market || has_guild_charters {
        return WayOfLife::FreeCharteredCity;
    }
    if wall_tier >= 1 || townhall_tier >= 2 {
        return WayOfLife::FeudalKingdom;
    }
    if is_highland_or_steppe {
        return WayOfLife::HighlandClan;
    }
    WayOfLife::FrontierFolk
}
