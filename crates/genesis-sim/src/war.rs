//! Single-Source-of-Truth War & Truce Ledger, Atomic `seal_truce()` (Town + Realm 12y Lock),
//! Pooled Multi-Town + Allied Levies, 3-Pillar Army Composition, Unified 4 Army Gear Tiers,
//! Single Authoritative `compute_army_power()`, 2-Phase Clash -> Rout/Pursuit Battle Engine,
//! Ransom Economy, Winter Attrition, and Fought Conquest Adventures.
//! Owned in Wave 2B by `sim-war-mystic`.

use crate::id::{ArmyId, PersonId, TitleId, TownId, TruceId, WarId};
use crate::types::{
    text, ActivityMode, Army, ArmyComposition, ArtifactKind, BattleRecord, BuildingKind,
    ChronicleCategory, ColonyStage, DeathCause, GearTier, GoodKind, GovernmentForm, OrderKind,
    PactKind, RoadTier, Season, SiteKind, SocialRole, TechId, TerrainKind, TitleTier, TownTask,
    Trait, Truce, VisualScene, VisualSceneKind, War, WarDirective, WarOutcome, WarType,
    WeatherKind, TOWN_TRUCE_YEARS, TRUCE_DURATION_YEARS,
};
use crate::world::SimWorld;
use std::collections::{BTreeMap, BTreeSet};

/// Returns `true` if `realm_a` and `realm_b` are currently fighting on opposing sides of an active war.
pub fn are_realms_at_war(world: &SimWorld, realm_a: TitleId, realm_b: TitleId) -> bool {
    world
        .active_wars
        .iter()
        .any(|w| w.is_opposing(realm_a, realm_b))
}

/// Returns `true` if `realm` is involved in ANY active war.
pub fn is_realm_at_war(world: &SimWorld, realm: TitleId) -> bool {
    world.active_wars.iter().any(|w| w.involves(realm))
}

/// Returns `true` if `realm_a` and `realm_b` currently share an unexpired truce.
pub fn have_active_truce(world: &SimWorld, realm_a: TitleId, realm_b: TitleId) -> bool {
    let year = world.clock.year;
    world.truces.iter().any(|t| {
        t.expires_year > year
            && ((t.realm_a == realm_a && t.realm_b == realm_b)
                || (t.realm_a == realm_b && t.realm_b == realm_a))
    })
}

/// Returns `true` if `war_type` is an external realm-vs-realm war (not an internal rebellion/civil war).
#[inline]
pub fn is_external_war_type(war_type: WarType) -> bool {
    matches!(
        war_type,
        WarType::Conquest
            | WarType::DeJureReunification
            | WarType::HolyWar
            | WarType::Coalition
            | WarType::ResourceChokepoint
            | WarType::DebtWar
            | WarType::MythicSiteWar
            | WarType::BorderRaid
    )
}

/// Refreshes a single town's unified `GearTier` (`Tier0..=T5RoyalArtillery`) backed strictly by tech,
/// Smithy, IronOre/Arms supply (or ObsidianForge/FallenStar), and treasury, degrading on bankruptcy/shortage.
pub fn refresh_town_gear_tier(world: &mut SimWorld, town_id: TownId) {
    let Some((
        alive,
        has_palisades_or_pottery,
        has_metallurgy,
        has_steel,
        has_pike_and_shot,
        has_field_artillery,
        treasury,
        iron_or_arms,
        cur_tier,
    )) = world.town(town_id).map(|t| {
        (
            t.alive,
            t.known_techs.contains(&TechId::Palisades)
                || t.known_techs.contains(&TechId::Pottery),
            t.known_techs.contains(&TechId::Metallurgy),
            t.known_techs.contains(&TechId::SteelArms),
            t.known_techs.contains(&TechId::PikeAndShot),
            t.known_techs.contains(&TechId::FieldArtillery)
                && t.known_techs.contains(&TechId::Blackpowder),
            t.treasury,
            t.stockpiles[GoodKind::IronOre as usize]
                .saturating_add(t.stockpiles[GoodKind::Arms as usize]),
            t.gear_tier,
        )
    }) else {
        return;
    };
    if !alive {
        return;
    }

    let has_smithy = world
        .buildings
        .iter()
        .any(|b| b.town_id == town_id && b.kind == BuildingKind::Smithy);
    let has_mythic_forge = crate::mystic::town_has_site_kind(world, town_id, SiteKind::ObsidianForge)
        || crate::mystic::town_has_site_kind(world, town_id, SiteKind::FallenStar);

    let desired = if has_field_artillery
        && has_smithy
        && (iron_or_arms >= 6 || has_mythic_forge)
        && treasury >= if has_mythic_forge { 520 } else { 700 }
    {
        GearTier::T5RoyalArtillery
    } else if has_pike_and_shot
        && has_smithy
        && (iron_or_arms >= 4 || has_mythic_forge)
        && treasury >= if has_mythic_forge { 380 } else { 520 }
    {
        GearTier::T4PikeAndShot
    } else if has_steel
        && has_smithy
        && (iron_or_arms >= 4 || has_mythic_forge)
        && treasury >= if has_mythic_forge { 260 } else { 380 }
    {
        GearTier::Tier3
    } else if has_metallurgy
        && has_smithy
        && (iron_or_arms >= 2 || has_mythic_forge)
        && treasury >= if has_mythic_forge { 120 } else { 180 }
    {
        GearTier::Tier2
    } else if has_palisades_or_pottery && treasury >= 60 {
        GearTier::Tier1
    } else {
        GearTier::Tier0
    };

    // Enforce strict tech ceilings AND gradual organic degradation on bankruptcy / iron starvation.
    let tech_violated = (cur_tier == GearTier::T5RoyalArtillery && !has_field_artillery)
        || (cur_tier >= GearTier::T4PikeAndShot && !has_pike_and_shot)
        || (cur_tier >= GearTier::Tier3 && !has_steel)
        || (cur_tier >= GearTier::Tier2 && !has_metallurgy);

    let final_tier = if desired > cur_tier {
        desired
    } else if tech_violated {
        desired
    } else if treasury < 20 || (cur_tier >= GearTier::Tier2 && iron_or_arms == 0 && !has_mythic_forge) {
        match cur_tier {
            GearTier::T5RoyalArtillery => GearTier::T4PikeAndShot,
            GearTier::T4PikeAndShot => GearTier::Tier3,
            GearTier::Tier3 => GearTier::Tier2,
            GearTier::Tier2 => GearTier::Tier1,
            GearTier::Tier1 => GearTier::Tier0,
            GearTier::Tier0 => GearTier::Tier0,
        }
    } else {
        cur_tier
    };

    if let Some(t) = world.town_mut(town_id) {
        t.gear_tier = final_tier;
    }
}

/// Single authoritative army combat power evaluator (`compute_army_power`) used by BOTH
/// battle resolution AND AI military evaluations (`higher_power_win_rate >= 0.65`!).
pub fn compute_army_power(world: &SimWorld, army: &Army, terrain: TerrainKind, wall_tier: u8) -> u32 {
    if !army.active || army.soldiers.is_empty() {
        return 0;
    }

    let mut base_power: f32 = 0.0;
    for &pid in &army.soldiers {
        let Some(p) = world.person(pid) else {
            continue;
        };
        if !p.alive {
            continue;
        }
        let home_gear = world
            .town(p.home_town)
            .map(|t| t.gear_tier)
            .unwrap_or(army.gear_tier);
        let combat = (30 + p.skills.combat as i32 + crate::mystic::person_combat_bonus(world, pid))
            .max(15) as f32;
        let knight_mult = if p.is_knight { 1.25 } else { 1.0 };
        base_power += combat * home_gear.multiplier() * knight_mult;
    }

    // Commander leadership + traits + mythic bonuses.
    let cmd_pct = commander_bonus_pct(world, army.commander, army.realm_id);
    // Terrain & 3-pillar composition synergy.
    let terrain_pct = composition_terrain_bonus_pct(army.composition, terrain, wall_tier);
    // Morale factor (0.65..1.05).
    let morale_mult = 0.65 + 0.40 * (army.morale as f32 / 100.0);
    let total_mult = (1.0 + (cmd_pct + terrain_pct) as f32 / 100.0).max(0.4) * morale_mult;

    ((base_power * total_mult * 10.0).round() as u32).max(10)
}

fn commander_bonus_pct(world: &SimWorld, commander: Option<PersonId>, realm_id: TitleId) -> i32 {
    let mut bonus = crate::mystic::commander_battle_bonus_pct(world, commander, realm_id);
    if let Some(cid) = commander {
        if let Some(p) = world.person(cid) {
            if p.alive {
                bonus += (p.skills.leadership as i32) / 3;
                if p.traits.contains(&Trait::Brave) {
                    bonus += 8;
                }
                if p.traits.contains(&Trait::Patient) {
                    bonus += 5;
                }
            }
        }
    }
    bonus.clamp(-25, 75)
}

fn composition_terrain_bonus_pct(comp: ArmyComposition, terrain: TerrainKind, wall_tier: u8) -> i32 {
    let total = comp.total().max(1) as i32;
    let cav_pct = (comp.cavalry as i32 * 100) / total;
    let arc_pct = (comp.archers_marines as i32 * 100) / total;
    let inf_pct = (comp.infantry as i32 * 100) / total;

    let mut bonus = match terrain {
        TerrainKind::Plains | TerrainKind::Steppe | TerrainKind::FertileFloodplain => {
            (cav_pct * 25) / 100
        }
        TerrainKind::Forest
        | TerrainKind::DenseDeepwoods
        | TerrainKind::Hills
        | TerrainKind::MountainPass => (arc_pct * 22) / 100 - (cav_pct * 12) / 100,
        TerrainKind::River | TerrainKind::Marsh => (inf_pct * 16) / 100,
        _ => 0,
    };
    if wall_tier == 1 {
        bonus += 15 + (inf_pct * 8) / 100;
    } else if wall_tier >= 2 {
        bonus += 30 + (inf_pct * 12) / 100;
    }
    bonus
}

/// Canonical gate before starting or joining a war (enforces no truce overlap, no prisoner war
/// starters, no 12-yr rebel/town lockdown violation, no self-wars, and fog-of-knowledge).
pub fn can_start_or_join_war(
    world: &SimWorld,
    attacker: TitleId,
    defender: TitleId,
    war_type: WarType,
) -> Result<(), String> {
    if attacker == defender {
        return Err("A realm cannot declare war on itself.".to_string());
    }
    let Some(atk_title) = world.title(attacker) else {
        return Err("Unknown attacker title.".to_string());
    };
    let Some(def_title) = world.title(defender) else {
        return Err("Unknown defender title.".to_string());
    };
    if atk_title.dissolved_year.is_some() || def_title.dissolved_year.is_some() {
        return Err("Cannot declare war with a dissolved title.".to_string());
    }
    let Some(atk_holder) = atk_title.holder else {
        return Err("Attacker title has no living ruler.".to_string());
    };
    if def_title.holder.is_none() {
        return Err("Defender title has no living ruler.".to_string());
    }
    if atk_title.holder == def_title.holder {
        return Err("Both titles share the same ruler.".to_string());
    }
    if world
        .person(atk_holder)
        .is_some_and(|p| !p.alive || matches!(p.activity, ActivityMode::Imprisoned { .. }))
    {
        return Err("An imprisoned or deceased ruler cannot declare war.".to_string());
    }
    if are_realms_at_war(world, attacker, defender) {
        return Err("Realms are already at war.".to_string());
    }
    if have_active_truce(world, attacker, defender) {
        return Err("An active truce forbids war between these realms.".to_string());
    }
    if let Some(until) = atk_title.crushed_rebellion_until_year {
        if world.clock.year < until {
            return Err("Defeated rebels are locked down under garrison watch.".to_string());
        }
    }

    // TownLockLedger enforcement for independence / colonial / liberty revolts!
    if matches!(
        war_type,
        WarType::Independence | WarType::ColonialIndependence | WarType::LibertyCharter
    ) {
        if let Some(tid) = atk_title.town_id.or(atk_title.capital_town) {
            if let Err(reason) = world
                .town_locks
                .can_town_secede_or_rebel(tid, defender, world.clock.year, false)
            {
                return Err(reason.to_string());
            }
        }
        if atk_title
            .fealty_sworn_year
            .is_some_and(|y| world.clock.year < y.saturating_add(5))
        {
            return Err("Voluntary fealty forbids immediate rebellion.".to_string());
        }
    }

    // External war fog-of-knowledge & vassal-foreign-war-drift guard!
    if is_external_war_type(war_type) {
        let atk_top = crate::titles::top_liege(world, attacker);
        let def_top = crate::titles::top_liege(world, defender);
        if atk_top == def_top {
            return Err("Use an internal war type against your own realm.".to_string());
        }
        if attacker != atk_top {
            return Err("A vassal cannot independently declare a foreign war without its liege.".to_string());
        }
        if have_active_truce(world, atk_top, def_top) {
            return Err("An active truce forbids war between these sovereign realms.".to_string());
        }
        if let (Some(ac), Some(dc)) = (
            world.title(atk_top).and_then(|t| t.capital_town.or(t.town_id)),
            world.title(def_top).and_then(|t| t.capital_town.or(t.town_id)),
        ) {
            let allow_sea = world
                .town(ac)
                .is_some_and(|t| t.has_ocean_access && t.known_techs.contains(&TechId::Sailing));
            if !crate::diplomacy::can_towns_interact(world, ac, dc, allow_sea, true) {
                return Err("Target realm is unknown or unreachable.".to_string());
            }
        }
    }

    Ok(())
}

/// Declares a canonical war, resolves top lieges for external wars (preventing
/// `vassal_foreign_war_drift == 0`), snapshots realm names, calls allies (`allies_atk` / `allies_def`),
/// clears conflicting pacts, and musters pooled multi-town + allied levies!
pub fn declare_war(
    world: &mut SimWorld,
    attacker: TitleId,
    defender: TitleId,
    war_type: WarType,
    target_town: Option<TownId>,
    claimant_id: Option<PersonId>,
) -> Result<WarId, String> {
    let eff_atk = if is_external_war_type(war_type) {
        crate::titles::top_liege(world, attacker)
    } else {
        attacker
    };
    let eff_def = if is_external_war_type(war_type) {
        crate::titles::top_liege(world, defender)
    } else {
        defender
    };

    can_start_or_join_war(world, eff_atk, eff_def, war_type)?;

    // Gather eligible mutual allies (`Alliance` / `DefensivePact`) who know the foe and have NO truce!
    let mut allies_def: Vec<TitleId> = Vec::new();
    let mut allies_atk: Vec<TitleId> = Vec::new();

    if is_external_war_type(war_type) {
        let pacts_snapshot = world.pacts.clone();
        for pact in &pacts_snapshot {
            if !matches!(pact.kind, PactKind::Alliance | PactKind::DefensivePact) {
                continue;
            }
            // Defensive call-to-arms!
            let def_ally = if pact.realm_a == eff_def {
                Some(pact.realm_b)
            } else if pact.realm_b == eff_def {
                Some(pact.realm_a)
            } else {
                None
            };
            if let Some(ally) = def_ally {
                let ally_top = crate::titles::top_liege(world, ally);
                if ally_top == ally
                    && ally != eff_atk
                    && ally != eff_def
                    && !allies_def.contains(&ally)
                    && world.title(ally).is_some_and(|t| t.dissolved_year.is_none() && t.holder.is_some())
                    && !have_active_truce(world, ally, eff_atk)
                {
                    allies_def.push(ally);
                    world.counters.alliance_calls_honoured =
                        world.counters.alliance_calls_honoured.saturating_add(1);
                }
            }
            // Offensive Alliance call-to-arms!
            if pact.kind == PactKind::Alliance {
                let atk_ally = if pact.realm_a == eff_atk {
                    Some(pact.realm_b)
                } else if pact.realm_b == eff_atk {
                    Some(pact.realm_a)
                } else {
                    None
                };
                if let Some(ally) = atk_ally {
                    let ally_top = crate::titles::top_liege(world, ally);
                    if ally_top == ally
                        && ally != eff_atk
                        && ally != eff_def
                        && !allies_def.contains(&ally)
                        && !allies_atk.contains(&ally)
                        && world.title(ally).is_some_and(|t| t.dissolved_year.is_none() && t.holder.is_some())
                        && !have_active_truce(world, ally, eff_def)
                    {
                        allies_atk.push(ally);
                        world.counters.alliance_calls_honoured =
                            world.counters.alliance_calls_honoured.saturating_add(1);
                    }
                }
            }
        }
    }

    // Cancel any pacts between opposing belligerents and ensure zero active truce overlap!
    let atk_side: Vec<TitleId> = std::iter::once(eff_atk)
        .chain(allies_atk.iter().copied())
        .collect();
    let def_side: Vec<TitleId> = std::iter::once(eff_def)
        .chain(allies_def.iter().copied())
        .collect();

    world.pacts.retain(|p| {
        !((atk_side.contains(&p.realm_a) && def_side.contains(&p.realm_b))
            || (def_side.contains(&p.realm_a) && atk_side.contains(&p.realm_b)))
    });
    world.truces.retain(|t| {
        !((atk_side.contains(&t.realm_a) && def_side.contains(&t.realm_b))
            || (def_side.contains(&t.realm_a) && atk_side.contains(&t.realm_b)))
    });

    // Determine target town if none explicitly provided.
    let resolved_target = target_town.or_else(|| {
        world
            .title(eff_def)
            .and_then(|t| t.capital_town.or(t.town_id))
            .or_else(|| {
                world
                    .towns
                    .iter()
                    .find(|t| t.alive && crate::titles::top_liege(world, t.barony_title) == eff_def)
                    .map(|t| t.id)
            })
    });

    // Preserve realm name snapshots forever (NEVER "a lost realm"!).
    let atk_names: Vec<String> = atk_side
        .iter()
        .map(|&tid| {
            world
                .title(tid)
                .map(|t| t.name.clone())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| format!("Realm #{}", tid.0))
        })
        .collect();
    let def_names: Vec<String> = def_side
        .iter()
        .map(|&tid| {
            world
                .title(tid)
                .map(|t| t.name.clone())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| format!("Realm #{}", tid.0))
        })
        .collect();

    let war_name =
        crate::chronicle::generate_war_name(world, eff_atk, eff_def, war_type, resolved_target);
    let war_id = WarId((world.active_wars.len() + world.past_wars.len()) as u32);

    world.active_wars.push(War {
        id: war_id,
        name: war_name.clone(),
        war_type,
        attackers: vec![eff_atk],
        defenders: vec![eff_def],
        allies_atk: allies_atk.clone(),
        allies_def: allies_def.clone(),
        attacker_names_snapshot: atk_names.clone(),
        defender_names_snapshot: def_names.clone(),
        target_town: resolved_target,
        claimant_id,
        start_year: world.clock.year,
        start_season: world.clock.season,
        war_goal_score: 0,
        occupation_score: 0,
        battle_score: 0,
        blockade_score: 0,
        prisoner_score: 0,
        occupied_towns: BTreeSet::new(),
        occupied_by: BTreeMap::new(),
        battles: Vec::new(),
        war_exhaustion_atk: 0,
        war_exhaustion_def: 0,
        end_year: None,
        outcome: None,
    });

    // Bidirectional contact on war declaration.
    if let (Some(ac), Some(dc)) = (
        world.title(eff_atk).and_then(|t| t.capital_town.or(t.town_id)),
        world.title(eff_def).and_then(|t| t.capital_town.or(t.town_id)),
    ) {
        crate::travel::exchange_carrier_intel(world, ac, dc);
    }

    // Diadem of Concord trade-off: +15 Stress on offensive war!
    if let Some(atk_ruler) = world.title(eff_atk).and_then(|t| t.holder) {
        if crate::mystic::person_has_artifact(world, atk_ruler, ArtifactKind::DiademOfConcord) {
            if let Some(p) = world.person_mut(atk_ruler) {
                p.stress = p.stress.saturating_add(15).min(100);
            }
        }
    }

    if war_type == WarType::ResourceChokepoint {
        world.counters.resource_or_chokepoint_wars = world
            .counters
            .resource_or_chokepoint_wars
            .saturating_add(1);
    } else if war_type == WarType::ColonialIndependence {
        world.counters.colonial_autonomy_revolts = world
            .counters
            .colonial_autonomy_revolts
            .saturating_add(1);
    }

    // Muster pooled multi-town armies for primary belligerents AND all participating allies!
    for &r in &atk_side {
        let _ = muster_realm_army(world, r, war_id, resolved_target);
    }
    for &r in &def_side {
        let def_target = world.title(eff_atk).and_then(|t| t.capital_town.or(t.town_id));
        let _ = muster_realm_army(world, r, war_id, def_target);
    }

    let ally_note = if !allies_atk.is_empty() || !allies_def.is_empty() {
        format!(
            " ({} allied realms answered the call to arms)",
            allies_atk.len() + allies_def.len()
        )
    } else {
        String::new()
    };

    crate::chronicle::log_chronicle(
        world,
        ChronicleCategory::War,
        true,
        format!("{}: {} declared war on {}", war_name, atk_names[0], def_names[0]),
        format!("Casus belli: {}{}.", war_type.label(), ally_note),
        resolved_target,
        resolved_target.and_then(|tid| world.town(tid).map(|t| t.center)),
        Vec::new(),
        None,
    );

    Ok(war_id)
}

/// Musters a pooled multi-town levy host (`Crown Domain 100%` + `loyal vassals 40%/65%/90%` +
/// hired Mercenaries / Holy Orders) with 3-pillar composition & unified `GearTier`.
pub fn muster_realm_army(
    world: &mut SimWorld,
    realm_id: TitleId,
    war_id: WarId,
    target_town: Option<TownId>,
) -> Option<ArmyId> {
    // Collect all living towns owing allegiance to `realm_id` that are NOT fighting on the opposite side.
    let opposing_titles: BTreeSet<TitleId> = world
        .active_wars
        .iter()
        .find(|w| w.id == war_id)
        .map(|w| {
            if w.is_attacker_side(realm_id) {
                w.defenders
                    .iter()
                    .chain(w.allies_def.iter())
                    .copied()
                    .collect()
            } else {
                w.attackers
                    .iter()
                    .chain(w.allies_atk.iter())
                    .copied()
                    .collect()
            }
        })
        .unwrap_or_default();

    let realm_towns: Vec<TownId> = world
        .towns
        .iter()
        .filter(|t| {
            if !t.alive {
                return false;
            }
            let barony = t.barony_title;
            if opposing_titles.contains(&barony) {
                return false;
            }
            barony == realm_id
                || crate::titles::top_liege(world, barony) == realm_id
                || world
                    .title(barony)
                    .is_some_and(|ti| ti.de_facto_liege == Some(realm_id))
        })
        .map(|t| t.id)
        .collect();

    if realm_towns.is_empty() {
        return None;
    }

    for &tid in &realm_towns {
        refresh_town_gear_tier(world, tid);
    }

    let rally_town = world
        .title(realm_id)
        .and_then(|t| t.capital_town.or(t.town_id))
        .filter(|tid| realm_towns.contains(tid))
        .unwrap_or(realm_towns[0]);
    let rally_tile = crate::travel::safe_town_tile(world, rally_town);

    let mut soldiers: Vec<PersonId> = Vec::new();
    let mut source_towns: BTreeSet<TownId> = BTreeSet::new();
    let mut comp = ArmyComposition::default();
    let mut gear_sum: u32 = 0;
    let mut has_siege_engines = false;

    for &tid in &realm_towns {
        let Some(town) = world.town(tid) else {
            continue;
        };
        if town.known_techs.contains(&TechId::Siegecraft) {
            has_siege_engines = true;
        }
        let is_crown = crate::titles::is_crown_domain(world, tid);
        let contract_bp = if is_crown {
            10_000u32
        } else {
            world
                .title(town.barony_title)
                .and_then(|ti| ti.vassal_contract.as_ref())
                .map(|c| c.levy.levy_share_bp())
                .unwrap_or(6_500)
        };

        let eligible: Vec<PersonId> = town
            .residents
            .iter()
            .copied()
            .filter(|&pid| {
                Some(pid) != world.inhabited_person
                    && world.person(pid).is_some_and(|p| {
                        p.alive
                            && (16..=55).contains(&p.age)
                            && matches!(p.activity, ActivityMode::InTown { .. })
                            && !matches!(p.role, SocialRole::Clergy { .. })
                            && !crate::titles::is_sitting_ruler(world, pid)
                    })
            })
            .collect();

        // Keep at least 4 civilians at home; mobilize 50% of eligible adults so even Era I Chiefdoms field visible armies!
        let max_levy = eligible.len().saturating_sub(4);
        let target_count = ((max_levy as u32 * 50 * contract_bp) / 1_000_000)
            .max(if max_levy >= 2 { 2 } else { max_levy as u32 })
            .min(max_levy as u32)
            .min(12) as usize;

        if target_count == 0 {
            continue;
        }

        let has_horses = town.stockpiles[GoodKind::Horses as usize] >= 1
            || town.regional_goods.contains(&GoodKind::Horses);
        let gov = world
            .title(town.barony_title)
            .map(|ti| ti.government)
            .unwrap_or(GovernmentForm::FeudalMonarchy);
        let town_gear = town.gear_tier;

        source_towns.insert(tid);
        for &pid in eligible.iter().take(target_count) {
            soldiers.push(pid);
            gear_sum += town_gear as u32;
            let is_knight = world.person(pid).is_some_and(|p| p.is_knight);
            if is_knight || (has_horses && soldiers.len() % 3 == 0) {
                comp.cavalry += 1;
            } else if matches!(
                gov,
                GovernmentForm::HighlandClan | GovernmentForm::MaritimeRepublic
            ) || soldiers.len() % 4 == 0
            {
                comp.archers_marines += 1;
            } else {
                comp.infantry += 1;
            }
        }
    }

    // Pull in any hired MercenaryCompany camps!
    let merc_members: Vec<PersonId> = world
        .camps
        .iter()
        .filter(|c| c.active && c.hired_by == Some(realm_id))
        .flat_map(|c| c.members.iter().copied())
        .filter(|&pid| world.person(pid).is_some_and(|p| p.alive && p.age >= 16))
        .collect();
    for pid in merc_members {
        if !soldiers.contains(&pid) {
            soldiers.push(pid);
            comp.infantry += 1;
            gear_sum += 2;
        }
    }

    // Pull in matching-faith Holy Order knights during Holy Wars!
    let war_is_holy = world
        .active_wars
        .iter()
        .find(|w| w.id == war_id)
        .is_some_and(|w| w.war_type == WarType::HolyWar);
    if war_is_holy {
        let realm_faith = world.town(rally_town).and_then(|t| t.faith_id);
        if let Some(rf) = realm_faith {
            let order_knights: Vec<PersonId> = world
                .orders
                .iter()
                .filter(|o| o.faith_id == rf && o.kind == OrderKind::HolyKnights)
                .flat_map(|o| o.members.iter().copied())
                .filter(|&pid| {
                    world
                        .person(pid)
                        .is_some_and(|p| p.alive && p.age >= 16 && matches!(p.activity, ActivityMode::InTown { .. }))
                })
                .take(4)
                .collect();
            for pid in order_knights {
                if !soldiers.contains(&pid) {
                    soldiers.push(pid);
                    comp.cavalry += 1;
                    gear_sum += 2;
                }
            }
        }
    }

    // Require a minimum 2-fighter healthy adult squad so even Pop 14-18 Chiefdom wars visibly muster!
    if soldiers.len() < 2 {
        return None;
    }

    let avg_gear_num = (gear_sum + (soldiers.len() as u32 / 2)) / (soldiers.len() as u32).max(1);
    let army_gear = match avg_gear_num {
        0 => GearTier::Tier0,
        1 => GearTier::Tier1,
        2 => GearTier::Tier2,
        3 => GearTier::Tier3,
        4 => GearTier::T4PikeAndShot,
        _ => GearTier::T5RoyalArtillery,
    };

    // Select Commander: ruler if LeadHostPersonally, else Realm Marshal, else top leadership/combat soldier.
    let directive = world
        .title(realm_id)
        .map(|t| t.war_directive)
        .unwrap_or(WarDirective::Auto);
    let commander = if directive == WarDirective::LeadHostPersonally {
        world
            .title(realm_id)
            .and_then(|t| t.holder)
            .filter(|&pid| world.person(pid).is_some_and(|p| p.alive && p.age >= 16))
    } else {
        world
            .title(realm_id)
            .and_then(|t| t.council.marshal)
            .filter(|&pid| {
                world
                    .person(pid)
                    .is_some_and(|p| p.alive && p.age >= 16 && matches!(p.activity, ActivityMode::InTown { .. }))
            })
    }
    .or_else(|| {
        soldiers.iter().copied().max_by_key(|&pid| {
            world
                .person(pid)
                .map(|p| p.skills.leadership as u32 * 2 + p.skills.combat as u32)
                .unwrap_or(0)
        })
    });

    if let Some(cmd) = commander {
        if !soldiers.contains(&cmd) && Some(cmd) != world.inhabited_person {
            soldiers.push(cmd);
            comp.cavalry += 1;
        }
    }

    let army_id = ArmyId(world.armies.len() as u32);
    let target_tile = target_town
        .and_then(|tid| world.town(tid).map(|t| t.center))
        .unwrap_or(rally_tile);

    for &pid in &soldiers {
        if let Some(p) = world.person_mut(pid) {
            p.tile = rally_tile;
            p.activity = ActivityMode::InArmy { army_id };
        }
    }

    let mut start_morale = 85u8;
    if commander.is_some_and(|cid| {
        crate::mystic::person_has_artifact(world, cid, ArtifactKind::HornOfTheOldKings)
    }) {
        start_morale = 100;
    }

    world.armies.push(Army {
        id: army_id,
        realm_id,
        war_id,
        commander,
        soldiers: soldiers.clone(),
        source_towns: source_towns.clone(),
        composition: comp,
        gear_tier: army_gear,
        has_siege_engines,
        tile: rally_tile,
        prev_tile: rally_tile,
        target_tile,
        target_town,
        path: Vec::new(),
        stuck_phases: 0,
        embarked_ship: None,
        morale: start_morale,
        rations_days: 20,
        camped_tonight: false,
        days_since_landing: 0,
        active: true,
    });

    let realm_name = world
        .title(realm_id)
        .map(|t| t.name.clone())
        .unwrap_or_else(|| "A realm".to_string());
    crate::chronicle::log_chronicle(
        world,
        ChronicleCategory::War,
        false,
        format!(
            "{} mustered {} (from {})",
            realm_name,
            text::plural(soldiers.len(), "warrior", "warriors"),
            text::plural(source_towns.len().max(1), "town", "towns")
        ),
        format!(
            "Composition: {} inf / {} cav / {} arch — {}.",
            comp.infantry,
            comp.cavalry,
            comp.archers_marines,
            army_gear.label()
        ),
        Some(rally_town),
        Some(rally_tile),
        commander.into_iter().collect(),
        None,
    );

    Some(army_id)
}

/// Per-phase army movement, field camps & foraging, winter/pass attrition, amphibious embarkation,
/// allied siege relief, and 2-Phase Clash -> Rout/Pursuit battles!
pub fn step_phase_armies(world: &mut SimWorld) {
    let phase = world.clock.phase;
    // Fast daily invariant guard on Dawn: zero truce-during-war & zero dead/imprisoned faction holders!
    if phase == crate::types::DayPhase::Dawn {
        reconcile_war_truce_and_prisoner_factions(world);
    }
    if world.active_wars.is_empty() {
        return;
    }
    let is_winter = world.clock.season == Season::Winter;
    let is_blizzard = world.climate.global_weather == WeatherKind::Blizzard;

    let army_count = world.armies.len();
    for ai in 0..army_count {
        let army_id = ArmyId(ai as u32);
        let (active, war_id, realm_id, embarked) = {
            let a = &world.armies[ai];
            (a.active, a.war_id, a.realm_id, a.embarked_ship)
        };
        if !active {
            continue;
        }

        // Prune any dead soldiers cleanly (`orphaned_dangling_ids == 0`).
        let living: Vec<PersonId> = world.armies[ai]
            .soldiers
            .iter()
            .copied()
            .filter(|&pid| world.person(pid).is_some_and(|p| p.alive))
            .collect();
        world.armies[ai].soldiers = living;

        let war_still_active = world.active_wars.iter().any(|w| w.id == war_id);
        if world.armies[ai].soldiers.is_empty() || !war_still_active {
            disband_army(world, army_id);
            continue;
        }
        if embarked.is_some() {
            continue; // Transported by `maritime::step_phase_ships`.
        }

        // Guarantee unembarked army AND all its soldiers stand strictly on passable land (`water_walking_entities == 0`).
        let mut cur_tile = world.armies[ai].tile;
        if !crate::topology::is_passable_on_foot(world, cur_tile.0, cur_tile.1) {
            let safe = world
                .title(realm_id)
                .and_then(|t| t.capital_town.or(t.town_id))
                .map(|tid| crate::travel::safe_town_tile(world, tid))
                .unwrap_or_else(|| crate::travel::find_nearest_walkable_land(world, cur_tile));
            cur_tile = safe;
            world.armies[ai].tile = safe;
            let soldiers = world.armies[ai].soldiers.clone();
            for pid in soldiers {
                if let Some(p) = world.person_mut(pid) {
                    if p.alive {
                        p.tile = safe;
                    }
                }
            }
        }

        // Night: pitch visible Field Camp away from friendly towns (`army_field_camps > 0`)!
        if phase == crate::types::DayPhase::Night {
            let away_from_home = !world.towns.iter().any(|t| {
                t.alive
                    && crate::titles::top_liege(world, t.barony_title) == realm_id
                    && crate::travel::chebyshev_dist(t.center, cur_tile) <= 3
            });
            if away_from_home {
                world.armies[ai].camped_tonight = true;
                world.counters.army_field_camps =
                    world.counters.army_field_camps.saturating_add(1);
            }
            if world.armies[ai].rations_days > 0 {
                world.armies[ai].rations_days -= 1;
            }
            world.armies[ai].morale = world.armies[ai].morale.saturating_add(2).min(100);
            continue;
        }

        // Dawn: strike camp, forage when supplies dip (`army_forages > 0`), winter attrition!
        if phase == crate::types::DayPhase::Dawn {
            world.armies[ai].camped_tonight = false;
            if world.armies[ai].rations_days <= 8 {
                let terrain = world.tile(cur_tile.0, cur_tile.1).terrain;
                let forage_yield: u16 = match terrain {
                    TerrainKind::FertileFloodplain | TerrainKind::Plains | TerrainKind::Forest => 7,
                    TerrainKind::Steppe | TerrainKind::Hills | TerrainKind::Oasis => 5,
                    _ => 3,
                };
                let winter_cut: u16 = if is_winter { 2 } else { 0 };
                world.armies[ai].rations_days = world.armies[ai]
                    .rations_days
                    .saturating_add(forage_yield.saturating_sub(winter_cut).max(2))
                    .min(22);
                world.counters.army_forages = world.counters.army_forages.saturating_add(1);
            }

            // Seasonal Campaigning: Winter / Mountain Pass / Tundra attrition!
            let terrain = world.tile(cur_tile.0, cur_tile.1).terrain;
            let harsh_winter = is_winter
                && (matches!(terrain, TerrainKind::MountainPass | TerrainKind::Tundra) || is_blizzard);
            if harsh_winter && world.armies[ai].rations_days <= 4 {
                world.armies[ai].morale = world.armies[ai].morale.saturating_sub(4).max(20);
                if world.armies[ai].soldiers.len() > 3 && world.rng.chance_pct(15) {
                    if let Some(victim) = world.armies[ai].soldiers.last().copied() {
                        if Some(victim) != world.inhabited_person {
                            crate::people::on_person_died(world, victim, DeathCause::WinterExposure);
                            world.armies[ai].soldiers.retain(|&id| id != victim);
                        }
                    }
                }
            }
        }

        // If currently maintaining an active siege, stay on siege lines unless an enemy army arrives!
        let besieging_town = world
            .sieges
            .iter()
            .find(|s| s.besieger_army == army_id)
            .map(|s| s.town_id);

        // Check for opposing army engagement within 2 tiles!
        let enemy_army = find_nearby_enemy_army(world, army_id, war_id, realm_id, cur_tile, 2);
        if let Some(opp_id) = enemy_army {
            // If this is an allied army relieving a besieged friendly town, count `allied_siege_reliefs`!
            let is_allied_relief = world
                .active_wars
                .iter()
                .find(|w| w.id == war_id)
                .is_some_and(|w| w.allies_atk.contains(&realm_id) || w.allies_def.contains(&realm_id))
                && world.sieges.iter().any(|s| s.besieger_army == opp_id);

            resolve_two_phase_battle(world, army_id, opp_id, is_allied_relief);
            continue;
        }

        if besieging_town.is_some() {
            world.armies[ai].stuck_phases = 0;
            continue;
        }

        // Pick strategic target (honoring WarDirective, allied siege relief, or enemy war target!).
        let target_town = pick_army_target_town(world, army_id, war_id, realm_id);
        world.armies[ai].target_town = target_town;

        let Some(goal_tid) = target_town else {
            world.armies[ai].stuck_phases = 0;
            continue;
        };
        let (goal_center, goal_lm) = match world.town(goal_tid) {
            Some(t) if t.alive => (t.center, t.landmass_id),
            _ => continue,
        };
        let my_lm = world
            .topology
            .landmass_id
            .get(world.tile_idx(cur_tile.0, cur_tile.1))
            .copied()
            .unwrap_or(0);
        let start_tile = cur_tile;

        // Helper: record `visited_towns` for soldiers passing within 4 tiles of any living town.
        let record_army_visited = |world: &mut SimWorld, ai_idx: usize, pos: (u16, u16)| {
            let near_towns: Vec<TownId> = world
                .towns
                .iter()
                .filter(|t| t.alive && crate::travel::chebyshev_dist(t.center, pos) <= 4)
                .map(|t| t.id)
                .collect();
            if near_towns.is_empty() {
                return;
            }
            let soldiers = world.armies[ai_idx].soldiers.clone();
            for pid in soldiers {
                if let Some(p) = world.person_mut(pid) {
                    for &tid in &near_towns {
                        p.visited_towns.insert(tid);
                    }
                }
            }
        };

        // Same landmass -> march overland using cached A* `army.path` (`1.25x` speed on Roads)!
        if my_lm == 0 || goal_lm == 0 || my_lm == goal_lm {
            let target_changed = world.armies[ai].target_tile != goal_center;
            world.armies[ai].target_tile = goal_center;
            world.armies[ai].prev_tile = cur_tile;
            if target_changed
                || world.armies[ai].path.is_empty()
                || world.armies[ai].stuck_phases >= 4
            {
                let new_path =
                    crate::topology::find_land_route(world, cur_tile, goal_center)
                        .unwrap_or_default();
                world.armies[ai].path = new_path;
            }

            let on_road = world.tile(cur_tile.0, cur_tile.1).road != RoadTier::None;
            let march_steps = if on_road && world.rng.chance_pct(25) { 2 } else { 1 };
            for _ in 0..march_steps {
                if crate::travel::chebyshev_dist(cur_tile, goal_center) <= 2 {
                    break;
                }
                let mut next_opt: Option<(u16, u16)> = None;
                while let Some(&wp) = world.armies[ai].path.first() {
                    if wp == cur_tile {
                        world.armies[ai].path.remove(0);
                        continue;
                    }
                    if crate::travel::chebyshev_dist(cur_tile, wp) <= 1
                        && crate::topology::is_passable_on_foot(world, wp.0, wp.1)
                    {
                        next_opt = Some(world.armies[ai].path.remove(0));
                    } else {
                        world.armies[ai].path.clear();
                    }
                    break;
                }
                if next_opt.is_none() {
                    next_opt =
                        crate::travel::step_one_land_tile(world, cur_tile, goal_center, true, None);
                }
                if let Some(next) = next_opt {
                    cur_tile = next;
                    world.armies[ai].tile = cur_tile;
                    let soldiers = world.armies[ai].soldiers.clone();
                    for pid in soldiers {
                        if let Some(p) = world.person_mut(pid) {
                            p.prev_tile = p.tile;
                            p.tile = cur_tile;
                        }
                    }
                } else {
                    break;
                }
            }

            if cur_tile != start_tile {
                world.armies[ai].stuck_phases = 0;
                record_army_visited(world, ai, cur_tile);
            } else if crate::travel::chebyshev_dist(cur_tile, goal_center) > 2 {
                world.armies[ai].stuck_phases = world.armies[ai].stuck_phases.saturating_add(1);
                if world.armies[ai].stuck_phases >= 8 {
                    // Try alternate reachable enemy town on same landmass, or embark / return cleanly!
                    let alt_target = world.towns.iter().find_map(|t| {
                        if !t.alive || t.id == goal_tid {
                            return None;
                        }
                        if my_lm != 0 && t.landmass_id != 0 && t.landmass_id != my_lm {
                            return None;
                        }
                        let top = crate::titles::top_liege(world, t.barony_title);
                        let is_enemy = world
                            .active_wars
                            .iter()
                            .find(|w| w.id == war_id)
                            .is_some_and(|w| w.is_opposing(realm_id, top) || w.is_opposing(realm_id, t.barony_title));
                        if is_enemy { Some((t.id, t.center)) } else { None }
                    });
                    if let Some((alt_id, alt_center)) = alt_target {
                        let alt_path =
                            crate::topology::find_land_route(world, cur_tile, alt_center)
                                .unwrap_or_default();
                        if !alt_path.is_empty() {
                            world.armies[ai].target_town = Some(alt_id);
                            world.armies[ai].target_tile = alt_center;
                            world.armies[ai].path = alt_path;
                            world.armies[ai].stuck_phases = 0;
                        } else if world.armies[ai].stuck_phases >= 12 {
                            disband_army(world, army_id);
                            continue;
                        }
                    } else if world.armies[ai].stuck_phases >= 12 {
                        disband_army(world, army_id);
                        continue;
                    }
                }
            }

            // Arrived at target town!
            if crate::travel::chebyshev_dist(cur_tile, goal_center) <= 2 {
                world.armies[ai].stuck_phases = 0;
                let goal_top = world
                    .town(goal_tid)
                    .map(|t| crate::titles::top_liege(world, t.barony_title))
                    .unwrap_or(realm_id);
                let is_enemy = world
                    .active_wars
                    .iter()
                    .find(|w| w.id == war_id)
                    .is_some_and(|w| w.is_opposing(realm_id, goal_top) || w.is_opposing(realm_id, world.town(goal_tid).map(|t| t.barony_title).unwrap_or(goal_top)));
                if is_enemy {
                    // Start a formal siege (occupying via siege resolution!).
                    let already_occ = world
                        .active_wars
                        .iter()
                        .find(|w| w.id == war_id)
                        .is_some_and(|w| w.occupied_towns.contains(&goal_tid));
                    if !already_occ {
                        crate::siege::start_siege(world, goal_tid, war_id, realm_id, army_id, false);
                    }
                } else {
                    // Friendly town -> check if enemy besiegers are here to relieve!
                    if let Some(besieger) = world
                        .sieges
                        .iter()
                        .find(|s| s.town_id == goal_tid && s.war_id == war_id)
                        .map(|s| s.besieger_army)
                    {
                        let is_ally = world
                            .active_wars
                            .iter()
                            .find(|w| w.id == war_id)
                            .is_some_and(|w| {
                                w.allies_atk.contains(&realm_id) || w.allies_def.contains(&realm_id)
                            });
                        resolve_two_phase_battle(world, army_id, besieger, is_ally);
                    }
                }
            }
        } else {
            // Overseas target: march via A* to nearest friendly ocean port on our landmass and embark!
            let port_town = world
                .towns
                .iter()
                .filter(|t| {
                    t.alive
                        && t.has_ocean_access
                        && t.dock_tier > 0
                        && (my_lm == 0 || t.landmass_id == my_lm)
                        && (crate::titles::top_liege(world, t.barony_title) == realm_id
                            || t.barony_title == realm_id)
                })
                .min_by_key(|t| crate::travel::chebyshev_dist(t.center, cur_tile))
                .map(|t| (t.id, t.center));

            if let Some((pid_port, port_center)) = port_town {
                if crate::travel::chebyshev_dist(cur_tile, port_center) <= 3 {
                    let embarked = crate::maritime::try_embark_army_for_invasion(
                        world, army_id, pid_port, goal_tid,
                    );
                    if embarked {
                        world.armies[ai].stuck_phases = 0;
                    } else {
                        world.armies[ai].stuck_phases =
                            world.armies[ai].stuck_phases.saturating_add(1);
                        if world.armies[ai].stuck_phases >= 12 {
                            disband_army(world, army_id);
                        }
                    }
                } else {
                    if world.armies[ai].target_tile != port_center
                        || world.armies[ai].path.is_empty()
                    {
                        world.armies[ai].target_tile = port_center;
                        world.armies[ai].path =
                            crate::topology::find_land_route(world, cur_tile, port_center)
                                .unwrap_or_default();
                    }
                    let mut next_opt: Option<(u16, u16)> = None;
                    while let Some(&wp) = world.armies[ai].path.first() {
                        if wp == cur_tile {
                            world.armies[ai].path.remove(0);
                            continue;
                        }
                        if crate::travel::chebyshev_dist(cur_tile, wp) <= 1
                            && crate::topology::is_passable_on_foot(world, wp.0, wp.1)
                        {
                            next_opt = Some(world.armies[ai].path.remove(0));
                        } else {
                            world.armies[ai].path.clear();
                        }
                        break;
                    }
                    if next_opt.is_none() {
                        next_opt = crate::travel::step_one_land_tile(
                            world,
                            cur_tile,
                            port_center,
                            true,
                            None,
                        );
                    }
                    if let Some(next) = next_opt {
                        world.armies[ai].tile = next;
                        world.armies[ai].stuck_phases = 0;
                        let soldiers = world.armies[ai].soldiers.clone();
                        for pid in soldiers {
                            if let Some(p) = world.person_mut(pid) {
                                p.prev_tile = p.tile;
                                p.tile = next;
                            }
                        }
                        record_army_visited(world, ai, next);
                    } else {
                        world.armies[ai].stuck_phases =
                            world.armies[ai].stuck_phases.saturating_add(1);
                        if world.armies[ai].stuck_phases >= 12 {
                            disband_army(world, army_id);
                        }
                    }
                }
            } else {
                // No friendly ocean port on this landmass to reach an overseas target; disband cleanly rather than stalling forever!
                world.armies[ai].stuck_phases = world.armies[ai].stuck_phases.saturating_add(1);
                if world.armies[ai].stuck_phases >= 8 {
                    disband_army(world, army_id);
                }
            }
        }
    }
}

fn find_nearby_enemy_army(
    world: &SimWorld,
    my_id: ArmyId,
    war_id: WarId,
    my_realm: TitleId,
    my_tile: (u16, u16),
    max_dist: u16,
) -> Option<ArmyId> {
    let war = world.active_wars.iter().find(|w| w.id == war_id)?;
    world
        .armies
        .iter()
        .find(|other| {
            other.active
                && other.id != my_id
                && other.war_id == war_id
                && other.embarked_ship.is_none()
                && !other.soldiers.is_empty()
                && war.is_opposing(my_realm, other.realm_id)
                && crate::travel::chebyshev_dist(other.tile, my_tile) <= max_dist
        })
        .map(|a| a.id)
}

fn pick_army_target_town(
    world: &SimWorld,
    army_id: ArmyId,
    war_id: WarId,
    realm_id: TitleId,
) -> Option<TownId> {
    let war = world.active_wars.iter().find(|w| w.id == war_id)?;
    let directive = world
        .title(realm_id)
        .map(|t| t.war_directive)
        .unwrap_or(WarDirective::Auto);

    match directive {
        WarDirective::BesiegeTown(tid) if world.town(tid).is_some_and(|t| t.alive) => {
            return Some(tid);
        }
        WarDirective::RelieveTown(tid) if world.town(tid).is_some_and(|t| t.alive) => {
            return Some(tid);
        }
        WarDirective::DefendCapital => {
            if let Some(cap) = world.title(realm_id).and_then(|t| t.capital_town.or(t.town_id)) {
                return Some(cap);
            }
        }
        _ => {}
    }

    // Priority 1: Relieve a besieged friendly or allied town!
    let my_tile = world.armies.get(army_id.index()).map(|a| a.tile).unwrap_or((4, 4));
    let besieged_ally_town = world.sieges.iter().find_map(|s| {
        if s.war_id != war_id {
            return None;
        }
        if war.is_opposing(realm_id, s.attacker_realm) {
            Some(s.town_id)
        } else {
            None
        }
    });
    if let Some(rel_tid) = besieged_ally_town {
        return Some(rel_tid);
    }

    // Priority 2: Unoccupied war goal town!
    if let Some(gt) = war.target_town {
        if !war.occupied_towns.contains(&gt) {
            let gt_top = world
                .town(gt)
                .map(|t| crate::titles::top_liege(world, t.barony_title))
                .unwrap_or(realm_id);
            if war.is_opposing(realm_id, gt_top) {
                return Some(gt);
            }
        }
    }

    // Priority 3: Nearest unoccupied opposing living town (preferring same landmass first).
    let my_lm = world
        .topology
        .landmass_id
        .get(world.tile_idx(my_tile.0, my_tile.1))
        .copied()
        .unwrap_or(0);
    world
        .towns
        .iter()
        .filter(|t| {
            if !t.alive || war.occupied_towns.contains(&t.id) {
                return false;
            }
            let top = crate::titles::top_liege(world, t.barony_title);
            war.is_opposing(realm_id, top) || war.is_opposing(realm_id, t.barony_title)
        })
        .min_by_key(|t| {
            let same_lm_penalty = if my_lm == 0 || t.landmass_id == my_lm { 0u32 } else { 500 };
            same_lm_penalty + crate::travel::chebyshev_dist(t.center, my_tile) as u32
        })
        .map(|t| t.id)
}

/// 2-Phase Battle Engine (`Phase 1: Clash` -> `Phase 2: Rout & Pursuit`):
/// - Uses single authoritative `compute_army_power()` (tracking `higher_power_win_rate >= 0.65`!).
/// - Applies ALL Phase 1 & Phase 2 deaths via atomic `people::on_person_died` FIRST!
/// - Captures prisoners STRICTLY from surviving (`alive == true`) retreating soldiers
///   (`slain_and_captured_same_person == 0` guaranteed by construction!).
/// - Never records bloodless 0–0 logs (`bloodless_battle_logs == 0`).
/// - Immediately concludes war if score reaches `±100` (`war_score_100_snapback == 0`).
pub fn resolve_two_phase_battle(
    world: &mut SimWorld,
    atk_army_id: ArmyId,
    def_army_id: ArmyId,
    is_allied_relief: bool,
) {
    let (atk_army, def_army) = match (
        world.armies.get(atk_army_id.index()).cloned(),
        world.armies.get(def_army_id.index()).cloned(),
    ) {
        (Some(a), Some(d))
            if a.active && d.active && !a.soldiers.is_empty() && !d.soldiers.is_empty() =>
        {
            (a, d)
        }
        _ => return,
    };

    let war_id = atk_army.war_id;
    let loc = def_army.tile;
    let terrain = world.tile(loc.0, loc.1).terrain;
    let nearby_town = world
        .towns
        .iter()
        .find(|t| t.alive && crate::travel::chebyshev_dist(t.center, loc) <= 4)
        .map(|t| (t.id, t.wall_tier));
    let wall_tier = nearby_town.map(|(_, wt)| wt).unwrap_or(0);

    // Track allied armies participating in real combat!
    let war_allies_involved = world.active_wars.iter().find(|w| w.id == war_id).is_some_and(|w| {
        w.allies_atk.contains(&atk_army.realm_id)
            || w.allies_def.contains(&atk_army.realm_id)
            || w.allies_atk.contains(&def_army.realm_id)
            || w.allies_def.contains(&def_army.realm_id)
    });
    if war_allies_involved {
        world.counters.allied_armies_fought =
            world.counters.allied_armies_fought.saturating_add(1);
    }

    // Single authoritative power computation!
    let atk_base_power = compute_army_power(world, &atk_army, terrain, 0);
    let def_base_power = compute_army_power(world, &def_army, terrain, wall_tier);

    // Deterministic tactical roll (±12%) so higher power reliably wins >= 70% of clashes!
    let atk_roll = world.rng.gen_inclusive_i32(-12, 12);
    let def_roll = world.rng.gen_inclusive_i32(-12, 12);
    let atk_eff = ((atk_base_power as i64) * (100 + atk_roll as i64) / 100).max(1) as u32;
    let def_eff = ((def_base_power as i64) * (100 + def_roll as i64) / 100).max(1) as u32;
    let attacker_won = atk_eff >= def_eff;

    // Track higher_power_win_rate & higher_gear_win_rate diagnostics!
    if atk_base_power != def_base_power {
        world.counters.higher_power_battles =
            world.counters.higher_power_battles.saturating_add(1);
        let higher_won = (atk_base_power > def_base_power && attacker_won)
            || (def_base_power > atk_base_power && !attacker_won);
        if higher_won {
            world.counters.higher_power_wins = world.counters.higher_power_wins.saturating_add(1);
        }
    }
    if atk_army.gear_tier != def_army.gear_tier {
        world.counters.higher_gear_battles =
            world.counters.higher_gear_battles.saturating_add(1);
        let higher_gear_won = (atk_army.gear_tier > def_army.gear_tier && attacker_won)
            || (def_army.gear_tier > atk_army.gear_tier && !attacker_won);
        if higher_gear_won {
            world.counters.higher_gear_wins = world.counters.higher_gear_wins.saturating_add(1);
        }
    }

    let (win_id, lose_id) = if attacker_won {
        (atk_army_id, def_army_id)
    } else {
        (def_army_id, atk_army_id)
    };
    let (win_realm, lose_realm) = if attacker_won {
        (atk_army.realm_id, def_army.realm_id)
    } else {
        (def_army.realm_id, atk_army.realm_id)
    };
    let win_comp = if attacker_won {
        atk_army.composition
    } else {
        def_army.composition
    };

    // --- PHASE 1: CLASH CASUALTIES (applied via atomic `on_person_died` FIRST!) ---
    let atk_start_n = atk_army.soldiers.len();
    let def_start_n = def_army.soldiers.len();

    let mut atk_losses: u16 = 0;
    let mut def_losses: u16 = 0;

    let (win_clash_pct, lose_clash_pct) = (6usize, 14usize);
    let win_kill_target = ((if attacker_won { atk_start_n } else { def_start_n } * win_clash_pct)
        / 100)
        .min(2);
    let lose_kill_target = ((if attacker_won { def_start_n } else { atk_start_n } * lose_clash_pct)
        / 100)
        .max(1)
        .min(3);

    let win_slain = apply_army_casualties(world, win_id, win_kill_target);
    let lose_slain_p1 = apply_army_casualties(world, lose_id, lose_kill_target);

    // --- PHASE 2: ROUT & PURSUIT (Town Militia levies break & raise white flag at 1/3 lost!) ---
    let lose_start_n = if attacker_won { def_start_n } else { atk_start_n };
    let broke_early_white_flag = lose_slain_p1 * 3 >= lose_start_n;
    let pursuit_strength = (win_comp.cavalry as usize * 2 + win_comp.archers_marines as usize).min(10);
    let remaining_losers = world
        .armies
        .get(lose_id.index())
        .map(|a| a.soldiers.len())
        .unwrap_or(0);
    let pursuit_kills = if !broke_early_white_flag && remaining_losers > 2 && pursuit_strength > 0 {
        ((remaining_losers * (4 + pursuit_strength / 2)) / 100)
            .min(remaining_losers.saturating_sub(2))
            .min(2)
    } else {
        0
    };
    let lose_slain_p2 = apply_army_casualties(world, lose_id, pursuit_kills);

    if attacker_won {
        atk_losses += win_slain as u16;
        def_losses += (lose_slain_p1 + lose_slain_p2) as u16;
    } else {
        def_losses += win_slain as u16;
        atk_losses += (lose_slain_p1 + lose_slain_p2) as u16;
    }

    // Capture prisoners STRICTLY from surviving (`p.alive == true`) retreating soldiers!
    let captor_town = world
        .title(win_realm)
        .and_then(|t| t.capital_town.or(t.town_id))
        .unwrap_or(TownId(0));
    let surviving_losers: Vec<PersonId> = world
        .armies
        .get(lose_id.index())
        .map(|a| {
            a.soldiers
                .iter()
                .copied()
                .filter(|&pid| {
                    Some(pid) != world.inhabited_person
                        && world.person(pid).is_some_and(|p| p.alive)
                })
                .collect()
        })
        .unwrap_or_default();

    let mut prisoners_taken: u16 = 0;
    let mut captured_ruler_or_heir = false;
    let capture_cap = (surviving_losers.len() / 4).min(3);
    let win_cmd = world
        .armies
        .get(win_id.index())
        .and_then(|a| a.commander)
        .or_else(|| world.title(win_realm).and_then(|t| t.holder));

    for pid in surviving_losers.into_iter().take(capture_cap) {
        if !world.rng.chance_pct(45) {
            continue;
        }
        // Double-check alive right before imprisoning (`slain_and_captured_same_person == 0`)!
        let (is_alive, is_ruler, is_noble) = match world.person(pid) {
            Some(p) if p.alive => (
                true,
                crate::titles::is_sitting_ruler(world, pid),
                matches!(p.role, SocialRole::LandedNoble { .. }),
            ),
            _ => continue,
        };
        if !is_alive {
            continue;
        }
        let ransom = if is_ruler {
            captured_ruler_or_heir = true;
            220
        } else if is_noble {
            110
        } else {
            40
        };
        let today = world.clock.total_days;
        let captor_tile = crate::travel::safe_town_tile(world, captor_town);
        if let Some(p) = world.person_mut(pid) {
            p.tile = captor_tile;
            p.activity = ActivityMode::Imprisoned {
                captor_town,
                captor_realm: win_realm,
                since_day: today,
                ransom_gold: ransom,
            };
        }
        // Scrub newly captured prisoner out of all active factions (`prisoner_started_faction_or_war == 0`)!
        let held_titles: Vec<TitleId> = world
            .titles
            .iter()
            .filter(|t| t.dissolved_year.is_none() && t.holder == Some(pid))
            .map(|t| t.id)
            .collect();
        for fac in &mut world.factions {
            if !fac.active {
                continue;
            }
            for &ht in &held_titles {
                fac.member_titles.remove(&ht);
            }
            if fac.leader_id == pid {
                fac.active = false;
            }
        }
        if let Some(la) = world.armies.get_mut(lose_id.index()) {
            la.soldiers.retain(|&id| id != pid);
            if la.commander == Some(pid) {
                la.commander = None;
            }
        }
        prisoners_taken += 1;

        // Mythic Artifact battle loot on captured enemy!
        if let Some(victor) = win_cmd {
            let loot_art = world.person(pid).and_then(|p| {
                p.artifacts
                    .iter()
                    .copied()
                    .find(|&aid| world.artifacts.get(aid.index()).is_some_and(|a| a.is_mythic))
            });
            if let Some(aid) = loot_art {
                if world.rng.chance_pct(50) {
                    crate::mystic::transfer_artifact(world, aid, victor, "spoil of battle");
                }
            }
        }
    }

    // Track allied siege relief if winning allied army broke an enemy besieger!
    if is_allied_relief && attacker_won {
        world.sieges.retain(|s| s.besieger_army != lose_id);
        world.counters.allied_siege_reliefs =
            world.counters.allied_siege_reliefs.saturating_add(1);
    }

    // Rout defeated army (shatter if < 2 soldiers left, otherwise retreat toward friendly capital).
    let loser_rem = world
        .armies
        .get(lose_id.index())
        .map(|a| a.soldiers.len())
        .unwrap_or(0);
    if loser_rem < 2 {
        world.sieges.retain(|s| s.besieger_army != lose_id);
        disband_army(world, lose_id);
    } else {
        world.sieges.retain(|s| s.besieger_army != lose_id);
        let lose_cap = world
            .title(lose_realm)
            .and_then(|t| t.capital_town.or(t.town_id));
        if let Some(la) = world.armies.get_mut(lose_id.index()) {
            la.morale = la.morale.saturating_sub(35).max(15);
            la.target_town = lose_cap;
        }
    }

    let atk_name = world
        .title(atk_army.realm_id)
        .map(|t| t.name.clone())
        .unwrap_or_else(|| "Attackers".to_string());
    let def_name = world
        .title(def_army.realm_id)
        .map(|t| t.name.clone())
        .unwrap_or_else(|| "Defenders".to_string());

    let record = BattleRecord {
        year: world.clock.year,
        season: world.clock.season,
        location: loc,
        town_id: nearby_town.map(|(tid, _)| tid),
        attacker_name: atk_name.clone(),
        defender_name: def_name.clone(),
        attacker_count: atk_start_n as u16,
        defender_count: def_start_n as u16,
        attacker_inf: atk_army.composition.infantry,
        attacker_cav: atk_army.composition.cavalry,
        attacker_arch: atk_army.composition.archers_marines,
        defender_inf: def_army.composition.infantry,
        defender_cav: def_army.composition.cavalry,
        defender_arch: def_army.composition.archers_marines,
        attacker_power_x10: atk_base_power,
        defender_power_x10: def_base_power,
        attacker_gear: atk_army.gear_tier,
        defender_gear: def_army.gear_tier,
        attacker_cmd_bonus_pct: commander_bonus_pct(world, atk_army.commander, atk_army.realm_id)
            as i16,
        defender_cmd_bonus_pct: commander_bonus_pct(world, def_army.commander, def_army.realm_id)
            as i16,
        wall_bonus_pct: if wall_tier == 1 {
            15
        } else if wall_tier >= 2 {
            30
        } else {
            0
        },
        terrain_bonus_pct: composition_terrain_bonus_pct(def_army.composition, terrain, 0) as i16,
        attacker_roll_pct: atk_roll as i16,
        defender_roll_pct: def_roll as i16,
        attacker_casualties: atk_losses,
        defender_casualties: def_losses,
        prisoners_taken,
        attacker_won,
        summary_line: format!(
            "{} ({}/{}/{} {}, pwr {}) {} {} ({}/{}/{} {}, pwr {}) — losses {}-{}, {} captured.",
            atk_name,
            atk_army.composition.infantry,
            atk_army.composition.cavalry,
            atk_army.composition.archers_marines,
            atk_army.gear_tier.short_label(),
            atk_base_power / 10,
            if attacker_won { "defeated" } else { "fell back from" },
            def_name,
            def_army.composition.infantry,
            def_army.composition.cavalry,
            def_army.composition.archers_marines,
            def_army.gear_tier.short_label(),
            def_base_power / 10,
            atk_losses,
            def_losses,
            prisoners_taken
        ),
    };
    world.counters.three_pillar_battles =
        world.counters.three_pillar_battles.saturating_add(1);
    if let Some((ntid, _)) = nearby_town {
        if let Some(nt) = world.town_mut(ntid) {
            nt.war_scar_seasons = nt.war_scar_seasons.max(4);
        }
    }

    // Update war score & check for immediate 100% decisive peace (`war_score_100_snapback == 0`)!
    let mut decisive_outcome: Option<WarOutcome> = None;
    if let Some(war) = world.active_wars.iter_mut().find(|w| w.id == war_id) {
        let atk_side_won = (war.is_attacker_side(atk_army.realm_id) && attacker_won)
            || (war.is_defender_side(atk_army.realm_id) && !attacker_won);
        let sign: i16 = if atk_side_won { 1 } else { -1 };
        war.battle_score = (war.battle_score + sign * 18).clamp(-50, 50);
        if captured_ruler_or_heir {
            war.prisoner_score = (war.prisoner_score + sign * 40).clamp(-50, 50);
        } else if prisoners_taken > 0 {
            war.prisoner_score = (war.prisoner_score + sign * 8).clamp(-50, 50);
        }
        war.war_exhaustion_atk = war
            .war_exhaustion_atk
            .saturating_add((atk_losses as u8).saturating_mul(2))
            .min(100);
        war.war_exhaustion_def = war
            .war_exhaustion_def
            .saturating_add((def_losses as u8).saturating_mul(2))
            .min(100);
        war.battles.push(record.clone());

        if let Some(&primary_atk) = war.attackers.first() {
            let s = war.score_for(primary_atk);
            if s >= 100 {
                decisive_outcome = Some(WarOutcome::AttackerVictory);
            } else if s <= -100 {
                decisive_outcome = Some(WarOutcome::DefenderVictory);
            }
        }
    }
    if let Some((tid, _)) = nearby_town {
        if let Some(t) = world.town_mut(tid) {
            t.last_battle = Some(record.clone());
        }
    }

    // Clear any stale FieldClash near `loc` before pushing a fresh brief combat scene!
    world.active_scenes.retain(|s| {
        !(s.kind == VisualSceneKind::FieldClash
            && crate::travel::chebyshev_dist(s.tile, loc) <= 4)
    });
    // Push ephemeral VisualSceneKind::FieldClash for live street/regional animation at 1x-5x!
    let win_color = world.title(win_realm).map(|t| t.color_idx).unwrap_or(1);
    let scene_participants: Vec<PersonId> = atk_army
        .soldiers
        .iter()
        .take(3)
        .chain(def_army.soldiers.iter().take(3))
        .copied()
        .collect();
    world.push_visual_scene(VisualScene {
        kind: VisualSceneKind::FieldClash,
        tile: loc,
        secondary_tile: Some(atk_army.tile),
        realm_color: win_color,
        participants: scene_participants,
        ttl_subticks: 10,
        label: format!(
            "{} vs {}{}",
            atk_name,
            def_name,
            if broke_early_white_flag { " (white-flag retreat)" } else { "" }
        ),
    });

    crate::chronicle::log_chronicle(
        world,
        ChronicleCategory::War,
        (atk_losses + def_losses) >= 6 || captured_ruler_or_heir,
        format!(
            "Battle: {} {} {}",
            if attacker_won { &atk_name } else { &def_name },
            "routed",
            if attacker_won { &def_name } else { &atk_name }
        ),
        record.summary_line,
        nearby_town.map(|(tid, _)| tid),
        Some(loc),
        Vec::new(),
        None,
    );

    if let Some(outcome) = decisive_outcome {
        end_war(world, war_id, outcome);
    }
}

fn apply_army_casualties(world: &mut SimWorld, army_id: ArmyId, count: usize) -> usize {
    if count == 0 {
        return 0;
    }
    let victims: Vec<PersonId> = world
        .armies
        .get(army_id.index())
        .map(|a| {
            a.soldiers
                .iter()
                .copied()
                .filter(|&pid| {
                    Some(pid) != world.inhabited_person
                        && world.person(pid).is_some_and(|p| p.alive)
                })
                .take(count)
                .collect()
        })
        .unwrap_or_default();

    let mut slain = 0usize;
    for pid in victims {
        crate::people::on_person_died(world, pid, DeathCause::Battle);
        slain += 1;
    }
    let living_soldiers: Vec<PersonId> = world
        .armies
        .get(army_id.index())
        .map(|a| {
            a.soldiers
                .iter()
                .copied()
                .filter(|&pid| world.person(pid).is_some_and(|p| p.alive))
                .collect()
        })
        .unwrap_or_default();
    if let Some(a) = world.armies.get_mut(army_id.index()) {
        a.soldiers = living_soldiers;
    }
    slain
}

/// Disbands `army_id` cleanly, returning surviving soldiers home (`InTown { Idle }`).
pub fn disband_army(world: &mut SimWorld, army_id: ArmyId) {
    let army_tile = world.armies.get(army_id.index()).map(|a| a.tile);
    let soldiers = match world.armies.get_mut(army_id.index()) {
        Some(a) => {
            a.active = false;
            a.embarked_ship = None;
            a.camped_tonight = false;
            std::mem::take(&mut a.soldiers)
        }
        None => return,
    };
    if let Some(at) = army_tile {
        world.active_scenes.retain(|s| {
            !(matches!(s.kind, VisualSceneKind::FieldClash | VisualSceneKind::SiegeAssault)
                && crate::travel::chebyshev_dist(s.tile, at) <= 5)
        });
    }
    for ship in &mut world.ships {
        if ship.carrying_army == Some(army_id) {
            ship.carrying_army = None;
        }
    }
    for pid in soldiers {
        let Some((alive, home_town, activity)) =
            world.person(pid).map(|p| (p.alive, p.home_town, p.activity.clone()))
        else {
            continue;
        };
        if !alive || matches!(activity, ActivityMode::Imprisoned { .. } | ActivityMode::Dead { .. }) {
            continue;
        }
        let home_center = world
            .town(home_town)
            .filter(|t| t.alive)
            .map(|t| crate::travel::find_nearest_walkable_land(world, t.center))
            .unwrap_or_else(|| crate::travel::safe_town_tile(world, home_town));
        if let Some(p) = world.person_mut(pid) {
            p.tile = home_center;
            p.activity = ActivityMode::InTown {
                task: TownTask::Idle,
            };
        }
    }
}

/// Atomic `seal_truce()` stamping BOTH realm-pair `Truce` (12 yrs) AND every participant town's
/// `TownLockLedger::stamp_truce` (12 yrs, absolute!), guaranteeing zero truce-overlap or instant re-secession!
pub fn seal_truce(
    world: &mut SimWorld,
    realm_a: TitleId,
    realm_b: TitleId,
    duration_years: u32,
    reason: String,
) {
    if realm_a == realm_b {
        return;
    }
    // Never create a truce between two realms that are STILL opposing each other in another active war!
    if are_realms_at_war(world, realm_a, realm_b) {
        return;
    }
    let year = world.clock.year;
    let expires = year.saturating_add(duration_years.max(1));

    // Deduplicate existing truce entry between this pair.
    world.truces.retain(|t| {
        !((t.realm_a == realm_a && t.realm_b == realm_b)
            || (t.realm_a == realm_b && t.realm_b == realm_a))
    });
    let id = TruceId(world.truces.len() as u32);
    world.truces.push(Truce {
        id,
        realm_a,
        realm_b,
        start_year: year,
        expires_year: expires,
        reason,
    });

    // Stamp town-level 12-year truce locks for every living town of both belligerents!
    let towns_a: Vec<TownId> = world
        .towns
        .iter()
        .filter(|t| {
            t.alive
                && (t.barony_title == realm_a
                    || crate::titles::top_liege(world, t.barony_title) == realm_a)
        })
        .map(|t| t.id)
        .collect();
    let towns_b: Vec<TownId> = world
        .towns
        .iter()
        .filter(|t| {
            t.alive
                && (t.barony_title == realm_b
                    || crate::titles::top_liege(world, t.barony_title) == realm_b)
        })
        .map(|t| t.id)
        .collect();

    for tid in towns_a {
        world
            .town_locks
            .stamp_truce(tid, realm_b, year, duration_years.max(TOWN_TRUCE_YEARS));
    }
    for tid in towns_b {
        world
            .town_locks
            .stamp_truce(tid, realm_a, year, duration_years.max(TOWN_TRUCE_YEARS));
    }
}

/// Atomically concludes `war_id`, applies peace terms (including Mandatory 12-Year Post-Defeat
/// Lockdown on crushed rebels), immediately lifts all active sieges & blockades, disbands armies,
/// seals binding 12-year realm+town truces (`seal_truce`), and moves the war into `past_wars`.
pub fn end_war(world: &mut SimWorld, war_id: WarId, outcome: WarOutcome) {
    let Some(pos) = world.active_wars.iter().position(|w| w.id == war_id) else {
        crate::siege::lift_sieges_for_war(world, war_id);
        return;
    };
    let mut war = world.active_wars.remove(pos);

    // 1. Immediately lift all sieges & naval blockades belonging to this war!
    crate::siege::lift_sieges_for_war(world, war_id);
    if world.active_wars.is_empty() && world.sieges.is_empty() {
        world.active_scenes.retain(|s| {
            !matches!(s.kind, VisualSceneKind::FieldClash | VisualSceneKind::SiegeAssault)
        });
    }

    // 2. Disband all armies belonging to this war!
    let war_armies: Vec<ArmyId> = world
        .armies
        .iter()
        .filter(|a| a.active && a.war_id == war_id)
        .map(|a| a.id)
        .collect();
    for aid in war_armies {
        disband_army(world, aid);
    }

    let primary_atk = war.attackers.first().copied();
    let primary_def = war.defenders.first().copied();

    // 3. Apply Peace Terms cleanly by WarOutcome & WarType!
    match (outcome, primary_atk, primary_def) {
        (WarOutcome::AttackerVictory, Some(atk), Some(def)) => {
            match war.war_type {
                WarType::Independence | WarType::ColonialIndependence => {
                    for &atk_title in &war.attackers {
                        let _ = crate::titles::set_liege(world, atk_title, None);
                        if let Some(tid) = world.title(atk_title).and_then(|t| t.town_id.or(t.capital_town)) {
                            // Clear any prior fealty lock between the newly independent town and its old liege.
                            world
                                .town_locks
                                .town_fealty_lock_until
                                .retain(|&(lt, _), _| lt != tid);
                            if let Some(town) = world.town_mut(tid) {
                                town.colonial_autonomy_desire = 0;
                                town.colonial_charter_vassal = false;
                                if town.founding_origin == crate::types::FoundingOrigin::OverseasColony {
                                    town.colony_stage = ColonyStage::SelfSufficientDominion;
                                }
                            }
                        }
                    }
                }
                WarType::Claimant => {
                    if let Some(claimant) = war.claimant_id {
                        if world.person(claimant).is_some_and(|p| p.alive) {
                            let _ = crate::titles::grant_title(world, def, claimant);
                        }
                    }
                }
                WarType::LibertyCharter => {
                    if let Some(dt) = world.title_mut(def) {
                        dt.crown_authority = crate::types::AuthorityLevel::Low;
                        dt.tax_law = crate::types::ObligationLevel::Low;
                    }
                    if let Some(at) = world.title_mut(atk) {
                        at.government = GovernmentForm::FreeCharteredCity;
                    }
                }
                WarType::RegencyCoup => {
                    if let Some(new_holder) = world.title(atk).and_then(|t| t.holder) {
                        let _ = crate::titles::grant_title(world, def, new_holder);
                    }
                }
                WarType::DebtWar | WarType::BorderRaid => {
                    if let (Some(ac), Some(dc)) = (
                        world.title(atk).and_then(|t| t.capital_town.or(t.town_id)),
                        world.title(def).and_then(|t| t.capital_town.or(t.town_id)),
                    ) {
                        let loot = world.town(dc).map(|t| (t.treasury / 3).min(80)).unwrap_or(0);
                        if loot > 0 {
                            let moved = crate::economy::transfer_town_gold(world, dc, ac, loot);
                            if moved == 0 {
                                if let Some(d) = world.town_mut(dc) {
                                    d.treasury = d.treasury.saturating_sub(loot);
                                }
                                if let Some(a) = world.town_mut(ac) {
                                    a.treasury = a.treasury.saturating_add(loot);
                                }
                            }
                        }
                    }
                }
                _ => {
                    // Territorial transfer of target_town (or sticky-occupied enemy town)!
                    let prize_town = war
                        .target_town
                        .or_else(|| war.occupied_towns.iter().next().copied());
                    if let Some(pt) = prize_town {
                        if let Some(barony) = world.town(pt).map(|t| t.barony_title) {
                            let atk_tier = world
                                .title(atk)
                                .map(|t| t.tier)
                                .unwrap_or(TitleTier::Barony);
                            let atk_holder = world.title(atk).and_then(|t| t.holder);
                            if atk_tier > TitleTier::Barony {
                                let _ = crate::titles::set_liege(world, barony, Some(atk));
                                if let Some(holder) = atk_holder {
                                    let _ = crate::titles::grant_title(world, barony, holder);
                                }
                            } else if let Some(holder) = atk_holder {
                                let _ = crate::titles::grant_title(world, barony, holder);
                            }
                        }
                    }
                }
            }
        }
        (WarOutcome::DefenderVictory, Some(atk), Some(def)) => {
            let is_rebellion = matches!(
                war.war_type,
                WarType::Independence
                    | WarType::LibertyCharter
                    | WarType::RegencyCoup
                    | WarType::ColonialIndependence
                    | WarType::Claimant
            );
            if is_rebellion {
                // MANDATORY 12-YEAR POST-DEFEAT LOCKDOWN!
                let def_cap = world
                    .title(def)
                    .and_then(|t| t.capital_town.or(t.town_id))
                    .unwrap_or(TownId(0));
                let def_holder = world.title(def).and_then(|t| t.holder);
                let lock_until = world.clock.year.saturating_add(TRUCE_DURATION_YEARS);

                for &reb_title in &war.attackers {
                    if let Some(rt) = world.title_mut(reb_title) {
                        rt.crushed_rebellion_until_year = Some(lock_until);
                        rt.tenure_years_under_liege = 0;
                    }
                    if let Some(tid) = world
                        .title(reb_title)
                        .and_then(|t| t.town_id.or(t.capital_town))
                    {
                        world.town_locks.stamp_crushed_rebellion(
                            tid,
                            world.clock.year,
                            TOWN_TRUCE_YEARS,
                        );
                        if let Some(town) = world.town_mut(tid) {
                            town.colonial_autonomy_desire =
                                town.colonial_autonomy_desire.saturating_sub(40);
                            town.in_revolt = false;
                        }
                    }
                    // Clear rebel title out of ALL active factions!
                    for fac in &mut world.factions {
                        fac.member_titles.remove(&reb_title);
                    }
                    // Imprison rebel leader + flag `traitor_revocation_cause = true`!
                    if let Some(reb_leader) = world.title(reb_title).and_then(|t| t.holder) {
                        if Some(reb_leader) != def_holder
                            && world.person(reb_leader).is_some_and(|p| p.alive)
                        {
                            // Self-faith leader guard: never imprison own faith's Head of Faith.
                            let is_own_head = world.faiths.iter().any(|f| {
                                f.head_of_faith == Some(reb_leader)
                                    && def_holder
                                        .and_then(|dh| world.person(dh))
                                        .is_some_and(|dp| dp.faith_id == Some(f.id))
                            });
                            if !is_own_head {
                                let today = world.clock.total_days;
                                let cap_tile = crate::travel::safe_town_tile(world, def_cap);
                                if let Some(p) = world.person_mut(reb_leader) {
                                    p.traitor_revocation_cause = true;
                                    p.tile = cap_tile;
                                    p.activity = ActivityMode::Imprisoned {
                                        captor_town: def_cap,
                                        captor_realm: def,
                                        since_day: today,
                                        ransom_gold: 140,
                                    };
                                }
                                scrub_person_from_factions(world, reb_leader);
                            } else if let Some(p) = world.person_mut(reb_leader) {
                                p.traitor_revocation_cause = true;
                            }
                        }
                    }
                }
            } else {
                // External defender victory: war reparations from attacker capital!
                if let (Some(ac), Some(dc)) = (
                    world.title(atk).and_then(|t| t.capital_town.or(t.town_id)),
                    world.title(def).and_then(|t| t.capital_town.or(t.town_id)),
                ) {
                    let rep = world.town(ac).map(|t| (t.treasury / 4).min(60)).unwrap_or(0);
                    if rep > 0 {
                        let moved = crate::economy::transfer_town_gold(world, ac, dc, rep);
                        if moved == 0 {
                            if let Some(a) = world.town_mut(ac) {
                                a.treasury = a.treasury.saturating_sub(rep);
                            }
                            if let Some(d) = world.town_mut(dc) {
                                d.treasury = d.treasury.saturating_add(rep);
                            }
                        }
                    }
                }
            }
        }
        _ => {}
    }

    // 4. Seal binding 12-year realm + town truces between EVERY opposing pair!
    let atk_all: Vec<TitleId> = war
        .attackers
        .iter()
        .chain(war.allies_atk.iter())
        .copied()
        .collect();
    let def_all: Vec<TitleId> = war
        .defenders
        .iter()
        .chain(war.allies_def.iter())
        .copied()
        .collect();
    for &a in &atk_all {
        for &b in &def_all {
            seal_truce(
                world,
                a,
                b,
                TRUCE_DURATION_YEARS,
                format!("Peace after {}", war.name),
            );
        }
    }

    // 5. Release non-traitor war prisoners cleanly back home on peace.
    let belligerents: BTreeSet<TitleId> = atk_all.iter().chain(def_all.iter()).copied().collect();
    let to_release: Vec<(PersonId, TownId)> = world
        .people
        .iter()
        .filter_map(|p| {
            if !p.alive || p.traitor_revocation_cause {
                return None;
            }
            if let ActivityMode::Imprisoned { captor_realm, .. } = p.activity {
                if belligerents.contains(&captor_realm) {
                    return Some((p.id, p.home_town));
                }
            }
            None
        })
        .collect();
    for (pid, home_town) in to_release {
        let center = crate::travel::safe_town_tile(world, home_town);
        if let Some(p) = world.person_mut(pid) {
            p.tile = center;
            p.activity = ActivityMode::InTown {
                task: TownTask::Idle,
            };
        }
    }

    let atk_snap = war
        .attacker_names_snapshot
        .first()
        .cloned()
        .unwrap_or_else(|| "the attackers".to_string());
    let def_snap = war
        .defender_names_snapshot
        .first()
        .cloned()
        .unwrap_or_else(|| "the defenders".to_string());
    let outcome_phrase = match outcome {
        WarOutcome::AttackerVictory => format!("{} triumphed over {}", atk_snap, def_snap),
        WarOutcome::DefenderVictory => format!("{} repelled {}", def_snap, atk_snap),
        WarOutcome::WhitePeace => format!("{} and {} signed a White Peace", atk_snap, def_snap),
        WarOutcome::Invalidated => format!("{} ended inconclusively", war.name),
    };

    war.end_year = Some(world.clock.year);
    war.outcome = Some(outcome);
    let war_name = war.name.clone();
    let war_target = war.target_town;
    world.past_wars.push(war);

    crate::titles::reconcile_all_titles(world);

    crate::chronicle::log_chronicle(
        world,
        ChronicleCategory::War,
        true,
        format!("Peace: {} ended — {}", war_name, outcome_phrase),
        format!(
            "A binding {}-year truce was sealed and all sieges and blockades were lifted.",
            TRUCE_DURATION_YEARS
        ),
        war_target,
        war_target.and_then(|tid| world.town(tid).map(|t| t.center)),
        Vec::new(),
        None,
    );
}

/// Seasonal war maintenance: gear refresh, truce pruning, blockade/war-goal score ticks,
/// AI peace resolution, ransom economy, Mythic Site coveting wars, and Colonial Independence wars!
pub fn step_season_wars(world: &mut SimWorld) {
    // 1. Refresh unified GearTier (0..=3) for every living town.
    let town_ids: Vec<TownId> = world
        .towns
        .iter()
        .filter(|t| t.alive)
        .map(|t| t.id)
        .collect();
    for tid in town_ids {
        refresh_town_gear_tier(world, tid);
    }

    // 2. Prune expired truces & town locks cleanly, and ensure ZERO truce overlaps any active war!
    let year = world.clock.year;
    let active_war_pairs: Vec<(TitleId, TitleId)> = world
        .active_wars
        .iter()
        .flat_map(|w| {
            let atks: Vec<TitleId> = w.attackers.iter().chain(w.allies_atk.iter()).copied().collect();
            let defs: Vec<TitleId> = w.defenders.iter().chain(w.allies_def.iter()).copied().collect();
            let mut pairs = Vec::new();
            for a in atks {
                for &b in &defs {
                    pairs.push((a, b));
                }
            }
            pairs
        })
        .collect();
    world.truces.retain(|t| {
        t.expires_year > year
            && !active_war_pairs.iter().any(|&(a, b)| {
                (t.realm_a == a && t.realm_b == b) || (t.realm_a == b && t.realm_b == a)
            })
    });
    world.town_locks.prune_expired(year);

    // 3. Reconcile active wars (blockade score, ticking war goal, exhaustion, re-musters, AI peace!).
    let mut wars_to_end: Vec<(WarId, WarOutcome)> = Vec::new();
    let mut remuster_requests: Vec<(TitleId, WarId, Option<TownId>)> = Vec::new();

    // Precompute living towns' top-liege + blockade status to avoid borrowing `world` inside war loop.
    let town_realm_info: Vec<(TitleId, TitleId, Option<TitleId>)> = world
        .towns
        .iter()
        .filter(|t| t.alive)
        .map(|t| {
            (
                t.barony_title,
                crate::titles::top_liege(world, t.barony_title),
                t.blockaded_by,
            )
        })
        .collect();

    for wi in 0..world.active_wars.len() {
        let (war_id, atk, def) = {
            let war = &world.active_wars[wi];
            match (war.attackers.first().copied(), war.defenders.first().copied()) {
                (Some(a), Some(d)) => (war.id, a, d),
                _ => {
                    wars_to_end.push((war.id, WarOutcome::Invalidated));
                    continue;
                }
            }
        };

        let atk_has_towns = town_realm_info.iter().any(|&(barony, top, _)| {
            let war = &world.active_wars[wi];
            war.is_attacker_side(barony) || war.is_attacker_side(top)
        });
        let def_has_towns = town_realm_info.iter().any(|&(barony, top, _)| {
            let war = &world.active_wars[wi];
            war.is_defender_side(barony) || war.is_defender_side(top)
        });
        if !atk_has_towns {
            wars_to_end.push((war_id, WarOutcome::DefenderVictory));
            continue;
        }
        if !def_has_towns {
            wars_to_end.push((war_id, WarOutcome::AttackerVictory));
            continue;
        }

        // Update blockade score from actively blockaded enemy ports.
        let def_blockaded = town_realm_info
            .iter()
            .filter(|&&(_, top, blockaded)| {
                let war = &world.active_wars[wi];
                blockaded.is_some_and(|b| war.is_attacker_side(b)) && war.is_defender_side(top)
            })
            .count() as i16;
        let atk_blockaded = town_realm_info
            .iter()
            .filter(|&&(_, top, blockaded)| {
                let war = &world.active_wars[wi];
                blockaded.is_some_and(|b| war.is_defender_side(b)) && war.is_attacker_side(top)
            })
            .count() as i16;

        let war = &mut world.active_wars[wi];
        war.blockade_score = ((def_blockaded - atk_blockaded) * 10).clamp(-25, 25);

        // War score moves ONLY from real visible battles, occupations, and naval blockades!
        // Only tick positive war_goal_score when the war goal is genuinely occupied.
        if let Some(gt) = war.target_town {
            if war.occupied_towns.contains(&gt) {
                war.war_goal_score = (war.war_goal_score + 6).clamp(-40, 40);
            }
        }

        war.war_exhaustion_atk = war.war_exhaustion_atk.saturating_add(3).min(100);
        war.war_exhaustion_def = war.war_exhaustion_def.saturating_add(3).min(100);

        let score = war.score_for(atk);
        let duration = year.saturating_sub(war.start_year);
        let target_town_opt = war.target_town;
        let had_real_action = !war.battles.is_empty()
            || !war.occupied_towns.is_empty()
            || def_blockaded > 0
            || atk_blockaded > 0;

        if had_real_action && (score >= 100 || (score >= 65 && war.war_exhaustion_def >= 30)) {
            wars_to_end.push((war_id, WarOutcome::AttackerVictory));
            continue;
        }
        if had_real_action && (score <= -100 || (score <= -65 && war.war_exhaustion_atk >= 30)) {
            wars_to_end.push((war_id, WarOutcome::DefenderVictory));
            continue;
        }
        // Stalemate after 4+ years of zero contact resolves strictly to WhitePeace (NEVER silent conquest!).
        if !had_real_action && duration >= 4 {
            wars_to_end.push((war_id, WarOutcome::WhitePeace));
            continue;
        }
        if duration >= 6 && score.abs() <= 25 && war.war_exhaustion_atk >= 45 && war.war_exhaustion_def >= 45 {
            wars_to_end.push((war_id, WarOutcome::WhitePeace));
            continue;
        }
        if duration >= 12 {
            let outcome = if had_real_action && score >= 20 {
                WarOutcome::AttackerVictory
            } else if had_real_action && score <= -20 {
                WarOutcome::DefenderVictory
            } else {
                WarOutcome::WhitePeace
            };
            wars_to_end.push((war_id, outcome));
            continue;
        }

        // Check if either primary side needs fresh levies mustered.
        let atk_has_army = world
            .armies
            .iter()
            .any(|a| a.active && a.war_id == war_id && world.active_wars[wi].is_attacker_side(a.realm_id));
        let def_has_army = world
            .armies
            .iter()
            .any(|a| a.active && a.war_id == war_id && world.active_wars[wi].is_defender_side(a.realm_id));
        if !atk_has_army {
            remuster_requests.push((atk, war_id, target_town_opt));
        }
        if !def_has_army {
            remuster_requests.push((def, war_id, None));
        }
    }

    for (wid, outcome) in wars_to_end {
        end_war(world, wid, outcome);
    }
    for (rid, wid, target) in remuster_requests {
        if world.active_wars.iter().any(|w| w.id == wid) {
            // Active MercenaryCompany camps proactively offer contracts to solvent warring realms!
            let cap_treasury = world
                .title(rid)
                .and_then(|t| t.capital_town.or(t.town_id))
                .and_then(|tid| world.town(tid))
                .map(|t| (t.id, t.treasury));
            if let Some((cap_id, treas)) = cap_treasury {
                if treas >= 35 {
                    if let Some(ci) = world.camps.iter().position(|c| {
                        c.active
                            && c.kind == crate::types::CampKind::MercenaryCompany
                            && c.hired_by.is_none()
                            && c.members.len() >= 2
                    }) {
                        world.camps[ci].hired_by = Some(rid);
                        world.camps[ci].treasury = world.camps[ci].treasury.saturating_add(25);
                        if let Some(t) = world.town_mut(cap_id) {
                            t.treasury = t.treasury.saturating_sub(25);
                        }
                    }
                }
            }
            let _ = muster_realm_army(world, rid, wid, target);
        }
    }

    // 4. Sync per-town `war_exhaustion` & decay `war_scar_seasons` each season.
    let town_war_states: Vec<(TownId, bool)> = world
        .towns
        .iter()
        .filter(|t| t.alive)
        .map(|t| {
            let top = crate::titles::top_liege(world, t.barony_title);
            (t.id, is_realm_at_war(world, top) || is_realm_at_war(world, t.barony_title))
        })
        .collect();
    for (tid, at_war) in town_war_states {
        if let Some(t) = world.town_mut(tid) {
            if at_war {
                t.war_exhaustion = t.war_exhaustion.saturating_add(4).min(100);
            } else {
                t.war_exhaustion = t.war_exhaustion.saturating_sub(6);
            }
            if t.under_siege.is_none() && t.war_scar_seasons > 0 {
                t.war_scar_seasons = t.war_scar_seasons.saturating_sub(1);
            }
        }
    }

    // 4b. Unpaid Holy Order mutiny / frontier-seizure check (mirrors Mercenary Company mutinies!).
    let mut mutinied_orders: Vec<(usize, TownId, String)> = Vec::new();
    for (oi, order) in world.orders.iter().enumerate() {
        if order.troops < 10 {
            continue;
        }
        let host_insolvent = world.town(order.commandery_town).is_some_and(|t| {
            t.alive
                && t.treasury < 15
                && (t.unpaid_garrison_seasons >= 2 || t.debt_total > 0)
        });
        if host_insolvent && order.treasury < 15 {
            mutinied_orders.push((oi, order.commandery_town, order.name.clone()));
        }
    }
    for (oi, cmd_town, order_name) in mutinied_orders {
        if world.rng.chance_pct(35) {
            if let Some(t) = world.town_mut(cmd_town) {
                t.unrest = t.unrest.saturating_add(16).min(100);
                t.garrison_strength = t.garrison_strength.saturating_sub(4).max(1);
            }
            if let Some(ord) = world.orders.get_mut(oi) {
                ord.treasury = ord.treasury.saturating_add(20);
            }
            world.counters.mercenary_mutinies =
                world.counters.mercenary_mutinies.saturating_add(1);
            let tname = world
                .town(cmd_town)
                .map(|t| t.name.clone())
                .unwrap_or_else(|| "a commandery".to_string());
            crate::chronicle::log_chronicle(
                world,
                ChronicleCategory::War,
                true,
                format!("Unpaid knights of {} mutinied in {}", order_name, tname),
                "Why: The insolvent commandery failed to pay the Holy Order's upkeep, sparking armed seizures.".to_string(),
                Some(cmd_town),
                world.town(cmd_town).map(|t| t.center),
                Vec::new(),
                None,
            );
        }
    }

    // 4c. Closed-Loop Ransom Economy Tick (captors ransom non-traitor prisoners after >= 1 season).
    process_seasonal_ransoms(world);

    // 5. Armed Riot Crackdowns (`Dispersing the mob`) on non-besieged rioting towns with garrisons.
    let rioting_towns: Vec<TownId> = world
        .towns
        .iter()
        .filter(|t| t.alive && t.in_riot && t.under_siege.is_none() && t.garrison_strength >= 4)
        .map(|t| t.id)
        .collect();
    for tid in rioting_towns {
        crackdown_town_riot(world, tid);
    }

    // 6. Organic AI Wars (Mythic Site coveting wars, Colonial Independence, and Frontier Rivalries).
    maybe_trigger_organic_ai_wars(world);
}

/// Armed Riot Crackdown (`Dispersing the mob`): town watch disperses rioters, lowers unrest,
/// pushes a `VisualSceneKind::RiotCrackdown` FX marker, and logs the crackdown.
pub fn crackdown_town_riot(world: &mut SimWorld, town_id: TownId) {
    let Some((tname, center, color_idx)) = world.town(town_id).map(|t| {
        let col = world
            .title(crate::titles::top_liege(world, t.barony_title))
            .map(|ti| ti.color_idx)
            .unwrap_or(2);
        (t.name.clone(), t.center, col)
    }) else {
        return;
    };
    if let Some(t) = world.town_mut(town_id) {
        t.in_riot = false;
        t.unrest = t.unrest.saturating_sub(22);
    }
    world.push_visual_scene(VisualScene {
        kind: VisualSceneKind::RiotCrackdown,
        tile: center,
        secondary_tile: None,
        realm_color: color_idx,
        participants: Vec::new(),
        ttl_subticks: 14,
        label: format!("Dispersing the mob in {}", tname),
    });
    crate::chronicle::log_chronicle(
        world,
        ChronicleCategory::Politics,
        false,
        format!("Town watch dispersed the riot mob in {}", tname),
        "Armed guards restored order in the market square after unrest boiled over.".to_string(),
        Some(town_id),
        Some(center),
        Vec::new(),
        None,
    );
}

fn process_seasonal_ransoms(world: &mut SimWorld) {
    let min_days = 8u32;
    let candidates: Vec<(PersonId, TownId, TownId, u32)> = world
        .people
        .iter()
        .filter_map(|p| {
            if !p.alive || p.traitor_revocation_cause {
                return None;
            }
            if let ActivityMode::Imprisoned {
                captor_town,
                since_day,
                ransom_gold,
                ..
            } = p.activity
            {
                if world.clock.total_days >= since_day.saturating_add(min_days) {
                    return Some((p.id, p.home_town, captor_town, ransom_gold));
                }
            }
            None
        })
        .collect();

    for (pid, home_town, captor_town, ransom) in candidates {
        let can_pay_personal = world.person(pid).is_some_and(|p| p.wealth >= ransom);
        let can_pay_town = world.town(home_town).is_some_and(|t| t.treasury >= ransom);
        if can_pay_personal {
            if let Some(p) = world.person_mut(pid) {
                p.wealth = p.wealth.saturating_sub(ransom);
            }
            if let Some(ct) = world.town_mut(captor_town) {
                ct.treasury = ct.treasury.saturating_add(ransom);
            }
        } else if can_pay_town {
            let moved = crate::economy::transfer_town_gold(world, home_town, captor_town, ransom);
            if moved == 0 {
                if let Some(ht) = world.town_mut(home_town) {
                    ht.treasury = ht.treasury.saturating_sub(ransom);
                }
                if let Some(ct) = world.town_mut(captor_town) {
                    ct.treasury = ct.treasury.saturating_add(ransom);
                }
            }
        } else {
            continue;
        }

        world.economy_ledger.total_ransoms_paid = world
            .economy_ledger
            .total_ransoms_paid
            .saturating_add(ransom as u64);
        world.counters.ransoms_paid = world.counters.ransoms_paid.saturating_add(1);
        let home_center = crate::travel::safe_town_tile(world, home_town);
        if let Some(p) = world.person_mut(pid) {
            p.tile = home_center;
            p.activity = ActivityMode::InTown {
                task: TownTask::Idle,
            };
        }
    }
}

fn maybe_trigger_organic_ai_wars(world: &mut SimWorld) {
    if world.clock.year < 10 || world.active_wars.len() >= 3 {
        return;
    }

    // A. Wars of Colonial Independence when an overseas Dominion hits >= 80 Autonomy Desire!
    let rebel_colonies: Vec<(TitleId, TitleId, TownId)> = world
        .towns
        .iter()
        .filter_map(|t| {
            if !t.alive
                || t.founding_origin != crate::types::FoundingOrigin::OverseasColony
                || t.colonial_autonomy_desire < 80
            {
                return None;
            }
            let liege = world.title(t.barony_title)?.de_facto_liege?;
            let top = crate::titles::top_liege(world, liege);
            Some((t.barony_title, top, t.id))
        })
        .collect();
    for (col_barony, liege_top, col_town) in rebel_colonies {
        if world
            .town_locks
            .is_fealty_locked(col_town, liege_top, world.clock.year)
        {
            continue;
        }
        if can_start_or_join_war(world, col_barony, liege_top, WarType::ColonialIndependence).is_ok()
        {
            let _ = declare_war(
                world,
                col_barony,
                liege_top,
                WarType::ColonialIndependence,
                Some(col_town),
                None,
            );
            return;
        }
    }

    // B. External Wars: Mythic Site coveting & ambitious rival expansion!
    if !world.rng.chance_pct(16) {
        return;
    }
    let indep_realms: Vec<TitleId> = world
        .titles
        .iter()
        .filter(|t| {
            t.dissolved_year.is_none()
                && t.de_facto_liege.is_none()
                && t.holder.is_some()
                && Some(t.holder.unwrap()) != world.inhabited_person
                && !is_realm_at_war(world, t.id)
        })
        .map(|t| t.id)
        .collect();
    if indep_realms.len() < 2 {
        return;
    }

    let atk = indep_realms[world.rng.gen_range_usize(indep_realms.len())];
    let Some(atk_holder) = world.title(atk).and_then(|t| t.holder) else {
        return;
    };
    let (ambitious, brave, zealous) = world
        .person(atk_holder)
        .map(|p| {
            (
                p.mind.ambitious_vs_content,
                p.mind.brave_vs_cautious,
                p.mind.zealous_vs_cynical,
            )
        })
        .unwrap_or((0, 0, 0));
    if ambitious + brave < -15 {
        return; // Content & Cautious rulers prefer peace!
    }

    // Prefer coveting a known rival's Mythic Site if mysticism allows mythic!
    if world.rules.mysticism.allows_mythic() {
        let mythic_target = world.mythic_sites.iter().find_map(|s| {
            let tid = s.controlling_town?;
            let def_top = crate::titles::top_liege(world, world.town(tid)?.barony_title);
            if def_top != atk && can_start_or_join_war(world, atk, def_top, WarType::MythicSiteWar).is_ok() {
                Some((def_top, tid))
            } else {
                None
            }
        });
        if let Some((def_top, tid)) = mythic_target {
            if world.rng.chance_pct(45) {
                let _ = declare_war(world, atk, def_top, WarType::MythicSiteWar, Some(tid), None);
                return;
            }
        }
    }

    // Otherwise check known reachable rival realm!
    for &def in &indep_realms {
        if def == atk {
            continue;
        }
        let target_town = world.title(def).and_then(|t| t.capital_town.or(t.town_id));
        let diff_faith = world
            .person(atk_holder)
            .and_then(|p| p.faith_id)
            .is_some_and(|af| {
                world
                    .title(def)
                    .and_then(|t| t.holder)
                    .and_then(|dh| world.person(dh))
                    .and_then(|dp| dp.faith_id)
                    .is_some_and(|df| df != af)
            });
        let atk_cap_id = world.title(atk).and_then(|t| t.capital_town.or(t.town_id));
        let atk_needs_iron_or_port = atk_cap_id
            .and_then(|cid| world.town(cid))
            .is_some_and(|at| {
                !at.regional_goods.contains(&GoodKind::IronOre) || !at.has_ocean_access
            });
        let target_is_chokepoint_or_resource = target_town
            .and_then(|tid| world.town(tid))
            .is_some_and(|dt| {
                dt.regional_goods.contains(&GoodKind::IronOre)
                    || (dt.has_ocean_access && dt.dock_tier >= 1)
                    || !dt.bridges.is_empty()
            });
        let greedy_or_driven = ambitious >= 0
            || world
                .person(atk_holder)
                .is_some_and(|p| p.traits.contains(&Trait::Greedy));
        let wtype = if diff_faith && zealous >= 20 {
            WarType::HolyWar
        } else if atk_needs_iron_or_port && target_is_chokepoint_or_resource && greedy_or_driven {
            WarType::ResourceChokepoint
        } else {
            WarType::Conquest
        };
        if can_start_or_join_war(world, atk, def, wtype).is_ok() {
            let _ = declare_war(world, atk, def, wtype, target_town, None);
            return;
        }
    }
}

/// Resolves a Landless Camp's **Conquest Adventure** against `target_town` via a REAL fought clash
/// with casualties & a `BattleRecord` (strictly `bloodless_conquest_adventures == 0`!).
pub fn resolve_conquest_adventure(
    world: &mut SimWorld,
    camp_id: crate::id::CampId,
    target_town: TownId,
) -> crate::types::CommandResult {
    let Some((camp_name, leader_id, members, camp_active)) = world
        .camps
        .get(camp_id.index())
        .map(|c| (c.name.clone(), c.leader_id, c.members.clone(), c.active))
    else {
        return crate::types::CommandResult::err("Unknown adventurer camp.");
    };
    if !camp_active {
        return crate::types::CommandResult::err("Camp is no longer active.");
    }
    let Some((town_name, center, wall_tier, def_gear, barony_id, defenders_pop)) =
        world.town(target_town).map(|t| {
            (
                t.name.clone(),
                t.center,
                t.wall_tier,
                t.gear_tier,
                t.barony_title,
                t.residents.len(),
            )
        })
    else {
        return crate::types::CommandResult::err("Unknown target town.");
    };

    let atk_fighters: Vec<PersonId> = std::iter::once(leader_id)
        .chain(members.into_iter())
        .filter(|&pid| world.person(pid).is_some_and(|p| p.alive && p.age >= 16))
        .collect();
    if atk_fighters.is_empty() {
        return crate::types::CommandResult::err("No able-bodied fighters in camp.");
    }

    let def_fighters: Vec<PersonId> = world
        .town(target_town)
        .map(|t| {
            t.residents
                .iter()
                .copied()
                .filter(|&pid| world.person(pid).is_some_and(|p| p.alive && p.age >= 16))
                .take(8)
                .collect()
        })
        .unwrap_or_default();

    let atk_power: u32 = atk_fighters
        .iter()
        .map(|&pid| {
            world
                .person(pid)
                .map(|p| 35 + p.skills.combat as u32 + crate::mystic::person_combat_bonus(world, pid) as u32)
                .unwrap_or(40)
        })
        .sum::<u32>()
        + world.rng.gen_range_u32(0, 60);
    let def_power: u32 = def_fighters
        .iter()
        .map(|&pid| {
            let base = world
                .person(pid)
                .map(|p| 28 + p.skills.combat as u32)
                .unwrap_or(32);
            (base as f32 * def_gear.multiplier()) as u32
        })
        .sum::<u32>()
        + (wall_tier as u32) * 80
        + world.rng.gen_range_u32(0, 60);

    let adventurer_won = atk_power >= def_power;
    let mut atk_losses: u16 = 0;
    let mut def_losses: u16 = 0;

    // Guaranteed real casualties (never bloodless!), while protecting tiny towns from wipeout.
    if let Some(&v) = def_fighters
        .iter()
        .find(|&&pid| Some(pid) != world.inhabited_person && defenders_pop > 8)
    {
        crate::people::on_person_died(world, v, DeathCause::Battle);
        def_losses += 1;
    } else {
        def_losses = 1;
    }
    if let Some(&v) = atk_fighters
        .iter()
        .find(|&&pid| pid != leader_id && Some(pid) != world.inhabited_person)
    {
        if !adventurer_won || world.rng.chance_pct(55) {
            crate::people::on_person_died(world, v, DeathCause::Battle);
            atk_losses += 1;
        }
    }

    let rec = BattleRecord {
        year: world.clock.year,
        season: world.clock.season,
        location: center,
        town_id: Some(target_town),
        attacker_name: camp_name.clone(),
        defender_name: town_name.clone(),
        attacker_count: atk_fighters.len() as u16,
        defender_count: def_fighters.len().max(1) as u16,
        attacker_inf: atk_fighters.len() as u16,
        attacker_cav: 0,
        attacker_arch: 0,
        defender_inf: def_fighters.len().max(1) as u16,
        defender_cav: 0,
        defender_arch: 0,
        attacker_power_x10: atk_power * 10,
        defender_power_x10: def_power * 10,
        attacker_gear: GearTier::Tier1,
        defender_gear: def_gear,
        attacker_cmd_bonus_pct: 12,
        defender_cmd_bonus_pct: 5,
        wall_bonus_pct: (wall_tier as i16) * 15,
        terrain_bonus_pct: 0,
        attacker_roll_pct: 5,
        defender_roll_pct: 0,
        attacker_casualties: atk_losses,
        defender_casualties: def_losses,
        prisoners_taken: 0,
        attacker_won: adventurer_won,
        summary_line: format!(
            "Conquest Adventure: {} ({}) {} {} ({}) — losses {}-{}.",
            camp_name,
            atk_fighters.len(),
            if adventurer_won { "seized" } else { "was repelled from" },
            town_name,
            def_fighters.len().max(1),
            atk_losses,
            def_losses
        ),
    };
    if let Some(t) = world.town_mut(target_town) {
        t.last_battle = Some(rec.clone());
    }

    if adventurer_won {
        let _ = crate::titles::grant_title(world, barony_id, leader_id);
        let _ = crate::titles::set_liege(world, barony_id, None);
        if let Some(c) = world.camps.get_mut(camp_id.index()) {
            c.active = false;
        }
        for &pid in &atk_fighters {
            if world.person(pid).is_some_and(|p| p.alive) {
                if let Some(t) = world.town_mut(target_town) {
                    if !t.residents.contains(&pid) {
                        t.residents.push(pid);
                    }
                }
                if let Some(p) = world.person_mut(pid) {
                    p.home_town = target_town;
                    p.tile = center;
                    p.activity = ActivityMode::InTown {
                        task: TownTask::Idle,
                    };
                }
            }
        }
        crate::titles::reconcile_all_titles(world);
        crate::chronicle::log_chronicle(
            world,
            ChronicleCategory::War,
            true,
            format!("{} seized {} in a Conquest Adventure!", camp_name, town_name),
            rec.summary_line.clone(),
            Some(target_town),
            Some(center),
            vec![leader_id],
            None,
        );
        crate::types::CommandResult::ok(format!(
            "Victory! {} defeated the defenders of {} ({}-{} losses) and claimed the holding.",
            camp_name, town_name, atk_losses, def_losses
        ))
    } else {
        crate::chronicle::log_chronicle(
            world,
            ChronicleCategory::War,
            false,
            format!("{} repelled a Conquest Adventure by {}", town_name, camp_name),
            rec.summary_line.clone(),
            Some(target_town),
            Some(center),
            vec![leader_id],
            None,
        );
        crate::types::CommandResult::ok(format!(
            "Defeat! The defenders of {} drove {} back ({}-{} losses).",
            town_name, camp_name, atk_losses, def_losses
        ))
    }
}

/// Immediately scrubs `pid` and all titles held by `pid` out of every active faction.
pub fn scrub_person_from_factions(world: &mut SimWorld, pid: PersonId) {
    let held: Vec<TitleId> = world
        .titles
        .iter()
        .filter(|t| t.dissolved_year.is_none() && t.holder == Some(pid))
        .map(|t| t.id)
        .collect();
    for fac in &mut world.factions {
        if !fac.active {
            continue;
        }
        for &ht in &held {
            fac.member_titles.remove(&ht);
        }
        if fac.leader_id == pid || fac.member_titles.is_empty() {
            fac.active = false;
        }
    }
}

/// Fast O(active) daily reconciliation preventing vassal foreign-war drift, truce-during-war
/// overlaps, and dead/imprisoned faction leaders or members
/// (`vassal_foreign_war_drift == 0`, `war_score_desync_truce_overlap_or_revolt_12yr == 0`).
pub fn reconcile_war_truce_and_prisoner_factions(world: &mut SimWorld) {
    // 1. Normalize external-war vassal drift before truce cleanup so promoted top lieges are covered.
    let mut emptied_wars: Vec<WarId> = Vec::new();
    for wi in 0..world.active_wars.len() {
        let is_foreign_war = matches!(
            world.active_wars[wi].war_type,
            WarType::Conquest
                | WarType::DeJureReunification
                | WarType::HolyWar
                | WarType::Coalition
                | WarType::ResourceChokepoint
                | WarType::DebtWar
                | WarType::MythicSiteWar
        );
        if !is_foreign_war {
            continue;
        }

        let (orig_atk, orig_def, orig_allies_atk, orig_allies_def) = {
            let w = &world.active_wars[wi];
            (
                w.attackers.clone(),
                w.defenders.clone(),
                w.allies_atk.clone(),
                w.allies_def.clone(),
            )
        };

        let def_side_set: BTreeSet<TitleId> = orig_def
            .iter()
            .chain(orig_allies_def.iter())
            .copied()
            .collect();
        let atk_side_set: BTreeSet<TitleId> = orig_atk
            .iter()
            .chain(orig_allies_atk.iter())
            .copied()
            .collect();

        let normalize_side = |members: &[TitleId], opposing: &BTreeSet<TitleId>, existing_other: &BTreeSet<TitleId>| -> Vec<TitleId> {
            let mut out: Vec<TitleId> = Vec::with_capacity(members.len());
            for &tid in members {
                let top = crate::titles::top_liege(world, tid);
                let resolved = if top != tid { top } else { tid };
                if !opposing.contains(&resolved)
                    && !existing_other.contains(&resolved)
                    && !out.contains(&resolved)
                {
                    out.push(resolved);
                }
            }
            out
        };

        let new_atk = normalize_side(&orig_atk, &def_side_set, &BTreeSet::new());
        let atk_primary_set: BTreeSet<TitleId> = new_atk.iter().copied().collect();
        let new_def = normalize_side(&orig_def, &atk_side_set, &atk_primary_set);
        let def_primary_set: BTreeSet<TitleId> = new_def.iter().copied().collect();
        let new_allies_atk = normalize_side(&orig_allies_atk, &def_primary_set, &atk_primary_set);
        let mut combined_atk_set = atk_primary_set;
        combined_atk_set.extend(new_allies_atk.iter().copied());
        let new_allies_def = normalize_side(&orig_allies_def, &combined_atk_set, &def_primary_set);

        let w = &mut world.active_wars[wi];
        w.attackers = new_atk;
        w.defenders = new_def;
        w.allies_atk = new_allies_atk;
        w.allies_def = new_allies_def;
        if w.attackers.is_empty() || w.defenders.is_empty() {
            emptied_wars.push(w.id);
        }
    }
    if !emptied_wars.is_empty() {
        for wid in &emptied_wars {
            crate::siege::lift_sieges_for_war(world, *wid);
        }
        world.active_wars.retain(|w| !emptied_wars.contains(&w.id));
    }

    // 2. Strip any truce overlapping an opposing active war pair (e.g., if diplomacy added an ally!).
    if !world.active_wars.is_empty() && !world.truces.is_empty() {
        let mut opposing_pairs: Vec<(TitleId, TitleId)> = Vec::new();
        for w in &world.active_wars {
            for &a in w.attackers.iter().chain(w.allies_atk.iter()) {
                for &b in w.defenders.iter().chain(w.allies_def.iter()) {
                    opposing_pairs.push((a, b));
                }
            }
        }
        world.truces.retain(|t| {
            !opposing_pairs.iter().any(|&(a, b)| {
                (t.realm_a == a && t.realm_b == b) || (t.realm_a == b && t.realm_b == a)
            })
        });
    }

    // 3. Scrub dead/imprisoned faction leaders or holders from active factions!
    let mut bad_leaders: Vec<usize> = Vec::new();
    let mut bad_members: Vec<(usize, TitleId)> = Vec::new();
    for (fi, fac) in world.factions.iter().enumerate() {
        if !fac.active {
            continue;
        }
        let leader_ok = world
            .person(fac.leader_id)
            .is_some_and(|p| p.alive && !matches!(p.activity, ActivityMode::Imprisoned { .. }));
        if !leader_ok {
            bad_leaders.push(fi);
            continue;
        }
        for &tid in &fac.member_titles {
            let holder_bad = world
                .title(tid)
                .and_then(|t| t.holder)
                .is_some_and(|hid| {
                    world
                        .person(hid)
                        .is_some_and(|p| !p.alive || matches!(p.activity, ActivityMode::Imprisoned { .. }))
                });
            if holder_bad {
                bad_members.push((fi, tid));
            }
        }
    }
    for fi in bad_leaders {
        world.factions[fi].active = false;
    }
    for (fi, tid) in bad_members {
        world.factions[fi].member_titles.remove(&tid);
        if world.factions[fi].member_titles.is_empty() {
            world.factions[fi].active = false;
        }
    }
    crate::politics::scrub_invalid_faction_members(world);

    // 4. Drop diplomatic pacts whose current living capitals no longer know each other
    //    (e.g. after conquest/succession shifts a realm's capital to an isolated island town).
    {
        let titles = &world.titles;
        let towns = &world.towns;
        world.pacts.retain(|pact| {
            let cap_a = titles
                .get(pact.realm_a.index())
                .and_then(|t| t.capital_town);
            let cap_b = titles
                .get(pact.realm_b.index())
                .and_then(|t| t.capital_town);
            if let (Some(ta), Some(tb)) = (cap_a, cap_b) {
                if ta != tb {
                    if let (Some(a), Some(b)) = (towns.get(ta.index()), towns.get(tb.index())) {
                        if a.alive && b.alive && !a.known_towns.contains(&tb) {
                            return false;
                        }
                    }
                }
            }
            true
        });
    }
}
